//! A publish's files, through seta's deploy resource: open the deploy the
//! manifest names, send what the server lacks, and commit if no send did.
//!
//! The request count follows the server's limits, not the file count: files
//! up to `request_bytes` are packed into sends of at most that many bytes,
//! `concurrency_hint` at a time; a larger file goes by the chunked routes and
//! a link by `PUT /files`, each carrying the deploy id. Sends are idempotent
//! on the server (a part already staged is ignored), so a send cut off is
//! sent again whole, and a deploy the server lost is opened again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::StreamExt as _;
use sha2::{Digest, Sha256};

use crate::build::emit::commerce::COMMERCE_PATH;
use crate::deploy::{profile, progress, upload, PublishError};
use crate::seta::client::{MossSetaClient, SetaError, SITE_NOT_FOUND};
use crate::seta::deploys::{file_part_framing, DeployAnswer, DeployState, Limits, Need, MULTIPART_CLOSE};
use crate::seta::upload_policy::Throughput;
use crate::types::content::{parse_entry, MODE_FILE, MODE_SYMLINK};

/// Opens after the first that one publish makes before it gives up: a lost
/// deploy, a file a commit found gone, or a corrected manifest each cost one.
const MAX_REOPENS: usize = 4;

/// What an answer without `limits` is held to: seta's own values.
const DEFAULT_LIMITS: Limits = Limits { request_bytes: 4 << 20, concurrency_hint: 6 };

pub(crate) struct Transfer<'a> {
    pub client: &'a MossSetaClient,
    pub site_id: &'a str,
    /// The generation directory the files are read from.
    pub dir: &'a Path,
    /// Files sent from memory instead: what is kept beside the generation.
    pub held: &'a HashMap<String, Vec<u8>>,
    pub(super) commerce: Option<SealedCommerce>,
    /// Each gated file's rule, declared in the manifest.
    pub gates: &'a crate::build::emit::members::Gates,
    pub sink: &'a Arc<dyn progress::DeploySink>,
    /// Publish even when the server finds it would remove most of the site
    /// ([`super::mass_remove::removal_accepted`]).
    pub allow_removal: bool,
    /// What the server checks the deploy against: refused when another copy
    /// of the folder published after this one last did. `None` publishes over anything.
    pub base: Option<&'a crate::build::manifest::change_set::PublishedSnapshot>,
    /// `[site] embeddable_on` ([`crate::build::site_config::embeddable_on`]), sent even when empty.
    pub embeddable_on: &'a [String],
}

/// Only a native build can attest to an installed audience. Pin the original
/// entry and its digest before a resumed transfer can repair a drifted file.
pub(super) struct SealedCommerce {
    entry: String,
    digest: Option<String>,
}

pub(super) async fn seal_commerce(dir: &Path, files: &HashMap<String, String>) -> Result<Option<SealedCommerce>, SetaError> {
    let Some(entry) = files.get(COMMERCE_PATH) else { return Ok(None) };
    let (mode, hash) = parse_entry(entry);
    if mode != MODE_FILE || hash.is_empty() {
        return Err(SetaError::Io(format!("Invalid manifest entry for {COMMERCE_PATH}")));
    }
    let base = tokio::fs::canonicalize(dir).await.map_err(|e| SetaError::Io(format!("Failed to resolve site dir: {e}")))?;
    let bytes = verified_bytes(None, &base, COMMERCE_PATH, entry).await?;
    let digest = serde_json::from_slice::<serde_json::Value>(&bytes)
        .is_ok_and(|json| json["subscribe"]["audience"].is_object())
        .then(|| hex::encode(Sha256::digest(&bytes)));
    Ok(Some(SealedCommerce { entry: entry.clone(), digest }))
}

async fn verified_bytes(held: Option<&Vec<u8>>, base: &Path, path: &str, entry: &str) -> Result<Vec<u8>, SetaError> {
    let bytes = match held {
        Some(bytes) => bytes.clone(),
        // allow:raw_read built output — dataless is absent
        None => tokio::fs::read(contained(base, path).await.map_err(SetaError::Io)?)
            .await
            .map_err(|e| SetaError::Io(format!("Failed to read {path}: {e}")))?,
    };
    upload::verify_bytes(path, &bytes, parse_entry(entry).1).map_err(SetaError::Io)?;
    Ok(bytes)
}

/// One request's worth of the files a deploy needs.
enum Piece {
    Send(Vec<Need>),
    Chunked(Need),
    Link(Need),
}

impl Transfer<'_> {
    /// The server's answer to `files`: live, or open with what it needs.
    pub(crate) async fn open(&self, files: &HashMap<String, String>) -> Result<DeployAnswer, SetaError> {
        let mut sizes = upload::entry_sizes(self.dir, files).await.map_err(SetaError::Io)?;
        sizes.extend(self.held.iter().map(|(path, bytes)| (path.clone(), bytes.len() as u64)));
        // Something other than a file where the manifest names one would go
        // out as 0 bytes. A missing one goes unsized, which the server refuses.
        for path in files.keys().filter(|p| parse_entry(&files[*p]).0 == MODE_FILE && !sizes.contains_key(*p)) {
            if tokio::fs::try_exists(self.dir.join(path)).await.unwrap_or(false) {
                return Err(SetaError::Io(format!("Failed to stat {path}")));
            }
        }
        profile::count("manifest_kb", sizes.values().sum::<u64>().div_ceil(1024));
        let commerce_sha256 = match &self.commerce {
            Some(pin) if files.get(COMMERCE_PATH) != Some(&pin.entry) => {
                return Err(SetaError::Io(format!("Sealed {COMMERCE_PATH} changed during publish")));
            }
            Some(pin) => pin.digest.as_deref(),
            None => None,
        };
        let open = || profile::open(self.client.open_deploy(self.site_id, files, &sizes, self.allow_removal, self.base, self.embeddable_on, self.gates, commerce_sha256));
        match open().await {
            // The folder names a site this server never registered: written by
            // hand, or carried from another environment. Register it as a first
            // publish would, so a site the server knows still costs one request.
            Err(SetaError::Api { status: 404, message }) if message == SITE_NOT_FOUND => {
                self.client.register_site(self.site_id).await?;
                open().await
            }
            answer => answer,
        }
    }

    /// Sends what `answer` needs until the deploy is live. A file that changed
    /// on disk since the seal and settled is corrected in `files`, which names
    /// another deploy, so that one is opened instead.
    pub(crate) async fn finish(&self, files: &mut HashMap<String, String>, mut answer: DeployAnswer) -> Result<DeployAnswer, PublishError> {
        let base = tokio::fs::canonicalize(self.dir).await.map_err(|e| format!("Failed to resolve site dir: {e}"))?;
        let throughput = Throughput::new(answer.limits.unwrap_or(DEFAULT_LIMITS).concurrency_hint);
        let heal_cap = upload::self_heal_cap(answer.needed.len());
        // A link stores no file bytes, as the server counts them, and its send credits none.
        let total: u64 = answer.needed.iter().filter(|n| parse_entry(&n.entry).0 == MODE_FILE).map(|n| n.size).sum();
        let state = Arc::new(progress::UploadProgressState::new(total, answer.needed.len() as u32, 0));
        let ticker = Ticker::start(&state, self.sink);
        let (mut uploaded, mut upload_started) = (0, None);
        for _ in 0..=MAX_REOPENS {
            if answer.state == DeployState::Live {
                drop(ticker);
                self.sink.upload_sample(&state);
                if let Some(started) = upload_started {
                    record_upload(started, uploaded, &throughput);
                }
                profile::landed_counts(&answer);
                return Ok(answer);
            }
            let healed = self.settle(files, &answer.needed, &base, &throughput, heal_cap).await?;
            if !healed.is_empty() {
                log::info!("[deploy] correcting {} manifest entries to the bytes on disk", healed.len());
                files.extend(healed);
                answer = self.open(files).await.map_err(profile::profiled_refusal)?;
                continue;
            }
            upload_started.get_or_insert_with(std::time::Instant::now);
            let sending = answer.needed.len() as u64;
            let sent = self.send_all(&answer, &base, &state, &throughput).await;
            if sent.is_ok() {
                uploaded += sending;
            }
            answer = match sent {
                Ok(Some(live)) => live,
                Ok(None) => {
                    self.sink.stage(progress::DeployStage::Committing, 0, 0, "Making changes live...");
                    profile::commit(self.client.commit_deploy(self.site_id, &answer.deploy)).await?
                }
                Err(SetaError::Api { status: 404, .. }) => self.open(files).await.map_err(profile::profiled_refusal)?,
                Err(e) => return Err(profile::profiled_refusal(e)),
            };
        }
        Err(format!("The server still needed {} files after {MAX_REOPENS} attempts; publish again.", answer.needed.len()).into())
    }

    /// The corrected entry of each needed file whose bytes no longer match
    /// its entry and have stopped changing, and of each link re-pointed since
    /// the seal.
    async fn settle(
        &self,
        files: &HashMap<String, String>,
        needed: &[Need],
        base: &Path,
        throughput: &Throughput,
        heal_cap: usize,
    ) -> Result<HashMap<String, String>, String> {
        let at_once = std::thread::available_parallelism().map_or(4, |n| n.get());
        // Built before the stream: iterator adapters held across the await
        // leave the publish future `Send` for one borrow lifetime only, and a
        // shell that spawns it needs every one.
        let hashes: Vec<_> = needed
            .iter()
            .filter(|n| parse_entry(&n.entry).0 == MODE_FILE && !self.held.contains_key(&n.path))
            .map(|need| async move {
                let at = contained(base, &need.path).await?;
                Ok(upload::settled_hash(&need.path, &at, parse_entry(&need.entry).1, throughput, heal_cap).await?.map(|hash| (need, hash)))
            })
            .collect();
        let settled: Vec<Result<Option<(&Need, String)>, String>> = futures::stream::iter(hashes)
            .buffer_unordered(at_once)
            .collect()
            .await;
        let mut healed = HashMap::new();
        for (need, hash) in settled.into_iter().collect::<Result<Vec<_>, _>>()?.into_iter().flatten() {
            for (path, _) in files.iter().filter(|(_, e)| **e == need.entry) {
                healed.insert(path.clone(), crate::types::content::file_entry(&hash));
            }
        }
        for need in needed.iter().filter(|n| parse_entry(&n.entry).0 == MODE_SYMLINK) {
            for (path, _) in files.iter().filter(|(_, e)| **e == need.entry) {
                let target = tokio::fs::read_link(self.dir.join(path)).await.map_err(|e| format!("Failed to read symlink {path}: {e}"))?;
                let entry = crate::types::content::symlink_entry(&target.to_string_lossy());
                if entry != need.entry {
                    upload::charge_self_heal(throughput, heal_cap, path)?;
                    log::warn!("[deploy] symlink '{path}' was re-pointed since the build; publishing its current target");
                    healed.insert(path.clone(), entry);
                }
            }
        }
        Ok(healed)
    }

    /// Sends every needed piece; the answer of a send that committed, or None
    /// when none did and the deploy must be committed. A live answer wins over
    /// a sibling's error: a send whose response was lost may still have
    /// staged the parts that made the deploy live.
    async fn send_all(
        &self,
        answer: &DeployAnswer,
        base: &Path,
        state: &Arc<progress::UploadProgressState>,
        throughput: &Throughput,
    ) -> Result<Option<DeployAnswer>, SetaError> {
        let limits = answer.limits.unwrap_or(DEFAULT_LIMITS);
        let deploy = answer.deploy.as_str();
        let results: Vec<Result<Option<DeployAnswer>, SetaError>> = futures::stream::iter(pieces(&answer.needed, limits.request_bytes))
            .map(|piece| self.send_piece(piece, deploy, base, state, throughput))
            .buffer_unordered(limits.concurrency_hint.max(1))
            .collect()
            .await;
        let mut first_error = None;
        for result in results {
            match result {
                Ok(Some(a)) if a.state == DeployState::Live => return Ok(Some(a)),
                Ok(_) => {}
                Err(e) => { first_error.get_or_insert(e); }
            }
        }
        first_error.map_or(Ok(None), Err)
    }

    async fn send_piece(
        &self,
        piece: Piece,
        deploy: &str,
        base: &Path,
        state: &Arc<progress::UploadProgressState>,
        throughput: &Throughput,
    ) -> Result<Option<DeployAnswer>, SetaError> {
        let io = |e: String| SetaError::Io(e);
        match piece {
            Piece::Send(needs) => {
                let mut parts = Vec::with_capacity(needs.len());
                for need in &needs {
                    state.begin_file(&need.path, need.size);
                    let bytes = verified_bytes(self.held.get(&need.path), base, &need.path, &need.entry).await?;
                    parts.push((need.entry.clone(), bytes));
                }
                let bytes = needs.iter().map(|n| n.size).sum();
                let sent_at = std::time::Instant::now();
                throughput.note_request();
                let answer = self.client.send_to_deploy(self.site_id, deploy, &parts).await?;
                throughput.note_request_ok();
                throughput.observe(bytes, sent_at.elapsed());
                for need in &needs {
                    state.credit_bytes(need.size);
                    state.finish_file(&need.path);
                }
                crate::infra::liveness::bump();
                Ok(Some(answer))
            }
            Piece::Chunked(need) => {
                state.begin_file(&need.path, need.size);
                let at = contained(base, &need.path).await.map_err(io)?;
                let st = Arc::clone(state);
                self.client
                    .upload_file_chunked(self.site_id, &need.path, &at, need.size, deploy, throughput, Some(&move |n: u64| st.credit_bytes(n)))
                    .await?;
                state.finish_file(&need.path);
                Ok(None)
            }
            Piece::Link(need) => {
                state.begin_file(&need.path, 0);
                let target = tokio::fs::read_link(self.dir.join(&need.path))
                    .await
                    .map_err(|e| SetaError::Io(format!("Failed to read symlink {}: {e}", need.path)))?;
                let target = target.to_string_lossy().into_owned();
                if crate::types::content::symlink_entry(&target) != need.entry {
                    return Err(SetaError::Io(format!("Deploy integrity error: symlink '{}' changed since the build; publish again", need.path)));
                }
                throughput.note_request();
                self.client.upload_symlink(self.site_id, &need.path, target, deploy).await?;
                throughput.note_request_ok();
                state.finish_file(&need.path);
                crate::infra::liveness::bump();
                Ok(None)
            }
        }
    }
}

/// The upload's span and counts in the deploy profile, and its summary line.
fn record_upload(started: std::time::Instant, files: u64, throughput: &Throughput) {
    drop(crate::build::phase::PhaseTrace::since("upload", started));
    profile::count("files_uploaded", files);
    for (name, value) in throughput.profile_counts(started.elapsed()) {
        profile::count(name, value);
    }
    log::info!("{}", throughput.deploy_summary(started.elapsed()));
}

/// `needed` as requests: files up to `request_bytes` packed in order into
/// sends whose multipart body (content plus each part's framing) is at most
/// that many bytes, larger files chunked, links each alone. A lone file just
/// under the limit overshoots by its framing, which the server's slack covers.
fn pieces(needed: &[Need], request_bytes: u64) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut batch: Vec<Need> = Vec::new();
    let mut bytes = MULTIPART_CLOSE;
    for need in needed {
        match parse_entry(&need.entry).0 {
            MODE_SYMLINK => out.push(Piece::Link(need.clone())),
            _ if need.size > request_bytes => out.push(Piece::Chunked(need.clone())),
            _ => {
                let cost = need.size + file_part_framing(&need.entry);
                if !batch.is_empty() && bytes + cost > request_bytes {
                    out.push(Piece::Send(std::mem::take(&mut batch)));
                    bytes = MULTIPART_CLOSE;
                }
                bytes += cost;
                batch.push(need.clone());
            }
        }
    }
    if !batch.is_empty() {
        out.push(Piece::Send(batch));
    }
    out
}

/// `path` under `base`, refusing one a link inside the build leads out of.
async fn contained(base: &Path, path: &str) -> Result<PathBuf, String> {
    let at = tokio::fs::canonicalize(base.join(path)).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("Manifest claims '{path}' exists but it's missing on disk. Your build record (hashes.json) may be stale. Try rebuilding the site. Underlying error: {e}")
        } else {
            format!("Failed to resolve {path}: {e}")
        }
    })?;
    if !at.starts_with(base) {
        return Err(format!("Path traversal detected: {path}"));
    }
    Ok(at)
}

/// Emits the upload's progress at 4 Hz until dropped. Sampling is not a
/// liveness bump: it fires whether or not bytes moved.
struct Ticker(tokio::task::JoinHandle<()>);

impl Ticker {
    fn start(state: &Arc<progress::UploadProgressState>, sink: &Arc<dyn progress::DeploySink>) -> Self {
        let (state, sink) = (Arc::clone(state), Arc::clone(sink));
        Self(tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
            loop {
                tick.tick().await;
                sink.upload_sample(&state);
            }
        }))
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(path: &str, size: u64) -> Need {
        Need { entry: format!("100644:{:016x}", size), path: path.into(), size }
    }

    fn shape(needed: &[Need], request_bytes: u64) -> Vec<String> {
        pieces(needed, request_bytes)
            .iter()
            .map(|p| match p {
                Piece::Send(n) => n.iter().map(|n| n.path.as_str()).collect::<Vec<_>>().join("+"),
                Piece::Chunked(n) => format!("chunked {}", n.path),
                Piece::Link(n) => format!("link {}", n.path),
            })
            .collect()
    }

    #[test]
    fn needed_files_pack_into_sends_up_to_request_bytes_and_a_larger_one_goes_chunked() {
        let room = |n: u64| MULTIPART_CLOSE + n * (file_part_framing(&need("x", 0).entry) + 1);
        let needed = [need("a", 1), need("b", 1), need("c", 1), need("d", room(9)), need("e", 1)];
        assert_eq!(shape(&needed, room(2)), ["a+b", "chunked d", "c+e"]);
    }

    #[test]
    fn a_send_counts_each_parts_framing_so_its_body_stays_within_the_limit() {
        let limit = 4 << 20;
        let needed: Vec<Need> = (0..2000).map(|i| need(&format!("f{i}"), 2000 + i)).collect();
        for piece in pieces(&needed, limit) {
            let Piece::Send(batch) = piece else { panic!("small files are sent") };
            let parts: Vec<(&str, &str, Vec<u8>)> = batch.iter().map(|n| (n.entry.as_str(), "application/octet-stream", vec![0; n.size as usize])).collect();
            let borrowed: Vec<(&str, &str, &[u8])> = parts.iter().map(|(a, b, c)| (*a, *b, c.as_slice())).collect();
            let (_, body) = crate::seta::deploys::multipart(&borrowed);
            assert!(body.len() as u64 <= limit, "send of {} files is {} bytes", batch.len(), body.len());
        }
    }
}
