//! In-process recent-events ring feeding Sentry breadcrumbs (crash trail) and
//! the Send Logs `=== RECENT ERRORS ===` section. Deduped on (target, message)
//! with a count, so a repeated line (e.g. 5000× cache hit) collapses to one
//! entry.
//!
//! **App-side only.** Everything here names `tauri_plugin_log` or `sentry`, so
//! none of it can travel with the build tree. The CLI's own status output and
//! the `--strict` problem count — which the build tree calls on every warning —
//! moved to [`crate::build::cli_output`].

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

const RING_CAPACITY: usize = 500;

#[derive(Clone, Debug)]
pub struct RingEntry {
    /// Log target (module path), e.g. `build`.
    pub target: String,
    /// The message alone — no timestamp, target or level prefix.
    pub msg: String,
    pub level: log::Level,
    pub count: u32,
    pub first_ts: SystemTime,
    pub last_ts: SystemTime,
}

pub struct DiagRing {
    inner: Mutex<VecDeque<RingEntry>>,
    capacity: usize,
}

impl DiagRing {
    pub fn new(capacity: usize) -> Self {
        Self { inner: Mutex::new(VecDeque::new()), capacity }
    }

    /// Pure core: dedup against the most-recent entry with the same
    /// (target, message). Callers pass the message already stripped of the
    /// formatter prefix — see [`strip_formatter_prefix`].
    pub fn push_parts(&self, target: String, level: log::Level, msg: String) {
        let now = SystemTime::now();
        let mut q = self.inner.lock().unwrap();
        if let Some(last) = q.iter_mut().rev().find(|e| e.target == target && e.msg == msg) {
            last.count = last.count.saturating_add(1);
            last.last_ts = now;
            return;
        }
        q.push_back(RingEntry { target, msg, level, count: 1, first_ts: now, last_ts: now });
        while q.len() > self.capacity {
            q.pop_front();
        }
    }

    pub fn snapshot(&self) -> Vec<RingEntry> {
        self.inner.lock().unwrap().iter().cloned().collect()
    }
}

/// Undo the formatting tauri-plugin-log already applied, returning the message
/// alone. `None` means the line carried no prefix this function recognises.
///
/// The plugin's global fern dispatch formats every record BEFORE fanning it out
/// to the targets, so by the time [`dispatch_target`] sees it `record.args()` is
/// the finished line `[YYYY-MM-DD][HH:MM:SS][target][LEVEL] message`. The
/// embedded clock would make every key unique so dedup never fires, and the
/// same prefix would ride into every Sentry breadcrumb message, duplicating
/// the timestamp Sentry stores itself and splitting its message-based grouping.
///
/// Both bracket orders are accepted because the plugin emits both:
/// `Builder::default` formats `{date}[{target}][{level}] {message}`, while
/// `timezone_strategy()` and `with_colors()` each REPLACE that format with
/// `{date}[{level}][{target}] {message}` — target and level swapped. moss
/// installs its own `.format()` in `lib.rs`, splicing `[{pid}]` in ahead of
/// `[{target}][{level}]`, i.e. `{date}[{pid}][{target}][{level}] {message}`.
/// This function only searches for `[{target}][{level}] ` /
/// `[{level}][{target}] ` as a substring — whatever precedes that pair (date +
/// pid) is irrelevant to the match. `.timezone_strategy(…)` would swap the
/// bracket order; both orders are matched.
///
/// `target` must be the printed form, [`target_label`] of the record's target.
fn strip_formatter_prefix<'a>(
    formatted: &'a str,
    target: &str,
    level: log::Level,
) -> Option<&'a str> {
    [format!("[{target}][{level}] "), format!("[{level}][{target}] ")]
        .iter()
        .filter_map(|m| formatted.find(m.as_str()).map(|i| i + m.len()))
        .min()
        .and_then(|i| formatted.get(i..))
}

/// The target as moss prints it. Frontend lines arrive as `webview:<bundle
/// location>`, which changes with every release and tells a reader nothing the
/// message doesn't; they print as `webview`.
pub fn target_label(target: &str) -> &str {
    if target.starts_with("webview:") {
        "webview"
    } else {
        target
    }
}

/// moss's log line, `[date][time][pid][target][LEVEL] message`, the `.format()`
/// installed in `lib.rs`. The pid names the writing process in a log file that
/// official and dev sessions share; the line still ends its prefix in
/// `[target][level] `, the order [`strip_formatter_prefix`] reads.
pub fn format_line(
    out: tauri_plugin_log::fern::FormatCallback,
    message: &std::fmt::Arguments,
    record: &log::Record,
) {
    write_line(out, &stamp(), message, record);
}

/// The `[date][time]` in UTC that begins every moss log line.
pub fn stamp() -> String {
    static DATE_FORMAT: &[time::format_description::FormatItem] =
        time::macros::format_description!("[[[year]-[month]-[day]][[[hour]:[minute]:[second]]");
    tauri_plugin_log::TimezoneStrategy::UseUtc.get_now().format(DATE_FORMAT).unwrap_or_default()
}

thread_local! {
    static CONSTANT_MESSAGE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The message of the record [`format_line`] is passing to the targets, when
/// it has no format arguments. A target sees only the finished line, so this
/// is the one way it can tell a constant message from text an argument filled.
pub fn constant_message() -> Option<&'static str> {
    CONSTANT_MESSAGE.with(std::cell::Cell::get)
}

fn write_line(
    out: tauri_plugin_log::fern::FormatCallback,
    date: &str,
    message: &std::fmt::Arguments,
    record: &log::Record,
) {
    // fern runs every target inside `finish`, on this thread.
    let outer = CONSTANT_MESSAGE.replace(message.as_str());
    out.finish(format_args!(
        "{date}[{}][{}][{}] {message}",
        std::process::id(),
        target_label(record.target()),
        record.level(),
    ));
    CONSTANT_MESSAGE.set(outer);
}

pub fn diag_ring() -> &'static Arc<DiagRing> {
    static R: OnceLock<Arc<DiagRing>> = OnceLock::new();
    R.get_or_init(|| Arc::new(DiagRing::new(RING_CAPACITY)))
}

// ---------------------------------------------------------------------------
// Sentry breadcrumb helpers
// ---------------------------------------------------------------------------

/// A breadcrumb holds only what the gate admitted.
fn breadcrumb(admitted: crate::log_report::gate::Admitted, level: log::Level) -> sentry::Breadcrumb {
    sentry::Breadcrumb {
        ty: "log".into(),
        category: Some(admitted.target.to_string()),
        message: (!admitted.text.is_empty()).then_some(admitted.text),
        level: match level {
            log::Level::Error => sentry::Level::Error,
            log::Level::Warn => sentry::Level::Warning,
            log::Level::Info => sentry::Level::Info,
            log::Level::Debug | log::Level::Trace => sentry::Level::Debug,
        },
        ..Default::default()
    }
}

/// Builds a `tauri_plugin_log::TargetKind::Dispatch` that:
/// - pushes every record into [`diag_ring`] (always), and
/// - adds a Sentry breadcrumb of what the gate admits, while crash reporting is ON.
///
/// Add this to the `tauri_plugin_log::Builder` targets array alongside
/// `Stdout` and `LogDir`. The global logger remains owned by tauri-plugin-log.
pub fn dispatch_target() -> tauri_plugin_log::TargetKind {
    tauri_plugin_log::TargetKind::Dispatch(diag_dispatch(Arc::clone(diag_ring())))
}

/// The sink behind [`dispatch_target`], taking its ring explicitly so a test can
/// drive the real formatting chain without the process-wide ring.
///
/// The formatter prefix is stripped ONCE here, at the only point that sees a
/// `log::Record`, for the ring's dedup key and for the gate.
pub(crate) fn diag_dispatch(ring: Arc<DiagRing>) -> tauri_plugin_log::fern::Dispatch {
    use tauri_plugin_log::fern;
    fern::Dispatch::new().chain(fern::Output::call(move |record: &log::Record| {
        let formatted = record.args().to_string();
        let (target, level) = (target_label(record.target()), record.level());
        let msg = strip_formatter_prefix(&formatted, target, level).unwrap_or_else(|| {
            debug_assert!(
                false,
                "tauri-plugin-log's format no longer matches either bracket order; \
                 ring dedup carries the timestamp again and the gate refuses records"
            );
            formatted.as_str()
        });
        if crate::sentry_integration::consent_enabled() {
            if let Some(admitted) = crate::log_report::gate::admit(record, msg, constant_message()) {
                sentry::add_breadcrumb(breadcrumb(admitted, level));
            }
        }
        ring.push_parts(target.to_string(), level, msg.to_string());
    }))
}

// ---------------------------------------------------------------------------
// Broken-pipe-resilient stdout target
// ---------------------------------------------------------------------------

/// A `std::io::Write` wrapper that never surfaces a write error to its caller.
///
/// It forwards to `inner` on the happy path, but on *any* write/flush error it
/// reports success — turning a failed write into a silent no-op.
///
/// Why this exists: `tauri-plugin-log`'s built-in `TargetKind::Stdout` routes
/// through fern's `Stdout` output, whose `log()` calls `backup_logging` on a
/// write error; `backup_logging` then tries to write the error to `stderr`, and
/// if *that* also fails it `panic!`s. When moss is launched from a terminal and
/// the reader of its stdout/stderr pipe closes early — `moss build | head`, a
/// closed terminal, a piped CI step — every write returns `EPIPE` (Rust sets
/// `SIGPIPE` to `SIG_IGN`, so writes error instead of signal-killing). With
/// `2>&1` both streams are the *same* closed pipe, so the fallback stderr write
/// fails too and fern panics; the panic hook then aborts the whole GUI app.
///
/// A publish/preview tool must not die because its output pipe closed. By
/// swallowing the error *before* fern's writer output ever sees it, fern's
/// `write!`/`flush` observe success and never take the panicking fallback path.
struct ResilientWriter<W: std::io::Write> {
    inner: W,
}

impl<W: std::io::Write> std::io::Write for ResilientWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // Claim the whole buffer as written on any error (or a 0-byte write) so
        // the caller's `write_all` neither spins nor takes its error branch. A
        // healthy stdout (terminal or file redirect) still writes for real.
        match self.inner.write(buf) {
            Ok(n) if n > 0 => Ok(n),
            _ => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = self.inner.flush();
        Ok(())
    }
}

/// Builds a stdout log target that is resilient to write errors (a closed
/// output pipe in particular), replacing `tauri_plugin_log::TargetKind::Stdout`.
///
/// Output is byte-identical to the built-in stdout target — the plugin's global
/// format dispatch has already stamped timestamp/target/level onto the record
/// by the time it reaches this sink, so this only appends the line separator —
/// but a broken-pipe `EPIPE` becomes a no-op instead of an app-aborting panic.
/// The persistent file (`LogDir`/`Folder`) target still records every line, so
/// nothing is lost when stdout logs are dropped.
pub fn stdout_target() -> tauri_plugin_log::TargetKind {
    use tauri_plugin_log::fern;
    let writer = ResilientWriter { inner: std::io::stdout() };
    let sink = fern::Dispatch::new().chain(fern::Output::writer(Box::new(writer), "\n"));
    tauri_plugin_log::TargetKind::Dispatch(sink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // Dedup of identical lines is covered end-to-end by
    // `dispatch_path_dedups_across_differing_timestamps`, which drives the real
    // formatting chain; a direct `push_parts` loop only re-asserted the same
    // collapse with a bigger number.

    #[test]
    fn same_message_from_different_targets_stays_separate() {
        // The key is the PAIR: one module's "cache hit" must not absorb another's.
        let r = DiagRing::new(100);
        r.push_parts("img".into(), log::Level::Error, "cache hit".into());
        r.push_parts("net".into(), log::Level::Error, "cache hit".into());
        r.push_parts("img".into(), log::Level::Error, "cache miss".into());
        assert_eq!(r.snapshot().len(), 3);
    }

    #[test]
    fn strip_formatter_prefix_handles_both_bracket_orders() {
        // `Builder::default` emits [target][LEVEL]; `timezone_strategy()` and
        // `with_colors()` emit [LEVEL][target]. Verified against
        // tauri-plugin-log 2.9.0 src/lib.rs:421-437 and :468-481.
        let l = log::Level::Warn;
        assert_eq!(
            strip_formatter_prefix("[2026-08-30][10:06:01][build][WARN] boom", "build", l),
            Some("boom")
        );
        assert_eq!(
            strip_formatter_prefix("[2026-08-30][10:06:01][WARN][build] boom", "build", l),
            Some("boom")
        );
        // A message that itself contains "] " must not be cut short.
        assert_eq!(
            strip_formatter_prefix("[x][build][WARN] parse of [a] b failed", "build", l),
            Some("parse of [a] b failed")
        );
        // Unrecognised shape reports itself rather than silently keying on the
        // whole line; the dispatch sink turns this into a debug_assert.
        assert_eq!(strip_formatter_prefix("bare line", "build", l), None);
    }

    #[test]
    fn dispatch_path_dedups_across_differing_timestamps() {
        // The bug this guards lives in what the dispatch path HANDS to the ring,
        // so the test has to go through that path: tauri-plugin-log formats the
        // record — timestamp included — before any target sees it, and keying
        // dedup on the formatted line made every entry unique.
        //
        // moss's own line format, with the clock replaced by a counter so two
        // lines differ exactly the way two real lines a second apart do.
        let (ring, logger) = ring_behind_moss_format();
        for _ in 0..2 {
            logger.log(
                &log::Record::builder()
                    .args(format_args!("site.lang missing"))
                    .level(log::Level::Warn)
                    .target("build")
                    .build(),
            );
        }

        let snap = ring.snapshot();
        assert_eq!(snap.len(), 1, "same message twice must collapse to one entry");
        assert_eq!(snap[0].count, 2);
        assert_eq!(snap[0].target, "build");
        assert_eq!(snap[0].msg, "site.lang missing", "the entry keeps the message, not the stamp");
    }

    fn ring_behind_moss_format() -> (Arc<DiagRing>, Box<dyn log::Log>) {
        use std::sync::atomic::{AtomicU32, Ordering};
        use tauri_plugin_log::fern;
        let ring = Arc::new(DiagRing::new(100));
        let tick = AtomicU32::new(0);
        let (_, logger) = fern::Dispatch::new()
            .format(move |out, message, record| {
                let date = format!("[2026-08-30][10:06:{:02}]", tick.fetch_add(1, Ordering::SeqCst));
                write_line(out, &date, message, record);
            })
            .chain(diag_dispatch(Arc::clone(&ring)))
            .into_log();
        (ring, logger)
    }

    #[test]
    fn frontend_lines_print_and_dedup_as_webview_whatever_the_bundle() {
        let (ring, logger) = ring_behind_moss_format();
        for target in ["webview:assets/index-a1b2.js@12:345", "webview:assets/index-c3d4.js@99:1"] {
            logger.log(
                &log::Record::builder()
                    .args(format_args!("[toast] shown id=publish"))
                    .level(log::Level::Info)
                    .target(target)
                    .build(),
            );
        }
        let snap = ring.snapshot();
        assert_eq!(snap.len(), 1, "one message from two bundle locations is one entry");
        assert_eq!(snap[0].target, "webview");
        assert_eq!(snap[0].msg, "[toast] shown id=publish");
    }

    #[test]
    fn capacity_evicts_oldest() {
        let r = DiagRing::new(2);
        for i in 0..4 {
            r.push_parts("k".into(), log::Level::Info, i.to_string());
        }
        let snap = r.snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].msg, "2"); // oldest two evicted, order preserved
    }

    /// A writer that fails every operation with `BrokenPipe`, standing in for a
    /// stdout pipe whose reader has closed (`moss build | head`).
    struct AlwaysBrokenPipe;
    impl Write for AlwaysBrokenPipe {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn resilient_writer_swallows_broken_pipe_without_panicking() {
        // This is the exact failure fern turns into an app-aborting panic; the
        // wrapper must absorb it. `write_all` + `flush` must both report Ok, and
        // `write` must claim the whole buffer so `write_all` can't spin.
        let mut w = ResilientWriter { inner: AlwaysBrokenPipe };
        assert!(w.write_all(b"a broken-pipe log line\n").is_ok());
        assert!(w.flush().is_ok());
        assert_eq!(w.write(b"data").unwrap(), 4);
    }

    #[test]
    fn resilient_writer_forwards_bytes_to_healthy_inner() {
        // A healthy stdout (terminal or file redirect) must still get the bytes.
        let mut sink: Vec<u8> = Vec::new();
        {
            let mut w = ResilientWriter { inner: &mut sink };
            write!(w, "hello {}", 42).unwrap();
            w.flush().unwrap();
        }
        assert_eq!(sink, b"hello 42");
    }

    #[test]
    fn stdout_target_builds_a_dispatch_kind() {
        // The real stdout target is constructible and is a Dispatch kind (so it
        // routes through ResilientWriter, not fern's panicking Stdout output).
        assert!(matches!(
            stdout_target(),
            tauri_plugin_log::TargetKind::Dispatch(_)
        ));
    }
}
