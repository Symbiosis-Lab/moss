//! Support log streaming. Once the person has said yes to the launcher's
//! question, moss sends the open folder's performance records, and for each
//! warning or error where in the code it came from, to moss support (seta's
//! `/api/logs/stream`) about once a minute. Every other line stays in the
//! local log. A folder stays out with
//!
//! ```toml
//! [support]
//! stream_logs = false
//! ```
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use toml::Value;

use super::gate::{admit, Class};
use super::perf;
use super::rollup::{paint_of, parse_record, BuildRollup, BuildSummary, SiteRollup, ROLLUP_WINDOW};

const BATCH_INTERVAL: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(15 * 60);
/// Half of seta's 512 KiB per-batch limit.
const MAX_BATCH_BYTES: usize = 256 * 1024;
const MAX_BUFFER_BYTES: usize = 1024 * 1024;
/// How long lines that only say moss is idle wait before they are sent.
const IDLE_FLUSH: Duration = Duration::from_secs(60 * 60);

/// Warnings and errors streamed per hour before the rest wait for the next hour.
const BACKSTOP_BYTES_PER_HOUR: usize = 512 * 1024;
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Whether the open folder streams.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StreamState {
    /// No yes from the person, no folder open, or the open one says
    /// `stream_logs = false`.
    Off,
    /// `stream_logs` is not a boolean; nothing is sent.
    Inactive(String),
    /// The config cannot be read right now, for instance because the file is
    /// still in the cloud. Whatever was streaming keeps its state and its buffer.
    Unknown,
    Active,
}

/// Whether the folder leaves streaming to the person's answer.
fn folder_state(config: &moss_build::config::ConfigFile) -> StreamState {
    match config.section(&["support"]).and_then(|table| table.get("stream_logs")) {
        None | Some(Value::Boolean(true)) => StreamState::Active,
        Some(Value::Boolean(false)) => StreamState::Off,
        Some(_) => StreamState::Inactive("[support] stream_logs must be true or false".into()),
    }
}

/// The stream state for `folder`, given the person's answer; none open is
/// `Off`; a config that cannot be read right now is `Unknown`. Never waits for a
/// file still in the cloud: the loop runs on the async runtime every minute.
fn state_for(yes: bool, folder: Option<&Path>) -> StreamState {
    let Some(folder) = folder.filter(|_| yes) else { return StreamState::Off };
    let path = folder.join(".moss").join("config.toml");
    match moss_build::build::site_config::read_managed_toml_no_wait(&path) {
        Ok(Some(text)) => moss_build::config::ConfigFile::parse(&text).map_or(StreamState::Off, |c| folder_state(&c)),
        Ok(None) => StreamState::Active,
        Err(_) => StreamState::Unknown,
    }
}

#[derive(Default)]
struct Buffer {
    lines: VecDeque<String>,
    bytes: usize,
    dropped: u64,
    /// Whether any waiting line is more than routine.
    signal: bool,
    /// When the oldest waiting line arrived.
    since: Option<std::time::Instant>,
    /// The backstop's hour: when it began, and the bytes counted in it.
    hour: Option<(std::time::Instant, usize)>,
    /// Lines the backstop held back since the last batch.
    held: u64,
    builds: Option<BuildRollup>,
    sites: Option<SiteRollup>,
}

impl Buffer {
    fn push(&mut self, class: Class, line: String) {
        self.push_at(class, line, std::time::Instant::now());
    }

    fn push_at(&mut self, class: Class, line: String, now: std::time::Instant) {
        match class {
            Class::Local => {}
            Class::CallSite | Class::Webview => {
                self.arrive(true, now);
                self.sites.get_or_insert_with(|| SiteRollup::new(now)).add(line);
            }
            Class::Record => self.add_record(line, now),
            Class::Heartbeat => self.queue(line, false, now),
        }
    }

    /// `signal`: worth sending before [`IDLE_FLUSH`].
    fn queue(&mut self, line: String, signal: bool, now: std::time::Instant) {
        self.arrive(signal, now);
        self.enqueue(line);
    }

    fn arrive(&mut self, signal: bool, now: std::time::Instant) {
        self.signal |= signal;
        self.since.get_or_insert(now);
        self.flush_rollups(now, false);
    }

    fn add_record(&mut self, line: String, now: std::time::Instant) {
        let Some(record) = parse_record(&line) else { return };
        if record.is_deploy() {
            return self.queue(line, true, now);
        }
        let (build, paint) = (BuildSummary::of(&record), paint_of(&record));
        if build.is_none() && paint.is_none() {
            return;
        }
        self.arrive(true, now);
        let rollup = self.builds.get_or_insert_with(|| BuildRollup::new(now));
        if let Some(paint) = paint {
            return rollup.add_paint(paint, line);
        }
        if let Some(raw) = build.and_then(|build| rollup.add(build, line)) {
            self.enqueue(raw);
        }
    }

    /// Queue each rollup whose window has closed; a batch also closes the
    /// warnings' window, so they wait for no more than the batch they go in.
    /// A warning's line meets the backstop here, once per site, so repeats
    /// cost the hour nothing.
    fn flush_rollups(&mut self, now: std::time::Instant, batch: bool) {
        if let Some(builds) = self.builds.take_if(|b| now.duration_since(b.start) >= ROLLUP_WINDOW) {
            for line in builds.lines() {
                self.enqueue(line);
            }
        }
        if let Some(sites) = self.sites.take_if(|s| batch || now.duration_since(s.start) >= ROLLUP_WINDOW) {
            for line in sites.lines() {
                if !self.backstop(&line, now) {
                    self.enqueue(line);
                }
            }
        }
    }

    fn enqueue(&mut self, mut line: String) {
        if line.len() > MAX_BATCH_BYTES {
            let mut cut = MAX_BATCH_BYTES - 1;
            while !line.is_char_boundary(cut) {
                cut -= 1;
            }
            line.truncate(cut);
            line.push('\n');
        }
        self.bytes += line.len();
        self.lines.push_back(line);
        while self.bytes > MAX_BUFFER_BYTES {
            let Some(old) = self.lines.pop_front() else { break };
            self.bytes -= old.len();
            self.dropped += 1;
        }
    }

    /// Whether `line` is held back: past [`BACKSTOP_BYTES_PER_HOUR`] of
    /// warnings and errors this hour.
    fn backstop(&mut self, line: &str, now: std::time::Instant) -> bool {
        let (start, bytes) = match self.hour {
            Some((start, bytes)) if now.duration_since(start) < HOUR => (start, bytes),
            _ => (now, 0),
        };
        if bytes + line.len() > BACKSTOP_BYTES_PER_HOUR {
            self.hour = Some((start, bytes));
            self.held += 1;
            return true;
        }
        self.hour = Some((start, bytes + line.len()));
        false
    }

    fn take_batch(&mut self) -> Option<String> {
        self.take_batch_at(std::time::Instant::now())
    }

    /// The oldest lines up to `MAX_BATCH_BYTES`, led by a note when lines
    /// were dropped since the last batch. Routine lines alone wait up to
    /// [`IDLE_FLUSH`] for company.
    fn take_batch_at(&mut self, now: std::time::Instant) -> Option<String> {
        self.flush_rollups(now, true);
        let notes = self.dropped + self.held;
        if self.lines.is_empty() && notes == 0 {
            return None;
        }
        let idle_wait = self.since.is_some_and(|t| now.duration_since(t) < IDLE_FLUSH);
        if !self.signal && notes == 0 && idle_wait {
            return None;
        }
        let mut out = String::new();
        if self.dropped > 0 {
            out.push_str(&format!(
                "[support-stream] {} earlier lines dropped while the buffer was full\n",
                self.dropped
            ));
            self.dropped = 0;
        }
        if self.held > 0 {
            out.push_str(&format!("[support-stream] {} lines held back past this hour's 512 KiB\n", self.held));
            self.held = 0;
        }
        while let Some(front) = self.lines.front() {
            if out.len() + front.len() > MAX_BATCH_BYTES {
                break;
            }
            let line = self.lines.pop_front().expect("front exists");
            self.bytes -= line.len();
            out.push_str(&line);
        }
        if self.lines.is_empty() && self.builds.is_none() {
            self.signal = false;
            self.since = None;
        } else {
            self.since = Some(now);
        }
        Some(out)
    }
}

/// The switch the log sink reads on every line, and the lines it buffered.
#[derive(Default)]
struct Shared {
    active: AtomicBool,
    buffer: Mutex<Buffer>,
    /// Bumped by every folder change. Capture turns on only for the
    /// generation its state was read in, and a batch read in an older one is
    /// dropped, so nothing crosses from one folder to the next.
    generation: AtomicU64,
    wake: tokio::sync::Notify,
}

impl Shared {
    fn buffer(&self) -> std::sync::MutexGuard<'_, Buffer> {
        self.buffer.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push_record(&self, record: &log::Record) {
        if !self.active.load(Ordering::Relaxed) {
            return;
        }
        let formatted = record.args().to_string();
        let level = record.level();
        let marker = format!("[{}][{level}] ", crate::diagnostics::target_label(record.target()));
        let Some((stamp, message)) = formatted.split_once(&marker) else { return };
        let Some(admitted) = admit(record, message, crate::diagnostics::constant_message()) else { return };
        let mut line = format!("{stamp}[{}][{level}]", admitted.target);
        if !admitted.text.is_empty() {
            line = format!("{line} {}", admitted.text);
        }
        self.push(admitted.class, format!("{line}\n"));
    }

    /// Checked under the lock `stop_capture` holds, so a line that saw
    /// capture on just before a stop is not kept past it.
    fn push(&self, class: Class, line: String) {
        let mut buffer = self.buffer();
        if self.active.load(Ordering::SeqCst) {
            buffer.push(class, line);
        }
    }

    /// A typed record the stream writes itself; the local log keeps a copy.
    fn push_perf(&self, line: &str) {
        log::info!("{line}");
        let mut buffer = self.buffer();
        if self.active.load(Ordering::SeqCst) {
            let line = format!("{}[support-stream] {line}\n", crate::diagnostics::stamp());
            buffer.queue(line, true, std::time::Instant::now());
        }
    }

    fn push_action(&self, plugin: &str, hook: perf::Hook, (outcome, kind): (perf::Outcome, perf::Kind), took: Duration) {
        self.push_perf(&perf::format_action(plugin, hook, outcome, kind, took));
    }

    #[cfg(test)]
    fn push_warn(&self, line: &str) {
        self.push(Class::CallSite, format!("{line}\n"));
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// The folder changed: stop capturing now, drop what was buffered, and
    /// make the loop read again.
    fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.stop_capture();
        self.wake.notify_one();
    }

    /// Capture, unless something changed since `generation` was read. The
    /// check and the switch happen under the buffer lock, which `stop_capture`
    /// also takes, so an invalidation cannot slip between them. True when
    /// this call turned capture on.
    fn start_capture(&self, generation: u64) -> bool {
        if self.active.load(Ordering::SeqCst) {
            return false;
        }
        let _buffer = self.buffer();
        self.generation() == generation && !self.active.swap(true, Ordering::SeqCst)
    }

    fn stop_capture(&self) {
        let mut buffer = self.buffer();
        self.active.store(false, Ordering::SeqCst);
        *buffer = Buffer::default();
    }
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(Shared::default)
}

/// The open folder or the person's answer changed. Capture stops at once, so
/// nothing about the next folder is buffered under the last one's key, and the
/// loop re-reads now rather than at its next tick.
pub fn reread() {
    shared().invalidate();
}

/// Record a plugin hook the person started, begun at `started`.
pub fn plugin_action(plugin: &str, hook: perf::Hook, outcome: (perf::Outcome, perf::Kind), started: std::time::Instant) {
    shared().push_action(plugin, hook, outcome, started.elapsed());
}

/// Stream one of `perf`'s typed records, while the folder streams.
pub(crate) fn record(line: perf::Line) {
    shared().push_perf(line.as_str());
}

#[cfg(test)]
pub(crate) fn capture_line_for_test(line: &str) {
    let shared = shared();
    shared.start_capture(shared.generation());
    shared.push_warn(line);
}

#[cfg(test)]
pub(crate) fn buffered_for_test() -> bool {
    !shared().buffer().lines.is_empty()
}

#[cfg(test)]
pub(crate) fn is_capturing_for_test() -> bool {
    shared().active.load(Ordering::Relaxed)
}

/// A log target that buffers what [`classify`] streams while streaming is
/// active; one atomic load per line otherwise.
pub fn sink() -> tauri_plugin_log::TargetKind {
    tauri_plugin_log::TargetKind::Dispatch(dispatch(shared()))
}

fn dispatch(shared: &'static Shared) -> tauri_plugin_log::fern::Dispatch {
    use tauri_plugin_log::fern;
    fern::Dispatch::new().chain(fern::Output::call(move |record: &log::Record| shared.push_record(record)))
}

/// One batch as seta's `/api/logs/stream` takes it. seta finds the site's
/// agreement by the key that signed it.
#[derive(serde::Serialize, Debug, Clone, PartialEq)]
struct Batch {
    session: String,
    seq: u64,
    version: String,
    os: String,
    lines: String,
}

/// Why a batch did not go.
#[derive(Debug, Clone, PartialEq)]
enum SendFailure {
    /// Worth retrying: offline or busy.
    Retry(String),
    /// seta answered 403: it refused this site's stream (for example, the
    /// site's key has no account), so retrying cannot help until the folder
    /// changes.
    Refused(String),
    /// The folder changed after the batch was read; it is dropped.
    Stale,
}

/// The stream's state between ticks. Pure apart from logging, so the policy
/// (retry, backoff, refusal) is testable without an app.
struct Streamer<'a> {
    shared: &'a Shared,
    session: String,
    version: String,
    os: String,
    seq: u64,
    /// The generation the last tick read; a new one drops `pending` and `refused`.
    generation: u64,
    /// A batch that failed to send, retried before anything newer.
    retry: Option<Retry>,
    /// seta refused this site; nothing is sent until the generation moves.
    refused: bool,
    /// What the log last said about the state, so it says it once per change.
    logged: Option<(StreamState, bool)>,
    /// The machine's state at the last tick while capturing.
    pressure: Option<crate::system::resource_heartbeat::Conditions>,
}

struct Retry {
    lines: String,
    /// No send before this; the state is still read every tick meanwhile.
    at: tokio::time::Instant,
    backoff: Duration,
}

impl<'a> Streamer<'a> {
    fn new(shared: &'a Shared, session: String, os: String) -> Self {
        Self {
            shared,
            session,
            version: batch_version(),
            os,
            seq: 0,
            generation: 0,
            retry: None,
            refused: false,
            logged: None,
            pressure: None,
        }
    }

    /// Act on `state`, read in `generation`; returns how long to sleep, never
    /// more than a batch interval, so a removed key or a closed folder stops
    /// capture within a minute even while a failed batch waits.
    async fn tick<F, Fut>(
        &mut self,
        state: StreamState,
        generation: u64,
        folder: Option<&Path>,
        conditions: crate::system::resource_heartbeat::Conditions,
        send: F,
    ) -> Duration
    where
        F: FnOnce(Batch) -> Fut,
        Fut: std::future::Future<Output = Result<(), SendFailure>>,
    {
        if generation != self.generation {
            self.generation = generation;
            self.retry = None;
            self.refused = false;
        }
        let sleep = self.act(&state, folder, conditions, send).await;
        let now = (state, self.refused);
        if self.logged.as_ref() != Some(&now) {
            log_state(&now.0, now.1);
            self.logged = Some(now);
        }
        sleep
    }

    async fn act<F, Fut>(
        &mut self,
        state: &StreamState,
        folder: Option<&Path>,
        conditions: crate::system::resource_heartbeat::Conditions,
        send: F,
    ) -> Duration
    where
        F: FnOnce(Batch) -> Fut,
        Fut: std::future::Future<Output = Result<(), SendFailure>>,
    {
        if *state == StreamState::Unknown {
            return BATCH_INTERVAL;
        }
        if *state != StreamState::Active || self.refused {
            self.shared.stop_capture();
            self.retry = None;
            return BATCH_INTERVAL;
        }
        if self.shared.start_capture(self.generation) {
            self.pressure = Some(conditions);
            if let Some(folder) = folder {
                let session = crate::system::resource_heartbeat::session(folder);
                let line = crate::log_report::perf::format_session(&session, &conditions, &self.version);
                self.shared.push_perf(&line);
            }
        } else if let Some(line) = crate::log_report::perf::pressure_change(&mut self.pressure, conditions) {
            self.shared.push_perf(&line);
        }
        let now = tokio::time::Instant::now();
        if let Some(at) = self.retry.as_ref().map(|r| r.at).filter(|at| *at > now) {
            return (at - now).min(BATCH_INTERVAL);
        }
        let failed = self.retry.take();
        let lines = match failed.as_ref() {
            Some(r) => r.lines.clone(),
            None => match self.shared.buffer().take_batch() {
                Some(lines) => lines,
                None => return BATCH_INTERVAL,
            },
        };
        let batch = Batch {
            session: self.session.clone(),
            seq: self.seq,
            version: self.version.clone(),
            os: self.os.clone(),
            lines: lines.clone(),
        };
        match send(batch).await {
            Ok(()) => {
                self.seq += 1;
                let backlog = self.shared.buffer().bytes >= MAX_BATCH_BYTES;
                if backlog { Duration::ZERO } else { BATCH_INTERVAL }
            }
            Err(SendFailure::Stale) => BATCH_INTERVAL,
            Err(SendFailure::Refused(e)) => {
                log::warn!("[support-stream] seta refused this site: {e}");
                self.refused = true;
                self.shared.stop_capture();
                BATCH_INTERVAL
            }
            Err(SendFailure::Retry(e)) => {
                if failed.is_none() {
                    log::warn!("[support-stream] send failed, will retry: {e}");
                }
                let backoff = (failed.map_or(BATCH_INTERVAL, |r| r.backoff) * 2).min(MAX_BACKOFF);
                self.retry = Some(Retry { lines, at: now + backoff, backoff });
                BATCH_INTERVAL
            }
        }
    }
}

/// Says nothing while off, so the log of a folder that never streams never
/// names the stream.
fn log_state(state: &StreamState, refused: bool) {
    match state {
        StreamState::Active if refused => log::warn!(
            "[support-stream] seta refused this site's stream; not sending until the folder changes"
        ),
        StreamState::Active => log::info!("[support-stream] streaming logs to moss support"),
        StreamState::Inactive(why) => log::warn!("[support-stream] not streaming: {why}"),
        StreamState::Off | StreamState::Unknown => {}
    }
}

/// The version a batch carries, which names the source a reader maps a
/// streamed `module:line` back to its message with: the package version for a
/// release build, else `<version>+<short sha>`, with `.dirty` when the build's
/// Rust differed from that commit, so a dev build is never read as a release.
fn batch_version() -> String {
    stream_version(env!("CARGO_PKG_VERSION"), env!("MOSS_RELEASE_BUILD") == "1", env!("GIT_SHA"), env!("GIT_SOURCE_DIRTY") == "1")
}

fn stream_version(version: &str, release: bool, sha: &str, dirty: bool) -> String {
    if release {
        return version.to_owned();
    }
    let short = sha.get(..10).unwrap_or(sha);
    format!("{version}+{short}{}", if dirty { ".dirty" } else { "" })
}

/// Start the stream loop for this process. It reads the open folder's config
/// before every batch, and at once when the folder changes.
pub fn spawn(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let session = format!("{:016x}", rand::random::<u64>());
        let mut streamer = Streamer::new(
            shared(),
            session,
            std::env::consts::OS.to_string(),
        );
        loop {
            let generation = shared().generation();
            let folder = open_folder(&app);
            let state = state_for(crate::sentry_integration::consent_enabled(), folder.as_deref());
            let send_folder = folder.clone();
            let conditions = crate::system::resource_heartbeat::conditions();
            let sleep = streamer
                .tick(state, generation, folder.as_deref(), conditions, |batch| async move {
                    let Some(folder) = send_folder else { return Err(SendFailure::Stale) };
                    send(&folder, generation, batch).await
                })
                .await;
            tokio::select! {
                _ = tokio::time::sleep(sleep) => {}
                _ = shared().wake.notified() => {}
            }
        }
    });
}

/// The folder whose config the loop reads: the one open in a live workspace.
/// A closed workspace keeps `project_path`, so it alone is not enough.
fn open_folder(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use crate::system::main_window::{main_window_state, MainWindowState};
    use tauri::Manager;
    if main_window_state(app) != MainWindowState::Interactive {
        return None;
    }
    app.try_state::<crate::state::AppState>()?.project_path()
}

/// Send under `folder`'s own key, loaded and never created. The generation is
/// checked after the key is loaded, so the lines, the key and the folder all
/// belong to the generation the batch was read in.
async fn send(folder: &Path, generation: u64, batch: Batch) -> Result<(), SendFailure> {
    use crate::domain::seta::client::SetaError;
    let identity = crate::identity::Identity::load_for_signing(folder).map_err(|e| SendFailure::Retry(e.to_string()))?;
    let environment = crate::domain::config::resolve_environment(&folder.to_string_lossy());
    if shared().generation() != generation {
        return Err(SendFailure::Stale);
    }
    let client = crate::domain::seta::client::MossSetaClient::for_environment(&identity, &environment);
    client
        .post_json::<_, serde_json::Value>("/api/logs/stream", &batch)
        .await
        .map(|_| ())
        .map_err(|e| match e {
            SetaError::Api { status: 403, .. } => SendFailure::Refused(e.to_string()),
            e => SendFailure::Retry(e.to_string()),
        })
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
