//! Start-progress estimation over the OnionPress launcher's own log.
//!
//! `onionpress start` is the slowest thing moss ever waits for, and the only
//! window into it is the log the launcher appends to. This module turns a
//! tail of that log into an honest 0..1 fraction plus a [`StartStep`] naming
//! what the wait currently IS — anchored to the launcher's real milestone
//! lines (sample logs in `fixtures/`), weighted by estimated phase
//! durations, and monotonic on an append-only log.
//!
//! Pure text → data; the file I/O (which log, scoped to which run) stays in
//! `stack_install.rs` ([`tail_estimate`](super::tail_estimate)).

use crate::system::detached_registry::DetachedStepDetail;

/// Tor's live bootstrap percentage as the launcher logs it (`Tor bootstrap: 45%`),
/// or `None` before the first such line. The LAST one wins — the launcher logs
/// a line each time the number moves (OnionPress commit 2c166899; pinned by
/// their `TestLauncherEmitsTorBootstrapProgress`). The percentage is Tor's own
/// and can stall or regress; callers must never synthesize forward motion.
pub fn parse_bootstrap_pct(log: &str) -> Option<u8> {
    log.lines()
        .filter_map(|l| l.to_lowercase().split_once("tor bootstrap:").map(|(_, r)| r.to_string()))
        .filter_map(|rest| {
            let digits: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u8>().ok()
        })
        .next_back()
        .map(|p| p.min(100))
}

/// What `onionpress start` is doing right now, read from its own log. Carried
/// onto the detached-task feed (see [`step_detail`]) so the UI can SAY it —
/// the step key and its numbers travel, the words are the frontend's (i18n).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartStep {
    /// Nothing recognized yet, or the Colima VM is still booting.
    Preparing,
    /// docker compose is pulling images. Bytes are summed over the layers
    /// whose sizes the log has revealed (`<id> Downloading [..] cur/total`);
    /// `0/0` until the first such line.
    Pulling { done_bytes: u64, total_bytes: u64 },
    StartingContainers,
    StartingTor,
    /// The launcher's `wait_for_services` poll. WordPress answers in seconds;
    /// Tor's bootstrap is the long tail, reported here once the launcher
    /// emits `Tor bootstrap: N%` lines.
    Waiting { bootstrap_pct: Option<u8> },
    Ready,
}

/// A phase estimate over a start-log tail: the running-max fraction plus the
/// step the log currently sits in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartEstimate {
    pub frac: f32,
    pub step: StartStep,
}

/// Internal phase tag — [`StartStep`] minus its payloads, for the parse loop.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Preparing,
    Pulling,
    Containers,
    Tor,
    Waiting,
    Ready,
}

/// Phase-boundary fractions, weighted by a slow-network first run
/// (the worst realistic case): Colima boot ~60s, docker pulls
/// 3m46s, container create/start ~10s, Tor-container setup ~15s, and the
/// ready-wait hard-capped at 120s by the launcher's `wait_for_services`.
/// Honest proportions, not equal steps — the old equal-step markers hit 99%
/// on the line that BEGINS the longest wait. A warm start skips whole phases
/// (no pull, ~29s total); floors are anchors, not a sequence, so a skipped
/// phase simply never holds the bar.
const PREPARE_END: f32 = 0.14;
const PULL_END: f32 = 0.66;
const CONTAINERS_END: f32 = 0.69;
const TOR_END: f32 = 0.72;
/// The wait phase saturates just short of done: only a completion line — the
/// launcher announcing success, or its own 120s give-up — reaches 1.0.
const WAIT_CAP: f32 = 0.99;

/// Milestone anchors: full launcher phrases (lowercased), each pinning a phase
/// and a floor. Anchored phrases, never bare words — the old substring markers
/// counted "tor" inside "directory" and "ready" inside "Waiting for services
/// to be ready (polling with curl)...", which is exactly the line that STARTS
/// the longest phase. Phrases come from the launcher's ~/.onionpress/onionpress.log; the
/// give-up WARNING and the idempotent-start line both end the run (the
/// launcher exits right after), so both anchor Ready.
const MILESTONES: &[(&str, Phase, f32)] = &[
    ("starting bundled colima", Phase::Preparing, 0.02),
    ("container runtime initialization required", Phase::Preparing, 0.02),
    ("detected container runtime", Phase::Preparing, 0.12),
    ("container runtime initialized successfully", Phase::Preparing, 0.12),
    ("starting onionpress containers", Phase::Pulling, PREPARE_END),
    ("pulling pre-built images", Phase::Pulling, PREPARE_END),
    ("wordpress, db, and tor client containers starting", Phase::Containers, PULL_END),
    ("wordpress is installed", Phase::Containers, 0.68),
    ("starting tor containers", Phase::Tor, CONTAINERS_END),
    ("clearnet logging rules installed", Phase::Tor, 0.71),
    ("waiting for services to be ready", Phase::Waiting, TOR_END),
    ("wordpress is responding on localhost", Phase::Waiting, 0.73),
    ("waiting for tor to bootstrap", Phase::Waiting, 0.74),
    ("onion service ready:", Phase::Ready, 1.0),
    ("all services are ready", Phase::Ready, 1.0),
    ("onionpress is running!", Phase::Ready, 1.0),
    ("services not fully ready after", Phase::Ready, 1.0),
    ("receiver already answering", Phase::Ready, 1.0),
];

/// The highest-floored milestone a (lowercased) line matches. Highest rather
/// than first: the launcher has been seen garbling two milestones onto one
/// line (`Detected container runtime: [..] Starting bundled Colima...`), and
/// the later of the two is where the run actually is.
fn milestone(lower: &str) -> Option<(Phase, f32)> {
    let mut hit: Option<(Phase, f32)> = None;
    for (needle, phase, floor) in MILESTONES {
        if lower.contains(needle) && hit.map_or(true, |(_, f)| *floor > f) {
            hit = Some((*phase, *floor));
        }
    }
    if hit.is_none()
        && lower.starts_with("container ")
        && ["creating", "created", "starting", "started"].iter().any(|s| lower.ends_with(s))
    {
        // docker compose's own ` Container onionpress-db  Creating` lines —
        // matched by shape (they end in the state) so "Container runtime
        // initialization required" can't anchor the containers phase.
        hit = Some((Phase::Containers, PULL_END));
    }
    hit
}

/// `1.378kb` / `305kb` / `30.14mb` / `2.6gb` / `912b` → bytes (lowercased
/// input; docker compose uses decimal units).
fn parse_docker_bytes(s: &str) -> Option<u64> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = s.split_at(split);
    let n: f64 = num.parse().ok()?;
    let mult: f64 = match unit {
        "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        _ => return None,
    };
    (n >= 0.0).then(|| (n * mult) as u64)
}

/// Fold one (lowercased) docker-compose layer line into the per-layer byte
/// map. `Downloading` lines carry `cur/total`; a layer that has moved past
/// downloading (`Extracting`, `Verifying Checksum`, `Download complete`,
/// `Pull complete`) has all its bytes in. Layers whose size the log never
/// revealed (cache hits, `Already exists`) simply don't count.
fn track_layer(lower: &str, layers: &mut std::collections::HashMap<String, (u64, u64)>) {
    let mut words = lower.split_whitespace();
    let (Some(id), Some(verb)) = (words.next(), words.next()) else { return };
    // Layer ids are 12-hex-digit digests; the shape check keeps ordinary
    // sentences (whose first word could be anything) out of the map.
    if id.len() != 12 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return;
    }
    match verb {
        "downloading" => {
            let Some(pair) = lower.split_whitespace().rfind(|w| w.contains('/')) else { return };
            let Some((cur, total)) = pair.split_once('/') else { return };
            if let (Some(c), Some(t)) = (parse_docker_bytes(cur), parse_docker_bytes(total)) {
                if t > 0 {
                    layers.insert(id.to_string(), (c.min(t), t));
                }
            }
        }
        "extracting" | "verifying" | "download" | "pull" => {
            if let Some(entry) = layers.get_mut(id) {
                entry.0 = entry.1;
            }
        }
        _ => {}
    }
}

/// Sum (done, total) over the layers with known sizes.
fn layer_totals(layers: &std::collections::HashMap<String, (u64, u64)>) -> (u64, u64) {
    layers.values().fold((0, 0), |(d, t), (ld, lt)| (d + ld, t + lt))
}

/// Estimate start progress over a tail of the launcher's log, anchored to its
/// own milestone lines. Guarantees:
///
/// - **Monotonic on an append-only log.** The fraction is the running max of
///   the per-line instantaneous estimate, so a raw signal that regresses (a
///   newly discovered layer inflating the pull total; Tor's bootstrap
///   percentage genuinely going backwards) can never drag the bar back.
/// - **Robust to unknown lines.** Anything unrecognized — colima's curl
///   noise, compose errors, retries — leaves the estimate exactly where the
///   last recognized milestone put it.
/// - Best-effort either way; the child's exit status is the real source of
///   truth for completion.
pub fn estimate_start(log: &str) -> StartEstimate {
    let mut layers: std::collections::HashMap<String, (u64, u64)> = Default::default();
    let mut bootstrap: Option<u8> = None;
    let mut phase = Phase::Preparing;
    let mut floor = 0.0f32;
    let mut max_frac = 0.0f32;

    for raw in log.lines() {
        let lower = raw.trim().to_lowercase();
        if let Some((p, f)) = milestone(&lower) {
            if f > floor {
                floor = f;
                phase = p;
            }
        } else if phase == Phase::Pulling {
            track_layer(&lower, &mut layers);
        }
        if let Some(pct) = parse_bootstrap_pct(&lower) {
            bootstrap = Some(pct);
        }

        let within = match phase {
            Phase::Pulling => {
                let (done, total) = layer_totals(&layers);
                if total > 0 {
                    (done as f32 / total as f32) * (PULL_END - PREPARE_END)
                } else {
                    0.0
                }
            }
            Phase::Waiting => bootstrap
                .map(|p| (f32::from(p) / 100.0) * (WAIT_CAP - floor))
                .unwrap_or(0.0),
            _ => 0.0,
        };
        let cap = match phase {
            Phase::Preparing => PREPARE_END,
            Phase::Pulling => PULL_END,
            Phase::Containers => CONTAINERS_END,
            Phase::Tor => TOR_END,
            Phase::Waiting => WAIT_CAP,
            Phase::Ready => 1.0,
        };
        max_frac = max_frac.max((floor + within).min(cap));
    }

    let step = match phase {
        Phase::Preparing => StartStep::Preparing,
        Phase::Pulling => {
            let (done_bytes, total_bytes) = layer_totals(&layers);
            StartStep::Pulling { done_bytes, total_bytes }
        }
        Phase::Containers => StartStep::StartingContainers,
        Phase::Tor => StartStep::StartingTor,
        Phase::Waiting => StartStep::Waiting { bootstrap_pct: bootstrap },
        Phase::Ready => StartStep::Ready,
    };
    StartEstimate { frac: max_frac, step }
}

/// The float-only view of [`estimate_start`].
pub fn estimate_start_progress(log: &str) -> f32 {
    estimate_start(log).frac
}

/// Project a [`StartStep`] into the wire detail the detached-task feed
/// carries. The step keys are a frontend contract — `describeStackStep` in
/// `apps/desktop/app/settings/sections/stack-download.ts` turns them into words.
pub fn step_detail(step: &StartStep) -> DetachedStepDetail {
    match step {
        StartStep::Preparing => DetachedStepDetail::bare("preparing"),
        StartStep::Pulling { done_bytes, total_bytes } => DetachedStepDetail {
            bytes_done: Some(*done_bytes as f64),
            bytes_total: Some(*total_bytes as f64),
            ..DetachedStepDetail::bare("pulling")
        },
        StartStep::StartingContainers => DetachedStepDetail::bare("containers"),
        StartStep::StartingTor => DetachedStepDetail::bare("tor"),
        StartStep::Waiting { bootstrap_pct } => DetachedStepDetail {
            pct: *bootstrap_pct,
            ..DetachedStepDetail::bare("waiting")
        },
        StartStep::Ready => DetachedStepDetail::bare("ready"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The fixtures are sample slices of ~/.onionpress/onionpress.log (pull
    // failures, retries, the 120s give-up — messy, not a transcript of the
    // happy path). The parser is anchored to these exact lines; if the
    // launcher's wording changes, update them to match.

    /// `onionpress quit` → Colima boot → start → pull (byte progress, then a
    /// TLS-timeout failure and the local-build fallback).
    const LOG_COLIMA_AND_PULL: &str = include_str!("fixtures/start-colima-and-pull.log");
    /// Concurrent docker layers mid-download (`<id> Downloading [..] cur/total`).
    const LOG_PULL_LAYERS: &str = include_str!("fixtures/pull-layers.log");
    /// Layers finishing: `Verifying Checksum` / `Download complete` / `Pull complete`.
    const LOG_PULL_COMPLETES: &str = include_str!("fixtures/pull-completes.log");
    /// A complete run, start to `OnionPress is running!`.
    const LOG_SUCCESS_TAIL: &str = include_str!("fixtures/start-success-tail.log");
    /// A run that hits the launcher's 120s cap: `WARNING: Services not fully
    /// ready after 120s (wp=true, onion=false)`, then exits.
    const LOG_GIVEUP_TAIL: &str = include_str!("fixtures/start-giveup-tail.log");

    #[test]
    fn start_progress_follows_the_launchers_own_milestones() {
        // Each milestone, in log order, must land the bar strictly further
        // along — and only the completion line reaches 1.0.
        let milestones = [
            "[2026-01-05 09:12:07] Starting bundled Colima...",
            "[2026-01-05 09:12:30] Detected container runtime: colima-bundled",
            "[2026-01-05 09:12:30] Starting OnionPress containers...",
            "[2026-01-05 09:38:20] WordPress, DB, and Tor client containers starting",
            "[2026-01-05 09:38:22] Starting Tor containers...",
            "[2026-01-05 09:38:40] Waiting for services to be ready (polling with curl)...",
            "[2026-01-05 09:38:42] OnionPress is running!",
        ];
        let mut log = String::new();
        let mut last = -1.0f32;
        for line in milestones {
            log.push_str(line);
            log.push('\n');
            let est = estimate_start_progress(&log);
            assert!(est > last, "{line:?} must advance the estimate ({est} <= {last})");
            assert!(
                est >= 1.0 || est < 0.995,
                "only a completion line may saturate the bar: {line:?} => {est}"
            );
            last = est;
        }
        assert!((last - 1.0).abs() < f32::EPSILON, "the running! line is completion");
    }

    #[test]
    fn waiting_for_ready_begins_the_wait_it_does_not_end_it() {
        // THE regression this parser exists for: the old substring markers
        // counted "ready" inside "Waiting for services to be ready (polling
        // with curl)..." — the line that STARTS the longest phase — so the
        // bar hit 99% right as the real waiting began and froze for minutes.
        let before_warning = LOG_GIVEUP_TAIL
            .split("WARNING: Services not fully ready")
            .next()
            .unwrap();
        assert!(before_warning.contains("Waiting for services to be ready"));
        let waiting = estimate_start_progress(before_warning);
        assert!((0.70..0.85).contains(&waiting), "the wait has just begun: {waiting}");

        // The give-up line ends the run (the launcher exits right after), so
        // it completes the ESTIMATE; bring_up then judges by capability.
        let gave_up = estimate_start_progress(LOG_GIVEUP_TAIL);
        assert!((gave_up - 1.0).abs() < f32::EPSILON, "give-up ends the run: {gave_up}");
    }

    #[test]
    fn docker_pull_bytes_move_the_bar_within_the_pull_phase() {
        let base = "[2026-01-05 09:12:31] Pulling pre-built images...\n";
        let start = estimate_start_progress(base);
        let mid = estimate_start_progress(&format!("{base}{LOG_PULL_LAYERS}"));
        assert!(mid > start, "layer byte counts advance the pull phase: {mid} vs {start}");

        // Finished layers count as fully downloaded.
        let done = estimate_start_progress(&format!("{base}{LOG_PULL_COMPLETES}"));
        assert!(done > start);

        // And the pull phase can never outrun its own boundary.
        let next = estimate_start_progress(&format!(
            "{base}{LOG_PULL_LAYERS}[x] WordPress, DB, and Tor client containers starting\n"
        ));
        assert!(mid < next, "the containers milestone still advances past any pull state");
    }

    #[test]
    fn the_estimate_never_moves_backwards_as_the_log_grows() {
        // Monotonicity over a messy history: pull failures, retried
        // pulls (whose new layers inflate the byte total — a raw fraction
        // would regress), interleaved colima/bash noise, then a full run.
        let full = format!("{LOG_COLIMA_AND_PULL}{LOG_SUCCESS_TAIL}");
        let mut upto = String::new();
        let mut prev = 0.0f32;
        for line in full.lines() {
            upto.push_str(line);
            upto.push('\n');
            let est = estimate_start_progress(&upto);
            assert!(est >= prev, "estimate regressed at {line:?}: {est} < {prev}");
            prev = est;
        }
        assert!((prev - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn tor_bootstrap_percentage_fills_the_wait_phase() {
        let base = "[x] Waiting for services to be ready (polling with curl)...\n\
                    [x] Waiting for Tor to bootstrap and onion service to be reachable (est. 30-90s)...\n";
        let floor = estimate_start_progress(base);
        let at_25 = estimate_start_progress(&format!("{base}[x] Tor bootstrap: 25%\n"));
        let at_80 = estimate_start_progress(&format!("{base}[x] Tor bootstrap: 80%\n"));
        assert!(at_25 > floor, "a bootstrap line moves the bar off the wait floor");
        assert!(at_80 > at_25, "and keeps moving as the percentage climbs");

        // Tor's own percentage can stall or regress; the estimate must hold,
        // never move back — and never claim completion on 100% alone.
        let regressed =
            estimate_start_progress(&format!("{base}[x] Tor bootstrap: 80%\n[x] Tor bootstrap: 40%\n"));
        assert!((regressed - at_80).abs() < f32::EPSILON, "a regressing pct holds the bar");
        let at_100 = estimate_start_progress(&format!("{base}[x] Tor bootstrap: 100%\n"));
        assert!(at_100 < 1.0, "only a completion line finishes the run: {at_100}");
    }

    #[test]
    fn a_warm_start_skips_phases_without_confusing_the_parser() {
        // A warm start pulls nothing — the log jumps straight from the start
        // line deep into the run. Floors are anchors, not a sequence.
        let est = estimate_start(
            "[x] Detected container runtime: colima-bundled\n\
             [x] Starting OnionPress containers...\n\
             [x] Waiting for services to be ready (polling with curl)...\n",
        );
        assert!(matches!(est.step, StartStep::Waiting { bootstrap_pct: None }));
        assert!((0.70..0.85).contains(&est.frac));

        // The idempotent short-circuit is a completed run in one line.
        let noop = estimate_start_progress(
            "[x] start: receiver already answering on port 8080 — stack is already running, nothing to do\n",
        );
        assert!((noop - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ordinary_words_never_trip_the_anchors() {
        // The old heuristic counted "tor" inside "directory" and "creating"
        // anywhere at all. Anchors are full launcher phrases.
        let est = estimate_start_progress(
            "creating a directory for the tor keys\ngetting ready to pull\napache noise\n",
        );
        assert_eq!(est, 0.0);
    }

    #[test]
    fn the_step_reports_what_the_launcher_is_doing() {
        assert!(matches!(estimate_start("").step, StartStep::Preparing));

        let pull = estimate_start(&format!(
            "[x] Pulling pre-built images...\n{LOG_PULL_LAYERS}"
        ));
        let StartStep::Pulling { done_bytes, total_bytes } = pull.step else {
            panic!("expected Pulling, got {:?}", pull.step)
        };
        assert!(
            done_bytes > 0 && total_bytes > done_bytes,
            "real layer lines yield real byte sums: {done_bytes}/{total_bytes}"
        );

        let wait = estimate_start(
            "[x] Waiting for Tor to bootstrap and onion service to be reachable (est. 30-90s)...\n\
             [x] Tor bootstrap: 45%\n",
        );
        assert!(matches!(wait.step, StartStep::Waiting { bootstrap_pct: Some(45) }));

        assert!(matches!(estimate_start(LOG_SUCCESS_TAIL).step, StartStep::Ready));
    }

    #[test]
    fn step_detail_projection_matches_the_frontend_contract() {
        // The step keys are read by `describeStackStep` in stack-download.ts;
        // renaming one silently blanks the words under the progress bar.
        let d = step_detail(&StartStep::Pulling { done_bytes: 43_000_000, total_bytes: 210_000_000 });
        assert_eq!(d.step, "pulling");
        assert_eq!(d.bytes_done, Some(43_000_000.0));
        assert_eq!(d.bytes_total, Some(210_000_000.0));

        let d = step_detail(&StartStep::Waiting { bootstrap_pct: Some(45) });
        assert_eq!((d.step.as_str(), d.pct), ("waiting", Some(45)));

        for (step, key) in [
            (StartStep::Preparing, "preparing"),
            (StartStep::StartingContainers, "containers"),
            (StartStep::StartingTor, "tor"),
            (StartStep::Ready, "ready"),
        ] {
            assert_eq!(step_detail(&step).step, key);
        }
    }

    #[test]
    fn bootstrap_percentage_parses_the_latest_line_only() {
        assert_eq!(parse_bootstrap_pct("no bootstrap here"), None);
        assert_eq!(
            parse_bootstrap_pct("Tor bootstrap: 5%\nTor bootstrap: 45%\nTor bootstrap: 100%"),
            Some(100),
            "the launcher logs each move; the last one is the current state"
        );
        // Malformed lines are skipped rather than reported as 0 — a wrong
        // number would drag a real bar backwards.
        assert_eq!(parse_bootstrap_pct("Tor bootstrap: soon\nTor bootstrap: 30%"), Some(30));
    }
}
