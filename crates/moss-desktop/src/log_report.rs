//! Log Report — Send Logs (user-initiated support logs)
//!
//! Provides functionality to read the current session's log file and send it
//! to the server for debugging and support purposes. A log report is
//! PII/path-scrubbed before it leaves the machine (see `crate::scrub`) and is
//! uploaded when the user chooses "Send Logs". Separately, `stream` sends
//! performance records and the code location of each warning or error about
//! once a minute while the open folder's `.moss/config.toml` has
//! `[support] stream_logs = true`.
//!
//! # Architecture
//!
//! - `read_log_content()` reads the actually-active log file from the log directory.
//!   Content is capped at 2 MB to avoid excessive payloads.
//! - `build_log_payload()` constructs the JSON payload with version, OS, and log content.
//! - `send_logs_impl()` is the async helper callable from both the Tauri command and menu handler.
//! - `run_send_logs_flow()` wraps `send_logs_impl` with the user-visible toast
//!   orchestration (ack → result), shared by the native menu item AND the
//!   Settings → Publishing "Send logs" disclosure link.
//! - `send_logs` is the `#[tauri::command]` that delegates to `run_send_logs_flow`.

pub mod signing;
pub(crate) mod gate;
pub mod perf;
pub mod paint;
mod rollup;
pub mod stream;

use std::path::Path;

use crate::diagnostics::RingEntry;
use crate::log_maintenance::{find_most_recent_rotated_log, LOG_FILENAME};
pub use signing::{pick_recent_identity, resolve_signing_root, send_logs_available, SigningRoot};

/// Upload tail budget: keep the most-recent ~0.75 MB of the composed log.
///
/// We keep the **tail**, not the head: in a multi-day `watch` session the
/// failure that prompts "Send logs" is at the END of the log. With the
/// emit-site noise taming (cache-hit demoted to debug!, coherence violations
/// collapsed) this budget now holds far more signal than the old 5 MB head.
/// Comfortably under 1 MB so a future diagnostic summary can be prepended and
/// the whole upload still stays small.
const MAX_LOG_TAIL_BYTES: usize = 768 * 1024;

/// Marker that opens the log-tail section of the composed upload body. Kept as
/// a `=== … ===` line so the server (and an AI reader) can locate section byte
/// offsets; future sections (summary, recent errors) prepend before it.
const LOG_TAIL_MARKER: &str = "=== LOG TAIL ===";

/// Maximum age (in seconds) for a rotated log to be included in "Send Logs".
/// Seven days, so users who delay reporting still ship the failure window. Bounded by `MAX_TOTAL_LOG_BYTES`
/// to keep on-disk cost predictable.
const MAX_ROTATED_AGE_SECS: u64 = 7 * 24 * 3600;

/// Total disk budget for rotated logs in `app_log_dir`. Once exceeded,
/// `prune_old_rotated_logs` deletes the oldest `moss_*.log` files until
/// the directory fits in this budget.
const MAX_TOTAL_LOG_BYTES: u64 = 50 * 1024 * 1024;

/// Separator inserted between rotated log content and active log content.
const LOG_SEPARATOR: &str = "\n--- previous session log ---\n";

/// Read the current session's log from the given directory.
///
/// The live stream is NOT always `moss.log`: on Unix a writer's fd follows the
/// inode across a rename, so once the log is rotated out from under the running
/// process the real bytes keep landing in the timestamped `moss_<ts>.log` while
/// `moss.log` is a stale 0-byte stub. So we read BOTH — the `moss.log` stub and
/// the most-recent `moss_*.log` within the retention window
/// ([`MAX_ROTATED_AGE_SECS`], 7 days) — and keep whichever carry content,
/// oldest first, separated by a marker line.
///
/// Ordering is by real **mtime**, never by the filename convention: in exactly
/// the rename-under-the-writer case above the timestamped file is the NEWEST,
/// so assuming "rotated is older" would put the LIVE log at the head and let
/// tail-truncation drop it first.
///
/// The result is reduced to its most-recent [`MAX_LOG_TAIL_BYTES`] via
/// [`tail_with_marker`]: we keep the TAIL, because in a multi-day session the
/// failure that prompts "Send logs" is at the end.
///
/// # Errors
/// Returns an error when neither file yields any content, and — distinctly —
/// when a log file exists but cannot be read. This is a DIAGNOSTICS tool, so a
/// permissions/IO failure must never be disguised as "nothing to send".
pub fn read_log_content(log_dir: &Path) -> Result<String, String> {
    let mut parts: Vec<(std::time::SystemTime, String)> = Vec::new();
    let mut push = |path: &Path| -> Result<(), String> {
        match std::fs::read_to_string(path) {
            // An empty `moss.log` stub contributes nothing (and no separator).
            Ok(text) if text.is_empty() => Ok(()),
            Ok(text) => {
                let mtime = std::fs::metadata(path)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                parts.push((mtime, text));
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Failed to read log file {}: {}", path.display(), e)),
        }
    };

    push(&log_dir.join(LOG_FILENAME))?;
    if let Some(rotated) = find_most_recent_rotated_log(log_dir).filter(|path| {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age.as_secs() < MAX_ROTATED_AGE_SECS)
    }) {
        push(&rotated)?;
    }

    if parts.is_empty() {
        return Err(format!("No log file found with content in {}", log_dir.display()));
    }

    // Oldest first, so tail-truncation drops the oldest bytes.
    parts.sort_by_key(|(mtime, _)| *mtime);
    let combined = parts
        .iter()
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join(LOG_SEPARATOR);

    Ok(tail_with_marker(&combined, MAX_LOG_TAIL_BYTES))
}

/// Keep the most-recent `budget` bytes of `content` (the TAIL). When earlier
/// bytes are dropped, prefix a one-line marker so a reader (human or AI) knows
/// the log was head-truncated and by how much. Char-boundary safe.
///
/// A copy's send lines in the dropped part are kept ahead of the tail, newest
/// first within [`SEND_LINES_BYTES`] of the budget: a send followed by a few
/// minutes of build notes would otherwise leave no trace of what it did. That
/// share is set aside before the tail is chosen, so every dropped byte is scanned.
fn tail_with_marker(content: &str, budget: usize) -> String {
    if content.len() <= budget {
        return content.to_string();
    }
    let reserve = SEND_LINES_BYTES.min(budget / 2);
    // Nudge forward to a char boundary so we never slice through a multi-byte sequence.
    let start = content.ceil_char_boundary(content.len() - budget + reserve);
    let sends = send_lines(content.get(..start).unwrap_or_default(), reserve);
    let kept = if sends.is_empty() { "" } else { "; the send lines among them follow, then the tail" };
    format!(
        "…[{} earlier bytes truncated{kept}; showing most-recent {} of {} bytes]…\n{sends}{}",
        start,
        content.len() - start,
        content.len(),
        content.get(start..).unwrap_or(content)
    )
}

/// The share of the tail budget given to send lines from the dropped part.
const SEND_LINES_BYTES: usize = 96 * 1024;

/// The lines of `head` a copy's send writes (`copy`, `syndication` and `plugin`
/// targets), newest kept within `budget` bytes, in their order.
fn send_lines(head: &str, budget: usize) -> String {
    let is_send = |line: &str| {
        let lead = line.get(..line.ceil_char_boundary(line.len().min(64))).unwrap_or_default();
        ["][copy][", "][syndication][", "][plugin]["].iter().any(|t| lead.contains(t))
    };
    let mut kept: Vec<&str> = Vec::new();
    let mut size = 0;
    for line in head.lines().rev().filter(|l| is_send(l)) {
        if size + line.len() + 1 > budget {
            break;
        }
        size += line.len() + 1;
        kept.push(line);
    }
    kept.iter().rev().map(|l| format!("{l}\n")).collect()
}

/// Compose the `=== RECENT ERRORS ===` section from a ring snapshot.
///
/// Filters to entries at `Warn` level or above, caps at ~100 lines, and
/// formats each as `[LEVEL] sig (N×, sample)`. The header line is always
/// included so callers can detect a non-empty section by checking for it.
///
/// Over the cap we keep the **most recent** entries, not the first ones. The
/// ring is oldest-first, so a plain `take` would have shown the 100 oldest
/// warnings of the session and dropped the ones nearest the failure the user
/// pressed "Send Logs" about — the same "wrong end" mistake as truncating a
/// log from the tail. Display order stays oldest→newest.
///
/// Returns an empty string (no header) when `entries` contains no warn/error
/// entries — callers omit the section entirely in that case.
///
/// Pure function — no global state, easy to unit-test.
pub fn format_recent_errors(entries: &[RingEntry]) -> String {
    const MAX_LINES: usize = 100;

    let all: Vec<&RingEntry> = entries
        .iter()
        .filter(|e| e.level <= log::Level::Warn) // Level::Error < Level::Warn numerically
        .collect();

    if all.is_empty() {
        return String::new();
    }
    let dropped = all.len().saturating_sub(MAX_LINES);
    let filtered = &all[dropped..];

    let mut out = String::from("=== RECENT ERRORS ===\n");
    if dropped > 0 {
        out.push_str(&format!(
            "…[{} earlier warn/error signature(s) omitted; showing most-recent {}]…\n",
            dropped, MAX_LINES
        ));
    }
    for e in filtered {
        let level_str = match e.level {
            log::Level::Error => "ERROR",
            log::Level::Warn => "WARN",
            _ => "INFO",
        };
        // `target: message (N×)` — the message appears ONCE. The earlier shape
        // rendered a "target:message" key AND a sample, printing every message
        // twice inside the 100-line budget.
        out.push_str(&format!("[{}] {}: {} ({}×)\n", level_str, e.target, e.msg, e.count));
    }
    out
}

/// Milliseconds elapsed since `ts`, saturating at 0 for a clock that runs
/// backwards (never expected, but `SystemTime` subtraction can fail).
fn ms_ago(ts: std::time::SystemTime) -> u128 {
    std::time::SystemTime::now()
        .duration_since(ts)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// The last `n` distinct toasts shown, most-recent-first, derived from the
/// ring's `[toast] shown id=... variant=...` entries (`toast-manager.ts`'s
/// `renderToast`, the one choke point every toast — direct or queued through
/// the overlay gate — renders through). No new emitter: this reads the
/// existing frontend `info()` line, which already reaches the ring the same
/// way any Rust `log::info!` does (`tauri_plugin_log`'s JS bridge).
///
/// "Distinct" is the ring's own dedup unit, not raw occurrence count: two
/// toasts with the identical id+variant collapse to one `RingEntry` whose
/// `count` and `last_ts` keep advancing — reported as one line with its
/// count, not as separate repeated lines. A rapid-fire progress toast that
/// reuses one id thus shows as "seen 12×, last 400ms ago", which is the more
/// useful answer to "is this stuck" than 12 identical lines would be.
///
/// Pure function over a ring snapshot — no global state, easy to unit-test.
pub fn last_n_toasts(entries: &[RingEntry], n: usize) -> Vec<String> {
    let mut toasts: Vec<&RingEntry> = entries
        .iter()
        .filter(|e| e.msg.starts_with("[toast] shown"))
        .collect();
    toasts.sort_by(|a, b| b.last_ts.cmp(&a.last_ts));
    toasts
        .into_iter()
        .take(n)
        .map(|e| format!("{} ({}×, {}ms ago)", e.msg, e.count, ms_ago(e.last_ts)))
        .collect()
}

/// The most recent terminal deploy outcome, derived from the existing
/// `[DEPLOY]` result lines `deploy-handler.ts` already logs at INFO/ERROR
/// (`push_site success:`/`push_site failed:`/`Completed - success:`/`Deploy
/// failed:`) — deliberately not a new emitter, and deliberately not every
/// `[DEPLOY]` line (the in-progress "Calling deploySite..." lines are noise
/// for this purpose, not a result).
///
/// `None` when no such line is in the ring — either nothing was ever
/// published this session, or it aged out of the 500-entry ring.
///
/// Pure function over a ring snapshot — no global state, easy to unit-test.
pub fn last_publish_result(entries: &[RingEntry]) -> Option<String> {
    entries
        .iter()
        .filter(|e| {
            e.msg.contains("[DEPLOY]")
                && (e.msg.contains("push_site success")
                    || e.msg.contains("push_site failed")
                    || e.msg.contains("Completed - success")
                    || e.msg.contains("Deploy failed"))
        })
        .max_by_key(|e| e.last_ts)
        .map(|e| format!("{} ({}ms ago)", e.msg, ms_ago(e.last_ts)))
}

/// Current background-job state per kind (images/videos/assets/notebooks/
/// sealing), derived from the existing `[bg-job] start kind=X` / `[bg-job]
/// end kind=X duration_ms=N` lines `progress-panel.ts`'s `BackgroundProgress`
/// listener already logs — no new emitter.
///
/// For each kind seen, compares the most recent `start` against the most
/// recent `end`: whichever is newer decides `running` vs `done`. A `start`
/// with no `end` at all reads as `running` — the case worth flagging, since
/// it can mean either "still working" or "never finished, or the app closed
/// mid-job."
///
/// Pure function over a ring snapshot — no global state, easy to unit-test.
pub fn background_job_states(entries: &[RingEntry]) -> Vec<serde_json::Value> {
    use std::collections::BTreeMap;

    let mut starts: BTreeMap<&str, &RingEntry> = BTreeMap::new();
    let mut ends: BTreeMap<&str, &RingEntry> = BTreeMap::new();
    fn keep_newest<'a>(map: &mut BTreeMap<&'a str, &'a RingEntry>, kind: &'a str, e: &'a RingEntry) {
        let slot = map.entry(kind).or_insert(e);
        if e.last_ts > slot.last_ts {
            *slot = e;
        }
    }
    for e in entries {
        if let Some(kind) = e.msg.strip_prefix("[bg-job] start kind=") {
            keep_newest(&mut starts, kind, e);
        } else if let Some(rest) = e.msg.strip_prefix("[bg-job] end kind=") {
            if let Some((kind, _)) = rest.split_once(' ') {
                keep_newest(&mut ends, kind, e);
            }
        }
    }

    starts
        .into_iter()
        .map(|(kind, start)| {
            let running = match ends.get(kind) {
                Some(end) => start.last_ts > end.last_ts,
                None => true,
            };
            serde_json::json!({
                "kind": kind,
                "status": if running { "running" } else { "done" },
                "since_ms_ago": ms_ago(start.last_ts),
            })
        })
        .collect()
}

/// Privacy-safe snapshot of current app state, embedded in the log report's
/// `DIAGNOSTIC SUMMARY`. Flags/paths only — NO site content. The whole report
/// body (including this) is PII- and path-scrubbed before upload, so the
/// `active_folder` username is redacted while the folder name (already present
/// throughout the log tail) is kept. Lets a user-initiated "Send Logs" ticket
/// diagnose silent no-ops — e.g. an action that did nothing because no folder
/// was open shows `active_folder: null`.
#[derive(Debug, Clone)]
pub struct AppStateSnapshot {
    /// Active project folder, or `None` when no project is open.
    pub active_folder: Option<String>,
    /// Hosting environment the app targets: "production" / "staging" / "local".
    pub environment: String,
    /// Whether a signing identity already exists for the LIVE project
    /// (checked WITHOUT creating one). `false` alongside
    /// `identity_context: "recent-site"` is the launcher case — the upload is
    /// still validly signed, just not by an open project.
    pub identity_present: bool,
    /// What the upload's signing pubkey MEANS — "open-site" (the active
    /// project's identity, today's normal case) or "recent-site" (no folder
    /// open; the most recent folder with an identity signed instead). Makes a
    /// ticket self-describing instead of pretending every pubkey is the open
    /// site.
    pub identity_context: &'static str,
    /// What the WINDOW was doing when the user hit "Send Logs" — the shape
    /// `system::main_window::window_snapshot` defines. `None` only in tests and
    /// the no-`AppHandle` wrapper below.
    ///
    /// A state snapshot rather than more log lines, because the two answer
    /// different questions and this class needs the first: by the time a user
    /// notices a stuck window and reports it, the transition that stuck it is
    /// long past the end of the 768 KB log tail. What survives is the state
    /// they are still sitting in.
    pub window: Option<serde_json::Value>,
}

impl Default for AppStateSnapshot {
    fn default() -> Self {
        Self {
            active_folder: None,
            environment: "unknown".to_string(),
            identity_present: false,
            identity_context: "open-site",
            window: None,
        }
    }
}

/// Build the JSON payload with an empty app-state snapshot. Production always
/// uses [`build_log_payload_with_state`]; this thin wrapper exists for call
/// sites and tests that don't carry live `AppState`.
pub fn build_log_payload(
    version: &str,
    os: &str,
    logs: &str,
    user_note: Option<&str>,
) -> serde_json::Value {
    build_log_payload_with_state(version, os, logs, user_note, &AppStateSnapshot::default())
}

/// Build the JSON payload for sending logs to the server.
///
/// Includes the expanded fields (build provenance + locale offset +
/// optional user note) plus a privacy-safe [`AppStateSnapshot`] in the
/// diagnostic summary. Optional fields that are absent are omitted from
/// the payload entirely (vs. sent as null) so old seta servers that
/// validate strictly stay happy. New seta accepts both.
///
/// # Arguments
/// * `version` - The app version string (e.g., "0.3.29")
/// * `os` - The operating system (e.g., "macos")
/// * `logs` - The log content string
/// * `user_note` - Optional free-text note from the user, already
///   client-side scrubbed for obvious PII patterns (server scrubs again).
/// * `app_state` - Privacy-safe snapshot embedded in the diagnostic summary.
pub fn build_log_payload_with_state(
    version: &str,
    os: &str,
    logs: &str,
    user_note: Option<&str>,
    app_state: &AppStateSnapshot,
) -> serde_json::Value {
    use chrono::Local;

    let git_sha = env!("GIT_SHA");
    // release.yml is the only writer of MOSS_RELEASE_BUILD; the old remote-URL
    // heuristic here read true on every clone, dev included. See build.rs.
    let is_official_build = env!("MOSS_RELEASE_BUILD") == "1";
    let build_date_unix: u64 = env!("BUILD_DATE_UNIX").parse().unwrap_or(0);
    // Compilation profile, independent of is_official_build (a local `cargo
    // build --release` is release profile but not an official build).
    let build_profile = if cfg!(debug_assertions) { "debug" } else { "release" };

    // Local timezone offset in minutes east of UTC. Lets operators
    // correlate user-local "I clicked at 14:32" with server log times.
    let tz_offset_minutes = Local::now().offset().local_minus_utc() / 60;

    // Snapshot the diagnostic ring so we can build both the summary and the
    // RECENT ERRORS section. The snapshot is cheap (clone of a VecDeque) and
    // must happen BEFORE any allocations that might log — no log calls below.
    let ring_snap = crate::diagnostics::diag_ring().snapshot();
    let recent_error_kinds = ring_snap
        .iter()
        .filter(|e| e.level <= log::Level::Warn)
        .count();

    // === DIAGNOSTIC SUMMARY (json) === — small metadata block; no new deps
    // (serde_json is already a workspace dep). Gives an AI/operator instant
    // context before reading the raw log.
    // Derived from the SAME ring snapshot, not a new bridge: frontend
    // `info()` calls already reach this ring exactly like a Rust `log::info!`
    // does (tauri_plugin_log's JS bridge), so "last N toasts"/"last publish
    // result"/"background job states" are read back out of lines the
    // relevant emitters already log.
    let last_toasts = last_n_toasts(&ring_snap, 5);
    let last_publish = last_publish_result(&ring_snap);
    let bg_jobs = background_job_states(&ring_snap);

    let summary_json = serde_json::json!({
        "app_version": version,
        "os": os,
        // Kept in the free-form log body, not the payload schema, so it
        // reaches seta with no server change.
        "build_profile": build_profile,
        "ring_entries": ring_snap.len(),
        "recent_error_kinds": recent_error_kinds,
        "last_toasts": last_toasts,
        "last_publish_result": last_publish,
        "background_jobs": bg_jobs,
        // App-state snapshot (flags/paths only, scrubbed with the body below) so
        // a silent no-op is diagnosable from a user-initiated "Send Logs" ticket.
        // `active_folder: null` means no project was open when the report was sent.
        "app_state": {
            "active_folder": app_state.active_folder,
            "environment": app_state.environment,
            "identity_present": app_state.identity_present,
            "identity_context": app_state.identity_context,
            "window": app_state.window,
        },
    });
    let summary_section = format!(
        "=== DIAGNOSTIC SUMMARY (json) ===\n{}\n",
        serde_json::to_string_pretty(&summary_json).unwrap_or_default()
    );

    // === RECENT ERRORS === — deduplicated ring tail; omit section entirely
    // when the ring has no warn/error entries (no header, no blank line added).
    let errors_section = {
        let raw = format_recent_errors(&ring_snap);
        if raw.is_empty() {
            String::new()
        } else {
            format!("{}\n", raw)
        }
    };

    // Compose the log body as a self-describing, PII-scrubbed section. The
    // `=== LOG TAIL ===` marker lets the server (and an AI reader) locate the
    // section. The scrub runs over the WHOLE body (not just user_note): the
    // server scrubs only user_note, so this client pass is the body's only
    // redaction.
    //
    // Section order: DIAGNOSTIC SUMMARY → RECENT ERRORS (when non-empty) → LOG TAIL
    // Whole-body redaction: PII (email/card/key) then user-home paths. The path
    // pass redacts the username in `app_state.active_folder` above and any raw
    // path that reached the log without emit-time redaction (defense in depth).
    // scrub_paths is idempotent on already-redacted `/Users/<user>/` segments.
    let log_body = crate::scrub::scrub_paths(&crate::scrub::scrub_pii(&format!(
        "{}{}{}\n{}",
        summary_section,
        errors_section,
        LOG_TAIL_MARKER,
        logs
    )));

    let mut payload = serde_json::json!({
        "version": version,
        "os": os,
        "logs": log_body,
        "git_sha": git_sha,
        "is_official_build": is_official_build,
        "build_date_unix": build_date_unix,
        "tz_offset_minutes": tz_offset_minutes,
    });

    // Wire-format choice: omit `user_note` entirely when absent (vs. send
    // `null`). seta accepts both shapes, but omission is
    // smaller on the wire and matches existing field-handling in the seta
    // route. Empty-string is also treated as absent — the modal sends
    // null/None when the user hits Skip.
    if let Some(note) = user_note {
        if !note.is_empty() {
            // Client-side scrub. Server scrubs again — defense in depth.
            payload["user_note"] = serde_json::json!(crate::scrub::scrub_pii(note));
        }
    }

    payload
}

/// Walk `app_log_dir`, sum sizes of rotated `moss_*.log` files, and delete
/// the oldest until the total fits in `MAX_TOTAL_LOG_BYTES`. Best-effort:
/// errors are logged and the function returns Ok regardless. The active
/// `moss.log` is never touched (rotated logs only).
///
/// Called at app boot. With 5 MB rotation and 7-day retention, a chatty
/// user could accumulate >50 MB of rotated logs; without pruning, the
/// directory grows without bound.
pub fn prune_old_rotated_logs(log_dir: &Path) -> Result<(), String> {
    if !log_dir.exists() {
        return Ok(());
    }

    let mut rotated: Vec<(std::path::PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let entries = std::fs::read_dir(log_dir)
        .map_err(|e| format!("Failed to read log dir: {}", e))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => continue,
        };
        // Match rotated logs only — never touch the active moss.log.
        if !(name.starts_with("moss_") && name.ends_with(".log")) {
            continue;
        }
        if let Ok(meta) = std::fs::metadata(&path) {
            let size = meta.len();
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            rotated.push((path, size, mtime));
        }
    }

    // Sort oldest first.
    rotated.sort_by_key(|(_, _, mtime)| *mtime);

    let mut total: u64 = rotated.iter().map(|(_, sz, _)| *sz).sum();
    if total <= MAX_TOTAL_LOG_BYTES {
        return Ok(());
    }

    for (path, size, _) in rotated.iter() {
        if total <= MAX_TOTAL_LOG_BYTES {
            break;
        }
        if let Err(e) = std::fs::remove_file(path) {
            // Best-effort: log and continue.
            eprintln!("[log_report] failed to prune {}: {}", path.display(), e);
            continue;
        }
        total = total.saturating_sub(*size);
    }

    Ok(())
}

/// Map a classified transport failure to the app-strings key for a localized,
/// self-contained "couldn't send logs" message. Total over `NetworkFailureClass`
/// so a newly added class can't silently fall through to the opaque reqwest
/// string. Reuses `updater::classify_network_failure` (the same source-chain walk
/// the auto-updater uses) rather than re-deriving a classifier.
fn net_failure_string_key(class: crate::updater::NetworkFailureClass) -> &'static str {
    use crate::updater::NetworkFailureClass as C;
    match class {
        // DNS lookup failed → the user can't reach moss at all: read as "offline".
        C::Offline | C::Dns => "send_logs_net_offline",
        C::Timeout => "send_logs_net_timeout",
        C::ConnectionRefused => "send_logs_net_refused",
        C::Tls => "send_logs_net_tls",
        // A network appliance answered but blocked us, or a captive portal is
        // intercepting. (The fast classifier never returns CaptivePortal, but map
        // it for totality.)
        C::HttpBlocked | C::CaptivePortal => "send_logs_net_blocked",
        C::Unknown => "send_logs_net_generic",
    }
}

/// Turn a `send_logs` failure into the message shown to the user (toast) and
/// written to the log.
///
/// For a connection-LAYER failure ([`SetaError::Http`] — i.e. no HTTP response
/// ever arrived) we classify the underlying transport cause, which reqwest's
/// `Display` otherwise collapses to the opaque `error sending request for url
/// (...)`, and return a specific, localized, actionable sentence (self-contained,
/// so no "Failed to send logs:" prefix). Every other variant (a status-bearing
/// API error, identity, parse, I/O) is NOT a reachability problem and keeps the
/// existing wording.
fn send_logs_error_message(err: &crate::domain::seta::client::SetaError) -> String {
    use crate::domain::seta::client::SetaError;
    match err {
        SetaError::Http(re) => {
            let class = crate::updater::classify_network_failure(re);
            // `app_language()` is the cross-platform backend accessor (macOS's
            // `language_sans_path_resolver` doesn't exist on Linux/CI); it's an
            // in-memory read (no file I/O on this async task) and stable for the
            // process lifetime (a language change restarts the app).
            let lang = crate::infra::app_config::app_language();
            crate::infra::app_strings::app_t(lang, net_failure_string_key(class)).to_string()
        }
        other => format!("Failed to send logs: {}", other),
    }
}

/// Who signs an upload to seta from this install: Send Logs and the support
/// log stream both use it.
pub(crate) struct UploadSigner {
    workspace_live: bool,
    open_project: Option<std::path::PathBuf>,
    recent: Option<(std::path::PathBuf, crate::identity::Identity)>,
}

impl UploadSigner {
    fn context(&self) -> &'static str {
        if self.open_project.is_some() {
            signing::CONTEXT_OPEN_SITE
        } else {
            signing::CONTEXT_RECENT_SITE
        }
    }

    /// The signing identity: a recent folder's EXISTING key (never created),
    /// or the live workspace's, created if missing.
    fn into_identity(
        self,
        state: &crate::state::AppState,
    ) -> Result<crate::identity::Identity, String> {
        match self.recent {
            Some((_, identity)) => Ok(identity),
            None => state.resolve_identity(),
        }
    }
}

/// Resolve who may sign an upload right now, or say why nobody can.
fn upload_signer(
    app: &tauri::AppHandle,
    state: &crate::state::AppState,
) -> Result<UploadSigner, String> {
    // Resolve WHO signs. A workspace only counts as open while it is LIVE
    // (Interactive): `AppState.project` is never cleared on close, so gating
    // on it alone would keep signing — and worse, MINTING keys — for a folder
    // the user already closed, and would mislabel the ticket "open-site".
    let workspace_live = crate::system::main_window::main_window_state(app)
        == crate::system::main_window::MainWindowState::Interactive;
    let open_project = if workspace_live { state.project_path() } else { None };

    // Launcher case: resolve the recent-folder identity up front so a recent
    // whose key fails to load (public.json without the secret key) falls
    // through to the next signable one.
    let recent_identity = if open_project.is_none() {
        let recents = {
            use tauri::Manager;
            app.path()
                .app_data_dir()
                .map(|d| crate::startup::recent_folders::load_recent_folder_paths(&d))
                .unwrap_or_default()
        };
        pick_recent_identity(&recents, &crate::identity::Identity::exists, &|p| {
            crate::identity::Identity::load_for_signing(p).map_err(|e| e.to_string())
        })
    } else {
        None
    };
    if open_project.is_none() && recent_identity.is_none() {
        return Err(
            "No folder open and no previous folder has an identity yet. Please open a folder first."
                .to_string(),
        );
    }
    Ok(UploadSigner { workspace_live, open_project, recent: recent_identity })
}

/// The app-state snapshot a ticket carries, built from stats and in-memory
/// state only: nothing here takes the identity lock or waits on a file still in
/// the cloud, so the payload is ready at once whatever else is busy.
fn app_state_snapshot(
    state: &crate::state::AppState,
    signer: &UploadSigner,
    window: Option<serde_json::Value>,
) -> AppStateSnapshot {
    AppStateSnapshot {
        active_folder: signer.open_project.as_ref().map(|p| p.display().to_string()),
        // `unknown` while the config that names it is still in the cloud. With no
        // folder open the environment is Production, so `environment: "production"`
        // can pair with `active_folder: null`: not "a production project was open".
        environment: state.active_environment_no_wait().map_or("unknown", |e| e.name()).to_string(),
        // Non-creating stat of the LIVE project's key (see the field doc: false +
        // "recent-site" is the launcher case, not "unsigned").
        identity_present: signer.workspace_live
            && signer.open_project.as_deref().is_some_and(crate::identity::Identity::exists),
        identity_context: signer.context(),
        window,
    }
}

/// The managed [`AppState`](crate::state::AppState), owned so it can move to
/// the blocking pool. Only built after `try_state` has found it.
struct ManagedState(tauri::AppHandle);

impl std::ops::Deref for ManagedState {
    type Target = crate::state::AppState;
    fn deref(&self) -> &Self::Target {
        use tauri::Manager;
        self.0.state::<crate::state::AppState>().inner()
    }
}

/// The signing key and the environment, resolved on the blocking pool: the
/// live key can wait on the identity lock and the environment on a config
/// still in the cloud, and neither may hold an async worker meanwhile.
async fn signing_identity_and_env<S>(
    state: S,
    signer: UploadSigner,
) -> Result<(crate::identity::Identity, crate::domain::types::HostingEnvironment), String>
where
    S: std::ops::Deref<Target = crate::state::AppState> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let identity = signer.into_identity(&state)?;
        Ok((identity, state.active_environment()))
    })
    .await
    .map_err(|e| format!("Failed to send logs: {e}"))?
}

/// Async implementation of send_logs, callable from both the Tauri command and menu handler.
///
/// 1. Gets the log directory from `app.path().app_log_dir()`
/// 2. Reads log content via `read_log_content()`
/// 3. Gets version from `app.package_info().version`
/// 4. Gets OS from `std::env::consts::OS`
/// 5. Builds payload via `build_log_payload()`
/// 6. Gets identity from managed `AppState`
/// 7. Creates `MossSetaClient::for_environment()` and calls `send_logs()`
/// 8. Returns success or error message
pub async fn send_logs_impl(
    app: &tauri::AppHandle,
    user_note: Option<&str>,
) -> Result<String, String> {
    use tauri::Manager;

    // 1. Get log directory — this instance's dir (honors MOSS_LOG_SUFFIX for
    // dev/worktree sessions; identical to app_log_dir() in release where the
    // suffix is unset) so "Send Logs" reads the same file the plugin wrote.
    let log_dir = crate::log_maintenance::get_log_dir()
        .ok_or_else(|| "Failed to resolve log directory".to_string())?;

    // 2. Read log content
    let logs = read_log_content(&log_dir)?;

    // 3. Get version
    let version = app.package_info().version.to_string();

    // 4. Get OS
    let os = std::env::consts::OS;

    // 5. Gather a privacy-safe app-state snapshot BEFORE building the payload so
    // a "Send Logs" ticket carries the context (e.g. a null active folder)
    // needed to diagnose silent no-ops. `state` is reused below for identity +
    // routing.
    let state = app
        .try_state::<crate::state::AppState>()
        .ok_or_else(|| "AppState not available".to_string())?;

    let signer = upload_signer(app, &state)?;

    let app_state_snapshot = app_state_snapshot(&state, &signer, Some(crate::system::main_window::window_snapshot(app)));
    let payload =
        build_log_payload_with_state(&version, os, &logs, user_note, &app_state_snapshot);

    // 6. Identity for signing the upload.
    if let Some((root, _)) = &signer.recent {
        log::info!("[SendLogs] no live workspace — signing with recent folder {}", root.display());
    }
    let (identity, env) = signing_identity_and_env(ManagedState(app.clone()), signer).await?;

    // 7. Create client and send logs
    let client = crate::domain::seta::client::MossSetaClient::for_environment(&identity, &env);

    let ticket = match client.send_logs(&payload).await {
        Ok(ticket) => ticket,
        // On failure, classify the transport cause so the user sees WHAT went
        // wrong (offline / timed out / connection refused / TLS) in a localized,
        // actionable message — not the opaque "error sending request for url".
        Err(e) => return Err(send_logs_error_message(&e)),
    };

    // 8. Return success — include the ticket id if seta returned one;
    // an older seta returns `{success: true}` with none, and we return a
    // generic success message.
    match ticket {
        Some(t) => Ok(format!("Logs sent: {}", t)),
        None => Ok("Logs sent".to_string()),
    }
}

/// Run the full user-facing "Send Logs" flow: show an initial "sending" toast,
/// call [`send_logs_impl`], and replace it with the success or failure toast —
/// exactly the sequence the native menu-bar "Send Logs" item performs.
///
/// This is the SINGLE reusable entry point shared by both places that can
/// trigger a log upload:
/// - the `send_logs` native menu item (Tray/App menu event handler in `lib.rs`)
/// - the Settings → Publishing "Send logs" disclosure link (via the
///   [`send_logs`] Tauri command below), shown on terminal setup failure
///
/// Both must produce an identical toast sequence, so the orchestration lives
/// here once rather than being reimplemented per call site.
///
/// # One toast, wherever the user is
/// The spinner and the result are the same toast (`id = "send-logs"`), so the
/// result replaces the spinner in place. `present_toast_feedback` routes each
/// to the surface on screen at that moment and clears a spinner left behind on
/// another one, so the flow needs no surface of its own to remember.
pub async fn run_send_logs_flow(app_handle: &tauri::AppHandle) -> Result<String, String> {
    use crate::events::MossEvent;
    use crate::system::feedback_router::present_toast_feedback;
    use crate::system::utils::{ToastDot, ToastPayload};

    // `app_language()` is the cross-platform accessor — macOS's
    // `language_sans_path_resolver` doesn't exist on Linux/CI, and this is a
    // plain in-memory read (same as send_logs_error_message above).
    let lang = crate::infra::app_config::app_language();
    let sending = ToastPayload::ack(crate::infra::app_strings::app_t(lang, "send_logs_sending"))
        .with_id(SEND_LOGS_TOAST_ID)
        .with_dot(ToastDot::Yellow)
        .persistent();
    present_toast_feedback(app_handle, MossEvent::ShowToast(sending), true);

    let result = send_logs_impl(app_handle, None).await;

    let outcome = match &result {
        Ok(msg) => {
            log::info!("[SendLogs] {}", msg);
            ToastPayload::ack(msg.clone()).with_dot(ToastDot::Green)
        }
        Err(e) => {
            log::error!("[SendLogs] Failed: {}", e);
            // `e` is already a complete, user-facing message from
            // send_logs_impl — a classified, localized network sentence, or a
            // "Failed to send logs:"-prefixed detail — so don't re-wrap it or
            // the toast compounds.
            ToastPayload::advisory(e.clone(), crate::advisory::Severity::Blocking)
        }
    };
    present_toast_feedback(
        app_handle,
        MossEvent::ShowToast(outcome.with_id(SEND_LOGS_TOAST_ID).with_duration(5000)),
        true,
    );

    result
}

const SEND_LOGS_TOAST_ID: &str = "send-logs";

/// Tauri command: Send the current session's logs to the server.
///
/// Delegates to [`run_send_logs_flow`], which shows the SAME "sending" →
/// success/failure toast sequence as the native menu-bar "Send Logs" item.
/// Frontend callers (e.g. the Settings → Publishing "Send logs" disclosure
/// link) don't need to build their own feedback UI — invoking this command
/// alone reproduces the whole flow. The returned `Result` mirrors
/// `send_logs_impl`'s for callers that also want the raw outcome, but no
/// current caller inspects it beyond logging a warning on error.
#[tauri::command]
#[specta::specta]
pub async fn send_logs(app: tauri::AppHandle) -> Result<String, String> {
    run_send_logs_flow(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn the_snapshot_is_built_while_another_thread_holds_the_identity_lock() {
        let dir = tempdir().unwrap();
        let state = std::sync::Arc::new(crate::state::AppState::new());
        let signer = UploadSigner { workspace_live: true, open_project: Some(dir.path().to_path_buf()), recent: None };
        let (held, release) = (std::sync::Arc::new(std::sync::Barrier::new(2)), std::sync::Arc::new(std::sync::Barrier::new(2)));
        let holder = {
            let (state, held, release) = (state.clone(), held.clone(), release.clone());
            std::thread::spawn(move || {
                let _guard = state.identity_service();
                held.wait();
                release.wait();
            })
        };
        held.wait();
        let (tx, rx) = std::sync::mpsc::channel();
        let builder = {
            let state = state.clone();
            std::thread::spawn(move || tx.send(app_state_snapshot(&state, &signer, None).identity_present).ok())
        };
        let built = rx.recv_timeout(std::time::Duration::from_secs(1));
        release.wait();
        holder.join().unwrap();
        builder.join().unwrap();
        assert_eq!(built, Ok(false), "the snapshot waited for the identity lock");
    }

    #[test]
    fn signing_waits_for_the_identity_lock_off_the_async_workers() {
        let dir = tempdir().unwrap();
        let state = std::sync::Arc::new(crate::state::AppState::new());
        state.set_project(dir.path().to_path_buf());
        let signer = UploadSigner { workspace_live: true, open_project: Some(dir.path().to_path_buf()), recent: None };
        let (held, release) = (std::sync::Arc::new(std::sync::Barrier::new(2)), std::sync::Arc::new(std::sync::Barrier::new(2)));
        let holder = {
            let (state, held, release) = (state.clone(), held.clone(), release.clone());
            std::thread::spawn(move || {
                let _guard = state.identity_service();
                held.wait();
                release.wait();
            })
        };
        held.wait();
        // One async worker: a signing step that blocked it would starve the probe.
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let probed = rt.block_on(async {
            let signing = tokio::spawn(signing_identity_and_env(state.clone(), signer));
            let (tx, rx) = std::sync::mpsc::channel();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                tx.send(()).ok();
            });
            // Waited on the blocking pool, so a starved worker cannot hang the test.
            let probed = tokio::task::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok()).await.unwrap();
            release.wait();
            signing.await.unwrap().ok();
            probed
        });
        holder.join().unwrap();
        assert!(probed, "signing held an async worker while it waited on the identity lock");
    }

    #[test]
    fn test_read_log_content_reads_log_file() {
        let dir = tempdir().unwrap();
        let log_file = dir.path().join("moss.log");
        std::fs::write(&log_file, "Hello from moss logs\nSecond line").unwrap();

        let content = read_log_content(dir.path()).unwrap();
        assert_eq!(content, "Hello from moss logs\nSecond line");
    }

    #[test]
    fn test_read_log_content_returns_error_when_no_log_file() {
        let dir = tempdir().unwrap();
        // No log file created

        let result = read_log_content(dir.path());
        assert!(result.is_err());
        assert!(
            result.unwrap_err().contains("No log file found"),
            "Error should mention missing log file"
        );
    }

    #[test]
    fn a_send_followed_by_more_than_the_budget_of_build_notes_keeps_its_lines() {
        let dir = tempdir().unwrap();
        let send = "[2026-12-04][15:53:01][1][copy][INFO] LinkedIn picture number=1 result=not-taken\n\
                    [2026-12-04][15:53:02][1][syndication][INFO] a copy handed off\n\
                    [2026-12-04][15:53:02][1][plugin][WARN] [plugin console] cover not placed\n";
        let note = "[2026-12-04][21:03:45][1][moss_build::build::markdown::hero_ink#note][WARN] a picture has no alt\n";
        let notes = note.repeat(MAX_LOG_TAIL_BYTES / note.len() + 10);
        std::fs::write(dir.path().join("moss.log"), format!("{send}{notes}")).unwrap();

        let out = read_log_content(dir.path()).unwrap();
        for line in send.lines() {
            assert!(out.contains(line), "{line} was dropped");
        }
        assert!(out.ends_with(note), "the tail stays");
        assert!(out.len() <= MAX_LOG_TAIL_BYTES + 256, "budget kept, got {}", out.len());
    }

    #[test]
    fn the_newest_send_just_inside_the_dropped_part_is_kept_with_an_older_one() {
        let dir = tempdir().unwrap();
        let send = |n: u32| format!("[2026-12-04][15:53:0{n}][1][copy][INFO] LinkedIn picture number={n} result=not-taken\n");
        let note = "[2026-12-04][21:03:45][1][moss_build::build::markdown::hero_ink#note][WARN] a picture has no alt\n";
        let (older, newest) = (send(1), send(2));
        // After the newest send, one byte short of the budget's worth: a cut at
        // `len - budget` falls on the newest send's first byte.
        let after = MAX_LOG_TAIL_BYTES - newest.len();
        let notes = note.repeat(after / note.len());
        let pad = format!("{}\n", "p".repeat(after - notes.len() - 1));
        std::fs::write(dir.path().join("moss.log"), format!("{older}{}{newest}{pad}{notes}", note.repeat(50))).unwrap();

        let out = read_log_content(dir.path()).unwrap();
        assert!(out.contains(newest.trim_end()), "the newest send was dropped");
        assert!(out.contains(older.trim_end()), "the older send was dropped");
        assert!(out.lines().next().unwrap().contains("send lines among them follow"), "the marker names where they come from");
        assert!(out.ends_with(note), "the tail stays");
        assert!(out.len() <= MAX_LOG_TAIL_BYTES + 256, "budget kept, got {}", out.len());
    }

    #[test]
    fn test_read_log_content_keeps_tail_not_head() {
        let dir = tempdir().unwrap();
        let log_file = dir.path().join("moss.log");

        // A file bigger than the tail budget with a unique head and tail so we
        // can prove which end survives. The deploy failure that prompts "Send
        // logs" is at the END, so the tail must win.
        let filler = "x".repeat(MAX_LOG_TAIL_BYTES);
        let content = format!("HEAD_DROP_ME\n{filler}\nTAIL_KEEP_ME");
        std::fs::write(&log_file, &content).unwrap();

        let out = read_log_content(dir.path()).unwrap();
        assert!(
            out.contains("TAIL_KEEP_ME"),
            "most-recent tail must be preserved"
        );
        assert!(
            !out.contains("HEAD_DROP_ME"),
            "the old head must be dropped (was head-truncated before)"
        );
        assert!(
            out.contains("truncated"),
            "head truncation must be marked so a reader knows bytes were dropped"
        );
        assert!(
            out.len() <= MAX_LOG_TAIL_BYTES + 256,
            "tail budget respected (+ small marker), got {}",
            out.len()
        );
    }

    #[test]
    fn test_build_log_payload_includes_required_fields() {
        let payload = build_log_payload("0.3.29", "macos", "some log content", None);

        assert_eq!(payload["version"], "0.3.29");
        assert_eq!(payload["os"], "macos");
        let body = payload["logs"].as_str().unwrap();
        // logs now starts with the diagnostic summary, followed by LOG TAIL.
        assert!(
            body.contains("=== DIAGNOSTIC SUMMARY"),
            "logs must include the diagnostic summary section: {body}"
        );
        assert!(
            body.contains("=== LOG TAIL ==="),
            "logs must include the log tail section marker: {body}"
        );
        // Summary precedes the tail.
        assert!(
            body.find("=== DIAGNOSTIC SUMMARY").unwrap()
                < body.find("=== LOG TAIL ===").unwrap(),
            "diagnostic summary must precede the log tail: {body}"
        );
        assert!(
            body.contains("some log content"),
            "the log text must still be present inside the section: {body}"
        );
    }

    #[test]
    fn window_state_reaches_the_diagnostic_summary() {
        // A stuck-window report must say whether the window was fullscreen.
        // `is_fullscreen` + `is_maximized` together are what tell macOS Zoom
        // (fills the visible frame, menu bar showing) apart from real
        // fullscreen — the pair that is easy to confuse.
        let state = AppStateSnapshot {
            window: Some(serde_json::json!({
                "is_fullscreen": false,
                "is_maximized": true,
                "main_state": "Interactive",
            })),
            ..Default::default()
        };
        let payload =
            build_log_payload_with_state("0.12.1", "macos", "log", None, &state);
        let body = payload["logs"].as_str().unwrap();
        let summary = &body[..body.find("=== LOG TAIL ===").unwrap()];
        let parsed: serde_json::Value = serde_json::from_str(
            summary
                .trim_start_matches("=== DIAGNOSTIC SUMMARY (json) ===")
                .trim(),
        )
        .expect("summary must stay valid JSON once the window object is in it");
        assert_eq!(parsed["app_state"]["window"]["is_maximized"], true);
        assert_eq!(parsed["app_state"]["window"]["is_fullscreen"], false);
    }

    #[test]
    fn absent_window_state_is_explicit_not_missing() {
        // A reader must be able to tell "no window" from "this build did not
        // report one" — the ambiguity that made the original ticket unreadable.
        let payload = build_log_payload("0.12.1", "linux", "log", None);
        let body = payload["logs"].as_str().unwrap();
        assert!(
            body.contains("\"window\": null"),
            "an absent snapshot must serialise as an explicit null: {body}"
        );
    }

    #[test]
    fn test_build_log_payload_handles_empty_logs() {
        let payload = build_log_payload("1.0.0", "linux", "", None);

        assert_eq!(payload["version"], "1.0.0");
        assert_eq!(payload["os"], "linux");
        let body = payload["logs"].as_str().unwrap();
        assert!(
            body.contains("=== DIAGNOSTIC SUMMARY"),
            "even an empty log has the diagnostic summary section: {body}"
        );
        assert!(
            body.contains("=== LOG TAIL ==="),
            "even an empty log carries the tail section marker: {body}"
        );
    }

    #[test]
    fn test_build_log_payload_scrubs_pii_in_log_body() {
        // Defense in depth: the whole log body is scrubbed, not just user_note.
        let logs = "user alice@example.com paid with card 4242424242424242";
        let payload = build_log_payload("0.7.3", "macos", logs, None);
        let body = payload["logs"].as_str().unwrap();
        assert!(body.contains("<email>"), "email in log body must be scrubbed: {body}");
        assert!(body.contains("<card>"), "card in log body must be scrubbed: {body}");
        assert!(!body.contains("alice@example.com"));
        assert!(!body.contains("4242424242424242"));
    }

    #[test]
    fn test_build_log_payload_includes_build_metadata() {
        let payload = build_log_payload("1.0.0", "linux", "x", None);

        // Build provenance from build.rs env vars (compiled in).
        assert!(payload.get("git_sha").is_some(), "git_sha must be present");
        assert!(
            payload.get("git_dirty").is_none(),
            "git_dirty was removed: release.yml rewrites tracked manifests before \
             `tauri build`, so it read `true` on every official build"
        );
        // `cargo test` never sets MOSS_RELEASE_BUILD (build.rs bakes "0"), so a
        // test/dev build must report false here — not merely present. This
        // guards against a remote-URL heuristic, which reads true on every
        // clone of the org repo and makes a `pnpm run dev` log look like a
        // shipped release.
        assert_eq!(
            payload["is_official_build"], false,
            "a non-release build must report is_official_build: false"
        );
        assert!(
            payload.get("build_date_unix").is_some(),
            "build_date_unix must be present"
        );

        // Locale for time correlation.
        assert!(
            payload.get("tz_offset_minutes").is_some(),
            "tz_offset_minutes must be present"
        );

        // git_sha is either a 40-char hex sha or "unknown" (graceful fallback).
        let sha = payload["git_sha"].as_str().unwrap();
        assert!(sha == "unknown" || sha.len() == 40, "git_sha shape: {}", sha);

        // Compilation profile (debug vs release) travels inside the free-form
        // log body's diagnostic summary, not as a top-level field — computed
        // the same way production code computes it, since `cargo test`'s own
        // profile depends on how the suite was invoked (plain vs --release).
        let expected_profile = if cfg!(debug_assertions) { "debug" } else { "release" };
        let body = payload["logs"].as_str().unwrap();
        assert!(
            body.contains(&format!("\"build_profile\": \"{expected_profile}\"")),
            "diagnostic summary must carry the compilation profile: {body}"
        );
    }

    #[test]
    fn test_build_log_payload_omits_user_note_when_absent() {
        let p = build_log_payload("1.0.0", "linux", "x", None);
        assert!(p.get("user_note").is_none());

        let p = build_log_payload("1.0.0", "linux", "x", Some(""));
        assert!(
            p.get("user_note").is_none(),
            "empty string treated as absent"
        );
    }

    #[test]
    fn test_build_log_payload_includes_user_note_when_present() {
        let p = build_log_payload("1.0.0", "linux", "x", Some("hit mira-vale.example issue"));
        assert_eq!(p["user_note"], "hit mira-vale.example issue");
    }

    #[test]
    fn test_build_log_payload_scrubs_user_note() {
        let p = build_log_payload(
            "1.0.0",
            "linux",
            "x",
            Some("my email is x@y.com and card 4242424242424242"),
        );
        let note = p["user_note"].as_str().unwrap();
        assert!(note.contains("<email>"));
        assert!(note.contains("<card>"));
        assert!(!note.contains("x@y.com"));
        assert!(!note.contains("4242424242424242"));
    }

    // --- tail_with_marker (pure) ---

    #[test]
    fn tail_with_marker_keeps_tail_drops_head() {
        let content = format!("HEAD_DROP{}TAIL_KEEP", "x".repeat(1000));
        let out = tail_with_marker(&content, 500);
        assert!(out.contains("TAIL_KEEP"), "tail kept: {out}");
        assert!(!out.contains("HEAD_DROP"), "head dropped");
        assert!(out.contains("truncated"), "truncation marked: {out}");
    }

    #[test]
    fn tail_with_marker_passthrough_when_under_budget() {
        assert_eq!(tail_with_marker("small log", 1000), "small log");
    }

    #[test]
    fn tail_with_marker_respects_char_boundaries() {
        // 2-byte chars; slicing at an arbitrary byte offset would panic.
        let content = "é".repeat(1000); // 2000 bytes
        let out = tail_with_marker(&content, 500);
        assert!(out.contains('é'), "kept some multibyte tail");
        assert!(out.len() <= 500 + 200, "budget + marker, got {}", out.len());
    }

    // --- format_recent_errors ---

    #[test]
    fn recent_errors_section_dedups_with_counts() {
        use crate::diagnostics::RingEntry;
        let now = std::time::SystemTime::now();
        let entries = vec![RingEntry {
            target: "img".into(),
            msg: "cache hit".into(),
            level: log::Level::Warn,
            count: 5000,
            first_ts: now,
            last_ts: now,
        }];
        let out = format_recent_errors(&entries);
        assert!(out.contains("=== RECENT ERRORS ==="));
        assert!(out.contains("[WARN] img: cache hit (5000×)"), "line shape: {out}");
        // The 100-line budget is spent once per entry, not twice: the message
        // must not be rendered a second time as a "sample".
        assert_eq!(out.matches("cache hit").count(), 1, "message printed once: {out}");
    }

    /// Over the cap, the digest must keep the warnings nearest the failure the
    /// user is reporting — not the oldest ones the session happened to start
    /// with. The ring is oldest-first, so a plain `take` kept the wrong end.
    #[test]
    fn recent_errors_over_the_cap_keeps_the_most_recent() {
        use crate::diagnostics::RingEntry;
        let now = std::time::SystemTime::now();
        let entries: Vec<RingEntry> = (0..150)
            .map(|i| RingEntry {
                target: format!("t{i}"),
                msg: format!("m{i}"),
                level: log::Level::Warn,
                count: 1,
                first_ts: now,
                last_ts: now,
            })
            .collect();
        let out = format_recent_errors(&entries);
        assert!(out.contains("t149: m149"), "newest warning must survive: {out}");
        assert!(!out.contains("t0: m0"), "oldest warning is the one dropped: {out}");
        assert!(out.contains("50 earlier"), "the drop must be declared: {out}");
    }

    // --- last_n_toasts / last_publish_result / background_job_states ---

    fn entry_ago(msg: &str, secs_ago: u64) -> crate::diagnostics::RingEntry {
        use crate::diagnostics::RingEntry;
        let ts = std::time::SystemTime::now() - std::time::Duration::from_secs(secs_ago);
        RingEntry { target: "webview".into(), msg: msg.into(), level: log::Level::Info, count: 1, first_ts: ts, last_ts: ts }
    }

    #[test]
    fn last_n_toasts_orders_most_recent_first_and_ignores_other_lines() {
        let entries = vec![
            entry_ago("[toast] shown id=a variant=info", 30),
            entry_ago("[bg-job] start kind=images", 20),
            entry_ago("[toast] shown id=b variant=error", 10),
        ];
        let out = last_n_toasts(&entries, 5);
        assert_eq!(out.len(), 2, "the bg-job line must not be picked up: {out:?}");
        assert!(out[0].starts_with("[toast] shown id=b"), "most recent first: {out:?}");
        assert!(out[1].starts_with("[toast] shown id=a"));
    }

    #[test]
    fn last_n_toasts_respects_the_limit() {
        let entries: Vec<_> = (0..10)
            .map(|i| entry_ago(&format!("[toast] shown id=t{i} variant=info"), i))
            .collect();
        assert_eq!(last_n_toasts(&entries, 3).len(), 3);
    }

    #[test]
    fn last_n_toasts_reports_count_and_recency_for_a_deduped_repeat() {
        // The ring dedups identical (id, variant) lines into one entry with a
        // running count — this must surface, not silently vanish.
        let mut repeated = entry_ago("[toast] shown id=send-logs variant=info", 1);
        repeated.count = 12;
        let out = last_n_toasts(&[repeated], 5);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("(12×"), "count must survive: {}", out[0]);
    }

    #[test]
    fn last_publish_result_ignores_in_progress_lines_and_picks_the_newest_result() {
        let entries = vec![
            entry_ago("✅ 🚀 [DEPLOY] Calling push_site (moss)...", 40),
            entry_ago("❌ 🚀 [DEPLOY] push_site failed: timeout", 30),
            entry_ago("✅ 🚀 [DEPLOY] push_site success: https://example.com", 5),
        ];
        let out = last_publish_result(&entries).expect("a result line exists");
        assert!(out.contains("push_site success"), "must pick the newest result, not the in-progress line: {out}");
        assert!(!out.contains("push_site failed"));
    }

    #[test]
    fn last_publish_result_is_none_when_nothing_was_ever_published() {
        let entries = vec![entry_ago("[toast] shown id=a variant=info", 1)];
        assert_eq!(last_publish_result(&entries), None);
    }

    #[test]
    fn background_job_states_reports_running_when_start_has_no_matching_end() {
        let entries = vec![entry_ago("[bg-job] start kind=images", 5)];
        let out = background_job_states(&entries);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["kind"], "images");
        assert_eq!(out[0]["status"], "running");
    }

    #[test]
    fn background_job_states_reports_done_when_end_is_newer_than_start() {
        let entries = vec![
            entry_ago("[bg-job] start kind=videos", 20),
            entry_ago("[bg-job] end kind=videos duration_ms=5000", 5),
        ];
        let out = background_job_states(&entries);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["kind"], "videos");
        assert_eq!(out[0]["status"], "done");
    }

    #[test]
    fn background_job_states_reports_running_again_when_a_new_start_follows_an_old_end() {
        // A second run of the same job kind within the ring's window — the
        // ring dedups the START line to one entry, so this proves the
        // comparison uses last_ts, not merely "does an end line exist".
        let entries = vec![
            entry_ago("[bg-job] end kind=images duration_ms=100", 30),
            entry_ago("[bg-job] start kind=images", 5),
        ];
        let out = background_job_states(&entries);
        assert_eq!(out[0]["status"], "running");
    }

    #[test]
    fn background_job_states_compares_the_newest_end_with_the_newest_start() {
        // The ring keeps one END line per distinct duration, so finished
        // runs leave several ends; the oldest must not decide the verdict.
        let entries = vec![
            entry_ago("[bg-job] end kind=sealing duration_ms=28000", 300),
            entry_ago("[bg-job] start kind=sealing", 60),
            entry_ago("[bg-job] end kind=sealing duration_ms=610000", 5),
        ];
        let out = background_job_states(&entries);
        assert_eq!(out[0]["status"], "done", "{out:?}");
    }

    #[test]
    fn background_job_states_is_empty_with_no_bg_job_lines() {
        let entries = vec![entry_ago("[toast] shown id=a variant=info", 1)];
        assert!(background_job_states(&entries).is_empty());
    }

    #[test]
    fn build_log_payload_prepends_diagnostic_sections_before_tail() {
        let p = build_log_payload("1.0.0", "macos", "raw log line", None);
        let body = p["logs"].as_str().unwrap();
        let diag = body.find("=== DIAGNOSTIC SUMMARY");
        let recent = body.find("=== RECENT ERRORS ===");
        let tail = body.find("=== LOG TAIL ===");
        assert!(diag.is_some() && tail.is_some());
        assert!(diag.unwrap() < tail.unwrap(), "summary precedes the tail");
        // RECENT ERRORS present only when the ring is non-empty; tail always present.
        let _ = recent; // may or may not be present depending on ring state
    }

    #[test]
    fn app_state_snapshot_appears_in_summary_and_is_path_scrubbed() {
        let snap = AppStateSnapshot {
            active_folder: Some("/Users/alice/Sites/my-blog".to_string()),
            environment: "staging".to_string(),
            identity_present: true,
            identity_context: "recent-site",
            window: None,
        };
        let p = build_log_payload_with_state("1.0.0", "macos", "raw log", None, &snap);
        let body = p["logs"].as_str().unwrap();
        // The diagnostic summary now carries the app-state block (flags/state).
        assert!(body.contains("\"app_state\""), "missing app_state block: {body}");
        assert!(body.contains("\"environment\": \"staging\""), "env shown: {body}");
        assert!(body.contains("\"identity_present\": true"), "identity flag shown: {body}");
        assert!(body.contains("\"identity_context\": \"recent-site\""), "signing context shown: {body}");
        // Folder NAME is kept (diagnostic value); the OS username is path-scrubbed.
        assert!(
            body.contains("/Users/<user>/Sites/my-blog"),
            "active_folder username must be scrubbed but folder kept: {body}"
        );
        assert!(!body.contains("/Users/alice/"), "raw username must not survive: {body}");
    }

    #[test]
    fn default_snapshot_marks_no_open_project() {
        // The back-compat wrapper => empty snapshot => `active_folder: null`,
        // the exact signal that disambiguates "no project open" from a failure.
        let p = build_log_payload("1.0.0", "macos", "x", None);
        let body = p["logs"].as_str().unwrap();
        assert!(
            body.contains("\"active_folder\": null"),
            "default snapshot should show a null active_folder: {body}"
        );
    }

    #[test]
    fn format_recent_errors_excludes_info_keeps_warn() {
        // Lock the warn-filter: Info must be EXCLUDED; Warn must be INCLUDED.
        use crate::diagnostics::RingEntry;
        let now = std::time::SystemTime::now();
        let entries = vec![
            RingEntry {
                target: "mod".into(),
                msg: "warn sample text".into(),
                level: log::Level::Warn,
                count: 1,
                first_ts: now,
                last_ts: now,
            },
            RingEntry {
                target: "mod".into(),
                msg: "info sample text".into(),
                level: log::Level::Info,
                count: 1,
                first_ts: now,
                last_ts: now,
            },
        ];
        let out = format_recent_errors(&entries);
        assert!(
            out.contains("warn sample text"),
            "Warn-level entry must be included in recent errors: {out}"
        );
        assert!(
            !out.contains("info sample text"),
            "Info-level entry must NOT be included in recent errors: {out}"
        );
    }

    // --- prune_old_rotated_logs ---

    #[test]
    fn test_prune_returns_ok_for_missing_dir() {
        let dir = tempdir().unwrap();
        let nonexistent = dir.path().join("nope");
        assert!(prune_old_rotated_logs(&nonexistent).is_ok());
    }

    #[test]
    fn test_prune_skips_active_log() {
        let dir = tempdir().unwrap();
        // Active log is named moss.log (no underscore-prefixed suffix).
        let active = dir.path().join("moss.log");
        std::fs::write(&active, vec![0u8; 100]).unwrap();

        prune_old_rotated_logs(dir.path()).unwrap();
        assert!(active.exists(), "Active moss.log must never be pruned");
    }

    #[test]
    fn test_prune_keeps_under_budget() {
        let dir = tempdir().unwrap();
        // Two small rotated logs, total well under 50 MB.
        let r1 = dir.path().join("moss_2025-01-01.log");
        let r2 = dir.path().join("moss_2025-01-02.log");
        std::fs::write(&r1, vec![0u8; 1024]).unwrap();
        std::fs::write(&r2, vec![0u8; 1024]).unwrap();

        prune_old_rotated_logs(dir.path()).unwrap();

        assert!(r1.exists());
        assert!(r2.exists());
    }

    // --- Tests for rotated log inclusion in read_log_content ---

    use filetime::{FileTime, set_file_mtime};

    /// Helper: set a file's mtime to `secs_ago` seconds in the past.
    fn set_mtime_secs_ago(path: &std::path::Path, secs_ago: u64) {
        let past = std::time::SystemTime::now()
            - std::time::Duration::from_secs(secs_ago);
        let unix_secs = past
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        set_file_mtime(path, FileTime::from_unix_time(unix_secs, 0)).unwrap();
    }

    #[test]
    fn test_read_log_content_includes_recent_rotated() {
        let dir = tempdir().unwrap();

        // Setup: moss.log with active content
        let log_file = dir.path().join("moss.log");
        std::fs::write(&log_file, "active content").unwrap();

        // Setup: moss_recent.log with rotated content (1 hour old mtime)
        let rotated_file = dir.path().join("moss_recent.log");
        std::fs::write(&rotated_file, "rotated content").unwrap();
        set_mtime_secs_ago(&rotated_file, 3600); // 1 hour ago

        // Action
        let content = read_log_content(dir.path()).unwrap();

        // Assert: result contains rotated content, separator, and active content
        assert!(
            content.contains("rotated content"),
            "Should include rotated log content"
        );
        assert!(
            content.contains("active content"),
            "Should include active log content"
        );
        assert!(
            content.contains("--- previous session log ---"),
            "Should include separator between rotated and active content"
        );

        // Assert: rotated content comes before active content
        let rotated_pos = content.find("rotated content").unwrap();
        let active_pos = content.find("active content").unwrap();
        assert!(
            rotated_pos < active_pos,
            "Rotated content should come before active content"
        );
    }

    #[test]
    fn test_read_log_content_excludes_rotated_older_than_retention() {
        let dir = tempdir().unwrap();

        // Setup: moss.log with active content
        let log_file = dir.path().join("moss.log");
        std::fs::write(&log_file, "active content").unwrap();

        // Setup: moss_old.log with content older than MAX_ROTATED_AGE_SECS (7 days).
        let old_file = dir.path().join("moss_old.log");
        std::fs::write(&old_file, "old content").unwrap();
        set_mtime_secs_ago(&old_file, MAX_ROTATED_AGE_SECS + 3600); // 7 days + 1h ago

        // Action
        let content = read_log_content(dir.path()).unwrap();

        // Assert: result contains only active content, NOT old content
        assert_eq!(content, "active content");
        assert!(
            !content.contains("old content"),
            "Should not include old rotated log content"
        );
    }

    /// The live log stream can BE a timestamped file: when the log is renamed
    /// out from under the writer, its fd follows the inode, so `moss.log` is a
    /// different, empty file. "Send logs" must not hardcode `moss.log`.
    #[test]
    fn test_read_log_content_uses_timestamped_log_when_moss_log_missing() {
        let dir = tempdir().unwrap();
        // No moss.log at all — the only log is the one the process holds open.
        let live = dir.path().join("moss_2026-01-01_00-00-00.log");
        std::fs::write(&live, "LIVE_STREAM_CONTENT").unwrap();

        let content = read_log_content(dir.path()).expect("live log must be found");
        assert!(
            content.contains("LIVE_STREAM_CONTENT"),
            "must read the actually-active timestamped log, got {content:?}"
        );
    }

    #[test]
    fn test_read_log_content_uses_timestamped_log_when_moss_log_is_empty_stub() {
        let dir = tempdir().unwrap();
        // A fresh 0-byte moss.log stub alongside the
        // timestamped file that actually holds the session.
        std::fs::write(dir.path().join("moss.log"), "").unwrap();
        let live = dir.path().join("moss_2026-01-01_00-00-00.log");
        std::fs::write(&live, "LIVE_STREAM_CONTENT").unwrap();

        let content = read_log_content(dir.path()).expect("live log must be found");
        assert!(
            content.contains("LIVE_STREAM_CONTENT"),
            "empty moss.log must not mask the real log, got {content:?}"
        );
        assert!(
            !content.contains("--- previous session log ---"),
            "no separator when there is no active-log content to separate from"
        );
    }

    #[test]
    fn test_read_log_content_includes_recent_rotated_within_retention() {
        // 7-day retention: rotated logs up to a week old must
        // be included in Send Logs bundles.
        let dir = tempdir().unwrap();
        let log_file = dir.path().join("moss.log");
        std::fs::write(&log_file, "active").unwrap();

        let recent_file = dir.path().join("moss_2day.log");
        std::fs::write(&recent_file, "from 2 days ago").unwrap();
        set_mtime_secs_ago(&recent_file, 2 * 24 * 3600); // 2 days ago, within 7-day window

        let content = read_log_content(dir.path()).unwrap();
        assert!(content.contains("from 2 days ago"));
        assert!(content.contains("active"));
    }

    #[test]
    fn test_read_log_content_combined_tail_drops_oldest_first() {
        let dir = tempdir().unwrap();

        // Active log: 1 MB (the current session — most recent, must survive).
        let log_file = dir.path().join("moss.log");
        let active_content = "A".repeat(1024 * 1024);
        std::fs::write(&log_file, &active_content).unwrap();

        // Rotated log: 1 MB (1 hour old, older context). Combined ≈ 2 MB,
        // well over the ~0.75 MB tail budget, so the OLDER rotated content
        // (which sits before the active content) must be dropped first.
        let rotated_file = dir.path().join("moss_recent.log");
        let rotated_content = "B".repeat(1024 * 1024);
        std::fs::write(&rotated_file, &rotated_content).unwrap();
        set_mtime_secs_ago(&rotated_file, 3600);

        let content = read_log_content(dir.path()).unwrap();

        assert!(
            content.len() <= MAX_LOG_TAIL_BYTES + 256,
            "combined content should fit the tail budget, got {}",
            content.len()
        );
        // The tail (most-recent = active "A"s) survives.
        assert!(
            content.contains('A'),
            "most-recent active content must survive in the tail"
        );
        // The oldest content (rotated "B"s, which precede active) is dropped.
        assert!(
            !content.contains('B'),
            "older rotated content should be dropped first when over budget"
        );
    }

    /// Part order must follow real mtime, not the
    /// filename convention. In the very failure mode the two-file read exists
    /// for (writer's fd follows the inode across a rename) the TIMESTAMPED file
    /// is the NEWEST — so ordering rotated-first would put the LIVE log at the
    /// head and tail-truncation would drop it first.
    #[test]
    fn test_read_log_content_orders_parts_by_mtime_not_filename() {
        let dir = tempdir().unwrap();

        // moss.log is the OLD one here (a stale pre-rotation file), 1 MB.
        let stale = dir.path().join("moss.log");
        std::fs::write(&stale, format!("OLD_DROP_ME{}", "O".repeat(1024 * 1024))).unwrap();
        set_mtime_secs_ago(&stale, 3600);

        // The timestamped file is the LIVE stream — newest — also 1 MB.
        let live = dir.path().join("moss_2026-01-01_00-00-00.log");
        std::fs::write(&live, format!("{}LIVE_KEEP_ME", "L".repeat(1024 * 1024))).unwrap();
        set_mtime_secs_ago(&live, 10);

        let out = read_log_content(dir.path()).unwrap();
        assert!(
            out.contains("LIVE_KEEP_ME"),
            "the NEWEST (live) log must sit last and survive tail-truncation"
        );
        assert!(
            !out.contains("OLD_DROP_ME"),
            "the OLDEST content must be the part truncation drops"
        );
    }

    #[test]
    fn test_read_log_content_puts_newest_part_last_when_under_budget() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("moss.log"), "OLDER_PART").unwrap();
        set_mtime_secs_ago(&dir.path().join("moss.log"), 3600);
        let live = dir.path().join("moss_2026-01-01_00-00-00.log");
        std::fs::write(&live, "NEWER_PART").unwrap();
        set_mtime_secs_ago(&live, 10);

        let out = read_log_content(dir.path()).unwrap();
        assert!(
            out.find("OLDER_PART").unwrap() < out.find("NEWER_PART").unwrap(),
            "oldest first, as the doc comment promises: {out:?}"
        );
    }

    /// A diagnostics tool must never disguise an IO failure as "nothing to
    /// send". Before this fix `read_to_string(..).unwrap_or_default()` swallowed
    /// every error and reported the misleading "No log file found with content".
    #[test]
    fn test_read_log_content_surfaces_io_error_instead_of_not_found() {
        let dir = tempdir().unwrap();
        // A directory where moss.log should be: read_to_string fails with
        // EISDIR — a real, deterministic, non-NotFound IO error.
        std::fs::create_dir(dir.path().join("moss.log")).unwrap();

        let err = read_log_content(dir.path()).expect_err("unreadable log must be an error");
        assert!(
            err.contains("Failed to read log file"),
            "IO failure must surface, not be reported as missing: {err}"
        );
        assert!(
            !err.contains("No log file found"),
            "must not misreport an unreadable log as absent: {err}"
        );
    }

    // --- network-failure message mapping (Send Logs offline UX) ---

    #[test]
    fn net_failure_key_is_total_and_localized_for_every_class() {
        use crate::infra::app_config::AppLanguage;
        use crate::infra::app_strings::app_t;
        use crate::updater::NetworkFailureClass as C;

        let classes = [
            C::Offline,
            C::Dns,
            C::Timeout,
            C::ConnectionRefused,
            C::Tls,
            C::HttpBlocked,
            C::CaptivePortal,
            C::Unknown,
        ];
        for class in classes {
            let key = net_failure_string_key(class);
            for lang in AppLanguage::ALL {
                let msg = app_t(lang, key);
                // A missing string returns the key verbatim (app_t convention),
                // so this guards that every class maps to a real localized string.
                assert_ne!(
                    msg, key,
                    "class {class:?} lang {lang:?}: '{key}' has no localized string"
                );
                assert!(!msg.is_empty(), "class {class:?} lang {lang:?}: empty message");
                // The user must never see the raw opaque reqwest wording.
                assert!(
                    !msg.contains("error sending request"),
                    "class {class:?} lang {lang:?}: leaked raw reqwest string: {msg}"
                );
            }
        }
    }

    #[test]
    fn net_failure_key_distinguishes_causes() {
        use crate::updater::NetworkFailureClass as C;
        // A DNS failure reads as "offline" to the user — same message.
        assert_eq!(
            net_failure_string_key(C::Dns),
            net_failure_string_key(C::Offline)
        );
        // Distinct causes get distinct messages.
        assert_ne!(
            net_failure_string_key(C::Timeout),
            net_failure_string_key(C::Offline)
        );
        assert_ne!(
            net_failure_string_key(C::ConnectionRefused),
            net_failure_string_key(C::Tls)
        );
    }

    #[test]
    fn offline_message_points_at_the_connection_in_english() {
        use crate::infra::app_config::AppLanguage;
        use crate::infra::app_strings::app_t;
        use crate::updater::NetworkFailureClass as C;
        let msg = app_t(AppLanguage::En, net_failure_string_key(C::Offline)).to_lowercase();
        assert!(
            msg.contains("offline") || msg.contains("connection") || msg.contains("internet"),
            "offline message should point at the connection: {msg}"
        );
    }

    #[test]
    fn send_logs_error_message_keeps_prefix_for_non_network_errors() {
        // Identity / parse / status-bearing errors are NOT reachability problems —
        // they keep the existing "Failed to send logs:" wording, unchanged.
        use crate::domain::seta::client::SetaError;
        let msg = send_logs_error_message(&SetaError::Identity("boom".to_string()));
        assert!(msg.starts_with("Failed to send logs:"), "got: {msg}");
        assert!(msg.contains("boom"), "underlying detail should survive: {msg}");
    }
}
