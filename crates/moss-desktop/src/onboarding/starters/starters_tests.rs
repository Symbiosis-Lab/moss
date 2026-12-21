//! Tests for [`StarterCache`]: the state each starter is in, the rows it
//! emits, which downloads intent starts, the unpack, the preview server and
//! "Use this starter". Everything the cache reaches outside itself is an
//! [`Env`] field, so these run against a temp cache dir and fixture zips. The
//! real-HTTP cases (registry on localhost, `fetch_verified`, checksums,
//! resume, offline) are `starters_e2e_tests.rs`.

use super::env::FreeSpaceFn;
use super::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Condvar;

use moss_build::plugins::install::registry_client::cache::Anchor;
use moss_build::plugins::install::registry_client::index::{accept_index, accept_revoked};

pub(super) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default())).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn fixture_archives_have_fixed_timestamps() {
    let bytes = zip_of(&[("first.md", b"first"), ("second.md", b"second")]);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for index in 0..archive.len() {
        let modified = archive.by_index(index).unwrap().last_modified().expect("fixture entries carry a timestamp");
        assert_eq!(
            (modified.year(), modified.month(), modified.day(), modified.hour(), modified.minute(), modified.second()),
            (1980, 1, 1, 0, 0, 0),
            "content-addressed fixtures must not contain the current wall-clock time"
        );
    }
}

pub(super) fn sha_of(bytes: &[u8]) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

fn preview_zip() -> Vec<u8> {
    zip_of(&[("index.html", b"<html><body>essays home</body></html>"), ("about/index.html", b"about")])
}

/// Shaped like a registry starter: `site/` carries its own `.moss/` (config,
/// notes and the `.gitignore` moss also generates in every folder it opens).
fn source_zip() -> Vec<u8> {
    zip_of(&[
        ("manifest.json", b"{}"),
        ("posters/home-light.jpg", b"jpg"),
        ("site/.moss/.gitignore", b"starter gitignore\n"),
        ("site/.moss/config.toml", b"[site]\n"),
        ("site/.moss/STARTER.md", b"# Notes\n"),
        ("site/index.md", b"# Index\n"),
        ("site/Welcome.md", b"---\nhome: true\n---\n# Welcome\n"),
        ("site/essays/one.md", b"# One\n"),
    ])
}

/// One index entry for `id`, pointing at `http://fixture/...` (or `base`).
fn entry_json(id: &str, base: &str, preview: &[u8], source: &[u8]) -> String {
    format!(
        r#"{{"type":"starter","id":"{id}","version":"1.0.0","display_name":"{id}",
             "download_url":"{base}/{id}.zip","sha256":"{}","size_bytes":{},
             "preview_url":"{base}/{id}-preview.zip","preview_sha256":"{}","preview_size_bytes":{}}}"#,
        sha_of(source),
        source.len(),
        sha_of(preview),
        preview.len()
    )
}

fn registry(entries: &[String], revoked: Option<&str>) -> CachedRegistry {
    let index = format!(r#"{{"schema_version":1,"serial":1,"entries":[{}]}}"#, entries.join(","));
    CachedRegistry {
        index: Some(accept_index(&index, 0).unwrap()),
        revoked: revoked.map(|r| {
            accept_revoked(&format!(r#"{{"schema_version":1,"serial":1,"revocations":[{r}]}}"#), 0, 0).unwrap()
        }),
        anchor: Anchor::default(),
    }
}

/// A cache over a temp dir, recording every emitted row and every fetch.
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    cache: StarterCache,
    rows: Arc<Mutex<Vec<StarterStateRow>>>,
    fetches: Arc<Mutex<Vec<String>>>,
}

/// What a test varies. `files` is what the fake fetch serves, by URL.
struct Spec {
    registry: CachedRegistry,
    files: HashMap<String, Vec<u8>>,
    /// Free space by path; `None` is "unknown", which never refuses.
    free: Box<FreeSpaceFn>,
    max_expanded: u64,
    /// Called inside every registry refresh; the registry it returns, if any,
    /// replaces the one in force.
    refresh: Arc<dyn Fn() -> Option<CachedRegistry> + Send + Sync>,
    /// Called inside every fetch, before the bytes are written.
    during_fetch: Arc<dyn Fn(&str) + Send + Sync>,
    /// Called inside the free-space check.
    during_space: Arc<dyn Fn() + Send + Sync>,
    /// Lay files in the cache dir before the cache is wired.
    seed: Box<dyn FnOnce(&Path)>,
}

impl Default for Spec {
    fn default() -> Self {
        let (p, s) = (preview_zip(), source_zip());
        Spec {
            registry: registry(&[entry_json("essays", "http://fixture", &p, &s)], None),
            files: HashMap::from([
                ("http://fixture/essays-preview.zip".to_string(), p),
                ("http://fixture/essays.zip".to_string(), s),
            ]),
            free: Box::new(|_| None),
            max_expanded: MAX_EXPANDED_BYTES,
            refresh: Arc::new(|| None),
            during_fetch: Arc::new(|_| {}),
            during_space: Arc::new(|| {}),
            seed: Box::new(|_| {}),
        }
    }
}

impl Fixture {
    fn new(spec: Spec) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("starters");
        std::fs::create_dir_all(&root).unwrap();
        (spec.seed)(&root);
        let rows: Arc<Mutex<Vec<StarterStateRow>>> = Arc::default();
        let fetches: Arc<Mutex<Vec<String>>> = Arc::default();
        let (rows2, fetches2) = (rows.clone(), fetches.clone());
        let (files, during_fetch, during_space, free) = (spec.files, spec.during_fetch, spec.during_space, spec.free);
        let registry = Arc::new(Mutex::new(spec.registry));
        let (registry_now, registry_new, refresh) = (registry.clone(), registry, spec.refresh);
        let env = Env {
            root: root.clone(),
            app_version: semver::Version::new(0, 15, 8),
            emit: Box::new(move |row| rows2.lock().unwrap().push(row)),
            registry: Box::new(move || registry_now.lock().unwrap().clone()),
            refresh: Box::new(move || {
                if let Some(next) = refresh() {
                    *registry_new.lock().unwrap() = next;
                }
            }),
            fetch: Box::new(move |url, dest, sha, progress| {
                fetches2.lock().unwrap().push(url.to_string());
                during_fetch(url);
                let bytes = files.get(url).ok_or_else(|| FetchError::Transport(format!("{url}: connection refused")))?;
                progress(bytes.len() as u64 / 2, Some(bytes.len() as u64));
                if sha_of(bytes) != sha {
                    return Err(FetchError::Mismatch);
                }
                std::fs::write(dest, bytes).unwrap();
                progress(bytes.len() as u64, Some(bytes.len() as u64));
                Ok(())
            }),
            free_space: Box::new(move |path| {
                during_space();
                free(path)
            }),
            max_expanded: spec.max_expanded,
            poster_wait: Duration::from_secs(5),
        };
        Fixture { _tmp: tmp, root, cache: StarterCache::with_env(env), rows, fetches }
    }

    fn state(&self, id: &str) -> StarterState {
        self.cache.states().into_iter().find(|r| r.id == id).unwrap().state
    }

    /// Poll until `id`'s state satisfies `done` (the worker is a thread).
    fn wait(&self, id: &str, done: impl Fn(&StarterState) -> bool) -> StarterState {
        let start = Instant::now();
        loop {
            let state = self.state(id);
            if done(&state) {
                return state;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{id} stuck at {state:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Poll until the refresh `cache.refresh()` started has been fully handled.
    fn wait_refreshed(&self) {
        let start = Instant::now();
        while lock(&self.cache.0.book).refreshing {
            assert!(start.elapsed() < Duration::from_secs(20), "refresh never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn fetch_count(&self) -> usize {
        self.fetches.lock().unwrap().len()
    }

    fn preview_dir(&self, id: &str, zip: &[u8]) -> PathBuf {
        self.root.join(id).join(sha_of(zip)).join("preview")
    }

    /// Entries in `id`'s version dir whose name starts with `staging-`.
    fn staging_left(&self, id: &str, zip: &[u8]) -> Vec<String> {
        std::fs::read_dir(self.root.join(id).join(sha_of(zip)))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("staging-"))
            .collect()
    }
}

fn is_ready(s: &StarterState) -> bool {
    *s == StarterState::Ready
}

fn is_failed(s: &StarterState) -> bool {
    matches!(s, StarterState::Failed { .. })
}

/// Lay out a finished preview for `zip` the way the cache leaves one.
fn seed_ready(root: &Path, id: &str, zip: &[u8]) {
    let preview = root.join(id).join(sha_of(zip)).join("preview");
    std::fs::create_dir_all(&preview).unwrap();
    std::fs::write(preview.join("index.html"), "<html><body>seeded preview</body></html>").unwrap();
    std::fs::write(preview.join(COMPLETE_MARKER), "").unwrap();
}

// ── States and rows ───────────────────────────────────────────────────────

#[test]
fn a_ready_starter_whose_marker_is_gone_is_demoted_to_poster() {
    let p = preview_zip();
    let f = Fixture::new(Spec { seed: Box::new(move |root| seed_ready(root, "essays", &preview_zip())), ..Spec::default() });
    assert_eq!(f.state("essays"), StarterState::Ready, "an unpacked preview on disk starts Ready");
    std::fs::remove_file(f.preview_dir("essays", &p).join(COMPLETE_MARKER)).unwrap();
    assert_eq!(f.state("essays"), StarterState::Poster);
    let last = f.rows.lock().unwrap().last().cloned().expect("the demotion is emitted");
    assert_eq!(last.state, StarterState::Poster);
}

/// A preview the frame could not load from its server fails like a download,
/// with a wait before interest alone tries again; Retry makes it `Ready` again
/// from what is already on disk, fetching nothing.
#[test]
fn a_preview_the_frame_could_not_load_fails_and_retry_readies_it_from_disk() {
    let f = Fixture::new(Spec { seed: Box::new(|root| seed_ready(root, "essays", &preview_zip())), ..Spec::default() });
    f.cache.preview_failed("essays");
    let StarterState::Failed { reason, retry_after } = f.state("essays") else { panic!("{:?}", f.state("essays")) };
    assert_eq!(reason, StarterFailure::Other);
    assert!(retry_after.is_some_and(|t| t > now_ms()), "{retry_after:?}");
    f.cache.retry("essays");
    f.wait("essays", is_ready);
    assert_eq!(f.fetch_count(), 0);
}

#[test]
fn a_preview_failure_leaves_a_starter_that_moved_on_alone() {
    let (p, s) = (preview_zip(), source_zip());
    let needs_9 = entry_json("essays", "http://fixture", &p, &s).replace(r#""version""#, r#""min_moss_version":"9.0.0","version""#);
    let f = Fixture::new(Spec { registry: registry(&[needs_9], None), ..Spec::default() });
    f.cache.preview_failed("essays");
    assert_eq!(f.state("essays"), StarterState::Unavailable { needs: "9.0.0".to_string() });
}

// ── Intent ────────────────────────────────────────────────────────────────

/// Two flights for one starter reach the disk check together; the per-id
/// lock lets one fetch.
#[test]
fn two_flights_for_one_starter_fetch_once() {
    let f = Fixture::new(Spec {
        during_space: Arc::new(|| std::thread::sleep(Duration::from_millis(200))),
        ..Spec::default()
    });
    let (a, b) = (f.cache.clone(), f.cache.clone());
    let t1 = std::thread::spawn(move || a.fetch_preview("essays"));
    std::thread::sleep(Duration::from_millis(20));
    let t2 = std::thread::spawn(move || b.fetch_preview("essays"));
    t1.join().unwrap();
    t2.join().unwrap();
    assert_eq!(f.fetch_count(), 1);
    assert_eq!(f.state("essays"), StarterState::Ready);
}

/// One download at a time, the newest intent first: while `a` downloads,
/// `b` then `c` are wanted, and `c` goes next.
#[test]
fn intent_downloads_one_at_a_time_newest_first() {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let active = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let (mut files, mut entries) = (HashMap::new(), Vec::new());
    for id in ["a", "b", "c"] {
        let (p, s) = (zip_of(&[("index.html", id.as_bytes())]), source_zip());
        entries.push(entry_json(id, "http://fixture", &p, &s));
        files.insert(format!("http://fixture/{id}-preview.zip"), p);
    }
    let during_fetch = {
        let (gate, active, most) = (gate.clone(), active.clone(), most.clone());
        Arc::new(move |_: &str| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            let (open, cv) = &*gate;
            let mut open = open.lock().unwrap();
            while !*open {
                open = cv.wait(open).unwrap();
            }
            drop(open);
            active.fetch_sub(1, Ordering::SeqCst);
        })
    };
    let f = Fixture::new(Spec {
        registry: registry(&entries, None),
        files,
        during_fetch,
        ..Spec::default()
    });
    f.cache.want("a");
    let start = Instant::now();
    while f.fetch_count() == 0 {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    f.cache.want("b");
    f.cache.want("c");
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    for id in ["a", "b", "c"] {
        f.wait(id, is_ready);
    }
    let order: Vec<String> = f.fetches.lock().unwrap().iter().map(|u| u.trim_start_matches("http://fixture/").to_string()).collect();
    assert_eq!(order, ["a-preview.zip", "c-preview.zip", "b-preview.zip"]);
    assert_eq!(most.load(Ordering::SeqCst), 1, "downloads overlapped");
}

/// A failure is not retried by a show of interest before `retry_after`;
/// Retry clears it.
#[test]
fn a_recent_failure_waits_for_retry_after_and_retry_clears_it() {
    let f = Fixture::new(Spec { files: HashMap::new(), ..Spec::default() });
    f.cache.want("essays");
    let failed = f.wait("essays", is_failed);
    let StarterState::Failed { reason, retry_after } = failed else { unreachable!() };
    assert_eq!(reason, StarterFailure::Connection);
    assert!(retry_after.is_some_and(|t| t > now_ms()), "{retry_after:?}");
    f.cache.want("essays");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.fetch_count(), 1, "interest before retry_after must not fetch again");
    f.cache.retry("essays");
    let start = Instant::now();
    while f.fetch_count() < 2 {
        assert!(start.elapsed() < Duration::from_secs(5), "Retry did not fetch");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A starter republished while the app runs: the refreshed index names a new
/// preview, so a `Ready` row holding the old one is demoted, unless a server
/// is showing it.
#[test]
fn a_republished_starter_is_demoted_unless_its_preview_is_being_served() {
    let (p2, s) = (zip_of(&[("index.html", b"v2")]), source_zip());
    for served in [false, true] {
        let next = registry(&[entry_json("essays", "http://fixture", &p2, &s)], None);
        let f = Fixture::new(Spec {
            seed: Box::new(|root| seed_ready(root, "essays", &preview_zip())),
            refresh: Arc::new(move || Some(next.clone())),
            ..Spec::default()
        });
        assert_eq!(f.state("essays"), StarterState::Ready);
        if served {
            let (shutdown, _rx) = tokio::sync::oneshot::channel();
            let dir = f.preview_dir("essays", &preview_zip());
            lock(&f.cache.0.servers).insert("essays".to_string(), Server { port: 1, dir, shutdown });
        }
        f.cache.refresh();
        f.wait_refreshed();
        let want = if served { StarterState::Ready } else { StarterState::Poster };
        assert_eq!(f.state("essays"), want, "served: {served}");
    }
}

#[test]
fn refresh_stays_busy_until_registry_rows_are_reconciled() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("starters");
    let old_preview = preview_zip();
    seed_ready(&root, "essays", &old_preview);
    let old = registry(&[entry_json("essays", "http://fixture", &old_preview, &source_zip())], None);
    let next = registry(&[entry_json("essays", "http://fixture", &zip_of(&[("index.html", b"v2")]), &source_zip())], None);
    let refreshed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = Mutex::new(Some(release_rx));
    let read_new = refreshed.clone();
    let cache = StarterCache::with_env(Env {
        root,
        app_version: semver::Version::new(0, 15, 8),
        emit: Box::new(|_| {}),
        registry: Box::new(move || {
            if !read_new.load(Ordering::SeqCst) {
                return old.clone();
            }
            let wait = lock(&release).take();
            if let Some(wait) = wait {
                entered_tx.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(20)).unwrap();
            }
            next.clone()
        }),
        refresh: Box::new(move || { refreshed.store(true, Ordering::SeqCst); }),
        fetch: Box::new(|_, _, _, _| panic!("refresh must not fetch a preview")),
        free_space: Box::new(|_| None),
        max_expanded: MAX_EXPANDED_BYTES,
        poster_wait: Duration::ZERO,
    });
    assert_eq!(cache.states()[0].state, StarterState::Ready);
    cache.refresh();
    entered_rx.recv_timeout(Duration::from_secs(20)).unwrap();
    let busy_during_reconciliation = lock(&cache.0.book).refreshing;
    release_tx.send(()).unwrap();
    let start = Instant::now();
    loop {
        let refreshing = lock(&cache.0.book).refreshing;
        if !refreshing && cache.states()[0].state == StarterState::Poster {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "refresh never completed");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(busy_during_reconciliation, "refresh cannot be idle before its rows settle");
}

#[test]
fn too_little_disk_fails_with_a_disk_reason_before_fetching() {
    let f = Fixture::new(Spec { free: Box::new(|_| Some(1024)), ..Spec::default() });
    f.cache.want("essays");
    let failed = f.wait("essays", is_failed);
    assert!(matches!(failed, StarterState::Failed { reason: StarterFailure::Disk, .. }), "{failed:?}");
    assert_eq!(f.fetch_count(), 0);
}

#[test]
fn a_revoked_starter_is_never_fetched() {
    let (p, s) = (preview_zip(), source_zip());
    let f = Fixture::new(Spec {
        registry: registry(
            &[entry_json("essays", "http://fixture", &p, &s)],
            Some(r#"{"id":"essays","versions":["1.0.0"],"reason":"withdrawn"}"#),
        ),
        ..Spec::default()
    });
    f.cache.want("essays");
    let failed = f.wait("essays", is_failed);
    assert_eq!(failed, StarterState::Failed { reason: StarterFailure::Other, retry_after: None });
    assert_eq!(f.fetch_count(), 0);
}

/// A starter the kill list withdrew is no card, and one whose floor is not a
/// version cannot be told to open, so it is no card either.
#[test]
fn a_revoked_starter_and_one_with_an_unreadable_floor_are_not_listed() {
    let (p, s) = (preview_zip(), source_zip());
    let odd = entry_json("odd", "http://fixture", &p, &s).replace(r#""version""#, r#""min_moss_version":"soon","version""#);
    let f = Fixture::new(Spec {
        registry: registry(
            &[entry_json("essays", "http://fixture", &p, &s), entry_json("gone", "http://fixture", &p, &s), odd],
            Some(r#"{"id":"gone","versions":["1.0.0"],"reason":"withdrawn"}"#),
        ),
        ..Spec::default()
    });
    let ids: Vec<String> = f.cache.list(false).into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["essays"]);
}

/// No index and no permission to fetch one (a per-worktree dev build): an
/// empty list, and nothing was asked of the network.
#[test]
fn a_list_reconciles_rows_from_the_same_index_as_its_cards() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, s) = (preview_zip(), source_zip());
    let earlier = registry(&[entry_json("essays", "http://fixture", &p, &s)], None);
    let later = registry(&[entry_json("notes", "http://fixture", &p, &s)], None);
    let reads = AtomicUsize::new(0);
    let cache = StarterCache::with_env(Env {
        root: tmp.path().to_path_buf(),
        app_version: semver::Version::new(0, 15, 8),
        emit: Box::new(|_| {}),
        registry: Box::new(move || {
            if reads.fetch_add(1, Ordering::SeqCst) < 2 { earlier.clone() } else { later.clone() }
        }),
        refresh: Box::new(|| {}),
        fetch: Box::new(|_, _, _, _| panic!("cards without posters must not fetch")),
        free_space: Box::new(|_| None),
        max_expanded: MAX_EXPANDED_BYTES,
        poster_wait: Duration::ZERO,
    });
    let cards: Vec<String> = cache.list(false).into_iter().map(|row| row.id).collect();
    let rows: Vec<String> = cache.states().into_iter().map(|row| row.id).collect();
    assert_eq!(cards, rows, "every displayed card must have its reconciled state row");
}

#[test]
fn no_index_and_no_refresh_lists_nothing() {
    let f = Fixture::new(Spec { registry: CachedRegistry::default(), refresh: Arc::new(|| panic!("must not refresh")), ..Spec::default() });
    assert!(f.cache.list(false).is_empty());
}

/// The first list with no cached index fetches it, then lists from it.
#[test]
fn a_first_list_fetches_the_index_it_lacks() {
    let (p, s) = (preview_zip(), source_zip());
    let arrived = registry(&[entry_json("essays", "http://fixture", &p, &s)], None);
    let f = Fixture::new(Spec { registry: CachedRegistry::default(), refresh: Arc::new(move || Some(arrived.clone())), ..Spec::default() });
    let ids: Vec<String> = f.cache.list(true).into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["essays"]);
    assert_eq!(f.state("essays"), StarterState::Poster);
}

#[test]
fn poster_response_allows_cross_origin_canvas_use() {
    use moss_build::editor::source_asset::SourceAssetResponse;
    let resp = super::cards::poster_response(SourceAssetResponse::not_found());
    assert_eq!(resp.headers().get("Access-Control-Allow-Origin").unwrap(), "*");
}

// ── Unpack ────────────────────────────────────────────────────────────────

/// An entry escaping the staging dir fails the unpack: nothing lands outside
/// it, no `preview/` appears, and no staging is left behind.
#[test]
fn a_zip_slip_preview_fails_and_leaves_nothing() {
    for evil in ["../escape.txt", "/abs.txt"] {
        let p = zip_of(&[("index.html", b"ok"), (evil, b"pwned")]);
        let s = source_zip();
        let f = Fixture::new(Spec {
            registry: registry(&[entry_json("essays", "http://fixture", &p, &s)], None),
            files: HashMap::from([("http://fixture/essays-preview.zip".to_string(), p.clone())]),
            ..Spec::default()
        });
        f.cache.want("essays");
        let failed = f.wait("essays", is_failed);
        assert!(matches!(failed, StarterState::Failed { reason: StarterFailure::Other, .. }), "{evil}: {failed:?}");
        let version = f.root.join("essays").join(sha_of(&p));
        assert!(!version.join("escape.txt").exists() && !Path::new("/abs.txt").exists(), "{evil} escaped");
        assert!(!version.join("preview").exists(), "{evil}: a failed unpack left preview/");
        assert_eq!(f.staging_left("essays", &p), Vec::<String>::new(), "{evil}: staging left behind");
    }
}

#[test]
fn a_preview_past_the_expansion_cap_fails_and_leaves_nothing() {
    let p = preview_zip();
    let f = Fixture::new(Spec { max_expanded: 10, ..Spec::default() });
    f.cache.want("essays");
    f.wait("essays", is_failed);
    assert!(!f.preview_dir("essays", &p).exists());
    assert_eq!(f.staging_left("essays", &p), Vec::<String>::new());
}

// ── Serving ───────────────────────────────────────────────────────────────

fn http_get(port: u16, path: &str) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

/// A `Ready` starter is served from its `preview/` on its own port, the same
/// server answers a second ask, and nothing outside `preview/` is reachable.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ready_preview_is_served_and_traversal_is_refused() {
    let f = Fixture::new(Spec {
        seed: Box::new(|root| {
            seed_ready(root, "essays", &preview_zip());
            std::fs::write(root.join("essays").join("secret.txt"), "TOP-SECRET").unwrap();
        }),
        ..Spec::default()
    });
    let (a, b) = tokio::join!(f.cache.port_for("essays"), f.cache.port_for("essays"));
    let port = a.unwrap();
    assert_eq!(b.unwrap(), port, "two asks must share one server");
    let pages = tokio::task::spawn_blocking(move || {
        ["/", "/../../secret.txt", "/%2e%2e/%2e%2e/secret.txt"].map(|p| http_get(port, p))
    })
    .await
    .unwrap();
    assert!(pages[0].starts_with("HTTP/1.1 200") && pages[0].contains("seeded preview"), "{}", pages[0]);
    for page in &pages[1..] {
        assert!(!page.contains("TOP-SECRET"), "traversal reached outside preview/: {page}");
    }
    f.cache.close();
}

#[tokio::test]
async fn a_starter_that_is_not_ready_has_no_url() {
    let f = Fixture::new(Spec::default());
    assert!(f.cache.port_for("essays").await.is_err());
}

// ── Use this starter ──────────────────────────────────────────────────────

#[test]
fn apply_refuses_a_folder_that_is_not_empty() {
    let f = Fixture::new(Spec::default());
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("notes.md"), "mine").unwrap();
    let err = f.cache.apply(folder.path(), "essays").unwrap_err();
    assert!(err.detail.contains("not empty"), "{err:?}");
    assert_eq!(f.fetch_count(), 0);
    assert_eq!(std::fs::read_to_string(folder.path().join("notes.md")).unwrap(), "mine");
}

/// What an opened empty folder holds before a starter goes in: moss built it,
/// so `.moss/` has the generated `.gitignore` and its state.
pub(super) fn opened_empty_folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".moss")).unwrap();
    std::fs::write(folder.path().join(".moss/.gitignore"), "generated\n").unwrap();
    std::fs::write(folder.path().join(".moss/state.toml"), "").unwrap();
    std::fs::write(folder.path().join(".DS_Store"), "").unwrap();
    folder
}

/// Every path under `dir` with its bytes (`None` for a directory), to compare
/// a folder before and after.
pub(super) fn snapshot(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    walkdir::WalkDir::new(dir)
        .min_depth(1)
        .into_iter()
        .flatten()
        .map(|e| {
            let rel = e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned();
            (rel, e.file_type().is_file().then(|| std::fs::read(e.path()).unwrap()))
        })
        .collect()
}

fn staging_in(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder.join(".moss"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("staging-"))
        .collect()
}

/// Only the source zip's `site/` lands in the folder, its `.moss/` merged into
/// the one moss made (`.moss/` and OS metadata already there do not count as
/// content), the marked home file is returned, and the zip is deleted.
#[test]
fn apply_copies_only_site_and_returns_the_marked_home() {
    let f = Fixture::new(Spec::default());
    let folder = opened_empty_folder();
    let home = f.cache.apply(folder.path(), "essays").expect("apply");
    assert_eq!(home, folder.path().join("Welcome.md"), "home: true wins over index.md");
    for path in ["index.md", "Welcome.md", "essays/one.md", ".moss/config.toml", ".moss/STARTER.md"] {
        assert!(folder.path().join(path).is_file(), "missing {path}");
    }
    for path in ["manifest.json", "posters", "site"] {
        assert!(!folder.path().join(path).exists(), "{path} must not be copied");
    }
    let moss = folder.path().join(".moss");
    assert_eq!(std::fs::read_to_string(moss.join(".gitignore")).unwrap(), "starter gitignore\n");
    assert!(moss.join("state.toml").is_file(), "what moss made in .moss/ stays");
    assert_eq!(staging_in(folder.path()), Vec::<String>::new());
    let source = f.root.join("essays").join(sha_of(&source_zip()));
    assert!(!source.join("source.zip").exists(), "the source zip is deleted once applied");
}

/// A file in the folder's `.moss/` that a starter's replaces is dropped only
/// when it has the starter's bytes. Any other, a hand-written config, is kept
/// beside the starter's, under a counter when that name is taken.
#[test]
fn apply_keeps_what_it_replaces_in_moss_unless_the_bytes_are_the_starters() {
    let f = Fixture::new(Spec::default());
    let folder = opened_empty_folder();
    let moss = folder.path().join(".moss");
    std::fs::write(moss.join(".gitignore"), "starter gitignore\n").unwrap();
    std::fs::write(moss.join("config.toml"), "# mine\n").unwrap();
    std::fs::write(moss.join("STARTER.md"), "my notes\n").unwrap();
    std::fs::write(moss.join("STARTER.md.before-starter"), "older notes\n").unwrap();
    f.cache.apply(folder.path(), "essays").expect("apply");
    let read = |name: &str| std::fs::read_to_string(moss.join(name)).unwrap();
    assert_eq!((read("config.toml").as_str(), read("config.toml.before-starter").as_str()), ("[site]\n", "# mine\n"));
    assert_eq!(read("STARTER.md.before-starter-2"), "my notes\n");
    assert_eq!(read("STARTER.md.before-starter"), "older notes\n");
    assert_eq!(read(".gitignore"), "starter gitignore\n");
    assert!(!moss.join(".gitignore.before-starter").exists(), "a file with the starter's own bytes is not kept twice");
}

/// The preview is not disturbed: the row's state stays `Ready` throughout and
/// the copy's progress goes out as `applying`, cleared at the end.
#[test]
fn apply_reports_its_own_progress_and_leaves_the_preview_alone() {
    let f = Fixture::new(Spec { seed: Box::new(|root| seed_ready(root, "essays", &preview_zip())), ..Spec::default() });
    let folder = opened_empty_folder();
    f.cache.apply(folder.path(), "essays").expect("apply");
    let rows = f.rows.lock().unwrap().clone();
    assert!(rows.iter().all(|r| r.state == StarterState::Ready), "the preview's state moved: {rows:?}");
    let total = source_zip().len() as f64;
    assert!(rows.iter().any(|r| r.applying == Some(StarterProgress { done: total, total })), "{rows:?}");
    assert_eq!(rows.last().map(|r| r.applying), Some(None), "applying is cleared: {rows:?}");
}

/// A source download does not hold the preview queue: while one is stuck,
/// the same starter's preview still downloads.
#[test]
fn a_preview_downloads_while_an_apply_is_downloading() {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let during_fetch = {
        let gate = gate.clone();
        Arc::new(move |url: &str| {
            if url.ends_with("/essays.zip") {
                let (open, cv) = &*gate;
                let mut open = open.lock().unwrap();
                while !*open {
                    open = cv.wait(open).unwrap();
                }
            }
        })
    };
    let f = Fixture::new(Spec { during_fetch, ..Spec::default() });
    let folder = opened_empty_folder();
    let (cache, path) = (f.cache.clone(), folder.path().to_path_buf());
    let applying = std::thread::spawn(move || cache.apply(&path, "essays"));
    let start = Instant::now();
    while f.fetch_count() == 0 {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    f.cache.want("essays");
    f.wait("essays", is_ready);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    applying.join().unwrap().expect("apply");
}

/// The emptiness check runs again after the download: a file that appeared
/// meanwhile refuses the copy, and the folder keeps no trace of it (no
/// `.moss/`, which it did not have).
#[test]
fn apply_refuses_a_folder_that_filled_during_the_download() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_path_buf();
    let f = Fixture::new(Spec {
        during_fetch: Arc::new(move |url| {
            if url.ends_with("/essays.zip") {
                std::fs::write(path.join("notes.md"), "mine").unwrap();
            }
        }),
        ..Spec::default()
    });
    let err = f.cache.apply(folder.path(), "essays").unwrap_err();
    assert!(err.detail.contains("not empty"), "{err:?}");
    let left: Vec<String> = snapshot(folder.path()).into_keys().collect();
    assert_eq!(left, ["notes.md"]);
}

/// A name that appears mid-copy stops it without being overwritten, and every
/// move already made is undone: the folder, `.moss/` included, is exactly as
/// before, a hand-written config kept aside meanwhile back under its own name. `.zz` is a dotfile, so the emptiness check passes it; it sorts
/// after `.moss`, which has been merged by then.
#[test]
fn a_collision_mid_apply_leaves_the_folder_exactly_as_it_was() {
    let p = preview_zip();
    let s = zip_of(&[
        ("site/.moss/.gitignore", b"starter gitignore\n"),
        ("site/.moss/config.toml", b"[site]\n"),
        ("site/.zz", b"theirs"),
        ("site/Welcome.md", b"---\nhome: true\n---\n"),
    ]);
    let f = Fixture::new(Spec {
        registry: registry(&[entry_json("essays", "http://fixture", &p, &s)], None),
        files: HashMap::from([("http://fixture/essays.zip".to_string(), s)]),
        ..Spec::default()
    });
    let folder = opened_empty_folder();
    std::fs::write(folder.path().join(".moss/config.toml"), "# mine\n").unwrap();
    std::fs::write(folder.path().join(".zz"), "mine").unwrap();
    let before = snapshot(folder.path());
    let err = f.cache.apply(folder.path(), "essays").unwrap_err();
    assert!(err.detail.contains("nothing was overwritten"), "{err:?}");
    assert_eq!(snapshot(folder.path()), before);
}

/// The unpack lands on the folder's volume: a full one refuses the copy
/// before anything is fetched, however roomy the cache.
#[test]
fn apply_checks_the_folders_volume_for_space() {
    let folder = opened_empty_folder();
    let full = folder.path().to_path_buf();
    let f = Fixture::new(Spec { free: Box::new(move |p| p.starts_with(&full).then_some(1024)), ..Spec::default() });
    let before = snapshot(folder.path());
    let err = f.cache.apply(folder.path(), "essays").unwrap_err();
    assert_eq!(err.kind, StarterFailure::Disk, "{err:?}");
    assert_eq!(f.fetch_count(), 0);
    assert_eq!(snapshot(folder.path()), before);
}

// ── Failures that must not wedge anything ─────────────────────────────────

/// A fetch that panics fails its row instead of leaving it downloading, and
/// the queue is free again: Retry fetches.
#[test]
fn a_panicking_fetch_fails_its_row_and_frees_the_queue() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let f = Fixture::new(Spec {
        during_fetch: Arc::new(move |_| {
            if c.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("injected fetch panic");
            }
        }),
        ..Spec::default()
    });
    f.cache.want("essays");
    let failed = f.wait("essays", is_failed);
    assert!(matches!(failed, StarterState::Failed { reason: StarterFailure::Other, .. }), "{failed:?}");
    f.cache.retry("essays");
    f.wait("essays", is_ready);
}

#[test]
fn ready_is_emitted_after_pruning_while_served_versions_are_retained() {
    for served in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("starters");
        let old = preview_zip();
        let next = zip_of(&[("index.html", b"new preview")]);
        seed_ready(&root, "essays", &old);
        let old_version = root.join("essays").join(sha_of(&old));
        let current_preview = root.join("essays").join(sha_of(&next)).join("preview");
        let current = registry(&[entry_json("essays", "http://fixture", &next, &source_zip())], None);
        let ready = Arc::new(AtomicUsize::new(0));
        let observed = ready.clone();
        let old_at_ready = old_version.clone();
        let cache = StarterCache::with_env(Env {
            root,
            app_version: semver::Version::new(0, 15, 8),
            emit: Box::new(move |row| {
                if row.state == StarterState::Ready {
                    assert_eq!(old_at_ready.exists(), served,
                        "Ready must follow pruning, retaining only an old version still being served");
                    assert!(is_complete(&current_preview));
                    observed.fetch_add(1, Ordering::SeqCst);
                }
            }),
            registry: Box::new(move || current.clone()),
            refresh: Box::new(|| {}),
            fetch: Box::new(move |_, dest, sha, _| {
                assert_eq!(sha_of(&next), sha);
                std::fs::write(dest, &next).unwrap();
                Ok(())
            }),
            free_space: Box::new(|_| None),
            max_expanded: MAX_EXPANDED_BYTES,
            poster_wait: Duration::ZERO,
        });
        if served {
            let (shutdown, _rx) = tokio::sync::oneshot::channel();
            lock(&cache.0.servers).insert("essays".to_string(), Server {
                port: 1, dir: old_version.join("preview"), shutdown,
            });
        }
        cache.fetch_preview("essays");
        assert_eq!(ready.load(Ordering::SeqCst), 1);
    }
}

/// Inside the versions kept, what a crash or failed unpack left is swept once
/// the preview is ready: staging directories and a finished source zip. A
/// `.part` stays, being a download to resume.
#[test]
fn prune_sweeps_leftovers_inside_the_versions_it_keeps() {
    let (p, s) = (preview_zip(), source_zip());
    let f = Fixture::new(Spec {
        seed: Box::new(move |root| {
            let (pv, sv) = (root.join("essays").join(sha_of(&p)), root.join("essays").join(sha_of(&s)));
            std::fs::create_dir_all(pv.join("staging-1-2/assets")).unwrap();
            std::fs::create_dir_all(&sv).unwrap();
            std::fs::write(sv.join("source.zip"), "left").unwrap();
            std::fs::write(sv.join("source.zip.part"), "resume").unwrap();
        }),
        ..Spec::default()
    });
    f.cache.want("essays");
    f.wait("essays", is_ready);
    let (p, s) = (preview_zip(), source_zip());
    let sv = f.root.join("essays").join(sha_of(&s));
    assert!(!sv.join("source.zip").exists(), "Ready includes the finished-zip sweep");
    assert!(f.staging_left("essays", &p).is_empty(), "Ready includes the staging sweep");
    assert!(sv.join("source.zip.part").exists(), "a partial download is kept");
}

/// A dev build carries the number of the release it becomes, so a starter
/// whose floor is that release opens in it.
#[test]
fn a_dev_build_opens_a_starter_whose_floor_is_its_own_release() {
    let (p, s) = (preview_zip(), source_zip());
    let dev = semver::Version::parse("0.15.9-dev").unwrap();
    let needs = |floor: &str| {
        let entry = entry_json("essays", "http://fixture", &p, &s).replace(r#""version""#, &format!(r#""min_moss_version":"{floor}","version""#));
        listed(&registry(&[entry], None), &dev).into_iter().map(|(_, needs)| needs).collect::<Vec<_>>()
    };
    assert_eq!(needs("0.15.9"), [None]);
    assert_eq!(needs("0.15.10"), [Some("0.15.10".to_string())]);
}
