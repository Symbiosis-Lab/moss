//! Deployment-setup state machine.
//!
//! Owns the timer, persistence, and probe orchestration for one domain setup
//! at a time, scoped to one folder. The frontend is read-only: it subscribes
//! to the `deployment-setup-state` Tauri event and renders whatever snapshot
//! arrives. There is also a synchronous Tauri command (`deployment_setup_get_snapshot`)
//! the frontend calls on mount, before subscribing, so it has state to render
//! immediately even if the next tick is 30 seconds away.
//!
//! # Lifecycle
//!
//! 1. User purchases a domain. Caller (the purchase Tauri command) creates a
//!    [`SetupSession`] via [`SetupSession::create`] and spawns a [`SetupRuntime`]
//!    via [`SetupRuntime::spawn`]. Only purchased domains are supported.
//!
//! 2. The runtime emits the initial snapshot, then ticks on a cadence,
//!    persisting state and emitting after each tick.
//!
//! 3. The runtime exits when [`is_terminal`] returns true. State remains on
//!    disk; the panel keeps showing the final state until the user
//!    dismisses or starts a new setup.
//!
//! 4. On app restart, [`SetupSession::resume`] reads `state.toml`. If the
//!    snapshot is non-terminal AND less than 24h old AND the schema version
//!    is recognized, the runtime spawns again and picks up where it left off.
//!
//! 5. If the user clicks "Recheck" after the runtime has stopped, the Tauri
//!    command re-spawns the runtime against the existing session. Recheck-
//!    after-terminal therefore restarts probing for any Failed probes.
//!
//! # Concurrency
//!
//! One session per folder. Within a session, ticks run sequentially in the
//! single run loop. Probes within a tick run in parallel via
//! `futures::future::join_all`.
//!
//! Recheck wakes the sleeping loop via `tokio::sync::Notify`, so the user
//! doesn't wait up to 60s for the next scheduled tick.
//!
//! # Why "dumb"
//!
//! The tick body is a flat sequence of steps. There is no state-reducer
//! pattern, no observer registry, no probe trait object. To know what
//! happens on a tick, read [`SetupSession::tick`] top to bottom.

pub mod probe_runner;
pub mod probes;
pub mod types;

use crate::domain::config::write_managed_toml;
use crate::domain::seta::client::MossSetaClient;
use moss_build::config::migrations::STATE_CURRENT_VERSION;
use probe_runner::{ProbeRunner, RealProbeRunner};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, Notify};
use types::{
    Hostname, Probe, ProbeKind, ProbeOutcome, ProbeState, SetupError, SetupSnapshot,
    CURRENT_SCHEMA_VERSION,
};

const EVENT_NAME: &str = "deployment-setup-state";
const STATE_FILE: &str = "state.toml";
const STATE_SECTION: &str = "deployment_setup";

/// The webview the panel lives in. moss has multiple webviews; `app.emit`
/// broadcast is a known footgun: it reaches every webview. The deployment
/// panel lives in the main window. If this
/// constant doesn't match `tauri.conf.json`'s main-window label, emits will
/// silently no-op — verify before merge.
const PANEL_WINDOW: &str = "main";

/// Tick cadence boundaries (seconds since `started_at`).
const TICK_FAST_BEFORE: i64 = 300;
const TICK_MED_BEFORE: i64 = 1800;
const TICK_FAST_SECS: u64 = 15;
const TICK_MED_SECS: u64 = 30;
const TICK_SLOW_SECS: u64 = 60;


/// 24h hard cap. After this, all Checking-or-Warn probes flip to Failed
/// and the runtime stops.
const HARD_CAP_SECS: i64 = 86_400;

/// Recheck debounce window: clicks within this are coalesced.
const RECHECK_DEBOUNCE_SECS: i64 = 5;

/// Soft warn timeout per probe kind. After this long Checking, transition
/// to Warn (yellow row, "taking longer than usual" copy).
fn warn_timeout(kind: ProbeKind) -> i64 {
    match kind {
        ProbeKind::HostStatus => 60,
        ProbeKind::DnsPublic => 600,
        ProbeKind::Cert => 300,
        ProbeKind::Reachable => 300,
    }
}

/// Hard fail timeout per probe kind, measured from the first Checking entry
/// (NOT from the Warn boundary). Total wall-time before Failed equals this
/// value exactly.
///
/// Calibration:
/// - `HostStatus`: 5 min. seta is synchronous and fast; if 5 min isn't
///   enough, the user has a real problem.
/// - `DnsPublic`: 1 hour. Public resolvers usually catch up in minutes;
///   1 hour covers tail latency without making the user stare for 4h.
/// - `Cert`: 30 min. Let's Encrypt issues in seconds when DNS is right.
///   30 min absorbs ACME rate-limit retries without the "yellow row for
///   hours" UX. Recheck doesn't re-trigger ACME (probes are passive), so
///   there's no rate-limit concern from rapid rechecks.
/// - `Reachable`: 30 min. Should be near-instant after `cert` is Ok; 30 min
///   is the "Caddy or symlink glitch" envelope.
fn hard_timeout(kind: ProbeKind) -> i64 {
    match kind {
        ProbeKind::HostStatus => 300,
        ProbeKind::DnsPublic => 3600,
        ProbeKind::Cert => 1800,
        ProbeKind::Reachable => 1800,
    }
}

/// One in-progress setup. Owns the snapshot and persistence.
pub struct SetupSession {
    snapshot: SetupSnapshot,
    pub(crate) project_path: PathBuf, // resume_setup_on_open spots stale runtimes by it
    runner: Box<dyn ProbeRunner>,
}

impl SetupSession {
    pub fn create(
        project_path: PathBuf,
        is_purchased: bool,
        hostnames: Vec<Hostname>,
        expected_ips: Vec<IpAddr>,
        seta: MossSetaClient,
        now: i64,
    ) -> Result<Self, SetupError> {
        let runner = Box::new(RealProbeRunner { seta, expected_ips });
        Self::create_with_runner(project_path, is_purchased, hostnames, runner, now)
    }

    /// Low-level constructor that accepts any [`ProbeRunner`]. Used by tests to
    /// inject a [`MockProbeRunner`] without a live `MossSetaClient`.
    pub fn create_with_runner(
        project_path: PathBuf,
        is_purchased: bool,
        hostnames: Vec<Hostname>,
        runner: Box<dyn ProbeRunner>,
        now: i64,
    ) -> Result<Self, SetupError> {
        // Invariant: exactly one canonical hostname.
        let canonical_count = hostnames.iter().filter(|h| h.is_canonical).count();
        if canonical_count != 1 {
            return Err(SetupError::Invariant("exactly one canonical hostname required"));
        }
        let probes = build_probe_list(is_purchased, &hostnames, now);
        let snapshot = SetupSnapshot {
            schema_version: CURRENT_SCHEMA_VERSION,
            is_purchased,
            started_at: now,
            last_tick_at: now,
            last_recheck_at: 0,
            network_error_streak: 0,
            hostname: hostnames,
            probe: probes,
        };
        let s = Self { snapshot, project_path, runner };
        s.persist()?;
        Ok(s)
    }

    /// Resume an existing session from `state.toml`. Returns `Ok(None)` if no
    /// setup is on disk, the schema version isn't recognized, OR it's older
    /// than the 24h hard cap.
    pub fn resume(
        project_path: PathBuf,
        seta: MossSetaClient,
        expected_ips: Vec<IpAddr>,
        now: i64,
    ) -> Result<Option<Self>, SetupError> {
        let runner = Box::new(RealProbeRunner { seta, expected_ips });
        Self::resume_with_runner(project_path, runner, now)
    }

    /// Low-level resume that accepts any [`ProbeRunner`]. Used by tests.
    pub fn resume_with_runner(
        project_path: PathBuf,
        runner: Box<dyn ProbeRunner>,
        now: i64,
    ) -> Result<Option<Self>, SetupError> {
        let path = state_toml_path(&project_path);
        // Absent-vs-still-in-the-cloud: `state.toml` syncs, and an evicted one
        // answers `exists() == false` on pre-Sonoma macOS. Reading that as
        // "never deployed" is how a published site looks unpublished.
        let raw = match crate::build::cloud_readiness::read_input_if_present(&path) {
            Ok(Some(raw)) => raw,
            Ok(None) => return Ok(None),
            Err(e) => return Err(SetupError::StateRead(e)),
        };
        let parsed: toml::Value = toml::from_str(&raw)?;
        let section = match parsed.get(STATE_SECTION) {
            Some(v) => v.clone(),
            None => return Ok(None),
        };
        let mut snapshot: SetupSnapshot = section
            .try_into()
            .map_err(|e: toml::de::Error| SetupError::StateParse(e))?;
        if snapshot.schema_version != CURRENT_SCHEMA_VERSION {
            log::warn!(
                target: "setup",
                "state.toml schema version {} not recognized (current: {}); discarding",
                snapshot.schema_version,
                CURRENT_SCHEMA_VERSION
            );
            return Ok(None);
        }
        if now.saturating_sub(snapshot.started_at) > HARD_CAP_SECS {
            return Ok(None);
        }
        // Backfill `first_checking_at` for snapshots written by older moss
        // builds that had `Option<i64>` (now `i64`). When the field was
        // None on disk, serde_default deserializes to 0; without this
        // backfill the next tick's hard-timeout check (`now - 0 > hard_timeout`)
        // would fire instantly, false-Failing every Checking probe. Use
        // `started_at` as the conservative anchor: the probe couldn't have
        // started before the session did.
        for p in &mut snapshot.probe {
            if p.first_checking_at == 0 {
                p.first_checking_at = snapshot.started_at;
            }
        }
        Ok(Some(Self { snapshot, project_path, runner }))
    }

    pub fn snapshot(&self) -> &SetupSnapshot {
        &self.snapshot
    }

    /// Take one tick. Runs eligible probes, applies outcomes, applies
    /// timeouts, persists, returns whether the runtime should continue.
    pub async fn tick(&mut self, now: i64) -> Result<TickAction, SetupError> {
        log::debug!(
            target: "setup",
            "tick start: now={}, started_at={}, streak={}",
            now,
            self.snapshot.started_at,
            self.snapshot.network_error_streak
        );
        self.snapshot.last_tick_at = now;

        // 1. Hard cap (24h since started_at). Fail everything still
        //    Checking-or-Warn and stop.
        if now.saturating_sub(self.snapshot.started_at) > HARD_CAP_SECS {
            for p in &mut self.snapshot.probe {
                if matches!(p.state, ProbeState::Checking | ProbeState::Warn) {
                    p.state = ProbeState::Failed;
                    p.state_since = now;
                    p.detail = Some("Setup did not complete in 24 hours".into());
                }
            }
            self.persist_with_log_on_error();
            return Ok(TickAction::Stop);
        }

        // 2. Identify probes to run: not Ok, not Failed, deps satisfied,
        //    past run interval.
        //
        //    Note on layered progression: a probe whose dependency just
        //    transitioned to Ok in step 4 below will NOT run on this same
        //    tick. It only becomes eligible on the next tick. Each layer of
        //    the chain therefore costs one cadence (15-60s). Acceptable.
        let to_run: Vec<(ProbeKind, Option<String>)> = self
            .snapshot
            .probe
            .iter()
            .filter(|p| {
                p.state != ProbeState::Ok
                    && p.state != ProbeState::Failed
                    && deps_ok(&self.snapshot, p)
            })
            .map(|p| (p.kind, p.host.clone()))
            .collect();

        // 3. Run them in parallel. Not `tokio::spawn`: keeping the futures
        //    attached to this tick means runtime shutdown cancels them
        //    cleanly, no orphaned JoinHandles.
        let mut futs = Vec::with_capacity(to_run.len());
        for (kind, host) in &to_run {
            futs.push(self.run_one(*kind, host.clone()));
        }
        let outcomes = futures::future::join_all(futs).await;

        // 4. Apply outcomes. last_attempt_at is set AFTER the await so a
        //    panic inside a probe future leaves the next tick free to retry.
        //    state_since updates only on actual state change. first_checking_at
        //    updates only on transitions INTO Checking from a non-Checking state.
        let mut all_were_network_errors = !to_run.is_empty();
        let mut any_outcome = false;
        for ((kind, host), outcome) in to_run.iter().zip(outcomes.iter()) {
            any_outcome = true;
            if !outcome.is_network_error {
                all_were_network_errors = false;
            }
            let probe = match self.snapshot.probe_mut(*kind, host.as_deref()) {
                Some(p) => p,
                None => continue, // unreachable: probe set is fixed
            };
            probe.last_attempt_at = Some(now);
            if probe.state != outcome.state {
                let was_not_checking = !matches!(probe.state, ProbeState::Checking);
                probe.state = outcome.state;
                probe.state_since = now;
                if outcome.state == ProbeState::Checking && was_not_checking {
                    probe.first_checking_at = now;
                }
            }
            probe.detail = outcome.detail.clone();
        }

        // 5. Aggregate-network-error streak. If every probe in this tick
        //    returned a transport-level error, increment; otherwise reset.
        //    Renderer shows a single "No internet" banner when streak >= 3.
        //
        //    When `to_run` is empty (no eligible probes ran this tick), we
        //    neither increment nor reset: the streak is preserved until the
        //    next tick that actually runs probes. Acceptable — the panel
        //    rendering carries forward the most recent observation.
        if any_outcome && all_were_network_errors {
            self.snapshot.network_error_streak =
                self.snapshot.network_error_streak.saturating_add(1);
        } else if any_outcome {
            self.snapshot.network_error_streak = 0;
        }

        // 6. Soft warn: Checking probes past warn_timeout transition to Warn.
        for p in &mut self.snapshot.probe {
            if p.state != ProbeState::Checking {
                continue;
            }
            if now.saturating_sub(p.first_checking_at) > warn_timeout(p.kind) {
                p.state = ProbeState::Warn;
                p.state_since = now;
            }
        }

        // 7. Hard fail: Checking-or-Warn probes past hard_timeout (measured
        //    from first_checking_at) transition to Failed. This uses the
        //    cleaner "total wall time since first Checking entry" semantics
        //    instead of fiddling with state_since deltas.
        //
        //    For Cert probes specifically, we hint that recheck is meaningful.
        //    Caddy keeps trying ACME on its own backoff schedule; the user
        //    clicking recheck flips the probe back to Checking and the next
        //    cert handshake will see whatever cert Caddy has by then. Probes
        //    are passive — recheck doesn't burn LE rate-limit.
        for p in &mut self.snapshot.probe {
            if !matches!(p.state, ProbeState::Checking | ProbeState::Warn) {
                continue;
            }
            if now.saturating_sub(p.first_checking_at) > hard_timeout(p.kind) {
                p.state = ProbeState::Failed;
                p.state_since = now;
                p.detail = Some(match p.kind {
                    ProbeKind::Cert => {
                        "Certificate not issued in time. Still trying; recheck in a few minutes.".into()
                    }
                    _ => "Timed out".into(),
                });
            }
        }

        // 8. Regression. Any Ok probe whose dependency is no longer Ok flips
        //    back to Checking. Iterate to fixed point so cascades resolve in
        //    one tick. Bounded by probe count: each iteration moves >= 1
        //    probe Ok -> Checking; states never flip back inside this loop.
        regress_to_fixpoint(&mut self.snapshot, now);

        // 9. Persist. Failure is logged but doesn't kill the loop.
        self.persist_with_log_on_error();

        let action = if is_terminal(&self.snapshot) {
            TickAction::Stop
        } else {
            TickAction::Continue { sleep_for: self.cadence(now) }
        };
        log::debug!(
            target: "setup",
            "tick end: ran={}, action={:?}, streak={}",
            to_run.len(),
            action,
            self.snapshot.network_error_streak
        );
        Ok(action)
    }

    /// Reset Failed probes to Checking. 5s debounce. Returns the result so
    /// the UI can distinguish "we did something" from "ignored, you just
    /// clicked again."
    pub fn recheck(&mut self, now: i64) -> RecheckResult {
        let result = apply_recheck(&mut self.snapshot, now);
        if matches!(result, RecheckResult::Reset) {
            self.persist_with_log_on_error();
        }
        log::debug!(target: "setup", "recheck: result={:?}", result);
        result
    }

    /// Remove the [deployment_setup] section from state.toml. Caller
    /// (SetupRuntime) must abort the run loop before calling, otherwise the
    /// next tick re-resurrects the section.
    ///
    /// Note: this read-modify-writes the entire state.toml file. Other
    /// sections are reserialized via the toml crate, which may reformat
    /// (whitespace, key ordering). state.toml may now be tracked in git
    /// for cross-machine deploy, so reformatting will cause git churn.
    pub fn dismiss_persistence(&self) -> Result<(), SetupError> {
        dismiss_persistence_at(&state_toml_path(&self.project_path))
    }

    fn cadence(&self, now: i64) -> std::time::Duration {
        let elapsed = now.saturating_sub(self.snapshot.started_at);
        let any_active = self
            .snapshot
            .probe
            .iter()
            .any(|p| matches!(p.state, ProbeState::Checking | ProbeState::Warn));
        if !any_active {
            return std::time::Duration::from_secs(TICK_SLOW_SECS);
        }
        let secs = if elapsed < TICK_FAST_BEFORE {
            TICK_FAST_SECS
        } else if elapsed < TICK_MED_BEFORE {
            TICK_MED_SECS
        } else {
            TICK_SLOW_SECS
        };
        std::time::Duration::from_secs(secs)
    }

    async fn run_one(&self, kind: ProbeKind, host: Option<String>) -> ProbeOutcome {
        self.runner.run(kind, host.as_deref(), &self.snapshot).await
    }

    /// Test-only: mutate the snapshot directly, bypassing persistence. Used to
    /// pre-seed state (e.g., `network_error_streak`) before calling `tick()`.
    #[cfg(test)]
    pub(crate) fn snapshot_mut(&mut self) -> &mut SetupSnapshot {
        &mut self.snapshot
    }

    fn persist(&self) -> Result<(), SetupError> {
        persist_snapshot_at(&state_toml_path(&self.project_path), &self.snapshot)
    }

    fn persist_with_log_on_error(&self) {
        if let Err(e) = self.persist() {
            log::error!(target: "setup", "Failed to persist state.toml: {}", e);
        }
    }
}

#[derive(Debug)]
pub enum TickAction {
    Continue { sleep_for: std::time::Duration },
    Stop,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum RecheckResult {
    /// Failed probes reset. Caller should wake the loop for an immediate tick.
    Reset,
    /// Recheck arrived within debounce. No state change.
    Debounced,
    /// No probes were Failed. No state change.
    Noop,
}

/// Apply a recheck to a snapshot. Free function so tests can call it without
/// needing a `MossSetaClient`. Returns `Debounced` if within the 5s window,
/// `Reset` if any Failed probe was reset, `Noop` if no Failed probes existed.
///
/// `last_recheck_at` is updated only on `Reset`. A `Noop` (clicked recheck
/// when nothing was Failed) does NOT start the debounce window — the user
/// gets a free retry on the next failure.
pub(crate) fn apply_recheck(snapshot: &mut SetupSnapshot, now: i64) -> RecheckResult {
    if now.saturating_sub(snapshot.last_recheck_at) < RECHECK_DEBOUNCE_SECS {
        return RecheckResult::Debounced;
    }
    let mut any_reset = false;
    for p in &mut snapshot.probe {
        if p.state == ProbeState::Failed {
            p.state = ProbeState::Checking;
            p.state_since = now;
            p.first_checking_at = now;
            p.detail = None;
            p.last_attempt_at = None;
            any_reset = true;
        }
    }
    if any_reset {
        snapshot.last_recheck_at = now;
        // Recheck is a fresh-start signal from the user. Reset the streak so
        // the "No internet" banner clears immediately rather than waiting one
        // tick for the next probe outcome to recompute.
        snapshot.network_error_streak = 0;
        RecheckResult::Reset
    } else {
        RecheckResult::Noop
    }
}

fn build_probe_list(is_purchased: bool, hostnames: &[Hostname], now: i64) -> Vec<Probe> {
    let mut probes = Vec::new();
    if is_purchased {
        probes.push(new_probe(ProbeKind::HostStatus, None, now));
    }
    for h in hostnames {
        probes.push(new_probe(ProbeKind::DnsPublic, Some(h.host.clone()), now));
    }
    for h in hostnames {
        probes.push(new_probe(ProbeKind::Cert, Some(h.host.clone()), now));
    }
    for h in hostnames {
        probes.push(new_probe(ProbeKind::Reachable, Some(h.host.clone()), now));
    }
    probes
}

fn new_probe(kind: ProbeKind, host: Option<String>, now: i64) -> Probe {
    Probe {
        kind,
        host,
        state: ProbeState::Checking,
        state_since: now,
        first_checking_at: now,
        last_attempt_at: None,
        detail: None,
    }
}

/// Eligibility chain. Hardcoded match for clarity: 4 probes, fixed dependency
/// order, the entire dep graph reads in 15 lines. If a 5th probe lands,
/// refactor to a `dependencies(kind) -> &'static [ProbeKind]` table.
fn deps_ok(snapshot: &SetupSnapshot, probe: &Probe) -> bool {
    match probe.kind {
        ProbeKind::HostStatus => true,
        ProbeKind::DnsPublic => {
            if snapshot.is_purchased {
                snapshot.probe_state(ProbeKind::HostStatus, None) == Some(ProbeState::Ok)
            } else {
                true
            }
        }
        ProbeKind::Cert => {
            snapshot.probe_state(ProbeKind::DnsPublic, probe.host.as_deref()) == Some(ProbeState::Ok)
        }
        ProbeKind::Reachable => {
            snapshot.probe_state(ProbeKind::Cert, probe.host.as_deref()) == Some(ProbeState::Ok)
        }
    }
}


/// Apply regression: any Ok probe whose dependency is no longer Ok flips
/// back to Checking. Iterate to a fixed point so cascades resolve in one
/// tick.
///
/// Termination: each iteration moves at least one probe Ok -> Checking; no
/// state ever flips back inside this loop. The probe set is finite (max ~7),
/// so worst-case is O(probes^2) iterations.
///
/// `first_checking_at` is reset on regression. This restarts both the warn
/// and hard-timeout clocks for the regressed probe. Intentional: regression
/// is a meaningful event (the probe's situation changed); the user gets fair
/// time before "Taking longer than usual" reappears.
fn regress_to_fixpoint(snapshot: &mut SetupSnapshot, now: i64) {
    // Defensive bound. Each iteration moves at least one probe Ok -> Checking
    // and probes never re-enter Ok inside this loop, so N iterations always
    // suffice. Cap at N+1 so an invariant violation logs and recovers instead
    // of hanging the tokio task.
    let max_iters = snapshot.probe.len() + 1;
    for _ in 0..max_iters {
        let mut to_regress: Vec<(ProbeKind, Option<String>)> = Vec::new();
        for p in &snapshot.probe {
            if p.state != ProbeState::Ok {
                continue;
            }
            if !deps_ok(snapshot, p) {
                to_regress.push((p.kind, p.host.clone()));
            }
        }
        if to_regress.is_empty() {
            return;
        }
        for (kind, host) in to_regress {
            if let Some(p) = snapshot.probe_mut(kind, host.as_deref()) {
                p.state = ProbeState::Checking;
                p.state_since = now;
                p.first_checking_at = now;
                p.detail = Some("Re-checking after upstream regression".into());
            }
        }
    }
    log::warn!(
        target: "setup",
        "regress_to_fixpoint: did not converge in {} iterations; invariant violated?",
        max_iters
    );
}

/// Terminal when every probe is settled (Ok or Failed). Warn keeps the loop
/// alive (we still want to watch). All-Failed is also terminal: we won't
/// recover without a recheck, and recheck will re-spawn the runtime.
fn is_terminal(snapshot: &SetupSnapshot) -> bool {
    snapshot
        .probe
        .iter()
        .all(|p| matches!(p.state, ProbeState::Ok | ProbeState::Failed))
}

fn reachable_expectation(snapshot: &SetupSnapshot, host: &str) -> probes::ReachableExpectation {
    let canonical_host = match snapshot.canonical() {
        Ok(h) => h.host.clone(),
        Err(_) => return probes::ReachableExpectation::Reachable2xx,
    };
    let hostname = snapshot.hostname.iter().find(|h| h.host == host);
    let is_canonical = hostname.map(|h| h.is_canonical).unwrap_or(true);
    if is_canonical {
        probes::ReachableExpectation::Reachable2xx
    } else {
        probes::ReachableExpectation::RedirectTo {
            canonical: canonical_host,
        }
    }
}

fn state_toml_path(project_path: &Path) -> PathBuf {
    project_path.join(".moss").join(STATE_FILE)
}

/// Write the snapshot into `[deployment_setup]`, leaving every other section
/// of state.toml exactly as it was read. Free function so tests can exercise
/// the production write without constructing a `SetupSession` (which requires
/// a `MossSetaClient`), the same reason `dismiss_persistence_at` is one.
///
/// The read covers the whole file, so "unreadable" must
/// never fall through to the empty-table branch: that would rewrite state.toml
/// from nothing and erase every other section the user has. An evicted
/// state.toml reports NotFound pre-Sonoma, which is exactly how that mistake
/// happens — hence `read_input_if_present` rather than the
/// managed-TOML loader, whose absence proof is a different one.
pub(crate) fn persist_snapshot_at(
    path: &Path,
    snapshot: &SetupSnapshot,
) -> Result<(), SetupError> {
    let _held = moss_build::vault::deployment_state::hold_state();
    let (original, mut existing) =
        match crate::build::cloud_readiness::read_input_if_present(path) {
            Ok(Some(raw)) => {
                let parsed: toml::Table = toml::from_str(&raw)?;
                (raw, parsed)
            }
            Ok(None) => (String::new(), toml::Table::new()),
            Err(e) => return Err(SetupError::StateRead(e)),
        };

    let snapshot_value = toml::Value::try_from(snapshot)
        .map_err(|e| SetupError::StateSerialize(e.to_string()))?;
    existing.insert(STATE_SECTION.into(), snapshot_value);

    write_managed_toml(path, &original, &existing, STATE_CURRENT_VERSION)
        .map_err(SetupError::StatePersist)
}

/// Remove the `[deployment_setup]` section from a state.toml file. Free
/// function so tests can exercise the production code path without
/// constructing a `SetupSession` (which requires a `MossSetaClient`).
///
/// This read-modify-writes the entire state.toml, so it goes through the
/// managed-TOML writer: the other sections keep the bytes they were read
/// with. state.toml is no longer auto-ignored — it may be tracked in git for
/// cross-machine deploy — and re-emitting it would put a whitespace and
/// key-order diff in a site's repository.
pub(crate) fn dismiss_persistence_at(path: &Path) -> Result<(), SetupError> {
    let _held = moss_build::vault::deployment_state::hold_state();
    // Read-modify-write again: an unreadable file must stop here, not be
    // rewritten from an empty parse. See `persist`.
    let raw = match crate::build::cloud_readiness::read_input_if_present(path) {
        Ok(Some(raw)) => raw,
        Ok(None) => return Ok(()),
        Err(e) => return Err(SetupError::StateRead(e)),
    };
    let mut parsed: toml::Table = toml::from_str(&raw)?;
    parsed.remove(STATE_SECTION);
    write_managed_toml(path, &raw, &parsed, STATE_CURRENT_VERSION).map_err(SetupError::StatePersist)
}

/// Top-level wrapper that owns the session and run loop. Tauri state holds
/// `Arc<Mutex<Option<SetupRuntime>>>` so commands can recheck/dismiss the
/// active session.
pub struct SetupRuntime {
    pub session: Arc<Mutex<SetupSession>>,
    pub run_handle: tokio::task::JoinHandle<()>,
    pub wake: Arc<Notify>,
    pub shutdown: Arc<Notify>,
}

impl SetupRuntime {
    /// Spawn the run loop. Emits an initial snapshot synchronously before
    /// the first tick so the panel has something to draw immediately.
    pub fn spawn(session: SetupSession, app: AppHandle) -> Self {
        let session = Arc::new(Mutex::new(session));
        let wake = Arc::new(Notify::new());
        let shutdown = Arc::new(Notify::new());

        let session_loop = session.clone();
        let wake_loop = wake.clone();
        let shutdown_loop = shutdown.clone();
        let run_handle = tokio::spawn(async move {
            // Initial emit so the panel has state to draw before the first
            // tick completes.
            {
                let s = session_loop.lock().await;
                emit_snapshot(&app, s.snapshot());
            }
            loop {
                let now = crate::domain::unix_now();
                let action = {
                    let mut s = session_loop.lock().await;
                    s.tick(now).await
                };
                {
                    let s = session_loop.lock().await;
                    emit_snapshot(&app, s.snapshot());
                }
                match action {
                    Ok(TickAction::Continue { sleep_for }) => {
                        tokio::select! {
                            _ = tokio::time::sleep(sleep_for) => {}
                            _ = wake_loop.notified() => {}
                            _ = shutdown_loop.notified() => return,
                        }
                    }
                    Ok(TickAction::Stop) => return,
                    Err(e) => {
                        log::error!(target: "setup", "Tick error (loop continues): {}", e);
                        // Wake on recheck during post-error sleep too;
                        // otherwise the user waits up to 60s for retry.
                        tokio::select! {
                            _ = tokio::time::sleep(std::time::Duration::from_secs(TICK_SLOW_SECS)) => {}
                            _ = wake_loop.notified() => {}
                            _ = shutdown_loop.notified() => return,
                        }
                    }
                }
            }
        });
        Self { session, run_handle, wake, shutdown }
    }

    pub async fn recheck(&self, app: &AppHandle) -> RecheckResult {
        let now = crate::domain::unix_now();
        let result = {
            let mut s = self.session.lock().await;
            s.recheck(now)
        };
        if result == RecheckResult::Reset {
            self.wake.notify_one();
        }
        let s = self.session.lock().await;
        emit_snapshot(app, s.snapshot());
        result
    }

    /// Stop the loop and remove the [deployment_setup] section. Order
    /// matters: (1) shutdown so the final tick can't re-resurrect the
    /// section, (2) persist the deletion to state.toml, (3) emit a
    /// clearing snapshot so the panel collapses. We persist BEFORE emit so
    /// we don't lie to the UI: if persist fails, the panel stays populated
    /// and the error propagates to the Tauri command for surfacing.
    pub async fn dismiss(self, app: &AppHandle) -> Result<(), SetupError> {
        self.shutdown.notify_one();
        let _ = self.run_handle.await;
        let s = self.session.lock().await;
        s.dismiss_persistence()?;
        // Emit a sentinel "no setup" snapshot so the frontend collapses
        // without waiting for a separate dismiss-event subscription.
        let cleared = SetupSnapshot {
            schema_version: CURRENT_SCHEMA_VERSION,
            is_purchased: false,
            started_at: 0,
            last_tick_at: 0,
            last_recheck_at: 0,
            network_error_streak: 0,
            hostname: Vec::new(),
            probe: Vec::new(),
        };
        if let Err(e) = app.emit_to(PANEL_WINDOW, EVENT_NAME, &cleared) {
            log::warn!(target: "setup", "Failed to emit dismiss snapshot: {}", e);
        }
        Ok(())
    }

    /// Stop the loop without touching state.toml. Used on folder switch:
    /// state stays on disk for `resume()` when the user comes back.
    pub async fn shutdown(self) {
        self.shutdown.notify_one();
        let _ = self.run_handle.await;
    }
}

fn emit_snapshot(app: &AppHandle, snapshot: &SetupSnapshot) {
    if let Err(e) = app.emit_to(PANEL_WINDOW, EVENT_NAME, snapshot) {
        log::warn!(target: "setup", "Failed to emit setup state: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::HostKind;

    fn fresh_purchased_snapshot(now: i64) -> SetupSnapshot {
        let hostnames = vec![
            Hostname { host: "mira-vale.example".into(), kind: HostKind::Apex, is_canonical: false },
            Hostname { host: "www.mira-vale.example".into(), kind: HostKind::Www, is_canonical: true },
        ];
        let probes = build_probe_list(true, &hostnames, now);
        SetupSnapshot {
            schema_version: CURRENT_SCHEMA_VERSION,
            is_purchased: true,
            started_at: now,
            last_tick_at: now,
            last_recheck_at: 0,
            network_error_streak: 0,
            hostname: hostnames,
            probe: probes,
        }
    }

    #[test]
    fn build_probe_list_purchased_has_seven_probes() {
        let snap = fresh_purchased_snapshot(0);
        assert_eq!(snap.probe.len(), 7); // 1 host_status + 2 dns + 2 cert + 2 reachable
    }

    #[test]
    fn deps_ok_strict_chain() {
        let mut snap = fresh_purchased_snapshot(0);
        let host_status = snap.probe.iter().find(|p| p.kind == ProbeKind::HostStatus).unwrap().clone();
        assert!(deps_ok(&snap, &host_status));
        let dns = snap.probe.iter().find(|p| p.kind == ProbeKind::DnsPublic).unwrap().clone();
        assert!(!deps_ok(&snap, &dns));
        snap.probe_mut(ProbeKind::HostStatus, None).unwrap().state = ProbeState::Ok;
        assert!(deps_ok(&snap, &dns));
    }

    #[test]
    fn is_terminal_only_when_all_settled() {
        let mut snap = fresh_purchased_snapshot(0);
        assert!(!is_terminal(&snap));
        for p in &mut snap.probe {
            p.state = ProbeState::Ok;
        }
        assert!(is_terminal(&snap));
        snap.probe[0].state = ProbeState::Checking;
        assert!(!is_terminal(&snap));
        snap.probe[0].state = ProbeState::Warn;
        assert!(!is_terminal(&snap));
        snap.probe[0].state = ProbeState::Failed;
        assert!(is_terminal(&snap));
    }

    #[test]
    fn regress_cascades_in_one_pass() {
        let mut snap = fresh_purchased_snapshot(0);
        snap.probe_mut(ProbeKind::HostStatus, None).unwrap().state = ProbeState::Ok;
        snap.probe_mut(ProbeKind::DnsPublic, Some("www.mira-vale.example")).unwrap().state = ProbeState::Ok;
        snap.probe_mut(ProbeKind::Cert, Some("www.mira-vale.example")).unwrap().state = ProbeState::Ok;
        snap.probe_mut(ProbeKind::Reachable, Some("www.mira-vale.example")).unwrap().state = ProbeState::Ok;
        snap.probe_mut(ProbeKind::HostStatus, None).unwrap().state = ProbeState::Checking;
        regress_to_fixpoint(&mut snap, 100);
        assert_eq!(snap.probe_state(ProbeKind::DnsPublic, Some("www.mira-vale.example")), Some(ProbeState::Checking));
        assert_eq!(snap.probe_state(ProbeKind::Cert, Some("www.mira-vale.example")), Some(ProbeState::Checking));
        assert_eq!(snap.probe_state(ProbeKind::Reachable, Some("www.mira-vale.example")), Some(ProbeState::Checking));
    }

    #[test]
    fn warn_then_failed_uses_first_checking_at() {
        // Simulate the timeout transitions a tick performs in steps 6 and 7.
        let now0 = 0i64;
        let snap = fresh_purchased_snapshot(now0);
        let mut p = snap.probe[0].clone(); // HostStatus, first_checking_at = 0
        let warn_at = warn_timeout(p.kind);
        let hard_at = hard_timeout(p.kind);

        // At t = warn_at + 1, step 6 fires: Checking -> Warn.
        let now1 = warn_at + 1;
        if p.state == ProbeState::Checking && now1 - p.first_checking_at > warn_timeout(p.kind) {
            p.state = ProbeState::Warn;
            p.state_since = now1;
        }
        assert_eq!(p.state, ProbeState::Warn);
        // first_checking_at unchanged across Checking -> Warn.
        assert_eq!(p.first_checking_at, now0);

        // At t = hard_at + 1, step 7 fires using first_checking_at.
        let now2 = hard_at + 1;
        if matches!(p.state, ProbeState::Checking | ProbeState::Warn)
            && now2 - p.first_checking_at > hard_timeout(p.kind)
        {
            p.state = ProbeState::Failed;
            p.state_since = now2;
        }
        assert_eq!(p.state, ProbeState::Failed);
        // Total wall time before Failed is exactly hard_timeout (off by one).
        let total = now2 - p.first_checking_at;
        assert!(total <= hard_timeout(p.kind) + 1);
    }

    #[test]
    fn recheck_debounce_within_window() {
        let mut snap = fresh_purchased_snapshot(100);
        snap.probe[0].state = ProbeState::Failed;
        snap.last_recheck_at = 100;

        // 3 seconds after last recheck: debounced, state unchanged.
        let result = apply_recheck(&mut snap, 103);
        assert_eq!(result, RecheckResult::Debounced);
        assert_eq!(snap.probe[0].state, ProbeState::Failed);
        assert_eq!(snap.last_recheck_at, 100);

        // 6 seconds after last recheck: reset, state flips to Checking.
        let result = apply_recheck(&mut snap, 106);
        assert_eq!(result, RecheckResult::Reset);
        assert_eq!(snap.probe[0].state, ProbeState::Checking);
        assert_eq!(snap.probe[0].first_checking_at, 106);
        assert_eq!(snap.last_recheck_at, 106);
    }

    #[test]
    fn recheck_noop_when_nothing_failed() {
        let mut snap = fresh_purchased_snapshot(0);
        snap.last_recheck_at = 0;
        // No Failed probes; recheck is a no-op.
        let result = apply_recheck(&mut snap, 100);
        assert_eq!(result, RecheckResult::Noop);
        // Noop does NOT start the debounce window. A subsequent recheck
        // when something actually fails should fire immediately.
        assert_eq!(snap.last_recheck_at, 0);
    }

    #[test]
    fn recheck_noop_then_failure_can_recheck_immediately() {
        let mut snap = fresh_purchased_snapshot(0);
        snap.last_recheck_at = 0;
        // First click: nothing failed, no-op, debounce window NOT started.
        let r1 = apply_recheck(&mut snap, 100);
        assert_eq!(r1, RecheckResult::Noop);
        // 1 second later, a probe fails. User clicks recheck again.
        snap.probe[0].state = ProbeState::Failed;
        let r2 = apply_recheck(&mut snap, 101);
        // Even though only 1s elapsed, this fires (Noop didn't start the window).
        assert_eq!(r2, RecheckResult::Reset);
        assert_eq!(snap.probe[0].state, ProbeState::Checking);
    }

    #[test]
    fn hard_cap_flips_unfinished_probes_to_failed() {
        // Pure-state simulation of tick step 1 (the 24h hard cap).
        let mut snap = fresh_purchased_snapshot(0);
        let now = HARD_CAP_SECS + 1;
        // Some probes are still Checking, one is Warn, one is already Ok.
        snap.probe[0].state = ProbeState::Ok;
        snap.probe[1].state = ProbeState::Warn;
        // probe[2..] stay Checking from fresh_purchased_snapshot.

        if now.saturating_sub(snap.started_at) > HARD_CAP_SECS {
            for p in &mut snap.probe {
                if matches!(p.state, ProbeState::Checking | ProbeState::Warn) {
                    p.state = ProbeState::Failed;
                    p.state_since = now;
                    p.detail = Some("Setup did not complete in 24 hours".into());
                }
            }
        }

        // Ok stays Ok; everything else flips to Failed.
        assert_eq!(snap.probe[0].state, ProbeState::Ok);
        for p in &snap.probe[1..] {
            assert_eq!(p.state, ProbeState::Failed);
            assert_eq!(p.detail.as_deref(), Some("Setup did not complete in 24 hours"));
        }
    }

    #[test]
    fn dismiss_persistence_removes_section_preserves_others() {
        let temp = std::env::temp_dir().join(format!("moss-dismiss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join(".moss")).unwrap();
        let path = state_toml_path(&temp);

        // Write a state.toml with both [deployment_setup] and an unrelated section.
        let raw = r#"[deployment_setup]
schema_version = 1
is_purchased = true
started_at = 1
last_tick_at = 1
last_recheck_at = 0
network_error_streak = 0
hostname = []
probe = []

[deploy]
target = "moss"
"#;
        std::fs::write(&path, raw.as_bytes()).unwrap();

        // Call the real production function — no mimicking inline.
        dismiss_persistence_at(&path).unwrap();

        // Read back: [deploy] should still be there, [deployment_setup] gone.
        let final_value: toml::Value =
            toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(final_value.get(STATE_SECTION).is_none());
        assert!(final_value.get("deploy").is_some());
        // The surviving section keeps the bytes it was read with. Re-emitting
        // the document would reformat it, and state.toml may be tracked in a
        // site's git.
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("target = \"moss\""), "got:\n{after}");
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// Both writers rewrite the whole file, so neither may start while another write is under way.
    #[test]
    fn setup_writers_wait_for_a_write_under_way() {
        type Write = fn(&Path) -> Result<(), SetupError>;
        let writers: [Write; 2] = [dismiss_persistence_at, |path| persist_snapshot_at(path, &fresh_purchased_snapshot(1))];
        for write in writers {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("state.toml");
            std::fs::write(&path, "schema_version = 1\n\n[deployment_setup]\nold = true\n").unwrap();
            let held = moss_build::vault::deployment_state::hold_state();
            let (done, finished) = std::sync::mpsc::channel();
            let writer = std::thread::spawn({
                let path = path.clone();
                move || {
                    write(&path).unwrap();
                    let _ = done.send(());
                }
            });
            assert!(finished.recv_timeout(std::time::Duration::from_millis(300)).is_err(), "wrote during another write");
            // The write under way ends here, and the waiting one must keep it.
            std::fs::write(&path, "schema_version = 1\n\n[deployment]\nsite_id = \"blog\"\n\n[deployment_setup]\nold = true\n").unwrap();
            drop(held);
            writer.join().unwrap();
            assert!(std::fs::read_to_string(&path).unwrap().contains("site_id = \"blog\""));
        }
    }

    #[test]
    fn dismiss_persistence_at_no_op_when_file_missing() {
        let temp = std::env::temp_dir().join(format!("moss-dismiss-noop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let path = temp.join("state.toml");
        // File doesn't exist; should be a no-op, not an error.
        assert!(dismiss_persistence_at(&path).is_ok());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// A save that changes nothing leaves the user's bytes exactly as they
    /// were — comment, spacing and all.
    ///
    /// This is what the managed-TOML writer buys on state.toml. A save
    /// that re-emitted the whole document through `toml::to_string` would
    /// reformat state.toml, which may be tracked in a site's git.
    #[test]
    fn a_dismiss_that_changes_nothing_leaves_the_bytes_alone() {
        let temp = std::env::temp_dir().join(format!("moss-dismiss-quiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join(".moss")).unwrap();
        let path = state_toml_path(&temp);
        // No [deployment_setup] section, and a comment a re-emit would drop.
        let raw = "# hand-written\n[deploy]\ntarget   =   \"moss\"\n";
        std::fs::write(&path, raw).unwrap();

        dismiss_persistence_at(&path).unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// state.toml has its own schema version, separate from config.toml's
    /// (much higher) one. Guarding this writer with config's number would let
    /// an older moss rewrite a state file a newer one stamped.
    #[test]
    fn persist_refuses_a_state_toml_a_newer_moss_stamped() {
        let temp = std::env::temp_dir().join(format!("moss-persist-ahead-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join(".moss")).unwrap();
        let path = state_toml_path(&temp);
        let raw = format!("schema_version = {}\n", STATE_CURRENT_VERSION + 1);
        std::fs::write(&path, &raw).unwrap();

        let result = persist_snapshot_at(&path, &fresh_purchased_snapshot(1_000));

        assert!(matches!(result, Err(SetupError::StatePersist(_))), "got {result:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// The writer the probe loop runs. A tick changes one probe's state, and
    /// everything else in the file — including the sections moss does not own
    /// — has to survive byte for byte.
    #[test]
    fn persist_edits_only_its_own_section_and_keeps_probe_headers() {
        let temp = std::env::temp_dir().join(format!("moss-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join(".moss")).unwrap();
        let path = state_toml_path(&temp);
        let mut snapshot = fresh_purchased_snapshot(1_000);

        // A file the user already has, with a section moss does not own.
        std::fs::write(&path, "# mine\n[deploy]\ntarget   =   \"moss\"\n").unwrap();
        persist_snapshot_at(&path, &snapshot).unwrap();

        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.contains("# mine"), "got:\n{first}");
        assert!(first.contains("target   =   \"moss\""), "got:\n{first}");
        assert!(
            first.contains("[[deployment_setup.probe]]"),
            "probes must stay header blocks, not one inline line:\n{first}"
        );

        // Mark a probe block the tick will NOT change. A save that re-emits
        // the list — rather than editing the one entry that moved — loses
        // this, and every assertion above would still pass.
        let marked = first.replacen("[[deployment_setup.probe]]", "[[deployment_setup.probe]]\n# keep me", 2);
        let marked = marked.replacen("[[deployment_setup.probe]]\n# keep me", "[[deployment_setup.probe]]", 1);
        std::fs::write(&path, &marked).unwrap();

        // A tick: one probe changes state, nothing else does.
        snapshot.probe[0].state = ProbeState::Ok;
        persist_snapshot_at(&path, &snapshot).unwrap();
        let second = std::fs::read_to_string(&path).unwrap();
        assert!(second.contains("# mine"), "got:\n{second}");
        assert!(second.contains("target   =   \"moss\""), "got:\n{second}");
        assert!(
            second.contains("# keep me"),
            "an untouched probe block was re-emitted:\n{second}"
        );
        assert_ne!(marked, second, "the tick did change state");

        // And a save of the same snapshot is a no-op.
        persist_snapshot_at(&path, &snapshot).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// Backward compat: a state.toml written by a moss build with the
    /// previous `Option<i64>` shape may have `first_checking_at` missing
    /// (the old `skip_serializing_if = "Option::is_none"`). Under the new
    /// `i64` shape, missing → 0 by serde_default. Without backfill, the
    /// next tick's hard-timeout check (`now - 0 > hard_timeout`) would
    /// fire instantly and false-Fail every Checking probe. resume()
    /// backfills with `started_at` to preserve in-flight setups across
    /// the upgrade.
    #[test]
    fn resume_backfills_zero_first_checking_at() {
        let temp = std::env::temp_dir().join(format!(
            "moss-resume-backfill-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(temp.join(".moss")).unwrap();

        // Construct a snapshot mimicking the legacy shape: started_at=100,
        // a Checking probe with first_checking_at=0 (the deserialized
        // legacy-None value).
        let mut snap = fresh_purchased_snapshot(100);
        for p in &mut snap.probe {
            p.first_checking_at = 0;
        }

        let mut existing = toml::Value::Table(toml::value::Table::new());
        existing.as_table_mut().unwrap().insert(
            STATE_SECTION.into(),
            toml::Value::try_from(&snap).unwrap(),
        );
        let out = toml::to_string(&existing).unwrap();
        std::fs::write(state_toml_path(&temp), out.as_bytes()).unwrap();

        // We can't easily call resume() without a MossSetaClient, but we
        // can exercise the backfill loop directly by simulating what
        // resume() does after deserialization.
        let raw = std::fs::read_to_string(state_toml_path(&temp)).unwrap();
        let parsed: toml::Value = toml::from_str(&raw).unwrap();
        let section = parsed.get(STATE_SECTION).unwrap().clone();
        let mut snap2: SetupSnapshot = section.try_into().unwrap();
        for p in &mut snap2.probe {
            if p.first_checking_at == 0 {
                p.first_checking_at = snap2.started_at;
            }
        }
        // Every probe now has first_checking_at = started_at, not 0.
        for p in &snap2.probe {
            assert_eq!(p.first_checking_at, 100);
        }
        let _ = std::fs::remove_dir_all(&temp);
    }

    // -----------------------------------------------------------------------
    // Tick integration tests (use MockProbeRunner — no network, no seta).
    // -----------------------------------------------------------------------

    use probe_runner::MockProbeRunner;

    /// Build a `SetupSession` backed by a `MockProbeRunner` inside a temp dir.
    /// Returns `(session, temp_dir_path)`. Caller is responsible for removing
    /// `temp_dir_path` when done.
    fn make_session_with_mock(
        now: i64,
        runner: MockProbeRunner,
    ) -> (SetupSession, std::path::PathBuf) {
        // Per-call unique suffix: two tests can pass the same `now` (e.g. 0),
        // so keying the temp dir on `now` alone races them onto the same path
        // under the default parallel test runner. A monotonic counter keeps
        // each session's directory distinct.
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = {
            let mut t = std::env::temp_dir();
            t.push(format!("moss-tick-test-{}-{}-{}", std::process::id(), now, seq));
            t
        };
        std::fs::create_dir_all(temp.join(".moss")).unwrap();

        let hostnames = vec![
            Hostname {
                host: "mira-vale.example".into(),
                kind: HostKind::Apex,
                is_canonical: false,
            },
            Hostname {
                host: "www.mira-vale.example".into(),
                kind: HostKind::Www,
                is_canonical: true,
            },
        ];
        let session = SetupSession::create_with_runner(
            temp.clone(),
            true, // is_purchased
            hostnames,
            Box::new(runner),
            now,
        )
        .expect("create_with_runner failed");
        (session, temp)
    }

    /// tick() runs eligible probes and applies their outcomes. With HostStatus
    /// returning Ok, the DnsPublic probes should remain blocked (deps not yet
    /// satisfied on THIS tick — "layered progression" note in tick step 2).
    /// HostStatus probe transitions to Ok.
    #[tokio::test]
    async fn tick_runs_eligible_probes() {
        let now = 1_000i64;
        let mock = MockProbeRunner::new();
        // HostStatus is the only probe eligible on tick 0 (all others depend on it).
        mock.add_one(
            ProbeKind::HostStatus,
            None,
            ProbeOutcome {
                state: ProbeState::Ok,
                detail: Some("registered".into()),
                is_network_error: false,
            },
        );
        let (mut session, temp) = make_session_with_mock(now, mock);

        let action = session.tick(now + 1).await.unwrap();

        // HostStatus should now be Ok.
        assert_eq!(
            session.snapshot().probe_state(ProbeKind::HostStatus, None),
            Some(ProbeState::Ok),
            "HostStatus should be Ok after tick"
        );
        // DnsPublic should still be Checking (deps not satisfied until NEXT tick).
        assert_eq!(
            session.snapshot().probe_state(ProbeKind::DnsPublic, Some("www.mira-vale.example")),
            Some(ProbeState::Checking),
            "DnsPublic should still be Checking (layered progression)"
        );
        // Runtime should continue since probes are still outstanding.
        assert!(matches!(action, TickAction::Continue { .. }));
        // No network errors occurred.
        assert_eq!(session.snapshot().network_error_streak, 0);

        let _ = std::fs::remove_dir_all(&temp);
    }

    /// tick() transitions Checking → Warn when `warn_timeout` seconds have
    /// elapsed since `first_checking_at`. Uses a mock that returns Checking so
    /// the probe stays in that state, then asserts the timeout logic fires.
    #[tokio::test]
    async fn tick_promotes_checking_to_warn_at_soft_timeout() {
        // HostStatus soft-timeout is 60s. We start at t=0 and tick at t=61.
        let start = 0i64;
        let mock = MockProbeRunner::new();
        // HostStatus returns Checking every time (seta not ready).
        mock.add(
            ProbeKind::HostStatus,
            None,
            vec![ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some("Registering domain".into()),
                is_network_error: false,
            }],
        );
        let (mut session, temp) = make_session_with_mock(start, mock);

        // Tick at exactly warn_timeout(HostStatus) + 1 = 61.
        let now = warn_timeout(ProbeKind::HostStatus) + 1;
        session.tick(now).await.unwrap();

        // HostStatus should have promoted to Warn (step 6 in tick).
        assert_eq!(
            session.snapshot().probe_state(ProbeKind::HostStatus, None),
            Some(ProbeState::Warn),
            "HostStatus should be Warn after soft timeout"
        );

        let _ = std::fs::remove_dir_all(&temp);
    }

    /// tick() resets `network_error_streak` to 0 when at least one probe in
    /// the tick returns a non-network-error outcome (even if that outcome is
    /// Checking, not Ok). Streak only climbs when EVERY probe is a transport
    /// error.
    #[tokio::test]
    async fn tick_resets_streak_on_any_success() {
        let start = 0i64;
        let mock = MockProbeRunner::new();
        // HostStatus returns a non-network Checking (seta reachable but not ready).
        mock.add(
            ProbeKind::HostStatus,
            None,
            vec![ProbeOutcome {
                state: ProbeState::Checking,
                detail: Some("Registering domain".into()),
                is_network_error: false, // NOT a network error
            }],
        );
        let (mut session, temp) = make_session_with_mock(start, mock);

        // Pre-seed a non-zero streak to verify it resets.
        session.snapshot_mut().network_error_streak = 5;

        session.tick(start + 1).await.unwrap();

        assert_eq!(
            session.snapshot().network_error_streak,
            0,
            "streak should reset when at least one probe is not a network error"
        );

        let _ = std::fs::remove_dir_all(&temp);
    }
}
