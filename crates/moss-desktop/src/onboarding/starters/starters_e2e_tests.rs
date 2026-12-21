//! The starter picker's fetching, end to end, against a registry on
//! 127.0.0.1: a real `index.json` accepted and cached by moss-build's
//! `refresh_from`, real downloads through `fetch_verified` (resume, retry,
//! sha256), the real unpack and `place_site`, and the cards and posters the
//! picker lists from that index alone (nothing is bundled).
//! Only the Tauri app handle is absent, so the cache is wired to an [`Env`]
//! by hand, the way [`Env::for_app`] does it. The cases are the ones the starter design calls for; the logic-level cases that
//! need a fake fetch (ordering, locks, disk space, zip-slip) stay in
//! `starters_tests.rs`.
//!
//! This runs on every platform the unit tests do: nothing here needs a window
//! or tauri-driver, so the WebDriver layer is not involved. What it cannot see
//! is the webview (card text, the frame), which the picker's frontend specs
//! cover.
//!
//! A download that fails is retried by `fetch_verified` six times, two seconds
//! apart, before the card sees it; the tests that end in a failure take about
//! ten seconds for that reason.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use moss_build::plugins::install::registry_client::{cache, fetch};
use serde_json::{json, Value};

use super::tests::{opened_empty_folder, sha_of, snapshot, zip_of};
use super::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/starters-registry");

// ── The registry on localhost ─────────────────────────────────────────────

#[derive(Clone, Debug)]
struct Hit {
    path: String,
    /// The `bytes=N-` a resumed download asked for.
    from: Option<u64>,
}

#[derive(Clone)]
enum Route {
    Body(Vec<u8>),
    /// Promises the whole body, sends half and hangs up, `left` more times,
    /// then serves it whole.
    Cut { body: Vec<u8>, left: usize },
}

struct Origin {
    url: String,
    hits: Arc<Mutex<Vec<Hit>>>,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Origin {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (hits, routes, stop) = (Arc::<Mutex<Vec<Hit>>>::default(), Arc::<Mutex<HashMap<String, Route>>>::default(), Arc::new(AtomicBool::new(false)));
        let (h, r, s) = (hits.clone(), routes.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (h, r) = (h.clone(), r.clone());
                        std::thread::spawn(move || serve(stream, &h, &r));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(2)),
                }
            }
        });
        Origin { url, hits, routes, stop, thread: Some(thread) }
    }

    fn put(&self, path: &str, body: Vec<u8>) {
        lock(&self.routes).insert(path.to_string(), Route::Body(body));
    }

    fn cut(&self, path: &str, body: Vec<u8>, times: usize) {
        lock(&self.routes).insert(path.to_string(), Route::Cut { body, left: times });
    }

    /// Hang up: later connections are refused, as when the network is gone.
    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }

    fn hits(&self, path: &str) -> Vec<Hit> {
        lock(&self.hits).iter().filter(|h| h.path == path).cloned().collect()
    }

    /// Requests for any archive: what "downloaded" means to a person's data plan.
    fn zip_hits(&self) -> usize {
        lock(&self.hits).iter().filter(|h| h.path.ends_with(".zip")).count()
    }
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve(mut stream: TcpStream, hits: &Mutex<Vec<Hit>>, routes: &Mutex<HashMap<String, Route>>) {
    let _ = stream.set_nonblocking(false);
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap().to_string();
    let mut from = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) <= 2 {
            break;
        }
        if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            from = range.trim().trim_end_matches('-').parse::<u64>().ok();
        }
    }
    lock(hits).push(Hit { path: path.clone(), from });
    let route = {
        let mut routes = lock(routes);
        let route = routes.get(&path).cloned();
        if let Some(Route::Cut { body, left }) = &route {
            let next = if *left <= 1 { Route::Body(body.clone()) } else { Route::Cut { body: body.clone(), left: left - 1 } };
            routes.insert(path.clone(), next);
        }
        route
    };
    let (body, cut) = match route {
        Some(Route::Body(b)) => (b, false),
        Some(Route::Cut { body, .. }) => (body, true),
        None => {
            let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
    };
    let total = body.len() as u64;
    let start = from.unwrap_or(0);
    if start >= total {
        let _ = write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let rest = &body[start as usize..];
    let head = if from.is_some() {
        format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{total}\r\n", total - 1)
    } else {
        "HTTP/1.1 200 OK\r\n".to_string()
    };
    let _ = write!(stream, "{head}Content-Length: {}\r\nConnection: close\r\n\r\n", rest.len());
    let _ = stream.write_all(if cut { &rest[..rest.len() / 2] } else { rest });
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
}

// ── The app side ──────────────────────────────────────────────────────────

/// A person's machine and the registry it talks to. `boot` is an app launch:
/// a fresh `StarterCache` over the same cache and app-data directories.
struct Site {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    app_data: PathBuf,
    origin: Origin,
    serial: u64,
}

struct App {
    cache: StarterCache,
    rows: Arc<Mutex<Vec<StarterStateRow>>>,
}

impl Site {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let (root, app_data) = (tmp.path().join("starters"), tmp.path().join("app-data"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        Site { _tmp: tmp, root, app_data, origin: Origin::start(), serial: 0 }
    }

    /// Publish `index.json` with `entries` (a new serial each time, as the
    /// registry's rollback guard requires) and serve each `(file, bytes)`.
    fn publish(&mut self, entries: &[Value], files: &[(&str, &[u8])]) {
        self.serial += 1;
        let index = json!({"schema_version": 1, "serial": self.serial, "entries": entries});
        self.origin.put("/index.json", index.to_string().into_bytes());
        for (path, bytes) in files {
            self.origin.put(path, bytes.to_vec());
        }
    }

    fn boot(&self) -> App {
        self.boot_as(env!("CARGO_PKG_VERSION"))
    }

    /// An app launch of moss `version`.
    fn boot_as(&self, version: &str) -> App {
        let rows: Arc<Mutex<Vec<StarterStateRow>>> = Arc::default();
        let sink = rows.clone();
        let (data_for_load, data_for_refresh, origin) = (self.app_data.clone(), self.app_data.clone(), self.origin.url.clone());
        let env = Env {
            root: self.root.clone(),
            app_version: semver::Version::parse(version).unwrap(),
            emit: Box::new(move |row| lock(&sink).push(row)),
            registry: Box::new(move || cache::load(&data_for_load)),
            refresh: Box::new(move || {
                fetch::refresh_from(&data_for_refresh, &origin, &[]);
            }),
            fetch: Box::new(super::env::fetch_over_network),
            free_space: Box::new(|_| None),
            max_expanded: MAX_EXPANDED_BYTES,
            poster_wait: Duration::from_secs(60),
        };
        App { cache: StarterCache::with_env(env), rows }
    }

    /// Every file under the starters cache, relative, to see what a failure left.
    fn cached_files(&self) -> Vec<String> {
        walkdir::WalkDir::new(&self.root)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                e.path()
                    .strip_prefix(&self.root)
                    .unwrap()
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .collect()
    }
}

impl App {
    fn state(&self, id: &str) -> StarterState {
        self.cache.states().into_iter().find(|r| r.id == id).unwrap().state
    }

    fn wait(&self, id: &str, done: impl Fn(&StarterState) -> bool) -> StarterState {
        let start = Instant::now();
        loop {
            let state = self.state(id);
            if done(&state) {
                return state;
            }
            assert!(start.elapsed() < Duration::from_secs(90), "{id} stuck at {state:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn ready(&self, id: &str) {
        self.wait(id, |s| *s == StarterState::Ready);
    }

    fn failed(&self, id: &str) -> StarterFailure {
        match self.wait(id, |s| matches!(s, StarterState::Failed { .. })) {
            StarterState::Failed { reason, .. } => reason,
            _ => unreachable!(),
        }
    }

    /// What the picker does on open: ask for the cards, which fetches the
    /// index on a first run and the posters not yet cached.
    fn list(&self) -> Vec<StarterRow> {
        self.cache.list(true)
    }

    /// What the webview does on mount: ask for the rows, which re-checks the registry.
    fn refresh(&self) {
        self.cache.refresh();
        let start = Instant::now();
        while lock(&self.cache.0.book).refreshing {
            assert!(start.elapsed() < Duration::from_secs(60), "refresh never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

// ── Fixtures ──────────────────────────────────────────────────────────────

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIXTURES}/{name}")).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The index entry the registry published for essays, with its two archives
/// pointed at `origin`: the shas and sizes are the real ones.
fn real_essays(origin: &str) -> Value {
    let mut entry: Value = serde_json::from_slice(&fixture("essays-entry.json")).unwrap();
    entry["download_url"] = json!(format!("{origin}/essays-1.0.0.zip"));
    entry["preview_url"] = json!(format!("{origin}/essays-1.0.0-preview.zip"));
    entry
}

/// Essays as the registry released it at 1.1.0 (the live index's entry):
/// description, credit, demo link and both posters, all four URLs pointed at
/// `origin`. The poster hashes are those of the two real JPEGs beside it.
fn real_essays_with_posters(origin: &str) -> Value {
    let mut entry: Value = serde_json::from_slice(&fixture("essays-1.1.0-entry.json")).unwrap();
    for (field, file) in [
        ("download_url", "essays-1.1.0.zip"),
        ("preview_url", "essays-1.1.0-preview.zip"),
        ("poster_light_url", "essays-1.1.0-poster-light.jpg"),
        ("poster_dark_url", "essays-1.1.0-poster-dark.jpg"),
    ] {
        entry[field] = json!(format!("{origin}/{file}"));
    }
    entry
}

const POSTER_LIGHT: &str = "essays-1.1.0-poster-light.jpg";
const POSTER_DARK: &str = "essays-1.1.0-poster-dark.jpg";

/// A small starter of our own making: preview says `marker`.
struct Starter {
    id: &'static str,
    version: &'static str,
    preview: Vec<u8>,
    source: Vec<u8>,
}

impl Starter {
    fn new(id: &'static str, version: &'static str, marker: &str) -> Self {
        Starter {
            id,
            version,
            preview: zip_of(&[("index.html", format!("<html><body>{marker}</body></html>").as_bytes()), ("about/index.html", b"about")]),
            source: zip_of(&[
                ("manifest.json", b"{}"),
                ("site/.moss/config.toml", b"[site]\n"),
                ("site/Home.md", format!("---\nhome: true\n---\n# {marker}\n").as_bytes()),
                ("site/notes/one.md", b"# One\n"),
            ]),
        }
    }
    fn preview_path(&self) -> String {
        format!("/{}-{}-preview.zip", self.id, self.version)
    }
    fn source_path(&self) -> String {
        format!("/{}-{}.zip", self.id, self.version)
    }
    fn entry(&self, origin: &str) -> Value {
        json!({
            "type": "starter", "id": self.id, "version": self.version, "display_name": self.id,
            "download_url": format!("{origin}{}", self.source_path()), "sha256": sha_of(&self.source), "size_bytes": self.source.len(),
            "preview_url": format!("{origin}{}", self.preview_path()), "preview_sha256": sha_of(&self.preview), "preview_size_bytes": self.preview.len(),
        })
    }
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        vec![(self.preview_path(), self.preview.clone()), (self.source_path(), self.source.clone())]
    }
    fn preview_dir(&self, site: &Site) -> PathBuf {
        site.root.join(self.id).join(sha_of(&self.preview)).join("preview")
    }
    fn source_dir(&self, site: &Site) -> PathBuf {
        site.root.join(self.id).join(sha_of(&self.source))
    }
}

impl Site {
    fn publish_starters(&mut self, starters: &[&Starter]) {
        let entries: Vec<Value> = starters.iter().map(|s| s.entry(&self.origin.url)).collect();
        let files: Vec<(String, Vec<u8>)> = starters.iter().flat_map(|s| s.files()).collect();
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        self.publish(&entries, &files);
    }
}

fn http_get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

// ── 1. The happy path, with a real released starter ───────────────────────

/// Essays as the registry released it: the picker fetches the preview, serves
/// it, and "Use this starter" puts only `site/` into an empty folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_released_starter_previews_and_is_chosen() {
    let mut site = Site::new();
    let (preview, source) = (fixture("essays-1.0.0-preview.zip"), fixture("essays-1.0.0.zip"));
    site.publish(&[real_essays(&site.origin.url)], &[("/essays-1.0.0-preview.zip", &preview), ("/essays-1.0.0.zip", &source)]);
    let app = site.boot();
    app.list();
    assert_eq!(app.state("essays"), StarterState::Poster);

    app.refresh();
    app.cache.want("essays");
    app.ready("essays");

    let rows = lock(&app.rows).clone();
    let total = preview.len() as f64;
    let states: Vec<StarterState> = rows.iter().map(|r| r.state.clone()).collect();
    assert_eq!(states.first(), Some(&StarterState::Downloading { done: 0.0, total }), "{states:?}");
    assert!(states.contains(&StarterState::Downloading { done: total, total }), "{states:?}");
    assert_eq!(states.last(), Some(&StarterState::Ready), "{states:?}");
    assert!(rows.windows(2).all(|w| w[0].rev < w[1].rev), "revs must rise: {rows:?}");
    let version = site.root.join("essays").join(sha_of(&preview));
    assert!(version.join("preview/index.html").is_file() && version.join("preview").join(COMPLETE_MARKER).is_file());
    assert!(!version.join("preview.zip").exists(), "the preview zip is deleted once unpacked");

    let port = app.cache.port_for("essays").await.expect("a Ready starter has a server");
    let page = tokio::task::spawn_blocking(move || http_get(port, "/")).await.unwrap();
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("Virginia Woolf"), "{}", &page[..page.len().min(400)]);
    app.cache.close();

    let folder = opened_empty_folder();
    let home = app.cache.apply(folder.path(), "essays").expect("apply");
    assert_eq!(home, folder.path().join("Virginia Woolf.md"), "the page marked `home: true`");
    for path in ["About.md", "Essays/Essays.md", "assets/portrait.jpg", ".moss/config.toml", ".moss/STARTER.md"] {
        assert!(folder.path().join(path).is_file(), "missing {path}");
    }
    for path in ["manifest.json", "posters", "site"] {
        assert!(!folder.path().join(path).exists(), "{path} is not part of the site");
    }
    assert!(folder.path().join(".moss/state.toml").is_file(), "what moss made in .moss/ stays");
    assert_eq!(site.origin.hits("/essays-1.0.0-preview.zip").len(), 1);
    assert_eq!(site.origin.hits("/essays-1.0.0.zip").len(), 1);
}

// ── 2. Offline ────────────────────────────────────────────────────────────

/// With the network gone the app launches on the index it cached: a preview
/// it already has is ready and served, one it never fetched says it needs a
/// connection, and nothing partial appears for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn offline_the_cached_index_and_cached_previews_still_work() {
    let mut site = Site::new();
    let (essays, other) = (Starter::new("essays", "1.0.0", "essays home"), Starter::new("other", "1.0.0", "other home"));
    site.publish_starters(&[&essays, &other]);
    let online = site.boot();
    online.list();
    online.cache.want("essays");
    online.ready("essays");
    online.cache.close();
    drop(online);

    site.origin.stop();
    let app = site.boot();
    assert_eq!(app.state("essays"), StarterState::Ready, "a cached preview needs no network to start Ready");
    app.refresh();
    assert_eq!(app.state("essays"), StarterState::Ready, "an index that cannot be reached must not demote what is cached");
    let port = app.cache.port_for("essays").await.expect("served offline");
    let page = tokio::task::spawn_blocking(move || http_get(port, "/")).await.unwrap();
    assert!(page.contains("essays home"), "{page}");
    app.cache.close();

    app.cache.want("other");
    let StarterState::Failed { reason, retry_after } = app.wait("other", |s| matches!(s, StarterState::Failed { .. })) else { unreachable!() };
    assert_eq!(reason, StarterFailure::Connection, "reads as \"Preview needs a connection\"");
    assert!(retry_after.is_some(), "a connection failure is retryable");
    assert!(!other.preview_dir(&site).exists(), "no preview/ for what never arrived");
    assert!(!site.cached_files().iter().any(|f| f.starts_with("other/") && !f.ends_with(".part")), "{:?}", site.cached_files());
}

/// First launch, offline, nothing cached: no index means no cards, not a
/// hang and not a crash, and nothing is bundled to fill the gap.
#[test]
fn offline_with_nothing_cached_the_list_is_empty() {
    let mut site = Site::new();
    site.origin.stop();
    let app = site.boot();
    assert!(app.list().is_empty());
    assert!(app.cache.states().is_empty(), "no row without an index");
    app.cache.want("essays");
    assert!(app.cache.states().is_empty(), "wanting a starter nobody listed does nothing");
    assert_eq!(site.cached_files(), Vec::<String>::new());
}

// ── 3. Wrong bytes ────────────────────────────────────────────────────────

/// A preview whose bytes are not the ones the index promised is never
/// unpacked: the card says the preview could not load, and the cache keeps
/// no file for it.
#[test]
fn a_preview_with_the_wrong_checksum_is_refused_and_leaves_nothing() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", "essays home");
    site.publish_starters(&[&essays]);
    site.origin.put(&essays.preview_path(), zip_of(&[("index.html", b"<html>swapped in transit</html>")]));
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    assert_eq!(app.failed("essays"), StarterFailure::Verify);
    assert!(!essays.preview_dir(&site).exists());
    assert_eq!(site.cached_files(), Vec::<String>::new(), "no zip, no .part, no staging");
}

/// The source zip fails the same check: the folder is exactly as it was, the
/// error says why, and the cache holds nothing.
#[test]
fn a_source_zip_with_the_wrong_checksum_places_nothing() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", "essays home");
    site.publish_starters(&[&essays]);
    site.origin.put(&essays.source_path(), zip_of(&[("site/Home.md", b"---\nhome: true\n---\nswapped")]));
    let app = site.boot();
    app.list();
    let folder = opened_empty_folder();
    let before = snapshot(folder.path());
    let err = app.cache.apply(folder.path(), "essays").unwrap_err();
    assert_eq!(err.kind, StarterFailure::Verify, "{err:?}");
    assert_eq!(snapshot(folder.path()), before, "nothing was placed");
    assert_eq!(site.cached_files(), Vec::<String>::new());
}

// ── 4. A download that stops halfway ──────────────────────────────────────

/// The server hangs up mid-body every time: the card reports a connection
/// failure and the cache has no `preview/` and no marker, only the resumable
/// `.part`. Once the server is whole again, Retry resumes from that `.part`
/// instead of starting over, and the preview is ready.
#[test]
fn an_interrupted_preview_leaves_no_entry_and_retry_resumes_it() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", &"x".repeat(200_000));
    site.publish_starters(&[&essays]);
    site.origin.cut(&essays.preview_path(), essays.preview.clone(), usize::MAX);
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    assert_eq!(app.failed("essays"), StarterFailure::Connection);
    assert!(!essays.preview_dir(&site).exists(), "no preview/ from half a download");
    let files = site.cached_files();
    assert!(files.iter().all(|f| f.ends_with("preview.zip.part")), "only the resumable partial may remain: {files:?}");
    let kept = files.iter().map(|f| std::fs::metadata(site.root.join(f)).unwrap().len()).max().unwrap_or(0);
    assert!(kept > 0 && kept < essays.preview.len() as u64, "{kept} of {}", essays.preview.len());

    site.origin.put(&essays.preview_path(), essays.preview.clone());
    app.cache.retry("essays");
    app.ready("essays");
    let last = site.origin.hits(&essays.preview_path()).pop().unwrap();
    assert_eq!(last.from, Some(kept), "the retry asks only for what is missing");
    assert!(essays.preview_dir(&site).join("index.html").is_file());
    assert_eq!(site.cached_files().iter().filter(|f| f.ends_with(".part") || f.ends_with(".zip")).count(), 0);
}

/// Same for "Use this starter": the folder is untouched by a failed attempt,
/// and the next attempt succeeds.
#[test]
fn an_interrupted_source_zip_leaves_the_folder_alone_and_the_next_use_succeeds() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", &"x".repeat(200_000));
    site.publish_starters(&[&essays]);
    site.origin.cut(&essays.source_path(), essays.source.clone(), usize::MAX);
    let app = site.boot();
    app.list();
    let folder = opened_empty_folder();
    let before = snapshot(folder.path());
    let err = app.cache.apply(folder.path(), "essays").unwrap_err();
    assert_eq!(err.kind, StarterFailure::Connection, "{err:?}");
    assert_eq!(snapshot(folder.path()), before);

    site.origin.put(&essays.source_path(), essays.source.clone());
    let home = app.cache.apply(folder.path(), "essays").expect("the next use");
    assert_eq!(home, folder.path().join("Home.md"));
}

// ── 5. Reuse ──────────────────────────────────────────────────────────────

/// A preview is downloaded once: asking again, closing the picker, and
/// relaunching the app fetch no archive. Only the index is re-checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cached_preview_is_never_downloaded_again() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", "essays home");
    site.publish_starters(&[&essays]);
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    app.ready("essays");
    assert_eq!(site.origin.zip_hits(), 1);

    app.cache.want("essays");
    app.cache.port_for("essays").await.unwrap();
    app.cache.close();
    app.cache.want("essays");
    drop(app);

    let relaunched = site.boot();
    assert_eq!(relaunched.state("essays"), StarterState::Ready);
    relaunched.refresh();
    relaunched.cache.want("essays");
    relaunched.cache.port_for("essays").await.unwrap();
    relaunched.cache.close();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(relaunched.state("essays"), StarterState::Ready);
    assert_eq!(site.origin.zip_hits(), 1, "{:?}", lock(&site.origin.hits));
    assert!(site.origin.hits("/index.json").len() >= 2, "the index is re-checked on every mount");
}

// ── 6. A newer version ────────────────────────────────────────────────────

/// A republished starter is fetched when next wanted and the old version's
/// directory (preview and source) is deleted, but not while a preview server
/// is still showing it: that waits for the picker to close.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_newer_version_replaces_and_prunes_the_old_one() {
    let mut site = Site::new();
    let (v1, v2) = (Starter::new("essays", "1.0.0", "first edition"), Starter::new("essays", "1.1.0", "second edition"));
    site.publish_starters(&[&v1]);
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    app.ready("essays");
    std::fs::create_dir_all(v1.source_dir(&site)).unwrap();
    std::fs::write(v1.source_dir(&site).join("source.zip.part"), "old resume").unwrap();
    let port = app.cache.port_for("essays").await.unwrap();

    site.publish_starters(&[&v2]);
    app.refresh();
    assert_eq!(app.state("essays"), StarterState::Ready, "the old preview is on screen, so it stays");
    assert!(v1.preview_dir(&site).is_dir());
    let shown = tokio::task::spawn_blocking(move || http_get(port, "/")).await.unwrap();
    assert!(shown.contains("first edition"));

    app.cache.close();
    assert!(!site.root.join("essays").join(sha_of(&v1.preview)).exists(), "closing the picker frees the old preview");
    assert!(!v1.source_dir(&site).exists(), "and the old source's leftovers");
    assert_eq!(app.state("essays"), StarterState::Poster, "its directory is gone, so it is fetched again");

    app.cache.want("essays");
    app.ready("essays");
    assert!(v2.preview_dir(&site).join("index.html").is_file());
    let versions: Vec<String> = std::fs::read_dir(site.root.join("essays")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(versions, [sha_of(&v2.preview)], "only the current version is kept");
}

/// With no preview on screen the republished starter is demoted by the
/// registry check, fetched on the next want, and the old version goes as soon
/// as the new one is ready.
#[test]
fn a_newer_version_fetched_while_nothing_is_shown_prunes_the_old_one_at_once() {
    let mut site = Site::new();
    let (v1, v2) = (Starter::new("essays", "1.0.0", "first edition"), Starter::new("essays", "1.1.0", "second edition"));
    site.publish_starters(&[&v1]);
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    app.ready("essays");

    site.publish_starters(&[&v2]);
    app.refresh();
    assert_eq!(app.state("essays"), StarterState::Poster, "the registry check retires the old preview");
    app.cache.want("essays");
    app.ready("essays");
    let versions: Vec<String> = std::fs::read_dir(site.root.join("essays")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(versions, [sha_of(&v2.preview)], "only the current version is kept");
    assert!(!v1.preview_dir(&site).exists());
}

// ── 7. The version floor ──────────────────────────────────────────────────

/// A moss older than the index entry's `min_moss_version` lists the starter
/// as unavailable: never fetched, previewed or applied, however the registry
/// serves it, and its card carries no cover or demo link. The current moss
/// gets it as an ordinary starter.
#[test]
fn a_starter_newer_than_this_moss_is_unavailable_and_never_fetched() {
    let mut site = Site::new();
    let (preview, source) = (fixture("essays-1.0.0-preview.zip"), fixture("essays-1.0.0.zip"));
    site.publish(&[real_essays(&site.origin.url)], &[("/essays-1.0.0-preview.zip", &preview), ("/essays-1.0.0.zip", &source)]);

    let app = site.boot_as("0.1.0");
    let cards = app.list();
    assert_eq!(app.state("essays"), StarterState::Unavailable { needs: "0.15.4".to_string() });
    assert_eq!((cards.len(), cards[0].available, &cards[0].poster_light, &cards[0].demo_url), (1, false, &None, &None));
    app.cache.want("essays");
    let folder = opened_empty_folder();
    let before = snapshot(folder.path());
    let err = app.cache.apply(folder.path(), "essays").unwrap_err();
    assert!(err.detail.contains("needs moss 0.15.4"), "{err:?}");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(app.state("essays"), StarterState::Unavailable { needs: "0.15.4".to_string() });
    assert_eq!(snapshot(folder.path()), before);
    assert_eq!(site.origin.zip_hits(), 0, "nothing was downloaded for it");

    let app = site.boot_as("0.15.4");
    assert!(app.list()[0].available, "a moss at the floor opens it");
    assert_eq!(app.state("essays"), StarterState::Poster);
    app.cache.want("essays");
    app.ready("essays");
}

// ── 8. "Use this starter" always fetches the source ───────────────────────

/// Every use downloads the source zip again and deletes it once the site is
/// placed; the cached preview is a different archive and is neither used nor
/// disturbed.
#[test]
fn every_use_downloads_the_source_again_and_deletes_it() {
    let mut site = Site::new();
    let essays = Starter::new("essays", "1.0.0", "essays home");
    site.publish_starters(&[&essays]);
    let app = site.boot();
    app.list();
    app.cache.want("essays");
    app.ready("essays");
    let cached_before = site.cached_files();

    for n in 1..=2 {
        let folder = opened_empty_folder();
        app.cache.apply(folder.path(), "essays").expect("apply");
        assert!(folder.path().join("notes/one.md").is_file());
        assert_eq!(site.origin.hits(&essays.source_path()).len(), n, "use {n} fetches the source");
        assert_eq!(site.cached_files(), cached_before, "the source zip is deleted after use {n}");
    }
    assert_eq!(site.origin.hits(&essays.preview_path()).len(), 1, "the preview was never fetched again");
    assert_eq!(app.state("essays"), StarterState::Ready);
}

// ── 9. A malformed entry ──────────────────────────────────────────────────

/// One starter row that does not read as a starter (its tour is not a list)
/// is dropped from the starters and takes neither the plugin listing nor the
/// other starters with it.
#[test]
fn a_malformed_starter_entry_breaks_neither_plugins_nor_other_starters() {
    let mut site = Site::new();
    let (good, other) = (Starter::new("essays", "1.0.0", "essays home"), Starter::new("other", "1.0.0", "other home"));
    let plugin = json!({"type": "plugin", "id": "github", "display_name": "GitHub", "version": "1.5.3",
        "download_url": format!("{}/github.zip", site.origin.url), "sha256": "aa"});
    let broken = json!({"type": "starter", "id": "broken", "version": "1.0.0", "display_name": "broken",
        "download_url": format!("{}/broken.zip", site.origin.url), "sha256": "aa", "tour": "not a list"});
    let files: Vec<(String, Vec<u8>)> = [&good, &other].iter().flat_map(|s| s.files()).collect();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    site.publish(&[plugin, good.entry(&site.origin.url), broken, other.entry(&site.origin.url)], &files);

    let app = site.boot();
    let cards: Vec<String> = app.list().into_iter().map(|c| c.id).collect();
    assert_eq!(cards, ["essays", "other"], "the broken entry is no card");
    let index = cache::load(&site.app_data).index.expect("the index was accepted");
    assert_eq!(index.plugins().iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["github"]);
    assert_eq!(index.starters().iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["essays", "other"]);

    for id in ["essays", "broken", "other"] {
        app.cache.want(id);
    }
    app.ready("essays");
    app.ready("other");
    assert_eq!(site.origin.hits("/github.zip").len(), 0);
}

// ── 10. The cards come from the index alone ───────────────────────────────

/// The cards are the index's starters in its `order`, with the words, credit
/// and demo link it carries, and nothing else: a plugin row is no card, a
/// demo link that is not https is dropped, and no folder of bundled
/// starters adds or removes one.
#[test]
fn cards_are_exactly_the_indexs_starters() {
    let mut site = Site::new();
    let origin = site.origin.url.clone();
    let late = |id: &str, order: u32, extra: Value| {
        let mut e = json!({"type": "starter", "id": id, "version": "1.0.0", "display_name": format!("Name of {id}"),
            "description": format!("Purpose of {id}"), "credit": format!("Fill of {id}"), "order": order,
            "download_url": format!("{origin}/{id}.zip"), "sha256": "aa"});
        e.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        e
    };
    let plugin = json!({"type": "plugin", "id": "github", "display_name": "GitHub", "version": "1.5.3",
        "download_url": format!("{origin}/github.zip"), "sha256": "aa"});
    site.publish(
        &[late("second", 20, json!({"demo_url": "https://second.example.org/"})), plugin, late("third", 30, json!({"demo_url": "javascript:alert(1)"})), late("first", 10, json!({}))],
        &[],
    );
    let app = site.boot();
    let cards = app.list();
    let shape: Vec<(&str, &str, &str, &str, Option<&str>)> =
        cards.iter().map(|c| (c.id.as_str(), c.name.as_str(), c.line.as_str(), c.credit.as_str(), c.demo_url.as_deref())).collect();
    assert_eq!(
        shape,
        [
            ("first", "Name of first", "Purpose of first", "Fill of first", None),
            ("second", "Name of second", "Purpose of second", "Fill of second", Some("https://second.example.org/")),
            ("third", "Name of third", "Purpose of third", "Fill of third", None),
        ]
    );
    assert!(cards.iter().all(|c| c.available && c.poster_light.is_none() && c.poster_dark.is_none()), "an index with no posters gives covers to none");
}

/// Both posters of an entry are fetched when the picker lists, checked
/// against the index's sha256, kept in the cache under a directory named by
/// that hash, and served from there: the card's `moss-starter://` URL
/// resolves to the exact bytes the registry published, and to nothing else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn posters_are_fetched_verified_cached_and_served_from_the_cache() {
    let mut site = Site::new();
    let (light, dark) = (fixture(POSTER_LIGHT), fixture(POSTER_DARK));
    site.publish(&[real_essays_with_posters(&site.origin.url)], &[("/essays-1.1.0-poster-light.jpg", &light), ("/essays-1.1.0-poster-dark.jpg", &dark)]);
    let app = site.boot();
    let cards = app.list();
    assert_eq!(cards[0].poster_light.as_deref(), Some("moss-starter://essays/posters/home-light.jpg"));
    assert_eq!(cards[0].poster_dark.as_deref(), Some("moss-starter://essays/posters/home-dark.jpg"));
    assert_eq!((cards[0].name.as_str(), cards[0].line.as_str()), ("Essays", "An essay collection."));
    assert_eq!(cards[0].demo_url.as_deref(), Some("https://virginia-woolf.mosspub.com/"));

    let mut cached = site.cached_files();
    cached.sort();
    let mut expected = vec![format!("essays/{}/poster.jpg", sha_of(&light)), format!("essays/{}/poster.jpg", sha_of(&dark))];
    expected.sort();
    assert_eq!(cached, expected, "only the two verified posters, no .part");

    for (file, bytes) in [("home-light.jpg", &light), ("home-dark.jpg", &dark)] {
        let path = app.cache.poster_file("essays", &format!("/posters/{file}")).expect("a cached poster is served");
        let response = moss_build::editor::source_asset::serve_source_asset(path.parent().unwrap(), "/poster.jpg", None).await;
        assert_eq!((response.status, response.content_type.as_str()), (200, "image/jpeg"));
        assert_eq!(&response.body, bytes, "{file} is the published file");
    }
    for refused in ["/posters/home-light.png", "/posters/../index.json", "/manifest.json", "/posters", "/"] {
        assert!(app.cache.poster_file("essays", refused).is_none(), "{refused}");
    }
    assert!(app.cache.poster_file("nobody", "/posters/home-light.jpg").is_none(), "an id the index does not list");
}

/// A poster whose bytes are not the ones the index promised is refused and
/// leaves nothing in the cache, yet its card is listed in full, without a
/// cover; the other poster is unaffected, and the next listing, once the
/// server is whole, brings the cover.
#[test]
fn a_poster_with_the_wrong_checksum_is_refused_and_its_card_still_renders() {
    let mut site = Site::new();
    let (light, dark) = (fixture(POSTER_LIGHT), fixture(POSTER_DARK));
    site.publish(&[real_essays_with_posters(&site.origin.url)], &[("/essays-1.1.0-poster-light.jpg", b"swapped in transit"), ("/essays-1.1.0-poster-dark.jpg", &dark)]);
    let app = site.boot();
    let cards = app.list();
    assert_eq!(cards.len(), 1, "the card renders");
    assert_eq!((cards[0].name.as_str(), cards[0].available, cards[0].line.as_str()), ("Essays", true, "An essay collection."));
    assert_eq!(cards[0].poster_light, None, "no cover from wrong bytes");
    assert!(cards[0].poster_dark.is_some());
    assert!(app.cache.poster_file("essays", "/posters/home-light.jpg").is_none());
    assert_eq!(site.cached_files(), [format!("essays/{}/poster.jpg", sha_of(&dark))], "no file, no .part, for the refused one");
    assert_eq!(app.state("essays"), StarterState::Poster, "the preview side is unaffected");

    site.origin.put("/essays-1.1.0-poster-light.jpg", light);
    let again = app.list();
    assert!(again[0].poster_light.is_some(), "a later open retries it");
}

/// A poster is downloaded once: listing again, and relaunching the app, fetch
/// no poster, only the index when asked to.
#[test]
fn a_cached_poster_is_never_downloaded_again() {
    let mut site = Site::new();
    let (light, dark) = (fixture(POSTER_LIGHT), fixture(POSTER_DARK));
    site.publish(&[real_essays_with_posters(&site.origin.url)], &[("/essays-1.1.0-poster-light.jpg", &light), ("/essays-1.1.0-poster-dark.jpg", &dark)]);
    let app = site.boot();
    app.list();
    app.list();
    drop(app);
    let relaunched = site.boot();
    let cards = relaunched.list();
    assert!(cards[0].poster_light.is_some() && cards[0].poster_dark.is_some());
    for file in ["/essays-1.1.0-poster-light.jpg", "/essays-1.1.0-poster-dark.jpg"] {
        assert_eq!(site.origin.hits(file).len(), 1, "{file}: {:?}", lock(&site.origin.hits));
    }
}

/// With the network gone the picker still lists what it cached: the cards
/// from the cached index, each with the posters it already holds.
#[test]
fn offline_the_cached_index_and_posters_still_list_the_cards() {
    let mut site = Site::new();
    let (light, dark) = (fixture(POSTER_LIGHT), fixture(POSTER_DARK));
    site.publish(&[real_essays_with_posters(&site.origin.url)], &[("/essays-1.1.0-poster-light.jpg", &light), ("/essays-1.1.0-poster-dark.jpg", &dark)]);
    site.boot().list();

    site.origin.stop();
    let app = site.boot();
    let cards = app.list();
    assert_eq!(cards.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["essays"]);
    assert!(cards[0].poster_light.is_some() && cards[0].poster_dark.is_some(), "{cards:?}");
    assert!(app.cache.poster_file("essays", "/posters/home-dark.jpg").is_some());
}
