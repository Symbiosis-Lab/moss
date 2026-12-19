//! Custom panic hook that funnels diagnostic info through the `log` crate
//! before delegating to the default hook (which then aborts or unwinds per
//! the configured panic strategy).
//!
//! Why this exists: when a panic happens deep inside an async/FFI boundary —
//! e.g. inside the editor IPC pipeline — Tauri's runtime can fail to
//! initiate the unwind cleanly and the process aborts with the cryptic
//! "fatal runtime error: failed to initiate panic, error 5" message,
//! leaving the user without any clue what went wrong.
//!
//! By installing a hook that runs before any abort or unwind, we guarantee the panic
//! message, location, thread, and a fresh backtrace land in the
//! `tauri_plugin_log` pipeline (stdout + LogDir file). The hook is a no-op
//! semantically — it does not alter control flow — so it works under both
//! `panic = "abort"` and `panic = "unwind"`.
//!
//! Install via `panic_hook::install()` very early in `lib::run()`, before
//! the Tauri builder runs.

use std::backtrace::Backtrace;
use std::panic;

/// Install the moss panic hook. Must be called once, early in `run()`.
///
/// The hook captures:
/// - the panic message (downcasting `&str` and `String` payloads),
/// - the source location (`file:line:col`),
/// - the current thread name,
/// - a forced backtrace (independent of `RUST_BACKTRACE`).
///
/// All four fields are emitted as a single `log::error!` record framed by a
/// `=== PANIC ===` banner so the entry is easy to grep in a long log file.
/// After logging, the previous (default) hook is invoked so `panic = "abort"`
/// still aborts and `panic = "unwind"` still unwinds — the moss hook only
/// adds observability, never changes behaviour.
pub fn install() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let message = panic_message(info);
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown location>".to_string());
        let thread = std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_string();

        // `force_capture` ignores the `RUST_BACKTRACE` env var so production
        // panics always carry a stack — without one the panic is nearly
        // useless to triage. The cost is paid only on the panic path.
        let backtrace = Backtrace::force_capture();

        log::error!(
            "\n=== PANIC ===\n\
             message:  {message}\n\
             location: {location}\n\
             thread:   {thread}\n\
             backtrace:\n{backtrace}\n\
             === END PANIC ==="
        );

        // Chain to the default hook so the runtime's normal panic path
        // (abort under `panic = \"abort\"`, unwind otherwise) proceeds.
        default_hook(info);
    }));
}

/// Best-effort extraction of the panic message from the payload.
///
/// `panic!` payloads are typically `&'static str` (string literal) or
/// `String` (formatted message). Anything else gets a placeholder so the
/// log entry stays well-formed.
fn panic_message(info: &panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}
