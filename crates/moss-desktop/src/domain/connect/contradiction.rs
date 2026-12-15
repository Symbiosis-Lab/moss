//! Whether a fresh probe verdict should change what moss has recorded about a
//! domain — the routing half of the evidence gate.
//!
//! `probe_domain` (`connect::commands`) and [`spawn_quiet_verification`] (the
//! quiet background probe a publish starts, via `orchestrator::run_orchestrator`,
//! when a quick probe misses against a good verdict) both reach this module's
//! [`decide_persist_action`]: one caller is gated on the settings panel being
//! open, the other is not, but the rule is identical either way — only a
//! confirmed contradiction may overturn a good verdict, and "could not check"
//! changes nothing.

use crate::domain::verdict::{contradiction_confirmed, ProbeVerdict};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

/// In-memory memory of a CONTRADICTED reading that has not yet repeated far
/// enough apart to overturn a good verdict (`crate::domain::verdict`'s
/// evidence-gate: one contradiction is a blip, a second one 60s+ later is
/// not). Keyed by host, not persisted to disk — losing this on restart costs
/// at most one extra contradiction before an overturn happens, which is the
/// safe direction: "not overturned yet" is never wrong, only late.
///
/// Also owns which hosts have a [`run_quiet_verification`] cycle currently in
/// flight (`in_flight`) — the natural place for it, since this struct is
/// already the one piece of state both callers (`probe_domain`'s panel-gated
/// loop and `spawn_quiet_verification`'s publish-gated one) share per host.
///
/// Managed as Tauri state (`register_shared_states`, `lib.rs`) so it is
/// shared between `probe_domain` calls from the panel's polling session and
/// the orchestrator's own quiet background probes — the same host reaches
/// the same evidence gate regardless of which caller is watching it.
pub struct ContradictionTracker {
    pending: Mutex<HashMap<String, i64>>,
    in_flight: Mutex<HashSet<String>>,
}

impl ContradictionTracker {
    pub fn new() -> Self {
        Self { pending: Mutex::new(HashMap::new()), in_flight: Mutex::new(HashSet::new()) }
    }

    /// A confirmed or no-longer-contradicting reading: nothing pending for
    /// `host` any more.
    fn clear(&self, host: &str) {
        self.pending.lock().unwrap().remove(host);
    }

    /// Record a contradiction for `host` at `now`. Returns `true` exactly on
    /// the sighting that CONFIRMS the pending one (see
    /// `crate::domain::verdict::contradiction_confirmed`) — the point at
    /// which the caller should overturn the persisted verdict. A first
    /// sighting, or a repeat that arrives too soon, returns `false` and keeps
    /// the original pending timestamp — a too-soon repeat does not restart
    /// the clock, which would let a contradiction that recurs faster than the
    /// gap never confirm.
    fn confirm(&self, host: &str, now: i64) -> bool {
        let mut map = self.pending.lock().unwrap();
        match map.get(host).copied() {
            Some(pending_since) if contradiction_confirmed(Some(pending_since), now) => {
                map.remove(host);
                true
            }
            Some(_) => false,
            None => {
                map.insert(host.to_string(), now);
                false
            }
        }
    }

    /// Claim `host` for one [`run_quiet_verification`] cycle. `true` means
    /// this caller now owns it and must eventually call [`Self::release`]
    /// (done automatically by [`InFlightGuard`]); `false` means a cycle for
    /// this host is already running — possibly asleep, waiting out the
    /// confirmation gap between its first and second probe — and the caller
    /// must not probe at all. Two independent loops for the same host could
    /// each see "nothing pending yet" and each record their own first
    /// sighting, so neither would ever confirm the other's — the exact race
    /// this exists to close.
    fn try_start(&self, host: &str) -> bool {
        self.in_flight.lock().unwrap().insert(host.to_string())
    }

    /// Release `host`'s in-flight claim. Idempotent — safe to call on a host
    /// that was never claimed, or already released.
    fn release(&self, host: &str) {
        self.in_flight.lock().unwrap().remove(host);
    }
}

impl Default for ContradictionTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// Releases a [`ContradictionTracker`]'s in-flight claim on drop — the RAII
/// half of "release the slot on every exit path". Every `return` inside [`run_quiet_verification`]'s loop
/// — confirmed, contradicted, inconclusive, or the site having switched out
/// from under the cycle — drops this guard on the way out, so there is no
/// path that claims the host and forgets to let go.
struct InFlightGuard<'a> {
    tracker: &'a ContradictionTracker,
    host: &'a str,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.tracker.release(self.host);
    }
}

/// What a caller should do to `[deployment].observed`, given a fresh verdict.
/// Pure — extracted (same reason as `orchestrator::decide_fast_path`) so the
/// routing rule at the heart of this design is unit-testable without a Tauri
/// app or a real `state.toml`: `Confirmed` always writes; `Contradicted`
/// writes only once `tracker` says it has been confirmed; `Inconclusive`
/// never writes, full stop — it does not even touch `tracker`, so a network
/// hiccup landing between two real contradictions cannot help confirm either
/// of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PersistAction {
    RecordVerified,
    RecordContradicted,
    None,
}

pub(crate) fn decide_persist_action(
    verdict: ProbeVerdict,
    tracker: &ContradictionTracker,
    host: &str,
    now: i64,
) -> PersistAction {
    match verdict {
        ProbeVerdict::Confirmed => {
            tracker.clear(host);
            PersistAction::RecordVerified
        }
        ProbeVerdict::Contradicted => {
            if tracker.confirm(host, now) {
                PersistAction::RecordContradicted
            } else {
                PersistAction::None
            }
        }
        ProbeVerdict::Inconclusive => PersistAction::None,
    }
}

/// Extra margin added to the confirmation gap when THIS module schedules its
/// own follow-up probe, so a sleep that wakes a hair early never lands inside
/// the gap and has to be discarded as "too soon" by `decide_persist_action`.
const CONFIRM_SLEEP_MARGIN_SECS: u64 = 1;

/// Run a domain's quiet verification cycle: one probe now, and — if it comes
/// back Contradicted — a second, confirming probe at least
/// `CONTRADICTION_CONFIRM_GAP_SECS` later, so a contradiction does not have
/// to wait for the settings panel to be open, or for the next publish, to
/// confirm. Only a CONFIRMED contradiction writes; a single contradiction or
/// an inconclusive reading writes nothing and ends the cycle (a future
/// publish, or the panel, gets the next chance to learn something); a
/// confirmed reading writes the good verdict back and also ends it.
///
/// Every dependency is injected, so the whole cycle — including the
/// two-probes-confirm-a-contradiction timing — is unit-testable without a
/// Tauri app, real DNS, or waiting 60 real seconds:
/// - `probe` performs one reading and returns its [`ProbeVerdict`].
/// - `sleep` waits out the confirmation gap between the first and second
///   probe. Production passes real `tokio::time::sleep`; a test passes a
///   no-op that only records the requested duration, decoupling the test
///   from real wall-clock time.
/// - `now` supplies the timestamp `decide_persist_action` reasons about —
///   decoupled from `sleep` so a test can advance it deterministically.
/// - `still_current` is checked before the probe runs and again before any
///   write: a probe that outlives the site it was launched for (the folder
///   closed, or the user switched to a different project) must never write
///   into another site's `state.toml`.
/// - `on_verified` / `on_contradicted` perform the actual persistence
///   (`domain::config::record_dns_verified` / `record_dns_contradicted` in
///   production) once `still_current` has confirmed it is safe to.
///
/// One cycle per host at a time: if a cycle for `host` is already running —
/// including while it is asleep, waiting out the confirmation gap between two
/// probes — this call returns immediately without probing at all
/// ([`ContradictionTracker::try_start`]). Two independent loops racing the
/// same host could each see no pending contradiction and each record their
/// own first sighting, so neither would ever confirm the other's — this is
/// what prevents that. [`InFlightGuard`] releases the claim on every exit
/// from the loop below, including the one where `still_current` turns up
/// false.
// Every parameter is an injected dependency the cycle needs to be testable
// without a Tauri app, real DNS, or a real 60-second wait (mirrors the
// frontend's own `DomainProbeSessionOptions` shape for the identical reason).
// Bundling them into a struct would rename the complexity, not reduce it.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_quiet_verification<Probe, ProbeFut, Sleep, SleepFut>(
    tracker: &ContradictionTracker,
    host: &str,
    probe: Probe,
    sleep: Sleep,
    now: impl Fn() -> i64,
    still_current: impl Fn() -> bool,
    on_verified: impl Fn(),
    on_contradicted: impl Fn(),
) where
    Probe: Fn() -> ProbeFut,
    ProbeFut: std::future::Future<Output = ProbeVerdict>,
    Sleep: Fn(Duration) -> SleepFut,
    SleepFut: std::future::Future<Output = ()>,
{
    if !tracker.try_start(host) {
        return;
    }
    let _in_flight = InFlightGuard { tracker, host };

    loop {
        if !still_current() {
            return;
        }
        let verdict = probe().await;
        if !still_current() {
            // The site changed out from under this cycle while the probe was
            // in flight. Whatever the reading says, it is not this cycle's
            // to act on any more.
            return;
        }
        match decide_persist_action(verdict, tracker, host, now()) {
            PersistAction::RecordVerified => {
                on_verified();
                return;
            }
            PersistAction::RecordContradicted => {
                on_contradicted();
                return;
            }
            PersistAction::None => {
                if verdict != ProbeVerdict::Contradicted {
                    // Inconclusive: not evidence in either direction. Nothing
                    // further to do — the next publish (or the panel, if it
                    // is open) gets the next chance to learn something.
                    return;
                }
                // A first (or still-too-soon) contradiction sighting: wait
                // out the confirmation gap ourselves and try again, rather
                // than leaving confirmation to whenever the panel next polls
                // or the next publish happens.
                sleep(std::time::Duration::from_secs(
                    crate::domain::verdict::CONTRADICTION_CONFIRM_GAP_SECS as u64
                        + CONFIRM_SLEEP_MARGIN_SECS,
                ))
                .await;
            }
        }
    }
}

/// Start the quiet background verification of a publish: the same probe
/// (records + HTTPS) and the same evidence gate `connect::commands::probe_domain`
/// runs for the settings panel, just not gated on the panel being open, and
/// never visible — no Job row, no `link_custom_domain` call. See
/// [`run_quiet_verification`] for the cycle itself (one probe now, a
/// confirming second one 60s+ later if the first contradicts) and why a
/// publish is "when it is needed."
///
/// `folder_path` is captured at spawn time; `still_current` re-checks it
/// against the LIVE `AppState::project_path()` before the probe runs and
/// again before any write, so a probe that outlives the folder it was
/// launched for — closed, or switched to a different project — writes into
/// nobody's `state.toml`.
///
/// Degrades to a no-op (logged) if `ContradictionTracker` is not managed —
/// should never happen in production; only reachable from a test harness
/// that does not call `register_shared_states`.
///
/// The orchestrator calls it in two places: for a good verdict its quick probe
/// couldn't confirm, and when a page on another host first answers, where this
/// is the only thing that writes the good verdict.
pub(crate) fn spawn_quiet_verification(
    app: &tauri::AppHandle,
    folder_path: &str,
    domain: String,
    dns_target: crate::plugins::types::DnsTarget,
) {
    use tauri::Manager;

    let tracker = match app.try_state::<std::sync::Arc<ContradictionTracker>>() {
        Some(t) => t.inner().clone(),
        None => {
            log::debug!(
                target: "dns",
                "ContradictionTracker not managed; skipping quiet verification for {}",
                domain
            );
            return;
        }
    };
    let app = app.clone();
    let folder_path = folder_path.to_string();
    tauri::async_runtime::spawn(async move {
        let folder_for_guard = folder_path.clone();
        let folder_for_verified = folder_path.clone();
        let folder_for_contradicted = folder_path.clone();
        let domain_for_probe = domain.clone();
        run_quiet_verification(
            &tracker,
            &domain,
            || async {
                super::probe::probe(&domain_for_probe, &dns_target)
                    .await
                    .verdict()
            },
            tokio::time::sleep,
            crate::domain::unix_now,
            move || {
                app.try_state::<crate::state::AppState>()
                    .and_then(|s| s.project_path())
                    .map(|p| p.to_string_lossy() == folder_for_guard)
                    .unwrap_or(false)
            },
            move || {
                if let Err(e) = crate::domain::config::record_dns_verified(&folder_for_verified) {
                    log::warn!(target: "dns", "quiet verification: failed to persist verified verdict: {}", e);
                }
            },
            move || {
                if let Err(e) =
                    crate::domain::config::record_dns_contradicted(&folder_for_contradicted)
                {
                    log::warn!(target: "dns", "quiet verification: failed to persist contradicted verdict: {}", e);
                }
            },
        )
        .await;
    });
}

#[cfg(test)]
mod persist_action_tests {
    use super::*;
    use crate::domain::verdict::CONTRADICTION_CONFIRM_GAP_SECS;

    #[test]
    fn a_confirmed_reading_always_records_verified() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Confirmed, &tracker, "example.org", 1_000),
            PersistAction::RecordVerified
        );
    }

    #[test]
    fn an_inconclusive_reading_never_writes_and_never_touches_the_tracker() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Inconclusive, &tracker, "example.org", 1_000),
            PersistAction::None
        );
        // Nothing pending — an inconclusive reading must not seed a
        // contradiction clock any more than it should spend one.
        assert!(!tracker.confirm("example.org", 1_000 + CONTRADICTION_CONFIRM_GAP_SECS));
    }

    #[test]
    fn a_single_contradiction_does_not_overturn() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_000),
            PersistAction::None,
            "the first sighting must not overturn a good verdict by itself"
        );
    }

    #[test]
    fn a_repeated_contradiction_confirms_and_overturns() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_000),
            PersistAction::None
        );
        // Too soon: still just the one sighting as far as the evidence gate cares.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_030),
            PersistAction::None
        );
        // 60s past the FIRST sighting: confirmed.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_060),
            PersistAction::RecordContradicted
        );
    }

    #[test]
    fn an_inconclusive_reading_between_two_contradictions_does_not_help_confirm_them() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_000),
            PersistAction::None
        );
        // A network hiccup lands between the two real contradictions.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Inconclusive, &tracker, "example.org", 1_030),
            PersistAction::None
        );
        // Still too soon relative to the FIRST contradiction, not the hiccup.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_050),
            PersistAction::None
        );
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_060),
            PersistAction::RecordContradicted
        );
    }

    #[test]
    fn a_confirmed_reading_clears_a_pending_contradiction() {
        // The domain answered correctly again before the second contradiction
        // arrived — the first sighting was a blip, not the start of a trend.
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_000),
            PersistAction::None
        );
        assert_eq!(
            decide_persist_action(ProbeVerdict::Confirmed, &tracker, "example.org", 1_010),
            PersistAction::RecordVerified
        );
        // The clock restarts: this "contradiction" is 60s+ after 1_010, but
        // if the FIRST one had survived it would already have confirmed by
        // 1_060. It does not, proving the earlier sighting was cleared.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "example.org", 1_060),
            PersistAction::None
        );
    }

    #[test]
    fn hosts_are_tracked_independently() {
        let tracker = ContradictionTracker::new();
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "a.example.org", 1_000),
            PersistAction::None
        );
        // A contradiction on a different host must not confirm `a.example.org`'s.
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "b.example.org", 1_060),
            PersistAction::None
        );
        assert_eq!(
            decide_persist_action(ProbeVerdict::Contradicted, &tracker, "a.example.org", 1_060),
            PersistAction::RecordContradicted
        );
    }
}

#[cfg(test)]
mod quiet_verification_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
    use std::sync::Arc;

    /// A fake clock the fake `sleep` advances, so the cycle's own gap-timing
    /// logic runs for real without a real 60-second wait.
    fn advancing_clock() -> (Arc<AtomicI64>, impl Fn() -> i64) {
        let clock = Arc::new(AtomicI64::new(1_000));
        let clock_read = clock.clone();
        (clock, move || clock_read.load(Ordering::SeqCst))
    }

    fn no_op_sleep(clock: Arc<AtomicI64>) -> impl Fn(Duration) -> std::future::Ready<()> {
        move |d: Duration| {
            clock.fetch_add(d.as_secs() as i64, Ordering::SeqCst);
            std::future::ready(())
        }
    }

    #[tokio::test]
    async fn two_contradictions_gap_apart_overturn_without_a_panel() {
        // The exact scenario a publish needs: nothing here ever touches
        // `probe_domain` or the settings panel.
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        let sleep = no_op_sleep(clock.clone());
        let verified = Arc::new(AtomicUsize::new(0));
        let contradicted = Arc::new(AtomicUsize::new(0));
        let (verified2, contradicted2) = (verified.clone(), contradicted.clone());

        run_quiet_verification(
            &tracker,
            "example.org",
            || std::future::ready(ProbeVerdict::Contradicted),
            sleep,
            now,
            || true,
            move || {
                verified2.fetch_add(1, Ordering::SeqCst);
            },
            move || {
                contradicted2.fetch_add(1, Ordering::SeqCst);
            },
        )
        .await;

        assert_eq!(verified.load(Ordering::SeqCst), 0);
        assert_eq!(contradicted.load(Ordering::SeqCst), 1, "the second, confirming probe must overturn");
    }

    /// What a publish to another host used to get wrong: the old host still
    /// answers, so the page is there, and the DNS doesn't point at the new one.
    #[tokio::test]
    async fn a_page_that_answers_while_the_dns_points_elsewhere_is_never_recorded_as_good() {
        use crate::domain::connect::probe::{DomainProbe, HttpsVerdict};
        use crate::domain::dns::RecordVerdict;
        use crate::plugins::types::DnsRecord;

        let reading = || DomainProbe {
            host: "blog.example.com".to_string(),
            zone: Some("example.com".to_string()),
            records: vec![RecordVerdict::Mismatched {
                expected: DnsRecord {
                    record_type: "CNAME".to_string(),
                    name: "blog".to_string(),
                    value: "someone.github.io".to_string(),
                    ttl: None,
                },
                actual: vec!["old-host.example.net".to_string()],
            }],
            https: HttpsVerdict::Answered { status: 200 },
            checked_at: 0,
        };
        let (clock, now) = advancing_clock();
        let verified = Arc::new(AtomicUsize::new(0));
        let verified2 = verified.clone();

        run_quiet_verification(
            &ContradictionTracker::new(),
            "blog.example.com",
            || std::future::ready(reading().verdict()),
            no_op_sleep(clock),
            now,
            || true,
            move || {
                verified2.fetch_add(1, Ordering::SeqCst);
            },
            || {},
        )
        .await;

        assert_eq!(verified.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_single_contradiction_stops_without_writing() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        // A probe that reports Contradicted once, then Confirmed — so if the
        // cycle DID loop again after the first sighting, it would see a
        // clean reading and neither overturn nor re-affirm should fire from
        // the first (unconfirmed) contradiction alone.
        let calls = Arc::new(AtomicUsize::new(0));
        let calls2 = calls.clone();
        let probe = move || {
            let n = calls2.fetch_add(1, Ordering::SeqCst);
            std::future::ready(if n == 0 { ProbeVerdict::Contradicted } else { ProbeVerdict::Inconclusive })
        };
        let contradicted = Arc::new(AtomicUsize::new(0));
        let contradicted2 = contradicted.clone();

        run_quiet_verification(
            &tracker,
            "example.org",
            probe,
            no_op_sleep(clock),
            now,
            || true,
            || {},
            move || {
                contradicted2.fetch_add(1, Ordering::SeqCst);
            },
        )
        .await;

        assert_eq!(contradicted.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_probe_finishing_after_the_site_switched_writes_nothing() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        let switched = Arc::new(AtomicBool::new(false));
        let switched2 = switched.clone();
        let verified = Arc::new(AtomicUsize::new(0));
        let contradicted = Arc::new(AtomicUsize::new(0));
        let (verified2, contradicted2) = (verified.clone(), contradicted.clone());

        run_quiet_verification(
            &tracker,
            "example.org",
            move || {
                // The site switches WHILE this probe is "in flight" — modeled
                // by flipping the flag as a side effect of the probe future
                // resolving, before `still_current` is re-checked.
                switched2.store(true, Ordering::SeqCst);
                std::future::ready(ProbeVerdict::Confirmed)
            },
            no_op_sleep(clock),
            now,
            move || !switched.load(Ordering::SeqCst),
            move || {
                verified2.fetch_add(1, Ordering::SeqCst);
            },
            move || {
                contradicted2.fetch_add(1, Ordering::SeqCst);
            },
        )
        .await;

        assert_eq!(verified.load(Ordering::SeqCst), 0, "a confirmed reading must not write once the site has switched");
        assert_eq!(contradicted.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_site_switch_before_the_first_probe_never_even_probes() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        let probed = Arc::new(AtomicUsize::new(0));
        let probed2 = probed.clone();

        run_quiet_verification(
            &tracker,
            "example.org",
            move || {
                probed2.fetch_add(1, Ordering::SeqCst);
                std::future::ready(ProbeVerdict::Confirmed)
            },
            no_op_sleep(clock),
            now,
            || false,
            || {},
            || {},
        )
        .await;

        assert_eq!(probed.load(Ordering::SeqCst), 0);
    }

    // ------------------------------------------------------------------
    // One verification per host at a time.
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn a_second_start_while_the_first_is_sleeping_does_not_probe() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();

        // Simulates a first cycle that is currently running — specifically,
        // asleep between its first Contradicted probe and its confirming
        // second one, the exact window this guards. Claiming the slot
        // directly (rather than actually driving a first
        // `run_quiet_verification` concurrently) is deliberate: what is
        // under test is entirely what the SECOND caller sees, which does not
        // depend on how the first one is spending its turn.
        assert!(tracker.try_start("example.org"));

        let probed = Arc::new(AtomicUsize::new(0));
        let probed2 = probed.clone();
        run_quiet_verification(
            &tracker,
            "example.org",
            move || {
                probed2.fetch_add(1, Ordering::SeqCst);
                std::future::ready(ProbeVerdict::Confirmed)
            },
            no_op_sleep(clock),
            now,
            || true,
            || {},
            || {},
        )
        .await;

        assert_eq!(
            probed.load(Ordering::SeqCst),
            0,
            "a second start for a host already in flight must not probe at all"
        );
    }

    #[tokio::test]
    async fn a_different_host_is_not_blocked_by_one_already_in_flight() {
        let tracker = ContradictionTracker::new();
        assert!(tracker.try_start("a.example.org"));

        let (clock, now) = advancing_clock();
        let probed = Arc::new(AtomicUsize::new(0));
        let probed2 = probed.clone();
        run_quiet_verification(
            &tracker,
            "b.example.org",
            move || {
                probed2.fetch_add(1, Ordering::SeqCst);
                std::future::ready(ProbeVerdict::Confirmed)
            },
            no_op_sleep(clock),
            now,
            || true,
            || {},
            || {},
        )
        .await;

        assert_eq!(probed.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn the_slot_is_released_when_a_cycle_finishes_so_a_later_one_can_run() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        run_quiet_verification(
            &tracker,
            "example.org",
            || std::future::ready(ProbeVerdict::Confirmed),
            no_op_sleep(clock),
            now,
            || true,
            || {},
            || {},
        )
        .await;

        assert!(
            tracker.try_start("example.org"),
            "a finished cycle must release its host — a later publish needs to be able to start one"
        );
    }

    #[tokio::test]
    async fn the_slot_is_released_even_when_the_site_switched_before_probing() {
        let tracker = ContradictionTracker::new();
        let (clock, now) = advancing_clock();
        run_quiet_verification(
            &tracker,
            "example.org",
            || std::future::ready(ProbeVerdict::Confirmed),
            no_op_sleep(clock),
            now,
            || false,
            || {},
            || {},
        )
        .await;

        assert!(
            tracker.try_start("example.org"),
            "the slot must be released even on the exit path that never probed"
        );
    }
}
