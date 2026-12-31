//! What a publish through seta's deploy resource (`POST /api/sites/:id/deploys`,
//! then `.../deploys/:deploy/files` and `.../deploys/:deploy/commit`) must keep
//! of the route it replaces (`/sync`, one `PUT /files` per file, `/commit`).
//!
//! The stand-in below serves the deploy resource and nothing of the old route.
//! Each test names its counterpart on the old route. The dry run and
//! `NeedsSetup` hold on both routes; their tests live beside that code.

use super::{push_without_rebuild, PushContext};
use crate::build::manifest::{HashBucket, PendingManifest, SealedManifest};
use crate::types::content::SiteHashes;
use crate::build::served_path::ServedPath;
use crate::deploy::progress::{self, DeployStage, RecordingSink};
use crate::deploy::PushResult;
use crate::moss_paths::MossPaths;
use crate::seta::client::tests::Received;
use crate::identity::Identity;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const SITE: &str = "parity-test";

/// What the stand-in does with one request: answer it, or drop the connection.
pub(crate) enum Reply {
    Json(u16, serde_json::Value),
    Drop,
    /// The stand-in handles the request, then answers with this status: a
    /// response lost after the server staged its parts.
    Staged(u16),
}

/// Lets a test answer a request itself; `n` counts the requests received
/// before this one. `None` leaves it to the stand-in.
pub(crate) type Fault = dyn Fn(&Received, usize) -> Option<Reply> + Send + Sync;

/// What the stand-in serves besides the deploy resource's own answers.
#[derive(Clone)]
pub(crate) struct Seta {
    /// The largest file a send takes as a part.
    pub request_bytes: u64,
    /// The answer to `GET .../generation`; `None` answers 404.
    pub generation: Option<serde_json::Value>,
    /// Fields that override a commit's answer, such as `url` or `files_updated`.
    pub committed: serde_json::Value,
    /// The deploy a manifest names is already what the site serves.
    pub already_live: bool,
    /// The `cf-ray` every answer carries.
    pub ray: Option<&'static str>,
    /// The address every answer to an open names, as hosting serves the site.
    pub url: Option<&'static str>,
    /// Every answer says `Accept-Encoding: gzip`, and a gzip body is inflated.
    pub accepts_gzip: bool,
    /// How many sends an open answer invites at once.
    pub concurrency: u32,
    /// Entries the server stores already, as from a generation it served: an
    /// open never asks for them.
    pub holds: Vec<String>,
}

impl Default for Seta {
    fn default() -> Self {
        Self { request_bytes: 4 << 20, generation: None, committed: serde_json::json!({}), already_live: false, ray: None, url: None, accepts_gzip: true, concurrency: 6, holds: Vec::new() }
    }
}

/// The open deploy: its id, and path -> (entry, size) of what it still needs;
/// and the deploy the site serves.
#[derive(Default)]
struct Pending {
    deploy: String,
    needed: BTreeMap<String, (String, u64)>,
    files: usize,
    live: String,
}

/// seta with nothing of the old route: it answers 404 to `/sync` and `/commit`.
pub(crate) struct DeployStandIn {
    pub url: String,
    pub addr: std::net::SocketAddr,
    seen: Arc<Mutex<Vec<Received>>>,
}

impl DeployStandIn {
    /// seta with nothing live, taking sends of up to `request_bytes`.
    pub(crate) async fn start(request_bytes: u64, fault: Box<Fault>) -> Self {
        Self::serve(Seta { request_bytes, ..Seta::default() }, fault).await
    }

    pub(crate) async fn serve(seta: Seta, fault: Box<Fault>) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        tokio::spawn(async move {
            let state = Mutex::new(Pending::default());
            loop {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let raw = crate::test_drain_http_request(&mut stream).await;
                if raw.is_empty() {
                    continue;
                }
                let req = Received::from_raw(&raw);
                let n = { let mut l = log.lock().unwrap(); l.push(req.clone()); l.len() - 1 };
                let reply = match fault(&req, n) {
                    Some(Reply::Staged(status)) => { answer(&req, &state, &seta); Reply::Json(status, serde_json::json!({})) }
                    other => other.unwrap_or_else(|| answer(&req, &state, &seta)),
                };
                match reply {
                    Reply::Drop | Reply::Staged(_) => drop(stream),
                    Reply::Json(status, body) => {
                        let body = body.to_string();
                        let ray = seta.ray.map(|r| format!("cf-ray: {r}\r\n")).unwrap_or_default();
                        let gzip = if seta.accepts_gzip { "Accept-Encoding: gzip\r\n" } else { "" };
                        let resp = format!("HTTP/1.1 {status} X\r\n{ray}{gzip}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                        crate::test_respond_and_close(&mut stream, resp.as_bytes()).await;
                    }
                }
            }
        });
        Self { url, addr, seen }
    }

    pub(crate) fn requests(&self) -> Vec<Received> {
        self.seen.lock().unwrap().clone()
    }

    /// The manifest the first open carried.
    pub(crate) fn opened(&self) -> serde_json::Value {
        manifest_part(self.requests().iter().find(|r| is_open(r)).expect("the publish never opened a deploy"))
    }
}

fn answer(req: &Received, state: &Mutex<Pending>, seta: &Seta) -> Reply {
    let path = req.path_and_query.split('?').next().unwrap_or("");
    let Some((site, rest)) = path.strip_prefix("/api/sites/").and_then(|p| p.split_once('/')) else {
        return Reply::Json(404, serde_json::json!({ "error": "Not found" }));
    };
    let mut state = state.lock().unwrap();
    let state = &mut *state;
    // A deploy completes once nothing is needed; opening it again finds it live.
    let answer_for_state = |state: &mut Pending| {
        if state.deploy == state.live {
            return serde_json::json!({ "deploy": state.deploy, "state": "live", "needed": [], "live_generation": state.live });
        }
        if state.needed.is_empty() {
            state.live = state.deploy.clone();
            let mut live = serde_json::json!({ "deploy": state.deploy, "state": "live", "needed": [], "live_generation": state.deploy,
                "url": format!("https://{site}.example"), "files_updated": state.files, "files_removed": 0, "timestamp": 1_700_000_000 });
            for (k, v) in seta.committed.as_object().into_iter().flatten() {
                live[k] = v.clone();
            }
            return live;
        }
        let needed: Vec<_> = state.needed.iter().map(|(p, (e, s))| serde_json::json!({ "entry": e, "path": p, "size": s })).collect();
        serde_json::json!({ "deploy": state.deploy, "state": "open", "needed": needed,
            "limits": { "request_bytes": seta.request_bytes, "chunk_bytes": 50 << 20, "concurrency_hint": seta.concurrency }, "live_generation": null })
    };
    let answer_for = |state: &mut Pending| {
        let mut answer = answer_for_state(state);
        answer["account"] = "owner@example.test".into();
        if let Some(url) = seta.url {
            answer["url"] = url.into();
        }
        answer
    };
    let (send_path, commit_path) = (format!("deploys/{}/files", state.deploy), format!("deploys/{}/commit", state.deploy));
    match req.method.as_str() {
        "POST" if rest == "deploys" => {
            let manifest = manifest_part(req);
            let files: std::collections::HashMap<String, String> = serde_json::from_value(manifest["files"].clone()).unwrap_or_default();
            // As the server's manifest check: every entry, a link's too, declares its size.
            if let Some(entry) = files.values().find(|e| manifest["sizes"][e.as_str()].as_u64().is_none()) {
                return Reply::Json(400, serde_json::json!({ "error": format!("No byte size for entry {entry}"), "code": "invalid_manifest" }));
            }
            let deploy = crate::build::assets::paths::compute_manifest_generation_id(&files);
            if seta.already_live {
                state.live = deploy.clone();
            }
            if deploy != state.deploy {
                state.deploy = deploy;
                state.files = files.len();
                state.needed = files.iter().filter(|(_, e)| !seta.holds.contains(e)).map(|(p, e)| (p.clone(), (e.clone(), manifest["sizes"][e].as_u64().unwrap()))).collect();
            }
            take_parts(req, &mut state.needed);
            Reply::Json(200, answer_for(state))
        }
        "POST" if rest == send_path => {
            take_parts(req, &mut state.needed);
            Reply::Json(200, answer_for(state))
        }
        "POST" if rest == commit_path => Reply::Json(200, answer_for(state)),
        "PUT" if req.header("x-moss-generation") == Some(state.deploy.as_str()) => {
            let file = urlencoding::decode(rest.trim_start_matches("files/")).unwrap().into_owned();
            state.needed.remove(&file);
            Reply::Json(204, serde_json::json!({}))
        }
        "GET" if rest == "manifest" => Reply::Json(200, serde_json::json!({ "files": {} })),
        "GET" if rest == "generation" => match &seta.generation {
            Some(g) => Reply::Json(200, g.clone()),
            None => Reply::Json(404, serde_json::json!({ "error": "Not found" })),
        },
        _ => Reply::Json(404, serde_json::json!({ "error": "Not found" })),
    }
}

/// The multipart parts of `req`, its body inflated when it is gzip-encoded:
/// (name, type, bytes as the part carries them).
pub(crate) fn wire_parts(req: &Received) -> Vec<(String, String, Vec<u8>)> {
    let Some(boundary) = req.header("content-type").and_then(|c| c.split("boundary=").nth(1)) else { return Vec::new() };
    let delim = format!("--{boundary}");
    let mut body = req.body.clone();
    if req.header("content-encoding") == Some("gzip") {
        body.clear();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&req.body[..]), &mut body).unwrap();
    }
    let mut out = Vec::new();
    let starts: Vec<usize> = body.windows(delim.len()).enumerate().filter(|(_, w)| *w == delim.as_bytes()).map(|(i, _)| i).collect();
    for pair in starts.windows(2) {
        let chunk = &body[pair[0] + delim.len()..pair[1]];
        let Some(head_end) = chunk.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&chunk[..head_end]).to_string();
        let name = head.split("name=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").to_string();
        let ty = head.split("Content-Type: ").nth(1).unwrap_or("").trim().to_string();
        out.push((name, ty, chunk[head_end + 4..chunk.len().saturating_sub(2)].to_vec()));
    }
    out
}

/// The parts of `req` as seta reads them: (name, bytes), an `application/gzip`
/// part inflated.
fn parts(req: &Received) -> Vec<(String, Vec<u8>)> {
    wire_parts(req).into_iter().map(|(name, ty, bytes)| {
        if ty != "application/gzip" {
            return (name, bytes);
        }
        let mut inflated = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut inflated).unwrap();
        (name, inflated)
    }).collect()
}

pub(crate) fn manifest_part(req: &Received) -> serde_json::Value {
    parts(req).into_iter().find(|(n, _)| n == "manifest").map(|(_, b)| serde_json::from_slice(&b).unwrap()).unwrap_or_default()
}

/// The entries of the file parts `req` carries.
fn part_entries(req: &Received) -> Vec<String> {
    parts(req).into_iter().map(|(n, _)| n).filter(|n| n != "manifest").collect()
}

fn take_parts(req: &Received, needed: &mut BTreeMap<String, (String, u64)>) {
    for entry in part_entries(req) {
        needed.retain(|_, (e, _)| *e != entry);
    }
}

pub(crate) fn is_deploy_send(r: &Received) -> bool {
    r.method == "POST" && r.path_and_query.contains("/deploys/") && r.path_and_query.ends_with("/files")
}

pub(crate) fn is_open(r: &Received) -> bool {
    r.method == "POST" && r.path_and_query.ends_with("/deploys")
}

/// A sealed generation of `files` (path -> bytes) and `links` (path ->
/// target), written to disk where the publish reads it.
fn generation(dir: &std::path::Path, files: &[(&str, &[u8])], links: &[(&str, &str)]) -> SealedManifest {
    let mut pending = PendingManifest::for_build(SiteHashes::default(), crate::build::cloud_ledger::InputEvidence::new(dir));
    for (p, bytes) in files {
        let sp = ServedPath::from_cached(p.trim_start_matches("_gated/")).unwrap();
        let sp = if p.starts_with("_gated/") { sp.gated() } else { sp };
        pending.register(&sp, bytes, HashBucket::Files);
    }
    for (p, target) in links {
        pending.register_hashed(&ServedPath::from_source(p).unwrap(), &crate::types::content::symlink_entry(target), HashBucket::Files);
    }
    pending.record_gates(files.iter().filter(|(p, _)| p.starts_with("_gated/")).map(|(p, _)| (p.to_string(), "subscribers".to_string())).collect());
    let sealed = pending.seal();
    std::fs::create_dir_all(MossPaths::new(dir).generations_dir()).unwrap();
    sealed.write_publish_view(&MossPaths::new(dir).generations_dir()).unwrap();
    let gen_dir = MossPaths::new(dir).generation_dir(sealed.generation_id());
    for (p, bytes) in files {
        let at = gen_dir.join(p);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    for (p, target) in links {
        std::fs::create_dir_all(&gen_dir).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, gen_dir.join(p)).unwrap();
    }
    sealed
}

/// Publishes `sealed` from `dir` to the stand-in at `url`; the outcome and
/// every progress event.
async fn publish(dir: &std::path::Path, sealed: &SealedManifest, url: &str) -> (Result<PushResult, String>, Vec<progress::DeployProgress>) {
    let prev = std::env::var("MOSS_SETA_URL").ok();
    std::env::set_var("MOSS_SETA_URL", url);
    let identity = Identity::generate().expect("generate identity");
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn progress::DeploySink> = recording.clone();
    let ports = crate::deploy::one_shot::HeadlessDeployPorts;
    let events_lock = Arc::new(tokio::sync::Mutex::new(()));
    let cx = PushContext { folder_path: dir, identity: &identity, site_id: SITE, sink: &sink, ports: &ports, events_lock: &events_lock };
    let result = push_without_rebuild(sealed, &cx).await.map_err(|e| e.to_string());
    match prev {
        Some(u) => std::env::set_var("MOSS_SETA_URL", u),
        None => std::env::remove_var("MOSS_SETA_URL"),
    }
    (result, recording.take())
}

const PAGES: &[(&str, &[u8])] = &[("index.html", b"<h1>home</h1>"), ("a/index.html", b"page a"), ("b/index.html", b"page b")];

fn assert_published(result: &Result<PushResult, String>, seen: &[Received]) {
    assert!(seen.iter().any(is_open), "the publish never opened a deploy: {result:?}");
    assert!(matches!(result, Ok(PushResult::Success { .. })), "got {result:?}");
    assert!(!seen.iter().any(|r| r.path_and_query.ends_with("/sync") || r.path_and_query.ends_with("/commit") && !r.path_and_query.contains("/deploys/")), "the old route was used");
}

/// A send cut off mid-request is sent again, freshly signed since seta accepts
/// a nonce once, and only the files the server still lacks go a second time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_send_is_resumed_and_sends_only_what_the_server_lacks() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let dropped = Arc::new(Mutex::new(false));
    let once = Arc::clone(&dropped);
    let seta = DeployStandIn::start(4 << 20, Box::new(move |r, _| {
        (is_deploy_send(r) && !std::mem::replace(&mut *once.lock().unwrap(), true)).then_some(Reply::Drop)
    })).await;
    let dir = tempfile::tempdir().unwrap();
    // Over open's 1 MiB of inline files together, so at least one goes by a send.
    let pages: Vec<(String, Vec<u8>)> = (0..3).map(|i| (format!("p{i}/index.html"), vec![b'a' + i as u8; 400 << 10])).collect();
    let pages: Vec<(&str, &[u8])> = pages.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let sealed = generation(dir.path(), &pages, &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let at = seen.iter().position(is_deploy_send).expect("no send was made to drop");
    let mut lost = part_entries(&seen[at]);
    let mut resent: Vec<String> = seen[at + 1..].iter().filter(|r| is_open(r) || is_deploy_send(r)).flat_map(part_entries).collect();
    lost.sort();
    resent.sort();
    assert!(!lost.is_empty(), "the dropped send carried no file");
    assert_eq!(resent, lost, "after the drop the client must send exactly what the dropped send carried");
    let signed: Vec<&str> = seen.iter().filter_map(|r| r.header("authorization")).collect();
    assert_eq!(signed.len(), seen.len(), "every request is signed");
    assert_eq!(signed.iter().collect::<std::collections::HashSet<_>>().len(), signed.len(), "a retry reused a signature");
}

/// Old route: `deploy::push::tests::the_sync_sends_regular_file_sizes_and_the_upload_counts_them`.
/// The app's panel counts the needed files and bytes, and the count reaches the total.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn upload_progress_counts_each_needed_file_and_its_bytes_to_the_total() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), PAGES, &[]);

    let (result, events) = publish(dir.path(), &sealed, &seta.url).await;

    assert_published(&result, &seta.requests());
    let bytes: u64 = PAGES.iter().map(|(_, b)| b.len() as u64).sum();
    let last = events.iter().rev().find(|e| e.stage == DeployStage::Uploading).expect("an upload sample");
    assert_eq!((last.current, last.total), (PAGES.len() as u32, PAGES.len() as u32));
    assert_eq!((last.bytes_uploaded, last.bytes_total), (Some(bytes as f64), Some(bytes as f64)));
}

/// Old route: `deploy::push::tests::a_server_that_gates_is_sent_the_gated_files_and_their_policy`.
/// The manifest names each members-only file with its policy, as `/sync` does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_manifest_names_each_gated_file_with_its_policy_and_the_gated_bytes_are_sent() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home"), ("_gated/map/rows.csv", b"rows")], &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let manifest = manifest_part(seen.iter().find(|r| is_open(r)).unwrap());
    let files: std::collections::HashMap<String, String> = serde_json::from_value(manifest["files"].clone()).unwrap();
    assert_eq!(manifest["gated"], serde_json::json!({ "_gated/map/rows.csv": { "access": "subscribers", "fallback": "unauthorized" } }));
    assert!(manifest["gated"].to_string().contains("_gated/map/rows.csv"), "got {manifest}");
}

/// A notebook's viewer comes from a downloaded bundle; this puts a one-file
/// bundle where the build looks first, so the test fetches nothing.
fn stub_notebook_viewer() {
    let config = crate::build::notebook::jupyterlite_asset_config();
    let dir = crate::build::assets::asset_resolver::get_moss_assets_dir().unwrap().join(format!("{}-{}", config.name, config.sha256));
    std::fs::create_dir_all(dir.join("content")).unwrap();
    std::fs::write(dir.join("content/jupyter-lite.json"), "{}").unwrap();
    std::fs::write(dir.join(".moss-asset-manifest.json"), serde_json::json!({ "archive_sha256": config.sha256, "files": { "jupyter-lite.json": 2 } }).to_string()).unwrap();
}

/// A site moss built, with an HTML page in a members folder: the publish goes
/// through, and the page's bytes are sent only as a members-only file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_site_with_an_html_page_in_a_members_folder_publishes_whole() {
    const SECRET: &str = "harbour-row-sentinel-552901";
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // The build must read the home the stub is in, or it downloads the viewer.
    let _home = crate::infra::home::MOSS_HOME_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::system::seed_app_version(crate::vault::config::MEMBERS_MOSS);
    stub_notebook_viewer();
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in [
        (".moss/state.toml", format!("[deployment]\nsite_id = \"{SITE}\"\ndeploy_method = \"moss\"\n")),
        ("index.md", "---\ntitle: Harbour watch\n---\nWelcome.\n".into()),
        ("club/index.md", format!("---\ntitle: Club\nmembers: subscribers\ncascade:\n  members: subscribers\n---\nOpen part.\n\n<!--members-only-->\n\n{SECRET}\n")),
        ("club/old.html", format!("<!doctype html><title>Old</title><p>{SECRET}</p>")),
        ("club/rows.csv", format!("place\n{SECRET}\n")),
        ("club/tides.ipynb", r#"{"cells":[],"metadata":{},"nbformat":4,"nbformat_minor":5}"#.into()),
    ] {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let root = crate::vault::paths::VaultRoot::resolve(dir.path());
    let host = crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(root.as_str().into()));
    let sealed = crate::deploy::one_shot::build_and_seal(&root, host, crate::build::PluginMode::Skip, false).await.unwrap().expect("a seal");
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let manifest = manifest_part(seen.iter().find(|r| is_open(r)).unwrap());
    let files: BTreeMap<String, String> = serde_json::from_value(manifest["files"].clone()).unwrap();
    for path in ["_gated/club/old.html", "_gated/club/rows.csv"] {
        assert_eq!(manifest["gated"][path], serde_json::json!({ "access": "subscribers", "fallback": "unauthorized" }), "{path}");
    }
    assert!(files.contains_key("club/tides.ipynb"), "a notebook is open by its kind");
    let secret: std::collections::HashSet<String> = seen.iter().flat_map(parts)
        .filter(|(name, bytes)| name != "manifest" && bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())).map(|(name, _)| name).collect();
    let holders: Vec<&str> = files.iter().filter(|(_, entry)| secret.contains(*entry)).map(|(path, _)| path.as_str()).collect();
    assert_eq!(holders, ["_gated/club/index.html", "_gated/club/old.html", "_gated/club/rows.csv"], "the members-only bytes were sent as these files");
    assert!(holders.iter().all(|path| manifest["gated"].get(path).is_some()), "got {}", manifest["gated"]);
}

/// Old route: `deploy::push::tests::the_sync_sends_regular_file_sizes_and_the_upload_counts_them`.
/// A link is never a file part: it goes by `PUT /files/<path>` as a link,
/// carrying the deploy id. Its size is its target string's, which the server
/// requires for every entry, and the upload bar still reaches its total.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_symlink_goes_by_put_with_its_entry_mode_and_the_deploy_id() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home")], &[("latest", "index.html")]);

    let (result, events) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let put = seen.iter().find(|r| r.method == "PUT" && r.path_and_query.ends_with("/files/latest")).expect("the link's PUT");
    assert_eq!((put.header("x-moss-entry"), put.header("x-moss-generation")), (Some("120000"), Some(sealed.generation_id())));
    assert_eq!(put.body, b"index.html");
    assert!(seen.iter().flat_map(part_entries).all(|e| !e.starts_with("120000:")), "a link went as a part");
    let manifest = seta.opened();
    let home = manifest["files"]["index.html"].as_str().unwrap();
    let link = manifest["files"]["latest"].as_str().unwrap();
    assert_eq!(manifest["sizes"], serde_json::json!({ home: 4, link: "index.html".len() }), "sizes name every entry, by entry");
    let last = events.iter().rev().find(|e| e.stage == DeployStage::Uploading).expect("an upload sample");
    assert_eq!((last.bytes_uploaded, last.bytes_total), (Some(4.0), Some(4.0)));
}

/// A sealed generation of `entries` (path -> the entry the seal recorded), and
/// the generation directory, where the test writes what is really on disk.
fn sealed_with(dir: &std::path::Path, entries: &[(&str, String)]) -> (SealedManifest, std::path::PathBuf) {
    let mut pending = PendingManifest::for_build(SiteHashes::default(), crate::build::cloud_ledger::InputEvidence::new(dir));
    for (p, entry) in entries {
        pending.register_hashed(&ServedPath::from_source(p).unwrap(), entry, HashBucket::Files);
    }
    let sealed = pending.seal();
    let gen_dir = MossPaths::new(dir).generation_dir(sealed.generation_id());
    std::fs::create_dir_all(&gen_dir).unwrap();
    (sealed, gen_dir)
}

/// The files the last open named.
fn last_opened(seen: &[Received]) -> serde_json::Value {
    manifest_part(seen.iter().rev().find(|r| is_open(r)).expect("an open"))["files"].clone()
}

/// Old route: `deploy::push::tests::a_self_healed_file_corrects_its_manifest_entry_before_commit`.
/// A file a racing rebuild rewrote after the seal ships with its real bytes,
/// and the deploy that goes live names their hash, never the sealed one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_rewritten_since_the_seal_goes_live_under_its_real_hash() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let real = b"<html>what a rebuild wrote after the seal</html>";
    let stale = crate::types::content::file_entry("0000000000000000");
    let (sealed, gen_dir) = sealed_with(dir.path(), &[("index.html", stale.clone())]);
    std::fs::write(gen_dir.join("index.html"), real).unwrap();

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let healed = crate::types::content::file_entry(&crate::build::assets::paths::compute_binary_hash(real));
    assert_eq!(last_opened(&seen), serde_json::json!({ "index.html": healed }));
    assert!(seen.iter().flat_map(part_entries).all(|e| e != stale), "the stale entry was sent");
}

/// Old route: `deploy::push::tests::a_drifted_symlink_target_self_heals_instead_of_failing_the_deploy`.
/// A link re-pointed after the seal ships with its current target.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_re_pointed_since_the_seal_goes_live_with_its_current_target() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let (sealed, gen_dir) = sealed_with(dir.path(), &[("link", crate::types::content::symlink_entry("stale-target"))]);
    std::os::unix::fs::symlink("current-target", gen_dir.join("link")).unwrap();

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    assert_eq!(last_opened(&seen), serde_json::json!({ "link": crate::types::content::symlink_entry("current-target") }));
    let put = seen.iter().find(|r| r.method == "PUT").expect("the link's PUT");
    assert_eq!(put.body, b"current-target");
}

/// Old route: `seta::sites_tests::upload_file_chunked_signs_each_request_and_sends_the_generation_once`.
/// A file over the server's `request_bytes` goes by the chunked routes, whose
/// session carries the deploy id the server named, never as a part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_over_request_bytes_goes_chunked_with_the_deploy_id() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(64, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let big = vec![b'x'; 200];
    let sealed = generation(dir.path(), &[("index.html", b"home"), ("big.bin", &big)], &[]);

    let _ = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert!(seen.iter().any(is_open), "the publish never opened a deploy");
    let create = seen.iter().find(|r| r.method == "POST" && r.path_and_query == format!("/api/sites/{SITE}/upload")).expect("a chunked session for big.bin");
    assert_eq!(create.header("x-moss-generation"), Some(sealed.generation_id()));
    let opened = manifest_part(seen.iter().find(|r| is_open(r)).unwrap());
    let big_entry = opened["files"]["big.bin"].as_str().unwrap().to_string();
    assert!(seen.iter().flat_map(part_entries).all(|e| e != big_entry), "the big file went as a part");
}

/// seta that cannot keep members-only files private: it refuses an open that names one.
fn refuse_gated(r: &Received, _: usize) -> Option<Reply> {
    (is_open(r) && manifest_part(r).get("gated").is_some())
        .then(|| Reply::Json(422, serde_json::json!({ "error": "This server cannot keep members-only files private.", "code": "gated_not_enforceable" })))
}

/// A server that refuses an audience (an older host given a list rule) fails
/// the publish at the open: the generation it serves now, with its members'
/// versions, stays live, and no public-only generation replaces it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_cannot_gate_keeps_the_live_generation() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(refuse_gated)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home"), ("_gated/map/rows.csv", b"rows")], &[]);
    let generations = MossPaths::new(dir.path()).generations_dir();
    std::fs::write(crate::build::manifest::publish_view::service_path(&generations, sealed.generation_id()), r#"{".moss-email/sender.json":{}}"#).unwrap();

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    assert!(result.is_err(), "got {result:?}");
    let seen = seta.requests();
    let opens: Vec<_> = seen.iter().filter(|r| is_open(r)).collect();
    assert_eq!(opens.len(), 1, "a public-only open followed the refusal");
    assert!(!seen.iter().any(is_deploy_send), "files were sent after the refusal");
    assert!(crate::deploy::publish_record_for(dir.path(), SITE).is_none(), "a refused publish was recorded");
}

/// Old route: `deploy::push::tests::a_server_error_on_sync_fails_the_publish_after_one_sync`.
/// A server error says nothing about gating: the open, retried to its four
/// attempts, fails the publish, and no public-only open follows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_error_on_open_fails_the_publish_with_no_public_only_open() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|r, _| is_open(r).then(|| Reply::Json(500, serde_json::json!({}))))).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home"), ("_gated/map/rows.csv", b"rows")], &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    assert!(result.is_err(), "got {result:?}");
    let opens: Vec<_> = seta.requests().into_iter().filter(is_open).collect();
    assert_eq!(opens.len(), 4, "one open, retried");
    assert!(opens.iter().all(|r| manifest_part(r).get("gated").is_some()), "a public-only open followed");
}

/// Old route: `deploy::push::tests::a_needed_file_without_a_size_fails_its_upload`.
/// A directory where the manifest names a file fails the publish with a plain
/// error before anything is opened, rather than going out as 0 bytes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_directory_where_the_manifest_names_a_file_fails_before_the_open() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let (sealed, gen_dir) = sealed_with(dir.path(), &[("index.html", crate::types::content::file_entry("0000000000000001"))]);
    std::fs::create_dir_all(gen_dir.join("index.html")).unwrap();

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let error = result.expect_err("a directory is not a file");
    assert!(error.ends_with("Failed to stat index.html"), "{error}");
    assert!(!seta.requests().iter().any(is_open));
}

/// The answers seta gives to open that the client turns into a named refusal:
/// (status, body, the words the publish ends with). The words are what the
/// same answer to `/sync` ended with; `mass_removal` is new to open.
fn refusals() -> Vec<(u16, serde_json::Value, String)> {
    vec![
        (413, serde_json::json!({ "error": "This site is over its storage cap.", "code": "storage_cap_exceeded", "cap_bytes": 1000, "site_bytes": 900 }), "This site is over its storage cap.".into()),
        (403, serde_json::json!({ "error": "This folder is not signed in.", "code": "folder_not_signed_in", "site": "other-site" }), "This folder isn't signed in to other-site. Sign it in again to publish it.".into()),
        (403, serde_json::json!({ "error": "subscription_expired" }), "API error: 403 - subscription_expired".into()),
        (403, serde_json::json!({ "error": "Not authorized for this site" }), "API error: 403 - Not authorized for this site".into()),
        (422, serde_json::json!({ "error": "unknown access for _gated/index.html: list", "code": "gated_not_enforceable" }), "Not published: this host can't yet limit pages to their readers.".into()),
        (410, serde_json::json!({ "error": "update", "code": "update_required", "message": "Update moss to publish.", "min_version": "0.16.0" }), "Update moss to publish. This needs moss 0.16.0 or newer.".into()),
        (409, serde_json::json!({ "error": "A newer publish replaced this one.", "code": "deploy_superseded" }), "A newer publish replaced this one.".into()),
        (409, serde_json::json!({ "error": "mass_removal", "code": "mass_removal", "files": 3, "live_files": 40, "removed": 37 }), crate::deploy::mass_remove::wipe_refusal(3, 40, 37)),
    ]
}

/// Old route: `deploy::push::tests::a_sync_that_fails_for_another_reason_sends_nothing`,
/// `seta::client_tests` (storage cap, update required, superseded,
/// sign-in) and `deploy::profile_tests::named_seta_refusals_record_their_kinds`.
/// Each refusal to open ends the publish with the words it had on `/sync`,
/// and before anything is sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_refusal_answered_to_open_ends_the_publish_with_its_old_words() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let mut wrong = Vec::new();
    for (status, body, words) in refusals() {
        let dir = tempfile::tempdir().unwrap();
        let sealed = generation(dir.path(), PAGES, &[]);
        let seta = DeployStandIn::start(4 << 20, Box::new(move |r, _| is_open(r).then(|| Reply::Json(status, body.clone())))).await;

        let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

        let seen = seta.requests();
        assert!(seen.iter().any(is_open), "{status}: the publish never opened a deploy");
        assert!(!seen.iter().any(is_deploy_send), "{status}: a refused open was followed by a send");
        assert_eq!(seen.iter().filter(|r| is_open(r)).count(), 1, "{status}: the refused open was sent again");
        if result.as_ref().err() != Some(&words) {
            wrong.push(format!("{status}: {result:?}"));
        }
    }
    assert!(wrong.is_empty(), "ended with other words:\n{}", wrong.join("\n"));
}

/// A send whose response is lost after the server staged its parts errors,
/// while a sibling's answer is live: the publish succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_answer_wins_over_a_sibling_send_that_failed() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let first: Arc<Mutex<Option<Vec<String>>>> = Arc::new(Mutex::new(None));
    let failing = Arc::clone(&first);
    let seta = DeployStandIn::start(500 << 10, Box::new(move |r, _| {
        if !is_deploy_send(r) {
            return None;
        }
        let entries = part_entries(r);
        let mut first = failing.lock().unwrap();
        (first.get_or_insert_with(|| entries.clone()) == &entries).then_some(Reply::Staged(400))
    })).await;
    let dir = tempfile::tempdir().unwrap();
    let pages: Vec<(String, Vec<u8>)> = (0..3).map(|i| (format!("p{i}/index.html"), vec![b'a' + i as u8; 400 << 10])).collect();
    let pages: Vec<(&str, &[u8])> = pages.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let sealed = generation(dir.path(), &pages, &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    assert!(first.lock().unwrap().is_some(), "no send was failed");
    assert_published(&result, &seta.requests());
}

/// The open names the sites allowed to frame this one, and `[]` when the
/// config names none, so the host clears a list the author deleted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_manifest_always_carries_embeddable_on() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    for (config, sent) in [
        ("[site]\nembeddable_on = [\"https://Example.org\"]\n", serde_json::json!(["https://example.org"])),
        ("", serde_json::json!([])),
    ] {
        let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
        let dir = tempfile::tempdir().unwrap();
        let sealed = generation(dir.path(), PAGES, &[]);
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), config).unwrap();

        let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

        let seen = seta.requests();
        assert_published(&result, &seen);
        assert_eq!(manifest_part(seen.iter().find(|r| is_open(r)).unwrap())["embeddable_on"], sent);
    }
}

/// A list moss cannot send stops the publish before any request, naming the entry.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_embeddable_on_entry_that_is_not_an_origin_stops_the_publish() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), PAGES, &[]);
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    std::fs::write(dir.path().join(".moss/config.toml"), "[site]\nembeddable_on = [\"example.org\"]\n").unwrap();

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let err = result.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("\"example.org\" is not an origin"), "got {err}");
    assert!(seta.requests().iter().all(|r| !is_open(r)), "no deploy was opened");
}

/// Publishes the three pages, then edits one too large to go inline with the
/// open, against a seta whose commit answers with `newest`; what the edit asked.
async fn one_page_edit(newest: serde_json::Value) -> (Vec<String>, String) {
    let seta = DeployStandIn::serve(Seta { committed: newest, ..Seta::default() }, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let (first, _) = publish(dir.path(), &generation(dir.path(), PAGES, &[]), &seta.url).await;
    assert_published(&first, &seta.requests());
    let before = seta.requests().len();
    let edited = vec![b'e'; 1 << 21];
    let pages: Vec<(&str, &[u8])> = PAGES.iter().map(|&(p, b)| if p == "a/index.html" { (p, edited.as_slice()) } else { (p, b) }).collect();

    let (result, _) = publish(dir.path(), &generation(dir.path(), &pages, &[]), &seta.url).await;

    assert!(matches!(result, Ok(PushResult::Success { .. })), "got {result:?}");
    let seen = &seta.requests()[before..];
    let line = |r: &Received| format!("{} {}", r.method, r.path_and_query.split('?').next().unwrap_or(""));
    let send = seen.iter().find(|r| is_deploy_send(r)).map(line).expect("the edit was never sent");
    (seen.iter().map(line).collect(), send)
}

/// A quiet site: the commit names every stream at what the folder holds, so the
/// read-back asks nothing and the edit is its open and the send that commits it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_one_page_edit_with_no_new_records_is_two_requests() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let quiet = serde_json::json!({ "newest": { "newsletter": 0, "forms": 0, "comments": 0, "analytics": 0 } });

    let (asked, send) = one_page_edit(quiet).await;

    assert_eq!(asked, [format!("POST /api/sites/{SITE}/deploys"), send]);
}

/// Only analytics moved: one page of it comes home, and nothing else is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_one_page_edit_after_new_visits_reads_back_only_analytics() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let visited = serde_json::json!({ "newest": { "newsletter": 0, "forms": 0, "comments": 0, "analytics": 7 } });

    let (asked, send) = one_page_edit(visited).await;

    assert_eq!(asked, [format!("POST /api/sites/{SITE}/deploys"), send, format!("GET /api/sites/{SITE}/events")]);
}

/// A seta that predates `newest`: every stream is read back, as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_one_page_edit_against_an_older_seta_reads_every_stream_back() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    let (asked, _) = one_page_edit(serde_json::json!({})).await;

    let gets: Vec<&str> = asked.iter().filter_map(|l| l.strip_prefix("GET ")).collect();
    assert_eq!(gets, [
        format!("/api/sites/{SITE}/subscriber-events"), format!("/api/sites/{SITE}/form-entries"),
        format!("/api/sites/{SITE}/comment-records"), format!("/api/sites/{SITE}/events"),
    ]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_signed_open_binds_only_an_audience_to_the_uploaded_commerce_bytes() {
    use crate::build::emit::commerce::COMMERCE_PATH;
    use sha2::{Digest, Sha256};
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    for (audience, already_live) in [(true, false), (true, true), (false, false)] {
        let seta = DeployStandIn::serve(Seta { already_live, ..Seta::default() }, Box::new(|r, n| {
            if r.path_and_query == "/api/sites" {
                return Some(Reply::Json(201, serde_json::json!({ "id": SITE })));
            }
            (is_open(r) && n == 0).then(|| Reply::Json(404, serde_json::json!({ "error": "Site not found" })))
        })).await;
        let dir = tempfile::tempdir().unwrap();
        let mut commerce = serde_json::json!({"site_id": SITE, "subscribe": {"turnstile": true}});
        if audience {
            commerce["subscribe"]["audience"] = serde_json::json!({"scope": "", "channel": "email"});
        }
        let bytes = serde_json::to_vec_pretty(&commerce).unwrap();
        let sealed = generation(dir.path(), &[("index.html", b"home"), (COMMERCE_PATH, &bytes)], &[]);
        let (result, _) = publish(dir.path(), &sealed, &seta.url).await;
        let seen = seta.requests();
        assert_published(&result, &seen);
        let opens: Vec<_> = seen.iter().filter(|r| is_open(r)).collect();
        assert_eq!(opens.len(), 2);
        let signer = opens[0].signer();
        let entry = last_opened(&seen)[COMMERCE_PATH].as_str().unwrap().to_string();
        let sent = seen.iter().filter(|r| is_deploy_send(r)).flat_map(parts).find(|(name, _)| name == &entry);
        assert_eq!(sent.map(|(_, data)| data), (!already_live).then(|| bytes.clone()));
        let digest = audience.then(|| serde_json::Value::String(hex::encode(Sha256::digest(&bytes))));
        for open in opens {
            assert_eq!(open.signer(), signer);
            assert_eq!(manifest_part(open).get("commerce_sha256"), digest.as_ref());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changed_commerce_bytes_are_rejected_before_open() {
    use crate::build::emit::commerce::COMMERCE_PATH;
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let seta = DeployStandIn::start(4 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home"), (COMMERCE_PATH, b"{}")], &[]);
    let at = MossPaths::new(dir.path()).generation_dir(sealed.generation_id()).join(COMMERCE_PATH);
    std::fs::write(at, br#"{"subscribe":{"audience":{"scope":"","channel":"email"}}}"#).unwrap();
    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;
    assert!(matches!(result, Err(ref e) if e.contains(COMMERCE_PATH)), "{result:?}");
    assert!(!seta.requests().iter().any(is_open));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_drift_reopen_cannot_add_an_audience_to_a_sealed_publish() {
    use crate::build::emit::commerce::COMMERCE_PATH;
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), &[("index.html", b"home"), (COMMERCE_PATH, b"{}")], &[]);
    let at = MossPaths::new(dir.path()).generation_dir(sealed.generation_id()).join(COMMERCE_PATH);
    let seta = DeployStandIn::start(4 << 20, Box::new(move |r, n| {
        if n == 0 && is_open(r) {
            std::fs::write(&at, br#"{"subscribe":{"audience":{"scope":"","channel":"email"}}}"#).unwrap();
        }
        None
    })).await;

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;
    assert!(matches!(result, Err(ref e) if e.contains(COMMERCE_PATH)), "{result:?}");
    let seen = seta.requests();
    assert_eq!(seen.iter().filter(|r| is_open(r)).count(), 1);
    assert!(seta.opened().get("commerce_sha256").is_none());
    assert!(!seen.iter().any(is_deploy_send));
}

/// A folder whose `state.toml` names a site the server never registered: the
/// open is answered "Site not found", so the publish registers that id and
/// opens again, and the site goes live rather than the publish ending in a 404.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_site_the_server_never_registered_is_registered_and_published() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let registered = Arc::new(Mutex::new(false));
    let known = Arc::clone(&registered);
    let seta = DeployStandIn::start(4 << 20, Box::new(move |r, _| {
        if r.method == "POST" && r.path_and_query == "/api/sites" {
            *known.lock().unwrap() = true;
            return Some(Reply::Json(201, serde_json::json!({ "id": SITE })));
        }
        (is_open(r) && !*known.lock().unwrap()).then(|| Reply::Json(404, serde_json::json!({ "error": "Site not found" })))
    })).await;
    let dir = tempfile::tempdir().unwrap();
    let sealed = generation(dir.path(), PAGES, &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;
    let seen = seta.requests();
    assert_published(&result, &seen);
    let register = seen.iter().filter(|r| r.method == "POST" && r.path_and_query == "/api/sites").collect::<Vec<_>>();
    assert_eq!(register.len(), 1, "{:?}", seen.iter().map(|r| &r.path_and_query).collect::<Vec<_>>());
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&register[0].body).unwrap()["id"], SITE);
}

/// A folder whose last publish served each `(path, entry)` of `served` as
/// rendition `k1`, and a build that encoded each again as other bytes and made
/// the image variants `images`; returns the entries the build made for
/// `served`, in order.
fn re_encoded(dir: &std::path::Path, served: &[(&str, &str)], images: &[(&str, &[u8])]) -> (SealedManifest, Vec<String>) {
    use crate::build::coordinator::{apply, EmitMessage};
    let mut pending = PendingManifest::for_build(SiteHashes::default(), crate::build::cloud_ledger::InputEvidence::new(dir));
    pending.register(&ServedPath::from_source("index.html").unwrap(), b"<h1>home</h1>", HashBucket::Files);
    let encodes: Vec<(&str, Vec<u8>)> = served.iter().map(|(path, _)| (*path, format!("a second encode of {path}").into_bytes())).collect();
    for (path, bytes) in &encodes {
        pending.register(&ServedPath::from_source(path).unwrap(), bytes, HashBucket::VideoOutputs);
        apply(&mut pending, EmitMessage::Derived { rel_path: (*path).into(), key: "k1".into() });
    }
    for (path, bytes) in images {
        pending.register(&ServedPath::from_source(path).unwrap(), bytes, HashBucket::ImageVariants);
    }
    let sealed = pending.seal();
    let gen_dir = MossPaths::new(dir).generation_dir(sealed.generation_id());
    std::fs::create_dir_all(&gen_dir).unwrap();
    std::fs::write(gen_dir.join("index.html"), b"<h1>home</h1>").unwrap();
    for (path, bytes) in encodes.iter().map(|(p, b)| (*p, b.as_slice())).chain(images.iter().copied()) {
        std::fs::write(gen_dir.join(path), bytes).unwrap();
    }
    let mut record = crate::build::manifest::change_set::PublishedSnapshot::from_sealed(&sealed, &crate::config::deployment::slot_for("moss", Some(SITE)).unwrap(), "2026-01-01T00:00:00Z".into());
    for (path, entry) in served {
        record.files.insert((*path).into(), (*entry).to_string());
    }
    crate::build::manifest::published_record::save(&MossPaths::new(dir), &record).unwrap();
    let entries = encodes.iter().map(|(_, bytes)| crate::types::content::file_entry(&crate::build::assets::paths::compute_binary_hash(bytes))).collect();
    (sealed, entries)
}

fn recorded_rendition(dir: &std::path::Path, path: &str) -> (String, String) {
    let record = crate::deploy::publish_record_for(dir, SITE).expect("a record");
    (record.files[path].clone(), record.derivations[path].clone())
}

/// The host still serves the rendition the record names: the publish names
/// that entry, sends none of the new bytes, and the record keeps naming it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rendition_encoded_again_under_its_published_key_is_not_sent() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let served = crate::types::content::file_entry("00000000000000aa");
    // The host holds `served`: an open naming it lacks only the page.
    let holds = served.clone();
    let seta = DeployStandIn::start(4 << 20, Box::new(move |r, _| {
        let files = manifest_part(r)["files"].clone();
        (is_open(r) && files["clip.mp4"] == holds.as_str()).then(|| {
            Reply::Json(200, serde_json::json!({ "deploy": "kept", "state": "live", "needed": [], "live_generation": "kept", "files_updated": 1, "account": "owner@example.test" }))
        })
    })).await;
    let dir = tempfile::tempdir().unwrap();
    let (sealed, encoded) = re_encoded(dir.path(), &[("clip.mp4", &served)], &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    assert_eq!(last_opened(&seen)["clip.mp4"], served.as_str());
    assert!(seen.iter().flat_map(part_entries).all(|e| e != encoded[0]), "the new encode was sent");
    assert_eq!(recorded_rendition(dir.path(), "clip.mp4"), (served, "k1".to_string()));
    assert_eq!(crate::deploy::publish_record_for(dir.path(), SITE).unwrap().live_generation_id(), "kept");
}

/// The server's only generation is an older build, and the folder's record
/// names a newer one that never landed there: each kept rendition goes with
/// its own bytes and the record names those, the image variant the server
/// lacks goes too, nothing it holds is sent, and the new build goes live. Four
/// renditions, since the transfer's drift self-heal would quietly correct up
/// to three entries and then refuse the rest as a systemic mismatch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_lost_the_newest_build_gets_every_rendition_it_lacks() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let entry = |bytes: &[u8]| crate::types::content::file_entry(&crate::build::assets::paths::compute_binary_hash(bytes));
    let (kept_image, new_image): (&[u8], &[u8]) = (b"an image variant the older build served", b"an image variant only the newer builds made");
    let older = Seta { holds: vec![entry(b"<h1>home</h1>"), entry(kept_image)], ..Seta::default() };
    let seta = DeployStandIn::serve(older, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = ["a.mp4", "b.mp4", "c.mp4", "d.mp4"];
    let served: Vec<String> = (0..paths.len()).map(|i| crate::types::content::file_entry(&format!("{:016x}", 0xaa + i))).collect();
    let pairs: Vec<(&str, &str)> = paths.iter().zip(&served).map(|(p, e)| (*p, e.as_str())).collect();
    let (sealed, encoded) = re_encoded(dir.path(), &pairs, &[("kept.800.webp", kept_image), ("new.800.webp", new_image)]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let sent: Vec<String> = seen.iter().flat_map(part_entries).collect();
    for (path, entry) in paths.iter().zip(&encoded) {
        assert_eq!(last_opened(&seen)[*path], entry.as_str(), "{path}");
        assert!(sent.contains(entry), "{path}'s encode was never sent");
        assert_eq!(recorded_rendition(dir.path(), path), (entry.clone(), "k1".to_string()));
    }
    assert!(sent.contains(&entry(new_image)), "the image variant the server lacks was never sent");
    assert!(!sent.contains(&entry(kept_image)) && !sent.contains(&entry(b"<h1>home</h1>")), "sent what the server holds: {sent:?}");
    let files: std::collections::HashMap<String, String> = serde_json::from_value(last_opened(&seen)).unwrap();
    let live = crate::deploy::publish_record_for(dir.path(), SITE).unwrap().live_generation_id();
    assert_eq!(live, crate::build::assets::paths::compute_manifest_generation_id(&files), "the new build is not what went live");
}

/// The bytes the sends of `seen` put on the wire: what `sent_kb` counts.
fn sent_bytes(seen: &[Received]) -> usize {
    seen.iter().filter(|r| is_deploy_send(r)).map(|r| r.body.len()).sum()
}

/// A host that says `Accept-Encoding: gzip` gets each send as one gzip body
/// that inflates to the parts; one that does not gets them plain.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_goes_gzipped_only_to_a_host_that_accepts_it() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let page = "<p class=\"moss-text\">a paragraph of a page</p>\n".repeat(200);
    for accepts_gzip in [true, false] {
        let seta = DeployStandIn::serve(Seta { accepts_gzip, ..Seta::default() }, Box::new(|_, _| None)).await;
        let dir = tempfile::tempdir().unwrap();
        let sealed = generation(dir.path(), &[("index.html", page.as_bytes())], &[]);

        let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

        let seen = seta.requests();
        assert_published(&result, &seen);
        let sends: Vec<_> = seen.iter().filter(|r| is_deploy_send(r)).collect();
        assert!(sends.iter().all(|r| r.header("content-encoding") == accepts_gzip.then_some("gzip")), "accepts_gzip {accepts_gzip}");
        assert_eq!(sent_bytes(&seen) < page.len() / 10, accepts_gzip);
        assert!(sends.iter().flat_map(|r| parts(r)).any(|(_, b)| b == page.as_bytes()));
    }
}

/// A host that answers 415 to a gzip body gets that send again plain, once,
/// and every later send plain, though its answers still advertise gzip. One
/// send at a time, since sends already in flight each meet the 415 themselves.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_host_refusing_the_encoding_gets_the_send_again_plain() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let refuse = |r: &Received, _: usize| (is_deploy_send(r) && r.header("content-encoding").is_some())
        .then(|| Reply::Json(415, serde_json::json!({ "error": "The body must be sent plain or gzip-encoded.", "code": "unsupported_encoding" })));
    let seta = DeployStandIn::serve(Seta { request_bytes: 48 << 10, concurrency: 1, ..Seta::default() }, Box::new(refuse)).await;
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (vec![b'a'; 40 << 10], vec![b'b'; 40 << 10], vec![b'c'; 40 << 10]);
    let sealed = generation(dir.path(), &[("a.html", &a), ("b.html", &b), ("c.html", &c)], &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let encoded: Vec<_> = seen.iter().filter(|r| is_deploy_send(r)).map(|r| r.header("content-encoding").is_some()).collect();
    assert!(encoded.iter().filter(|e| !**e).count() >= 3, "{encoded:?}");
    assert_eq!(encoded.iter().filter(|e| **e).count(), 1, "{encoded:?}");
}

/// A stylesheet-only publish of a 256-page site sent 320 files, 11,314 KB
/// (`sent_kb`). Its files, rebuilt before and after the change and diffed,
/// are read from `MOSS_RESTYLE_CASE`; gzip sends carry them in a third.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs MOSS_RESTYLE_CASE: a folder of the files a restyle publishes"]
async fn a_restyle_publish_sends_a_third_of_its_bytes() {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let case = std::path::PathBuf::from(std::env::var("MOSS_RESTYLE_CASE").expect("MOSS_RESTYLE_CASE"));
    let files: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(&case).into_iter().map(Result::unwrap).filter(|e| e.file_type().is_file())
        .map(|e| (e.path().strip_prefix(&case).unwrap().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
    let seta = DeployStandIn::start(64 << 20, Box::new(|_, _| None)).await;
    let dir = tempfile::tempdir().unwrap();
    let named: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let sealed = generation(dir.path(), &named, &[]);

    let (result, _) = publish(dir.path(), &sealed, &seta.url).await;

    let seen = seta.requests();
    assert_published(&result, &seen);
    let raw_kb = files.iter().map(|(_, b)| b.len()).sum::<usize>().div_ceil(1024);
    let sent_kb = sent_bytes(&seen).div_ceil(1024);
    eprintln!("restyle case: {} files, {raw_kb} KB raw, {sent_kb} KB sent", files.len());
    assert!(sent_kb * 3 <= 11_314, "{} files: sent {sent_kb} KB of {raw_kb} KB", files.len());
}
