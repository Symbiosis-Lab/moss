//! The starters: one owner of the picker's cards (all of them from the
//! registry index, none bundled), their posters, what each starter's preview
//! is doing, its download, its local server, and "Use this starter"'s
//! download. Putting a downloaded site into the folder (`place_site`) is
//! `onboarding.rs`'s.
//!
//! Nothing is built here. The registry builds each starter once and publishes
//! the output; [`StarterCache`] downloads it the first time someone shows
//! interest, keeps it in the OS cache directory, and serves it from there
//! It is the only thing that
//! decides what a starter is doing: every change goes out whole, with a
//! rising `rev`, as `MossEvent::StarterState` to every webview, and
//! `starter_states` answers a webview that mounts late.
//!
//! A `Ready` starter is served by `moss_build::ops::serve::start_server_headless`
//! on its own port — never through the app's per-window `start_preview_server`
//! (`preview/server.rs`), which keeps one server per window and would re-point
//! the OPEN folder's server at the starter instead. The headless server is the
//! one `moss build --serve` uses, so the guest page gets the same iframe
//! bridge (`moss-navigation`, `moss-iframe-scroll`) the frame listens for.
//!
//! The picker UI lives in the editor (action-panel) child webview and the
//! preview frame in the main webview; the editor hands the frame its picker
//! signals itself with the frontend's `emitTo` (`starter-switch-to`,
//! `starter-preview-cleared`, listened to by
//! `starter-frame-bridge.ts`), and the frame asks [`starter_preview`] for a
//! `Ready` starter's URL itself. Each starter shows in its own preloaded guest
//! iframe inside one fixed frame.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use moss_build::plugins::install::registry_client::cache::CachedRegistry;
use moss_build::plugins::install::registry_client::index::StarterEntry;
use moss_build::types::events::{StarterFailure, StarterProgress, StarterState, StarterStateRow};
use serde::Serialize;
use specta::Type;

/// Why "Use this starter" failed: `kind` picks the words the person sees,
/// `detail` is for the log.
#[derive(Debug, Serialize, Type)]
pub struct StarterApplyError {
    pub kind: StarterFailure,
    pub detail: String,
}

impl StarterApplyError {
    fn other(detail: String) -> Self {
        StarterApplyError { kind: StarterFailure::Other, detail }
    }
}

mod env;
pub(crate) use env::{Env, FetchError};
use env::{listed, resolve, sha_dir, Failure, Scheme};

mod cards;
pub use cards::StarterRow;

/// Everything the starter picker needs on the Tauri builder: the starter
/// cache and the `moss-starter://` poster scheme.
pub fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    cards::register_poster_scheme(builder.manage(StarterCache::default()))
}

// ── The cache: one owner for each starter's state ─────────────────────────

/// Inside an unpacked `preview/`, written before it is renamed into place: a
/// `preview/` without it was evicted or never finished, and is never served.
const COMPLETE_MARKER: &str = ".complete";
/// How long a failure keeps a later show of interest from trying again.
const RETRY_AFTER_MS: f64 = 30_000.0;
/// Progress rows go out at most this often (about ten a second).
const EMIT_INTERVAL: Duration = Duration::from_millis(100);
/// Free space a download needs beyond three times its zip (the zip, its
/// unpacked copy, and room to spare).
const DISK_SLACK: u64 = 64 * 1024 * 1024;
/// Ceilings on one unpacked archive. A preview zips to under 8 MB today.
const MAX_ENTRIES: usize = 20_000;
const MAX_EXPANDED_BYTES: u64 = 256 * 1024 * 1024;
/// How long the picker waits for posters before showing cards without them.
const POSTER_WAIT: Duration = Duration::from_secs(4);

/// Where the registry's current preview of `id` is (or will be) unpacked.
fn preview_dir(root: &Path, registry: &CachedRegistry, id: &str) -> Option<PathBuf> {
    let entry = resolve(registry, id).ok()?;
    Some(sha_dir(root, id, entry.preview_sha256.as_deref()?).ok()?.join("preview"))
}

fn is_complete(preview: &Path) -> bool {
    preview.join(COMPLETE_MARKER).is_file()
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `lock`, unless someone else holds it.
fn try_lock<T>(m: &Mutex<T>) -> Option<std::sync::MutexGuard<'_, T>> {
    match m.try_lock() {
        Ok(guard) => Some(guard),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Unpack a verified preview zip into `preview` atomically: staging beside it,
/// the completion marker inside staging, then one rename. A failure leaves no
/// `preview/` and no staging. The unpack rejects an entry with `..` or an
/// absolute path, a symlink, and an archive past the size ceilings.
fn unpack_preview(zip: &Path, preview: &Path, max_bytes: u64) -> Result<(), String> {
    use moss_build::plugins::install::zip_extract::extract_zip_capped;
    let staging = preview.with_file_name(super::staging_dir_name());
    extract_zip_capped(zip, &staging, MAX_ENTRIES, max_bytes).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&staging);
    })?;
    let promoted = std::fs::write(staging.join(COMPLETE_MARKER), b"")
        .and_then(|()| match std::fs::remove_dir_all(preview) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => std::fs::rename(&staging, preview),
        })
        .map_err(|e| format!("could not place {}: {e}", preview.display()));
    if promoted.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    promoted
}

struct Record {
    state: StarterState,
    rev: u32,
    /// The `preview/` a `Ready` starter is served from.
    ready: Option<PathBuf>,
    /// "Use this starter" is copying it into a folder; `state` is untouched.
    applying: Option<StarterProgress>,
}

impl Record {
    fn row(&self, id: &str) -> StarterStateRow {
        StarterStateRow { id: id.to_string(), rev: self.rev, state: self.state.clone(), applying: self.applying }
    }
}

/// Held for one download of one archive.
type Flight = Arc<Mutex<()>>;

/// Which archive of a starter a download fetches: each has its own lock.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Archive {
    Preview,
    Source,
    Poster,
}

#[derive(Default)]
struct Book {
    rows: BTreeMap<String, Record>,
    rev: u32,
    /// Wanted and not yet started, newest last.
    queue: Vec<String>,
    /// A worker thread is draining `queue`.
    working: bool,
    /// A registry refresh is running ([`StarterCache::refresh`]).
    refreshing: bool,
}

/// A running preview server: its port, the `preview/` it serves, and the
/// sender that stops it (`start_server_headless`'s contract).
struct Server {
    port: u16,
    dir: PathBuf,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

#[derive(Default)]
struct Shared {
    env: OnceLock<Env>,
    book: Mutex<Book>,
    /// One lock per id and archive, held for a whole download: two pickers
    /// never fetch one preview twice at once, nor two "Use this starter"s one
    /// source, and a source download never holds up the preview queue.
    flights: Mutex<HashMap<(String, Archive), Flight>>,
    servers: Mutex<HashMap<String, Server>>,
    /// Held from "is one running?" through the insert, so two overlapping
    /// asks for one starter's URL start one server. A second server's insert
    /// would stop the first, whose URL the frame already holds.
    starting: tokio::sync::Mutex<()>,
}

/// App-managed: every starter's state, its downloads and its server.
#[derive(Clone, Default)]
pub struct StarterCache(Arc<Shared>);

impl StarterCache {
    /// A cache wired to `env` — for tests; the app wires itself on first use.
    #[cfg(test)]
    pub(crate) fn with_env(env: Env) -> Self {
        let cache = StarterCache::default();
        cache.wire(|| env);
        cache
    }

    fn attach(&self, app: &tauri::AppHandle) -> &Self {
        self.wire(|| Env::for_app(app));
        self
    }

    /// Install the environment once and seed a row per starter in the cached
    /// index (none on a first run: the first [`Self::list`] brings them).
    fn wire(&self, make: impl FnOnce() -> Env) {
        self.0.env.get_or_init(|| {
            let env = make();
            self.sync_rows(&env, &(env.registry)());
            env
        });
    }

    /// Make the rows the index's starters: a new one starts `Ready` when its
    /// preview is already unpacked, `Unavailable` when this moss is below its
    /// floor, else `Poster`; one the index dropped goes; one that crossed its
    /// floor (a republish, or no longer) is reset. Any other row is left as
    /// it is.
    fn sync_rows(&self, env: &Env, registry: &CachedRegistry) {
        let starters = listed(registry, &env.app_version);
        let mut book = lock(&self.0.book);
        book.rows.retain(|id, _| starters.iter().any(|(e, _)| &e.id == id));
        for (entry, needs) in starters {
            let held = book.rows.get(&entry.id).map(|r| matches!(r.state, StarterState::Unavailable { .. }));
            if held == Some(needs.is_some()) {
                continue;
            }
            let ready = preview_dir(&env.root, registry, &entry.id).filter(|p| is_complete(p));
            let state = match (needs, &ready) {
                (Some(v), _) => StarterState::Unavailable { needs: v },
                (None, Some(_)) => StarterState::Ready,
                (None, None) => StarterState::Poster,
            };
            book.rev += 1;
            let rev = book.rev;
            book.rows.insert(entry.id, Record { state, rev, ready, applying: None });
        }
    }

    fn env(&self) -> &Env {
        self.0.env.get().expect("StarterCache used before it was wired")
    }

    fn get(&self, id: &str) -> Option<(StarterState, Option<PathBuf>)> {
        lock(&self.0.book).rows.get(id).map(|r| (r.state.clone(), r.ready.clone()))
    }

    /// Change one row and send it whole. Unknown ids are ignored.
    fn update(&self, id: &str, change: impl FnOnce(&mut Record)) {
        let row = {
            let mut book = lock(&self.0.book);
            book.rev += 1;
            let rev = book.rev;
            let Some(record) = book.rows.get_mut(id) else { return };
            change(record);
            record.rev = rev;
            record.row(id)
        };
        (self.env().emit)(row);
    }

    fn set(&self, id: &str, state: StarterState, ready: Option<PathBuf>) {
        self.update(id, |r| (r.state, r.ready) = (state, ready));
    }

    fn set_applying(&self, id: &str, applying: Option<StarterProgress>) {
        self.update(id, |r| r.applying = applying);
    }

    fn fail(&self, id: &str, failure: Failure) {
        let retry_after = failure.retry.then(|| now_ms() + RETRY_AFTER_MS);
        self.set(id, StarterState::Failed { reason: failure.reason, retry_after }, None);
    }

    /// The row's state, after demoting a `Ready` whose `preview/` the OS has
    /// since evicted (or that lost its marker) to `Poster`.
    fn check(&self, id: &str) -> Option<StarterState> {
        let (state, ready) = self.get(id)?;
        if state == StarterState::Ready && !ready.as_deref().is_some_and(is_complete) {
            self.set(id, StarterState::Poster, None);
            return Some(StarterState::Poster);
        }
        Some(state)
    }

    /// Every row, each checked.
    pub(crate) fn states(&self) -> Vec<StarterStateRow> {
        let ids: Vec<String> = lock(&self.0.book).rows.keys().cloned().collect();
        for id in &ids {
            self.check(id);
        }
        let book = lock(&self.0.book);
        book.rows.iter().map(|(id, r)| r.row(id)).collect()
    }

    /// Someone is looking at `id`: queue its preview unless it is there,
    /// on its way, out of reach, or failed too recently.
    pub(crate) fn want(&self, id: &str) {
        let due = match self.check(id) {
            Some(StarterState::Poster) => true,
            Some(StarterState::Failed { retry_after: Some(t), .. }) => now_ms() >= t,
            _ => false,
        };
        if due {
            self.enqueue(id);
        }
    }

    /// Re-check the registry off-thread (one at a time). A `Ready` preview
    /// the new index has superseded goes back to `Poster`.
    pub(crate) fn refresh(&self) {
        if std::mem::replace(&mut lock(&self.0.book).refreshing, true) {
            return;
        }
        let cache = self.clone();
        std::thread::spawn(move || {
            (cache.env().refresh)();
            cache.refreshed();
        });
    }

    fn refreshed(&self) {
        let registry = (self.env().registry)();
        // A starter republished while the app runs: a `Ready` row holding an
        // older preview is demoted, unless a server is showing it right now.
        let served: Vec<String> = lock(&self.0.servers).keys().cloned().collect();
        for (id, state) in self.states().into_iter().map(|r| (r.id, r.state)) {
            let current = preview_dir(&self.env().root, &registry, &id);
            let held = self.get(&id).and_then(|(_, dir)| dir);
            if state == StarterState::Ready && current.is_some() && current != held && !served.contains(&id) {
                self.set(&id, StarterState::Poster, None);
            }
        }
        // Last, so whoever waits for `refreshing` to clear sees the demotions.
        lock(&self.0.book).refreshing = false;
    }

    /// The frame could not load `id`'s preview from its server, twice: fail it
    /// as a download fails, so its card offers Retry. A row that has moved on
    /// (downloading again, say) is left alone.
    pub(crate) fn preview_failed(&self, id: &str) {
        if matches!(self.check(id), Some(StarterState::Ready | StarterState::Poster)) {
            self.fail(id, Failure::retryable(StarterFailure::Other));
        }
    }

    /// The person asked again: forget the failure and want it.
    pub(crate) fn retry(&self, id: &str) {
        if let Some(StarterState::Failed { .. }) = self.check(id) {
            self.set(id, StarterState::Poster, None);
        }
        self.want(id);
    }

    /// Newest intent first, one download at a time: a worker thread drains the
    /// queue from its end and exits when it is empty.
    fn enqueue(&self, id: &str) {
        {
            let mut book = lock(&self.0.book);
            book.queue.retain(|q| q != id);
            book.queue.push(id.to_string());
        }
        self.kick();
    }

    /// Start a worker if the queue has work and none is draining it.
    fn kick(&self) {
        let start = {
            let mut book = lock(&self.0.book);
            !book.queue.is_empty() && !std::mem::replace(&mut book.working, true)
        };
        if start {
            let cache = self.clone();
            std::thread::spawn(move || cache.drain());
        }
    }

    fn drain(&self) {
        loop {
            let next = {
                let mut book = lock(&self.0.book);
                match book.queue.pop() {
                    Some(id) => id,
                    None => {
                        book.working = false;
                        return;
                    }
                }
            };
            let _unwinding = Unwinding { cache: self, id: &next };
            self.fetch_preview(&next);
        }
    }

    fn flight(&self, id: &str, archive: Archive) -> Flight {
        lock(&self.0.flights).entry((id.to_string(), archive)).or_default().clone()
    }

    fn fetch_preview(&self, id: &str) {
        let flight = self.flight(id, Archive::Preview);
        let _held = lock(&flight);
        // Asked again under the lock: another flight may have finished it.
        if !matches!(self.check(id), Some(StarterState::Poster | StarterState::Failed { .. })) {
            return;
        }
        if let Err(failure) = self.try_fetch_preview(id) {
            self.fail(id, failure);
        }
    }

    fn try_fetch_preview(&self, id: &str) -> Result<(), Failure> {
        let env = self.env();
        let entry = resolve(&(env.registry)(), id)?;
        let (Some(url), Some(sha)) = (entry.preview_url.as_deref(), entry.preview_sha256.as_deref()) else {
            return Err(Failure::retryable(StarterFailure::Other));
        };
        let preview = sha_dir(&env.root, id, sha)?.join("preview");
        if !is_complete(&preview) {
            let zip = preview.with_file_name("preview.zip");
            let progress = |done, total| self.set(id, StarterState::Downloading { done, total }, None);
            self.download(url, &zip, sha, entry.preview_size_bytes, &[&env.root], &progress)?;
            unpack_preview(&zip, &preview, env.max_expanded).map_err(|e| {
                log::warn!("starter {id:?}: preview did not unpack: {e}");
                Failure::retryable(StarterFailure::Other)
            })?;
            let _ = std::fs::remove_file(&zip);
        }
        // Before `Ready` is announced, so whoever acts on it finds the old versions gone.
        self.prune(id, &entry);
        self.set(id, StarterState::Ready, Some(preview));
        Ok(())
    }

    /// Download one archive, reporting `(done, total)` bytes, after checking
    /// that every volume in `volumes` has room for the zip and its unpacked
    /// copy. Reports `done == total` ("Preparing") for the unpack that follows.
    fn download(&self, url: &str, dest: &Path, sha: &str, size: u64, volumes: &[&Path], report: &dyn Fn(f64, f64)) -> Result<(), Failure> {
        let env = self.env();
        let disk = Failure::retryable(StarterFailure::Disk);
        std::fs::create_dir_all(dest.parent().unwrap_or(&env.root)).map_err(|_| disk)?;
        let needed = size.saturating_mul(3).saturating_add(DISK_SLACK);
        if volumes.iter().any(|v| (env.free_space)(v).is_some_and(|free| free < needed)) {
            return Err(disk);
        }
        report(0.0, size as f64);
        let last = Cell::new(None::<Instant>);
        let progress = |done: u64, total: Option<u64>| {
            let total = total.unwrap_or(size);
            if done >= total || last.get().is_none_or(|t| t.elapsed() >= EMIT_INTERVAL) {
                last.set(Some(Instant::now()));
                report(done as f64, total as f64);
            }
        };
        (env.fetch)(url, dest, sha, &progress).map_err(|e| {
            Failure::retryable(match e {
                FetchError::Mismatch => {
                    log::warn!("starter download {url} does not match its sha256");
                    StarterFailure::Verify
                }
                FetchError::Transport(e) => {
                    log::warn!("starter download {url} failed: {e}");
                    StarterFailure::Connection
                }
            })
        })?;
        report(size as f64, size as f64);
        Ok(())
    }

    /// Delete `id`'s cached versions other than `entry`'s, unless a server is
    /// still serving one, and inside the versions kept, what a crash or a
    /// failed unpack left: `staging-*` directories and finished zips. A
    /// `.part` stays, being a download to resume. The caller holds `id`'s
    /// preview flight, so no unpack of it is running; the source zip goes
    /// only while no "Use this starter" is using it.
    fn prune(&self, id: &str, entry: &StarterEntry) {
        let poster = |s: Scheme| s.source(entry).map_or("", |(_, sha)| sha);
        let keep = [
            entry.sha256.as_str(),
            entry.preview_sha256.as_deref().unwrap_or(""),
            poster(Scheme::Light),
            poster(Scheme::Dark),
        ];
        let served: Vec<PathBuf> = lock(&self.0.servers).values().map(|s| s.dir.clone()).collect();
        let source = self.flight(id, Archive::Source);
        let source_idle = try_lock(&source);
        let Ok(dirs) = std::fs::read_dir(self.env().root.join(id)) else { return };
        for dir in dirs.flatten().map(|e| e.path()) {
            let name = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if keep.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
                sweep_leftovers(&dir, source_idle.is_some());
            } else if !served.iter().any(|s| s.starts_with(&dir)) {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }

    /// The port serving `id`'s preview, starting a server only if none serves
    /// that `preview/` yet. Only a `Ready` starter has one.
    async fn port_for(&self, id: &str) -> Result<u16, String> {
        let _starting = self.0.starting.lock().await;
        let dir = match self.check(id) {
            Some(StarterState::Ready) => self.get(id).and_then(|(_, dir)| dir),
            _ => None,
        }
        .ok_or_else(|| format!("starter {id:?} has no preview yet"))?;
        if let Some(server) = lock(&self.0.servers).get(id).filter(|s| s.dir == dir) {
            return Ok(server.port);
        }
        // An unpacked starter preview is no site folder: it names itself.
        let cell = moss_build::moss_paths::Served {
            folder: moss_build::vault::paths::VaultRoot::resolve(&dir),
            dir: dir.clone(),
        }
        .into_cell();
        let (port, _, shutdown) = moss_build::ops::serve::start_server_headless(
            &dir.to_string_lossy(),
            Some(cell),
            None,
            moss_build::ops::serve::HeadlessServe::default(),
        )
        .await?;
        if let Some(old) = lock(&self.0.servers).insert(id.to_string(), Server { port, dir, shutdown }) {
            let _ = old.shutdown.send(());
        }
        Ok(port)
    }

    /// The picker closed: drop the wanted queue (a download in flight
    /// finishes), stop every server, then delete the versions they held.
    pub(crate) fn close(&self) {
        {
            let mut book = lock(&self.0.book);
            book.queue.clear();
        }
        let servers: Vec<(String, Server)> = lock(&self.0.servers).drain().collect();
        let registry = (self.env().registry)();
        for (id, server) in servers {
            let _ = server.shutdown.send(());
            // A preview download in flight prunes when it finishes.
            let flight = self.flight(&id, Archive::Preview);
            let Some(_held) = try_lock(&flight) else { continue };
            if let Ok(entry) = resolve(&registry, &id) {
                self.prune(&id, &entry);
            }
        }
    }

    /// "Use this starter": fetch `id`'s source zip, reporting progress on its
    /// row's `applying` and never its `state` (the preview stays as it is),
    /// then put its `site/` into the empty `folder` (`place_site`). Returns
    /// the home file. Runs on the caller's thread, outside the preview queue.
    pub(crate) fn apply(&self, folder: &Path, id: &str) -> Result<PathBuf, StarterApplyError> {
        super::refuse_non_empty(folder).map_err(StarterApplyError::other)?;
        match self.get(id) {
            None => return Err(StarterApplyError::other(format!("no starter {id:?}"))),
            Some((StarterState::Unavailable { needs }, _)) => {
                return Err(StarterApplyError::other(format!("starter {id:?} needs moss {needs}")))
            }
            Some(_) => {}
        }
        let flight = self.flight(id, Archive::Source);
        let _held = lock(&flight);
        let _applying = Applying { cache: self, id };
        let env = self.env();
        let cannot = |f: Failure| StarterApplyError { kind: f.reason, detail: format!("starter {id:?} could not be fetched ({:?})", f.reason) };
        let entry = resolve(&(env.registry)(), id).map_err(cannot)?;
        let zip = sha_dir(&env.root, id, &entry.sha256).map_err(cannot)?.join("source.zip");
        let progress = |done, total| self.set_applying(id, Some(StarterProgress { done, total }));
        // The zip lands in the cache and unpacks on the folder's volume.
        self.download(&entry.download_url, &zip, &entry.sha256, entry.size_bytes, &[&env.root, folder], &progress)
            .map_err(cannot)?;
        let home = super::place_site(&zip, folder, MAX_ENTRIES, env.max_expanded)
            .map_err(|e| StarterApplyError::other(format!("starter {id:?}: {e}")))?;
        let _ = std::fs::remove_file(&zip);
        Ok(home)
    }
}

/// Clears a row's `applying` however "Use this starter" ends, a panic included.
struct Applying<'a> {
    cache: &'a StarterCache,
    id: &'a str,
}

impl Drop for Applying<'_> {
    fn drop(&mut self) {
        self.cache.set_applying(self.id, None);
    }
}

/// Fails the row and frees the queue when a fetch panics. Without it the
/// worker unwinds with `working` still set, so nothing is fetched again until
/// a restart, and the row stays wherever the panic left it.
struct Unwinding<'a> {
    cache: &'a StarterCache,
    id: &'a str,
}

impl Drop for Unwinding<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(&self.cache.0.book).working = false;
            self.cache.fail(self.id, Failure::retryable(StarterFailure::Other));
            self.cache.kick();
        }
    }
}

/// Inside a kept version: remove `staging-*` directories and finished zips,
/// the source zip only when `source_idle`.
fn sweep_leftovers(dir: &Path, source_idle: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with("staging-") {
            let _ = std::fs::remove_dir_all(&path);
        } else if name == "preview.zip" || (name == "source.zip" && source_idle) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

// ── Commands ──────────────────────────────────────────────────────────────

/// The picker's cards, from the registry index (see [`StarterCache::list`]).
/// A first run with no index fetches it first, off the UI thread. No
/// `Result`: no index (offline, first run) is just no cards.
#[tauri::command]
#[specta::specta]
pub async fn starter_list(app: tauri::AppHandle) -> Vec<StarterRow> {
    // The cache comes from the handle, not as a `State` argument: an async command that borrows must return a `Result`.
    let cache = tauri::Manager::state::<StarterCache>(&app).attach(&app).clone();
    let may_refresh = crate::infra::app_config::registry_refresh_allowed(&tauri::Manager::config(&app).identifier);
    tauri::async_runtime::spawn_blocking(move || cache.list(may_refresh)).await.unwrap_or_else(|e| {
        log::error!("starter list worker failed: {e}");
        Vec::new()
    })
}

/// Every starter's row, for a webview that mounts after rows were emitted.
/// Also re-checks the registry off-thread, as opening the plugin catalog
/// does, so a newly published starter or a withdrawal is heard without a
/// restart.
#[tauri::command]
#[specta::specta]
pub async fn starter_states(
    app: tauri::AppHandle,
    cache: tauri::State<'_, StarterCache>,
) -> Result<Vec<StarterStateRow>, String> {
    let cache = cache.attach(&app);
    if crate::infra::app_config::registry_refresh_allowed(&tauri::Manager::config(&app).identifier) {
        cache.refresh();
    }
    Ok(cache.states())
}

/// The picker opened on `id`, or the person dwelt on or clicked it: fetch its
/// preview, newest intent first.
#[tauri::command]
#[specta::specta]
pub async fn starter_want(app: tauri::AppHandle, cache: tauri::State<'_, StarterCache>, id: String) -> Result<(), String> {
    cache.attach(&app).want(&id);
    Ok(())
}

/// Retry: clears a failure's wait and wants the starter again.
#[tauri::command]
#[specta::specta]
pub async fn starter_retry(app: tauri::AppHandle, cache: tauri::State<'_, StarterCache>, id: String) -> Result<(), String> {
    cache.attach(&app).retry(&id);
    Ok(())
}

/// The URL of a `Ready` starter's preview, starting its server if needed. An
/// error for any other state: the frame shows the poster until the row says
/// `Ready`.
#[tauri::command]
#[specta::specta]
pub async fn starter_preview(app: tauri::AppHandle, cache: tauri::State<'_, StarterCache>, id: String) -> Result<String, String> {
    let port = cache.attach(&app).port_for(&id).await?;
    Ok(format!("http://localhost:{port}/"))
}

/// The frame asked [`starter_preview`] twice and got no URL it could load.
#[tauri::command]
#[specta::specta]
pub async fn starter_preview_failed(app: tauri::AppHandle, cache: tauri::State<'_, StarterCache>, id: String) -> Result<(), String> {
    cache.attach(&app).preview_failed(&id);
    Ok(())
}

/// The picker closed (Back/Escape): stop every starter server and drop the
/// wanted queue. A download in flight finishes.
#[tauri::command]
#[specta::specta]
pub async fn starter_preview_stop(app: tauri::AppHandle, cache: tauri::State<'_, StarterCache>) -> Result<(), String> {
    cache.attach(&app).close();
    Ok(())
}

/// "Use this starter": copy starter `id`'s site into the empty folder at
/// `folder_path` and return the absolute path of its home file.
#[tauri::command]
#[specta::specta]
pub async fn starter_apply(
    app: tauri::AppHandle,
    cache: tauri::State<'_, StarterCache>,
    folder_path: String,
    id: String,
) -> Result<String, StarterApplyError> {
    let cache = cache.attach(&app).clone();
    let home = tauri::async_runtime::spawn_blocking(move || cache.apply(Path::new(&folder_path), &id))
        .await
        .map_err(|e| StarterApplyError::other(format!("starter apply worker failed: {e}")))??;
    Ok(home.to_string_lossy().into_owned())
}

/// Snapshots `rect` of the `preview` webview as PNG, for the watercolour
/// wash's start print (`watercolor/prints.ts` falls back to the poster or the
/// last-seen print without one). Answers a raw binary IPC response (an
/// `ArrayBuffer` on the JS side — a `Vec<u8>` would travel as a JSON number
/// array, ~30 ms of decode on its own). Only macOS implements it; elsewhere
/// the platform seam returns an error, and the frontend never asks.
///
/// Invoke-only: `tauri::ipc::Response` has no specta type, so the command
/// routes through `lib.rs`'s `generate_handler!` fallback and the frontend
/// calls it through `platform/invoke`.
///
/// Async on purpose: Tauri runs a synchronous command on the main thread, and
/// the macOS snapshot blocks until WebKit's completion handler, which itself
/// needs the main thread. As a sync command every hover froze the app for the
/// full five-second timeout. The blocking wait goes to a worker.
#[tauri::command]
pub async fn starter_snapshot_rect(
    app: tauri::AppHandle,
    rect: crate::platform::SnapshotRect,
) -> Result<tauri::ipc::Response, String> {
    let png = tauri::async_runtime::spawn_blocking(move || crate::platform::snapshot_preview_rect(&app, rect))
        .await
        .map_err(|e| format!("snapshot worker failed: {e}"))??;
    Ok(tauri::ipc::Response::new(png))
}

#[cfg(test)]
#[path = "starters/starters_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "starters/starters_e2e_tests.rs"]
mod e2e_tests;
