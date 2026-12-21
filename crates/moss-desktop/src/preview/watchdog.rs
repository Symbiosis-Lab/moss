//! Notices when the preview's web content stops answering, and logs what it
//! was doing, once per stall.
//!
//! A WebKit content process stuck in a loop cannot log, and the shell page
//! that would report it runs in that same process, so the watch runs here:
//! the preview evaluates a no-op script every cadence tick, and a probe left
//! unanswered for [`STALL_AFTER`] produces one WARN line. It names the pages
//! requested just before (a page that hangs while loading never reports
//! itself to the shell), the content process's CPU and memory, and the busiest
//! path through its main thread from a `sample` capture saved beside the log.
//! One INFO line follows when it answers again; nothing is logged otherwise.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STALL_AFTER: Duration = Duration::from_secs(6);
const RECENT_NAVIGATIONS: usize = 6;
const KEPT_CAPTURES: usize = 5;
const CAPTURE_PREFIX: &str = "preview-stall-";

static NAVIGATIONS: Mutex<VecDeque<(Instant, String)>> = Mutex::new(VecDeque::new());

/// Remember a URL the preview webview is about to load, in any frame.
pub fn note_navigation(url: &str) {
    let mut recent = NAVIGATIONS.lock().unwrap_or_else(|e| e.into_inner());
    if recent.len() == RECENT_NAVIGATIONS {
        recent.pop_front();
    }
    recent.push_back((Instant::now(), url.to_string()));
}

fn recent_navigations(now: Instant) -> String {
    let recent = NAVIGATIONS.lock().unwrap_or_else(|e| e.into_inner());
    if recent.is_empty() {
        return "none".to_string();
    }
    recent
        .iter()
        .rev()
        .map(|(at, url)| format!("{url} ({}s ago)", now.saturating_duration_since(*at).as_secs()))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Quiet,
    Stalled { silent_for: Duration, main_thread_ran: bool },
    Recovered { after: Duration },
}

/// Probes answer in order, so the oldest unanswered one dates the silence.
#[derive(Default)]
struct StallWatch {
    oldest_unanswered: Option<(u64, Instant)>,
    newest_sent: Option<(u64, Instant)>,
    stalled_since: Option<Instant>,
}

impl StallWatch {
    fn sent(&mut self, seq: u64, at: Instant) {
        self.oldest_unanswered.get_or_insert((seq, at));
        self.newest_sent = Some((seq, at));
    }

    /// `answered`/`dispatched`: the highest probe that reached each stage.
    fn observe(&mut self, now: Instant, answered: u64, dispatched: u64) -> Verdict {
        let Some((oldest, sent_at)) = self.oldest_unanswered else {
            return Verdict::Quiet;
        };
        if answered >= oldest {
            self.oldest_unanswered = self.newest_sent.filter(|&(newest, _)| newest > answered);
            return match self.stalled_since.take() {
                Some(since) => Verdict::Recovered { after: now.saturating_duration_since(since) },
                None => Verdict::Quiet,
            };
        }
        let silent_for = now.saturating_duration_since(sent_at);
        if self.stalled_since.is_none() && silent_for >= STALL_AFTER {
            self.stalled_since = Some(sent_at);
            return Verdict::Stalled { silent_for, main_thread_ran: dispatched >= oldest };
        }
        Verdict::Quiet
    }
}

/// Start the watch. Called once from setup; a no-op loop where
/// `platform::probe_webview_liveness` is unsupported.
pub fn spawn(app: tauri::AppHandle) {
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        let probe = Arc::new(crate::platform::LivenessProbe::default());
        let mut watch = StallWatch::default();
        let mut seq = 0u64;
        loop {
            let cadence = app
                .try_state::<crate::system::cadence::CadenceState>()
                .map(|s| s.current())
                .unwrap_or(moss_build::ops::watch::cadence::Cadence::Live);
            tokio::time::sleep(cadence.interval()).await;
            let now = Instant::now();
            match watch.observe(now, probe.answered.load(Ordering::Relaxed), probe.dispatched.load(Ordering::Relaxed)) {
                Verdict::Quiet => {}
                Verdict::Recovered { after } => log::info!(
                    target: "moss::preview::watchdog",
                    "preview answering again after {}s", after.as_secs()
                ),
                Verdict::Stalled { silent_for, main_thread_ran } => {
                    let pid = probe.content_pid.load(Ordering::Relaxed);
                    let log_dir = app.path().app_log_dir().ok();
                    tauri::async_runtime::spawn_blocking(move || {
                        report_stall(silent_for, main_thread_ran, pid, log_dir.as_deref(), now)
                    });
                }
            }
            seq += 1;
            if crate::platform::probe_webview_liveness(&app, crate::system::window_controller::PREVIEW_LABEL, probe.clone(), seq) {
                watch.sent(seq, now);
            } else {
                // No preview to watch (no folder open); a later one starts clean.
                watch = StallWatch::default();
            }
        }
    });
}

fn report_stall(silent_for: Duration, main_thread_ran: bool, pid: i32, log_dir: Option<&Path>, now: Instant) {
    let recent = recent_navigations(now);
    if !main_thread_ran {
        log::warn!(
            target: "moss::preview::watchdog",
            "preview unanswered for {}s, but the probe never ran on the app's main thread: the app is busy, not the page. recent pages: {recent}",
            silent_for.as_secs()
        );
        return;
    }
    let usage = (pid > 0).then(|| process_usage(pid)).flatten().unwrap_or_else(|| "usage unknown".to_string());
    let capture = (pid > 0).then(|| log_dir.and_then(|dir| capture_stacks(pid, dir))).flatten();
    let (hot, file) = match &capture {
        Some((path, text)) => (hot_path(text).join(" > "), path.display().to_string()),
        None => (String::new(), "none".to_string()),
    };
    log::warn!(
        target: "moss::preview::watchdog",
        "preview unanswered for {}s: content process pid={pid} {usage}; recent pages: {recent}; main-thread hot path: {}; stacks: {file}",
        silent_for.as_secs(),
        if hot.is_empty() { "unknown" } else { &hot },
    );
}

fn process_usage(pid: i32) -> Option<String> {
    let out = std::process::Command::new("/bin/ps").args(["-o", "%cpu=,rss=", "-p", &pid.to_string()]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut fields = text.split_whitespace();
    let cpu = fields.next()?;
    let rss_kb: u64 = fields.next()?.parse().ok()?;
    Some(format!("cpu={cpu}% rss={}MB", rss_kb / 1024))
}

fn capture_stacks(pid: i32, log_dir: &Path) -> Option<(PathBuf, String)> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let path = log_dir.join(format!("{CAPTURE_PREFIX}{stamp}.txt"));
    let status = std::process::Command::new("/usr/bin/sample")
        .args([&pid.to_string(), "2", "-file"])
        .arg(&path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    prune_captures(log_dir);
    if !status.success() {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    Some((path, text))
}

fn prune_captures(log_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(log_dir) else { return };
    let mut captures: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(CAPTURE_PREFIX)))
        .collect();
    // Same-width epoch stamps, so name order is age order.
    captures.sort();
    let excess = captures.len().saturating_sub(KEPT_CAPTURES);
    for old in &captures[..excess] {
        let _ = std::fs::remove_file(old);
    }
}

/// The frames on at least half of the main thread's samples, outermost first,
/// from the first named (`::`) frame and at most the twelve deepest: one line
/// that says what the thread was stuck doing.
fn hot_path(sample: &str) -> Vec<String> {
    let mut total = 0u64;
    let mut path: Vec<String> = Vec::new();
    let graph = sample.lines().skip_while(|l| !l.starts_with("Call graph:")).skip(1);
    for line in graph {
        let Some((count, frame)) = parse_frame(line) else {
            if total > 0 {
                break;
            }
            continue;
        };
        if frame.starts_with("Thread_") {
            if total > 0 {
                break;
            }
            if frame.contains("com.apple.main-thread") {
                total = count;
            }
            continue;
        }
        if total == 0 || count * 2 < total {
            continue;
        }
        let name = frame_name(frame);
        if (!path.is_empty() || name.contains("::")) && path.last() != Some(&name) {
            path.push(name);
        }
    }
    let skip = path.len().saturating_sub(12);
    path.split_off(skip)
}

/// `"    + ! : 1420 WebCore::Page::updateRendering()  (in WebCore) + 1884  [0x1]"`
/// → `(1420, "WebCore::Page::updateRendering()  (in WebCore) …")`.
fn parse_frame(line: &str) -> Option<(u64, &str)> {
    let rest = line.trim_start_matches(|c: char| c == ' ' || "+!:|".contains(c));
    let (count, frame) = rest.split_at_checked(rest.find(|c: char| !c.is_ascii_digit())?)?;
    Some((count.parse().ok()?, frame.trim_start()))
}

fn frame_name(frame: &str) -> String {
    let symbol = frame.split("  (in ").next().unwrap_or(frame);
    let name = match symbol.split_once('(') {
        Some((head, _)) if !head.is_empty() => head,
        _ => symbol,
    };
    name.chars().take(80).collect()
}

#[cfg(test)]
#[path = "watchdog_tests.rs"]
mod tests;
