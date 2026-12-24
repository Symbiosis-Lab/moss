//! seta's deploy resource: open a deploy with the manifest, send the files it
//! needs, commit it if no send did.
//!
//!   POST /api/sites/:id/deploys                  manifest
//!   POST /api/sites/:id/deploys/:deploy/files    files
//!   POST /api/sites/:id/deploys/:deploy/commit   nothing
//!
//! Each answers one shape, [`DeployAnswer`]: `live`, or `open` with what is
//! still needed. A refusal is the same coded body the old routes answer, read
//! by `SetaError::from_failed_response`.

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::atomic::Ordering;

use bytes::Bytes;
use reqwest::Method;
use serde::Deserialize;

use super::client::{MossSetaClient, SetaError};
use crate::build::manifest::change_set::PublishedSnapshot;
use super::upload_policy::{manifest_request_timeout, UPLOAD_REQUEST_TIMEOUT};

/// `MossSetaClient::deploy_gzip`: no deploy answer has said `Accept-Encoding:
/// gzip` (RFC 7694) yet, one has, or the host answered 415 to a gzip body.
pub(super) const GZIP_UNKNOWN: u8 = 0;
pub(super) const GZIP_ACCEPTED: u8 = 1;
pub(super) const GZIP_REFUSED: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeployState {
    Live,
    Open,
}

/// One entry the server lacks, and the path to read its bytes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Need {
    pub entry: String,
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Limits {
    /// The largest file a send takes as a part; a larger one goes chunked.
    pub request_bytes: u64,
    pub concurrency_hint: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeployAnswer {
    /// The deploy id: the generation this manifest names.
    pub deploy: String,
    pub state: DeployState,
    #[serde(default)]
    pub needed: Vec<Need>,
    pub limits: Option<Limits>,
    pub url: Option<String>,
    /// The number of files in the site after this publish, on a commit.
    pub files_updated: Option<u32>,
    pub files_removed: Option<u32>,
    pub timestamp: Option<u64>,
    pub live_generation: Option<String>,
    /// The account the signing key belongs to now; `None` from a server that
    /// predates the field or for a key linked to no account.
    pub account: Option<String>,
    /// On a commit, each read-back stream's newest key by part name. A stream
    /// it leaves out, or a server that predates it, is pulled as before.
    pub newest: Option<std::collections::BTreeMap<String, u64>>,
}

/// Length of the `moss-<uuid>` boundary `multipart` draws.
const BOUNDARY_LEN: usize = 37;

fn part_head(boundary: &str, name: &str, content_type: &str) -> String {
    format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"f\"\r\nContent-Type: {content_type}\r\n\r\n")
}

/// Bytes `multipart` adds around a file part's content: the boundary line, its
/// headers and the closing CRLF. A send's body is the parts' content plus this
/// for each part plus `MULTIPART_CLOSE`.
pub(crate) fn file_part_framing(entry: &str) -> u64 {
    (part_head(&"-".repeat(BOUNDARY_LEN), entry, FILE_PART_TYPE).len() + 2) as u64
}

/// Bytes of the closing boundary line.
pub(crate) const MULTIPART_CLOSE: u64 = (BOUNDARY_LEN + 6) as u64;

const FILE_PART_TYPE: &str = "application/octet-stream";

/// A part's form-data name is its manifest entry; the filename is required
/// for the server to read it as bytes.
pub(crate) fn multipart(parts: &[(&str, &str, &[u8])]) -> (String, Vec<u8>) {
    let boundary = format!("moss-{}", uuid::Uuid::new_v4().simple());
    debug_assert_eq!(boundary.len(), BOUNDARY_LEN);
    let mut body = Vec::new();
    for (name, content_type, bytes) in parts {
        body.extend_from_slice(part_head(&boundary, name, content_type).as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// Open's manifest part: gzip JSON `{ files, sizes, commerce_sha256?, gated?, allow_removal?, embeddable_on, base? }`,
/// `sizes` keyed by entry. `base` is the publish this folder last recorded: the
/// server refuses the deploy when another copy published after it.
/// `embeddable_on` is always sent: the server leaves its setting alone only
/// for a client that does not know the key.
fn manifest_gz(files: &HashMap<String, String>, sizes: &HashMap<String, u64>, allow_removal: bool, base: Option<&PublishedSnapshot>, embeddable_on: &[String], gates: &crate::build::emit::members::Gates, commerce_sha256: Option<&str>) -> Result<Vec<u8>, SetaError> {
    let by_entry: HashMap<&str, u64> = files.iter().filter_map(|(path, entry)| Some((entry.as_str(), *sizes.get(path)?))).collect();
    let mut json = serde_json::json!({ "files": files, "sizes": by_entry, "embeddable_on": embeddable_on });
    if let Some(digest) = commerce_sha256 {
        json["commerce_sha256"] = digest.into();
    }
    let gated = crate::build::emit::members::gated_entries(files, gates).map_err(SetaError::Io)?;
    if !gated.is_empty() {
        json["gated"] = serde_json::json!(gated);
    }
    if allow_removal {
        json["allow_removal"] = serde_json::json!(true);
    }
    if let Some(base) = base {
        json["base"] = serde_json::json!({ "generation_id": base.live_generation_id(), "published_at": base.published_at });
    }
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(json.to_string().as_bytes()).and_then(|()| gz.finish()).map_err(|e| SetaError::Io(e.to_string()))
}

impl MossSetaClient {
    /// Opens the deploy `files` names. Opening it again is the resume.
    #[allow(clippy::too_many_arguments)]
    pub async fn open_deploy(
        &self,
        site_id: &str,
        files: &HashMap<String, String>,
        sizes: &HashMap<String, u64>,
        allow_removal: bool,
        base: Option<&PublishedSnapshot>,
        embeddable_on: &[String],
        gates: &crate::build::emit::members::Gates,
        commerce_sha256: Option<&str>,
    ) -> Result<DeployAnswer, SetaError> {
        let manifest = manifest_gz(files, sizes, allow_removal, base, embeddable_on, gates, commerce_sha256)?;
        let (content_type, body) = multipart(&[("manifest", "application/gzip", &manifest)]);
        let path = format!("/api/sites/{}/deploys", urlencoding::encode(site_id));
        log::debug!(target: "seta", "POST {}{} ({} files, {} bytes)", self.base_url, path, files.len(), body.len());
        let timeout = manifest_request_timeout(body.len() as u64);
        self.post_deploy("open deploy", &path, content_type, body.into(), None, timeout).await
    }

    /// Sends `parts` (entry, bytes) into an open deploy. The answer is live when
    /// they were the last it needed.
    pub async fn send_to_deploy(&self, site_id: &str, deploy: &str, parts: &[(String, Vec<u8>)]) -> Result<DeployAnswer, SetaError> {
        let named: Vec<(&str, &str, &[u8])> = parts.iter().map(|(entry, bytes)| (entry.as_str(), FILE_PART_TYPE, bytes.as_slice())).collect();
        let (content_type, body) = multipart(&named);
        let path = format!("/api/sites/{}/deploys/{}/files", urlencoding::encode(site_id), urlencoding::encode(deploy));
        log::debug!(target: "seta", "POST {}{} ({} files, {} bytes)", self.base_url, path, parts.len(), body.len());
        if self.deploy_gzip.load(Ordering::Relaxed) == GZIP_ACCEPTED {
            let mut gz = flate2::write::GzEncoder::new(Vec::with_capacity(body.len() / 3), flate2::Compression::default());
            let packed = gz.write_all(&body).and_then(|()| gz.finish()).map_err(|e| SetaError::Io(e.to_string()))?;
            match self.post_deploy("send to deploy", &path, content_type.clone(), packed.into(), Some("gzip"), UPLOAD_REQUEST_TIMEOUT).await {
                Err(SetaError::Api { status: 415, .. }) => self.deploy_gzip.store(GZIP_REFUSED, Ordering::Relaxed),
                answer => return answer,
            }
        }
        self.post_deploy("send to deploy", &path, content_type, body.into(), None, UPLOAD_REQUEST_TIMEOUT).await
    }

    /// Commits a deploy no send saw complete: its last piece went chunked or
    /// as a link.
    pub async fn commit_deploy(&self, site_id: &str, deploy: &str) -> Result<DeployAnswer, SetaError> {
        let path = format!("/api/sites/{}/deploys/{}/commit", urlencoding::encode(site_id), urlencoding::encode(deploy));
        self.post_deploy("commit deploy", &path, String::new(), Bytes::new(), None, UPLOAD_REQUEST_TIMEOUT).await
    }

    /// A 415 to a `Content-Encoding` body is `SetaError::Api { status: 415 }`,
    /// whatever its body says, so the send can go again plain.
    async fn post_deploy(&self, what: &str, path: &str, content_type: String, body: Bytes, encoding: Option<&str>, timeout: std::time::Duration) -> Result<DeployAnswer, SetaError> {
        let budget = super::client::RetryBudget::new();
        let (path, body, content_type) = (path, &body, content_type.as_str());
        let response = super::client::retry_transient(what, &budget, || async move {
            let mut request = self.signed(Method::POST, path, body.clone())?.timeout(timeout);
            if !content_type.is_empty() {
                request = request.header("Content-Type", content_type);
            }
            if let Some(encoding) = encoding {
                request = request.header("Content-Encoding", encoding);
            }
            let response = self.send(request).await?;
            if encoding.is_some() && response.status() == reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE {
                return Err(SetaError::Api { status: 415, message: format!("{what}: the host does not read an encoded body") });
            }
            if !response.status().is_success() {
                return Err(SetaError::from_failed_response(response).await);
            }
            Ok(response)
        })
        .await?;
        let accepts_gzip = response.headers().get_all("accept-encoding").iter()
            .filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(|coding| coding.trim().eq_ignore_ascii_case("gzip"));
        if accepts_gzip {
            let _ = self.deploy_gzip.compare_exchange(GZIP_UNKNOWN, GZIP_ACCEPTED, Ordering::Relaxed, Ordering::Relaxed);
        }
        response.json().await.map_err(|e| SetaError::Parse(e.to_string()))
    }
}
