//! Is the user's site actually being served — and if not, whose turn is it?
//!
//! moss owns the outcome the user asked for: open a folder that publishes to
//! OnionPress, publish it, and have the site be live. Nobody should have to
//! know that a Snowflake proxy went away while the laptop slept. So while such
//! a folder is open, moss watches whether the site is being served and drives
//! a recovery when the stack has demonstrably failed to drive its own.
//!
//! ## The watch belongs to the open folder
//!
//! Launching moss starts nothing here. The watch is a task owned by the folder
//! session ([`watch`]): it starts when a folder opens and dies with it, and on
//! every tick it asks afresh whether that folder's host is OnionPress
//! ([`is_onionpress_host`]) — nothing stores the answer, so a host change in
//! the settings tab needs no bookkeeping, only a [`wake`]. A folder hosted
//! elsewhere gets a dormant watch that never probes. Opening an
//! OnionPress-hosted one warms the stack straight away, so the status is live
//! and the first publish is fast, instead of leaving a down stack alone until
//! [`SELF_HEAL_GRACE`] has run out.
//!
//! What this gives up, on purpose: a published onion site is not revived while
//! its folder is closed — its container watchdog and the vendor menu bar app
//! own it then (the OnionPress plugin's decision record covers the
//! trade). moss still never stops the stack: closing a folder leaves a serving
//! site serving.
//!
//! Decision numbers here are the OnionPress plugin's own, kept in its
//! plugin directory. This repository's own decision with the same number, about
//! where the plugin engine ships, is a different decision and governs nothing
//! here.
//!
//! This is **subsidiarity, not failover**. OnionPress heals itself
//! first, and it is better at it: its watchdog sits inside the container, sees
//! Tor's control port, and can restart a wedged pluggable transport without
//! touching anything else. moss cannot see any of that. So the work belongs to
//! OnionPress wherever OnionPress is capable — but the responsibility never
//! transfers, which has two consequences this module is built around:
//!
//! - **Awareness is unconditional while the folder is open.** moss observes
//!   the serving state while everything is healthy, not only after something
//!   has gone wrong. A design that starts watching at the first failure has
//!   already lost the timeline it needs to tell "the stack is recovering" from
//!   "the stack has given up".
//! - **Intervention is not.** Every rung of OnionPress's own escalation ladder
//!   gets to run to completion first. Its ladder tops out at a Tor process
//!   restart 420 s into an outage, with a 300 s cooldown behind it, so moss's
//!   first move lands no earlier than [`SELF_HEAL_GRACE`] — after the stack's
//!   last move has had time to work. Racing it would produce two supervisors
//!   restarting the same Tor, which is worse than either alone.
//!
//! ## What moss is allowed to do
//!
//! Only what OnionPress already exposes: `onionpress start` and, one rung up,
//! `onionpress quit` + `start` — the same verbs the user's menu bar app runs.
//! moss reaches into no container, edits no torrc, and above all **mints no
//! keys**. The vanity `.onion` address is the stack's, and it survives every
//! rung of this because no rung can create one; a recovery that handed the user
//! a new address would be a far worse outcome than a site that is briefly down.
//! See [`crate::system::stack_install::recovery_argv`], which is the whole
//! surface, and the test that pins it.
//!
//! ## Silent by default
//!
//! The user publishes; the stack heals. Every observation and every recovery is
//! a log line and nothing else. The only user-visible consequence is the one
//! they asked for: the publish surface eventually says the site is live.
//!
//! ## Why this polls, and why that is cheap
//!
//! There is nothing to subscribe to: the receiver has a `/status` route and no
//! push channel. One loopback GET at [`IDLE_TICK`] while the site is serving is
//! the entire steady-state cost — the same request the settings tab already
//! makes when you look at it. The cadence tightens to [`ATTENTIVE_TICK`] only
//! around a publish, when the answer is changing and someone is watching, and
//! goes to [`ABSENT_TICK`] when the stack is not even installed or the open
//! folder publishes elsewhere. Nothing here schedules a wake: these are
//! ordinary timers, so a sleeping machine simply does not tick.

use crate::system::stack_install::{RecoveryTier, ServingProbe};

/// The publish-verification slot, a pure
/// fold answering "is the site actually serving THIS publish?". The wiring
/// below arms it, feeds it, and announces its transitions.
/// The cross-process half of the publish lease: the file a terminal publish
/// writes and this process reads back into the policy's field.
mod activity;
pub mod verify;
pub use verify::{
    PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState, VerifyTransition,
    STACK_DOWN_CODE,
};
use verify::VERIFY_TERMINAL_ELAPSED;

// ── Cadence ────────────────────────────────────────────────────────────────

/// Steady state: the site is serving, or the stack is up and has no verdict.
pub const IDLE_TICK: std::time::Duration = std::time::Duration::from_secs(300);
/// The site is NOT serving. Faster, because the timeline now matters — it is
/// what decides when moss's turn arrives — but still nowhere near a busy poll.
pub const WATCHFUL_TICK: std::time::Duration = std::time::Duration::from_secs(60);
/// Around a publish: someone is looking at a surface that says "checking".
pub const ATTENTIVE_TICK: std::time::Duration = std::time::Duration::from_secs(20);
/// No stack on this machine. Re-checked rarely, and it is a `stat`, not a GET.
pub const ABSENT_TICK: std::time::Duration = std::time::Duration::from_secs(1800);
/// Right after a publish armed verification: the answer is changing second by
/// second and a surface says "checking", so probe at 5s for the first
/// [`VERIFYING_WINDOW`] — a healthy re-publish verifies on the first probe.
pub const VERIFYING_TICK: std::time::Duration = std::time::Duration::from_secs(5);
/// How long the 5s cadence holds after arming, in monotonic seconds.
pub const VERIFYING_WINDOW: u64 = 120;

// ── When moss's turn arrives ───────────────────────────────────────────────

/// How long a site may be un-served before moss intervenes at all.
///
/// Deliberately longer than OnionPress's own ladder: transport restart at
/// 180 s, Tor process restart at 420 s, 300 s cooldown behind that. 15 minutes
/// means the container watchdog has run its last rung AND been given time for
/// it to take effect. Anything shorter makes moss a competing supervisor.
pub const SELF_HEAL_GRACE: u64 = 900;
/// Between moss's own interventions. Long, because each one costs the user a
/// restart of everything and because the stack keeps working the problem
/// throughout.
pub const INTERVENTION_COOLDOWN: u64 = 1800;
/// Interventions allowed in [`INTERVENTION_WINDOW`] before moss stops trying.
///
/// A stack that is still un-served after three moss-driven restarts is not
/// failing at something a restart fixes — it is a restricted network, a dead
/// bridge, no network at all. Restarting it every half hour forever would burn
/// the user's battery to no effect and hide the real state. moss keeps
/// WATCHING (the verdict stays honest); it just stops pulling the lever.
pub const MAX_INTERVENTIONS: usize = 3;
pub const INTERVENTION_WINDOW: u64 = 3 * 3600;
/// How long after a publish starts the cadence stays attentive, and — more
/// importantly — how long intervention stays suppressed. A lease, not a flag:
/// a publish that dies without telling anyone must not disable recovery for
/// the rest of the session.
///
/// Owned by `stack_activity`, which is also where a lease is WRITTEN, because
/// the writer can be a `moss deploy` in a terminal — a different process from
/// this one — and a lease is only honoured if both sides mean the same window.
pub use moss_build::deploy::stack_activity::PUBLISH_LEASE;

// ── The state being decided over ───────────────────────────────────────────

/// What one probe saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observation {
    /// No stack staged on this machine — nothing to supervise.
    NotInstalled,
    /// Installed, but the receiver is not answering on any loopback port.
    Down,
    /// The receiver answered; the probe carries its whole `/status` view.
    /// `reachable` is ITS verdict on whether the site is fetchable over Tor:
    /// `None` means it has no verdict yet (an older receiver, or its
    /// dual-probe check has not completed a cycle).
    Up(ServingProbe),
}

/// moss's answer to the only question the user asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Serving {
    /// Confirmed: a real Tor-routed fetch of the site succeeded.
    Yes,
    /// Confirmed otherwise: the stack is down, or the receiver says the site
    /// is not fetchable.
    No,
    /// No verdict. NEVER collapse this into either answer — see below.
    Unknown,
}

/// The policy. Pure: every decision is a function of observations and a clock
/// passed in, so the ladder can be tested without a stack, a network or a wait.
#[derive(Debug, Default)]
pub struct Supervisor {
    verdict: Option<Serving>,
    /// When the current un-served stretch began. `None` while serving — and
    /// also while UNKNOWN, because a stretch moss cannot see the start of is
    /// not a stretch it may act on.
    not_serving_since: Option<u64>,
    /// Stamps of moss's own interventions, for the cooldown and the give-up
    /// rule.
    interventions: Vec<u64>,
    /// Whether moss has already intervened during THIS un-served stretch,
    /// which is what promotes the next rung from `start` to `quit`+`start`.
    intervened_this_outage: bool,
    /// Intervention is suppressed and the cadence is attentive until this
    /// stamp. Set by a publish.
    publish_lease_until: u64,
    installed: bool,
    /// Latched so the give-up decision is logged once, not every tick.
    gave_up: bool,
    /// The publish being verified, when one is. Single slot, newest-wins:
    /// the local receiver serves one site, so a re-publish during checking
    /// simply replaces the target. Note on ids: plugin generation ids are
    /// `moss-<unix_seconds>`, so two publishes in one second collide
    /// harmlessly — equal ids still match the same serving generation.
    /// The slot's own fold lives in [`verify`].
    verify: Option<verify::VerifyTarget>,
}

impl Supervisor {
    pub fn verdict(&self) -> Serving {
        self.verdict.unwrap_or(Serving::Unknown)
    }

    /// A publish is starting. Two effects, both leased: watch closely, and do
    /// not restart the stack out from under the bytes being uploaded.
    ///
    /// Pure, and only half the story: the publish that must not be
    /// interrupted can belong to another process. See [`activity`].
    pub fn note_publish(&mut self, now: u64) {
        self.publish_lease_until = now + PUBLISH_LEASE;
    }

    /// Adopt a lease taken by SOMEONE ELSE — a `moss deploy` in a terminal,
    /// read off disk by [`activity::adopt`]. Monotonic, so a stale file never
    /// shortens an in-flight local publish, and the fold below still reads
    /// one number without caring who wrote it.
    pub fn extend_publish_lease(&mut self, until: u64) {
        self.publish_lease_until = self.publish_lease_until.max(until);
    }

    /// Fold in one observation and say whether it is moss's turn to act.
    ///
    /// Returns the rung to run, or `None` — which is the answer almost every
    /// time, including most of the time the site is down.
    pub fn observe(&mut self, now: u64, obs: &Observation) -> Option<RecoveryTier> {
        let serving = match obs {
            Observation::NotInstalled => Serving::Unknown,
            Observation::Down => Serving::No,
            Observation::Up(p) => match p.reachable {
                Some(true) => Serving::Yes,
                Some(false) => Serving::No,
                // The receiver is up but has no verdict. moss must not
                // manufacture one: an older receiver never sends the field, so
                // treating this as "not serving" would restart a perfectly
                // healthy stack every SELF_HEAL_GRACE, forever, on every
                // machine running it.
                None => Serving::Unknown,
            },
        };
        self.installed = !matches!(obs, Observation::NotInstalled);
        self.verdict = Some(serving);

        if serving != Serving::No {
            // Recovered, or we stopped being able to tell. Either way the
            // outage clock is void — a later `No` starts a fresh stretch, and
            // the next rung starts from the bottom again.
            self.clear_outage();
            return None;
        }

        let since = *self.not_serving_since.get_or_insert(now);

        // Never restart the stack while a publish is moving bytes through it.
        if now < self.publish_lease_until {
            return None;
        }
        // OnionPress's ladder owns this window. This is the subsidiarity rule
        // in one line.
        if now.saturating_sub(since) < SELF_HEAL_GRACE {
            return None;
        }
        self.interventions
            .retain(|t| now.saturating_sub(*t) < INTERVENTION_WINDOW);
        if self.interventions.len() >= MAX_INTERVENTIONS {
            self.gave_up = true;
            return None;
        }
        if let Some(last) = self.interventions.last() {
            if now.saturating_sub(*last) < INTERVENTION_COOLDOWN {
                return None;
            }
        }

        self.interventions.push(now);
        let tier = if self.intervened_this_outage {
            RecoveryTier::Restart
        } else {
            RecoveryTier::Start
        };
        self.intervened_this_outage = true;
        Some(tier)
    }

    /// Forget the current un-served stretch: the next `No` starts a fresh one
    /// with the whole grace window and the bottom rung. The intervention
    /// stamps stay — the rate limit is on moss, not on one stretch.
    ///
    /// Called by `observe` on recovery, and by a watch that is just starting
    /// on a folder, because a stretch that began under a previous open (or
    /// never ended because the watch died with its folder) is not one this
    /// watch has seen the start of.
    pub fn clear_outage(&mut self) {
        self.not_serving_since = None;
        self.intervened_this_outage = false;
        self.gave_up = false;
    }

    /// True once moss has stopped pulling the lever for this outage. Watching
    /// continues; only intervening stops.
    pub fn gave_up(&self) -> bool {
        self.gave_up
    }

    /// How long to wait before the next probe.
    pub fn next_tick(&self, now: u64) -> std::time::Duration {
        let base = if !self.installed {
            ABSENT_TICK
        } else if now < self.publish_lease_until {
            ATTENTIVE_TICK
        } else {
            match self.verdict() {
                Serving::No => WATCHFUL_TICK,
                _ => IDLE_TICK,
            }
        };
        // A pending verification tightens the cadence and never loosens it:
        // 5s through the first VERIFYING_WINDOW, then the publish lease keeps
        // it attentive, then watchful for as long as the slot is pending —
        // including after the terminal, because the diagnosis keeps watching.
        let Some(v) = &self.verify else { return base };
        // A slot holding a CONFIRMED claim is not pending: it watches for the
        // claim's revocation, which is exactly what the base cadence already
        // does. Tightening here would make the steady-state cost of a healthy
        // published site 5× what this module's header promises, permanently,
        // in exchange for learning about an outage a few minutes sooner than
        // the ladder that acts on it ever could.
        if v.holds_live_claim() {
            return base;
        }
        let verify = if now.saturating_sub(v.armed_at_mono) < VERIFYING_WINDOW {
            VERIFYING_TICK
        } else if now < self.publish_lease_until {
            ATTENTIVE_TICK
        } else {
            WATCHFUL_TICK
        };
        base.min(verify)
    }
}

// ── The live wiring ────────────────────────────────────────────────────────

static SUPERVISOR: std::sync::Mutex<Option<Supervisor>> = std::sync::Mutex::new(None);

fn with_supervisor<T>(f: impl FnOnce(&mut Supervisor) -> T) -> T {
    let mut guard = SUPERVISOR.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Supervisor::default))
}

/// Monotonic seconds since the first call. Only the differences matter, and a
/// wall clock that jumps (a laptop waking, an NTP step) would make an outage
/// look hours long or negative.
fn now_secs() -> u64 {
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BASE.get_or_init(std::time::Instant::now).elapsed().as_secs()
}

/// Unix seconds. Wall clock, for the two verification facts that must survive
/// a relaunch: elapsed-since-deploy and the receiver's verdict freshness stamp.
fn wall_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parse an ISO-8601 stamp (the plugin's `deployed_at`, persisted as
/// `last_deployment_at`) into unix seconds.
fn parse_wall_secs(iso: &str) -> Option<u64> {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|d| d.timestamp().max(0) as u64)
}

/// Wake the watch so its next probe is immediate rather than up to a tick
/// away. A publish arming verification wakes it (a healthy re-publish then
/// verifies in about a second), and so does a host change in the settings tab
/// (the watch derives the host per tick, so this is what turns a switch to
/// OnionPress into a warm-up now rather than within [`ABSENT_TICK`]).
pub fn wake() {
    waker().notify_waiters();
}

fn waker() -> &'static tokio::sync::Notify {
    static WAKE: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
    WAKE.get_or_init(tokio::sync::Notify::new)
}

/// One observation, off the async runtime (it stats a path and makes a
/// loopback request with its own timeout).
fn observe_now() -> Observation {
    let Ok(stack_dir) = crate::system::stack_install::onionpress_stack_dir() else {
        return Observation::NotInstalled;
    };
    if !crate::system::stack_install::is_installed(&stack_dir) {
        return Observation::NotInstalled;
    }
    let probe = crate::system::stack_install::serving_probe();
    if probe.running {
        Observation::Up(probe)
    } else {
        Observation::Down
    }
}

/// Does this folder publish to the Tor stack? The one host predicate this
/// module uses — for the watch, the publish pre-flight and the verify slot —
/// and it is the Publish routing rule itself
/// ([`crate::deploy::current_deploy_target`]), because the watch exists to make
/// Publish's outcome true. Reads config; writes nothing.
pub fn is_onionpress_host(folder_path: &str) -> bool {
    crate::deploy::current_deploy_target(folder_path)
        == crate::system::stack_install::ONIONPRESS_CHANNEL_ID
}

/// Watch the site this folder publishes, for as long as the folder is open.
///
/// Folder-scoped by construction: the task ends when the session's cancel
/// token fires, and a session exists only for an open folder, so nothing can
/// start a watch from app launch. One folder is open at a time and
/// opening a folder retires the previous session first,
/// so at most one watch feeds the supervisor.
pub fn watch(
    app: tauri::AppHandle,
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
) {
    tauri::async_runtime::spawn(run(app, session));
}

async fn run(
    app: tauri::AppHandle,
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
) {
    let folder = session.folder.to_string_lossy().into_owned();
    let mut was_hosted = false;
    loop {
        let hosted = {
            let folder = folder.clone();
            tokio::task::spawn_blocking(move || is_onionpress_host(&folder))
                .await
                .unwrap_or(false)
        };
        let tick = if hosted {
            if !was_hosted {
                log::info!("[stack-serving] the open folder publishes to OnionPress — watching");
                // A stretch that began under a previous open is not one this
                // watch saw the start of; and the warm-up below is not an
                // intervention, so a stack it has just brought up must get
                // the whole grace window before the ladder can restart it.
                with_supervisor(|s| s.clear_outage());
                tokio::select! {
                    _ = warm_up(&app) => {}
                    _ = session.cancel.cancelled() => break,
                }
            }
            was_hosted = true;
            observe_and_act(&app).await
        } else {
            if was_hosted {
                log::info!("[stack-serving] the open folder no longer publishes to OnionPress — idle");
            }
            was_hosted = false;
            ABSENT_TICK
        };

        tokio::select! {
            _ = tokio::time::sleep(tick) => {}
            _ = waker().notified() => {}
            _ = session.cancel.cancelled() => break,
        }
    }
    log::info!("[stack-serving] folder closed — watch stopped");
}

/// Bring the stack up on open, before anyone asks it for anything, through
/// the stack's own start + provision path: one probe when it is up, a pinned
/// update when the staged copy is behind, a no-op when nothing is installed
/// (Settings is the only install path). Skipped while an install holds the
/// machine lock, for the same reason the ladder skips.
async fn warm_up(app: &tauri::AppHandle) {
    use tauri::Manager;
    if crate::system::stack_install::install_in_progress() {
        log::info!("[stack-serving] a stack install/update is in progress — no warm-up");
        return;
    }
    let state = app.state::<crate::state::AppState>();
    match crate::system::stack_install::ensure_onionpress_ready(app.clone(), state).await {
        Ok(status) if !status.installed => {
            log::info!("[stack-serving] OnionPress is not installed — nothing to warm up")
        }
        Ok(_) => log::info!("[stack-serving] OnionPress is ready"),
        Err(e) => log::warn!("[stack-serving] could not warm up OnionPress on open: {e}"),
    }
}

/// One tick: probe, fold, announce, and take moss's turn if it has come.
/// Returns how long to wait before the next one.
async fn observe_and_act(app: &tauri::AppHandle) -> std::time::Duration {
    let obs = tokio::task::spawn_blocking(observe_now)
        .await
        .unwrap_or(Observation::NotInstalled);
    let now = now_secs();
    let now_wall = wall_secs();
    // A `moss deploy` in a terminal may be mid-upload right now; its lease is
    // on disk, not in this process. Read before the fold that could restart
    // the stack under it.
    activity::adopt(now);
    let (action, transition, tick, gave_up) = with_supervisor(|s| {
        let action = s.observe(now, &obs);
        let transition = s.observe_verification(now, now_wall, &obs);
        (action, transition, s.next_tick(now), s.gave_up())
    });

    if let Some(t) = transition {
        verify::announce(app, t);
    }

    if let Some(tier) = action {
        if crate::system::stack_install::install_in_progress() {
            // An install or pinned update holds the machine lock, so the
            // receiver being down right now is the rotation itself, not a
            // fault — and a recovery queued behind that lock would land
            // after the update and bounce the healthy new stack.
            log::info!(
                "[stack-serving] a stack install/update is in progress — skipping {tier:?}"
            );
        } else {
            log::warn!(
                "[stack-serving] the site has not been served for at least {SELF_HEAL_GRACE}s \
                 and OnionPress has not recovered it — moss is running {tier:?}"
            );
            match run_recovery(app, tier).await {
                Ok(()) => log::info!("[stack-serving] recovery {tier:?} completed"),
                Err(e) => log::error!("[stack-serving] recovery {tier:?} failed: {e}"),
            }
        }
    } else if gave_up {
        log::error!(
            "[stack-serving] the site is still not being served after {MAX_INTERVENTIONS} \
             moss-driven recoveries — no longer intervening, still watching"
        );
    }

    tick
}

/// Run one rung of the ladder off the async runtime.
async fn run_recovery(app: &tauri::AppHandle, tier: RecoveryTier) -> Result<(), String> {
    let registry = detached_registry(app);
    tokio::task::spawn_blocking(move || crate::system::stack_install::recover(tier, &registry))
        .await
        .unwrap_or_else(|e| Err(format!("recovery task join failed: {e}")))
}

/// Deploy-pipeline hook: arm verification for a plugin publish that just
/// committed. Called from `deploy_site_body`'s success arm, on the same proof
/// the shared driver records a landing on — the plugin reported success WITH a
/// deployment — and after the driver has recorded it. Only OnionPress publishes
/// carrying a generation enter the machine; every other target (moss hosting,
/// GitHub Pages, prebuilt) passes through and keeps its existing meaning of
/// `Complete`.
///
/// Renews the publish lease (the verification window is part of the publish),
/// announces the `checking` transition, and wakes the
/// watch for an immediate first probe.
pub fn begin_deploy_verification(
    app: &tauri::AppHandle,
    folder_path: &str,
    deployment: &crate::plugins::types::DeploymentInfo,
) {
    if deployment.method != crate::system::stack_install::ONIONPRESS_CHANNEL_ID {
        return;
    }
    let Some(generation) = deployment.metadata.get("generation") else {
        return;
    };
    let now = now_secs();
    let deployed_at_wall = parse_wall_secs(&deployment.deployed_at).unwrap_or_else(wall_secs);
    activity::note_publish_now(now);
    let transition = with_supervisor(|s| {
        s.arm_verification(
            now,
            generation.to_string(),
            deployment.url.to_string(),
            folder_path.to_string(),
            deployed_at_wall,
            false,
            PublishVerdictOrigin::Publish,
        )
    });
    if let Some(verdict) = transition {
        log::info!("[stack-serving] verifying publish {generation} at {}", deployment.url);
        // See `verify::announce`'s own comment: PublishVerdict always goes
        // through the all-webviews emitter.
        crate::events::emit_moss_event_all(app, crate::events::MossEvent::PublishVerdict(verdict));
    }
    wake();
}

/// Hook for `deploy_site`: the publish guard has
/// just emitted `Complete` for a result whose verification may still be
/// running. When THIS successful publish is the one in the slot, emit
/// `Verifying` after it — the frontend renders the LAST stage, so no surface
/// settles green at commit; the green moment arrives via `PublishVerdict`.
/// The guard and its other callers stay untouched; the ≤1-frame `Complete`
/// is the accepted residual.
pub fn emit_verifying_stage(app: &tauri::AppHandle, result: &crate::plugins::types::DeployResult) {
    let Some(gen) = with_supervisor(|s| s.verifying_generation()) else {
        return;
    };
    let crate::plugins::types::DeployResult::Completed { result: r } = result else {
        return;
    };
    let this_publish = r.success
        && r.deployment
            .as_ref()
            .and_then(|d| d.metadata.get("generation"))
            .is_some_and(|g| *g == gen);
    if this_publish {
        use crate::deploy::progress::DeploySink;
        crate::deploy::app_seam::for_app(app).stage(
            crate::deploy::progress::DeployStage::Verifying,
            0,
            0,
            &crate::infra::app_advisory::t("uploaded_checking_live"),
        );
    }
}

/// Pull the current verification state, for the frontend's mount-time drain
/// (reload survival): `checking`/`unreachable` repaint the resume surface;
/// `None` (idle, or verified) paints nothing.
///
/// Takes a `target` parameter for the email composer, a separate
/// webview with no path to `deploy-handler.ts`'s in-memory state — every
/// other target still reads the OnionPress supervisor slot as before.
#[tauri::command]
#[specta::specta]
pub fn get_publish_verdict(
    target: PublishTarget,
    folder_path: String,
) -> Option<PublishVerdict> {
    route_publish_verdict(target, || {
        crate::infra::folder_state::session_for(std::path::Path::new(&folder_path))?
            .extension::<crate::infra::folder_state::DesktopFolderState>()
            .latest_moss_verdict()
    })
}

/// The routing behind [`get_publish_verdict`], carved out so a unit test can
/// supply the moss branch without a live `tauri::State`.
fn route_publish_verdict(
    target: PublishTarget,
    moss_stash: impl FnOnce() -> Option<PublishVerdict>,
) -> Option<PublishVerdict> {
    match target {
        PublishTarget::Moss => moss_stash(),
        _ => with_supervisor(|s| s.publish_verdict()),
    }
}

/// Re-arm the serving watch on folder open, for either of the two states a
/// persisted OnionPress deployment can be in.
///
/// **Still unverified** — the original case. Idempotent: a slot already
/// holding that generation is left untouched. Displayed elapsed continues from
/// `last_deployment_at`; the in-process arm grace starts fresh, so a relaunch
/// cannot flash the terminal before a probe cycle has run. A site that came up
/// while moss was closed goes live on the first resumed probe.
///
/// **Already verified** — armed live-latched, announcing nothing. This is the
/// half that makes the live claim survivably honest: `last_verified_generation`
/// is what the rail paints a published site from, so without a watch here a
/// moss relaunched after the stack died would re-assert "live" out of a file
/// with nothing able to contradict it. Arming costs one loopback GET at the
/// idle cadence and buys the claim an answer.
#[tauri::command]
#[specta::specta]
pub async fn resume_publish_verification(
    app: tauri::AppHandle,
    folder_path: String,
) -> Result<(), String> {
    let config = crate::domain::config::get_domain_config(&folder_path)?;
    // moss hosting resumes via its own fire-and-forget burst below.
    if let Some(session) = crate::infra::folder_state::session_for(std::path::Path::new(&folder_path)) {
        crate::deploy::app_seam::resume_moss_verification(&app, &session, &folder_path, &config);
    }

    let (generation, already_live) = match verify::pending_verification(&config) {
        Some(g) => (g, false),
        None => match verify::verified_generation(&config) {
            Some(g) => (g, true),
            None => return Ok(()),
        },
    };
    if !is_onionpress_host(&folder_path) {
        // The slot arms off `deploy_method` alone; the watch probes only for
        // the Publish routing rule. A hand-edited config can split the two,
        // and then this verdict never leaves "checking".
        log::warn!(
            "[stack-serving] this folder has an OnionPress publish to verify but does not \
             resolve to OnionPress as its host — the watch will not probe it"
        );
    }
    let url = config
        .site_url
        .clone()
        .or(config.last_deployment_url.clone())
        .unwrap_or_default();
    let deployed_at_wall = config
        .last_deployment_at
        .as_deref()
        .and_then(parse_wall_secs)
        .unwrap_or_else(wall_secs);
    let now = now_secs();
    let transition = with_supervisor(|s| {
        s.arm_verification(
            now,
            generation,
            url,
            folder_path,
            deployed_at_wall,
            already_live,
            PublishVerdictOrigin::Resume,
        )
    });
    if let Some(verdict) = transition {
        log::info!(
            "[stack-serving] resuming verification of publish {} after relaunch",
            verdict.generation
        );
        crate::events::emit_moss_event_all(&app, crate::events::MossEvent::PublishVerdict(verdict));
    }
    // Wake either way: a live-latched arm announces nothing, but the whole
    // point of it is the probe, and waiting up to IDLE_TICK for the first one
    // would leave a dead site painted green for five minutes after open.
    wake();
    Ok(())
}

/// Pre-flight a publish, if this project publishes to the Tor stack at all.
///
/// The host check lives here rather than at the call site because it is part of
/// this module's policy: moss owns the serving outcome for OnionPress sites
/// and for nothing else, so every other host must pass through untouched.
pub async fn preflight_publish(app: &tauri::AppHandle, folder_path: &str) {
    if !is_onionpress_host(folder_path) {
        return;
    }
    preflight(app).await;
}

/// Before a publish moves any bytes: make the stack ready, and if it has been
/// un-served long enough that it is moss's turn, take that turn NOW rather
/// than on the watch's next tick — the user is standing right here.
///
/// Best-effort by construction. It returns nothing and fails nothing: the
/// plugin's own "No running OnionPress found" is still the failure surface for
/// a publish that genuinely cannot proceed, and adding a second one here would
/// mean a publish could be refused by a pre-flight the user never asked for.
pub async fn preflight(app: &tauri::AppHandle) {
    let now = now_secs();
    // Asked BEFORE this publish writes its own lease, because the two cannot
    // be told apart afterwards: the file holds one number, not one per
    // publisher. A lease already standing here belongs to somebody else's
    // publish — a `moss deploy` in a terminal — and the whole point of it is
    // that this process must not restart the stack under those bytes.
    let foreign_publish = activity::lease_active();
    activity::note_publish_now(now);

    // Delegate first: `ensure_onionpress_ready` is the stack's own start +
    // provision path. On a healthy, up-to-date stack it is one loopback probe;
    // when the staged app is behind the release moss pins it also applies that
    // update here, once per pin per session — the one publish that
    // lands on a stale stack pays the download, every later one probes.
    {
        use tauri::Manager;
        let state = app.state::<crate::state::AppState>();
        if let Err(e) = crate::system::stack_install::ensure_onionpress_ready(app.clone(), state).await
        {
            log::warn!("[stack-serving] publish pre-flight could not make OnionPress ready: {e}");
        }
    }

    let obs = tokio::task::spawn_blocking(observe_now)
        .await
        .unwrap_or(Observation::NotInstalled);
    // `note_publish` above suppresses intervention for the whole lease, which
    // is right during the upload and wrong right here — this runs BEFORE any
    // bytes move, so a restart now costs nothing. Ask the ladder with the
    // lease lifted, then put it back. The fold still runs when somebody
    // else's publish holds the lease, because its verdict is what the surface
    // reports; only the ACTION is dropped.
    let action = with_supervisor(|s| {
        let lease = std::mem::take(&mut s.publish_lease_until);
        let action = s.observe(now, &obs);
        s.publish_lease_until = lease;
        action
    });
    if foreign_publish {
        if action.is_some() {
            log::info!(
                "[stack-serving] pre-flight: another moss process is publishing — \
                 not restarting the stack under it"
            );
        }
        return;
    }
    if let Some(tier) = action {
        log::warn!("[stack-serving] pre-flight: the site is not being served — running {tier:?}");
        if let Err(e) = run_recovery(app, tier).await {
            log::error!("[stack-serving] pre-flight recovery failed: {e}");
        }
    }
}

/// The app-global [`DetachedRegistry`](crate::system::detached_registry::DetachedRegistry)
/// a recovery reports its progress through.
fn detached_registry(
    app: &tauri::AppHandle,
) -> std::sync::Arc<crate::system::detached_registry::DetachedRegistry> {
    use tauri::Manager;
    app.state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>()
        .inner()
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A publish in ANOTHER process must not be restarted out from under.
    ///
    /// A `moss deploy` in a terminal writes the lease, and a moss window left
    /// open must not take its turn mid-upload. These are the two halves that
    /// can be tested without a machine: the clock conversion, and the fold
    /// reading a lease it did not write.
    #[test]
    fn a_lease_written_by_another_process_suppresses_the_ladder() {
        // Wall-clock lease → monotonic. 200s of wall time left is 200s of
        // monotonic time left, whatever this process's base happens to be.
        assert_eq!(activity::in_local_clock(1_400, 1_200, 50_000), Some(50_200));
        // Already expired, and exactly expired, extend nothing.
        assert_eq!(activity::in_local_clock(1_200, 1_200, 50_000), None);
        assert_eq!(activity::in_local_clock(1_100, 1_200, 50_000), None);

        // A stack un-served for the whole grace window: without a lease, the
        // next observation is moss's turn.
        let unserved_through_the_grace_window = || {
            let mut s = Supervisor::default();
            for t in (0..SELF_HEAL_GRACE).step_by(60) {
                s.observe(t, &up_unserved());
            }
            s
        };
        assert_eq!(
            unserved_through_the_grace_window().observe(SELF_HEAL_GRACE, &up_unserved()),
            Some(RecoveryTier::Start),
            "past the grace window it is moss's turn"
        );

        // Same stretch, with a lease this process did not write: the verdict
        // stays honest and the lever is not pulled.
        let now = SELF_HEAL_GRACE;
        let mut s = unserved_through_the_grace_window();
        s.extend_publish_lease(activity::in_local_clock(2_000, 1_700, now).unwrap());
        assert_eq!(s.observe(now, &up_unserved()), None, "a foreign publish is leased");
        assert_eq!(s.verdict(), Serving::No, "the verdict is still honest");

        // Monotonic: a shorter lease never shortens a longer one, so a stale
        // file cannot cut an in-flight publish's protection short.
        s.extend_publish_lease(now + 1);
        assert_eq!(s.observe(now, &up_unserved()), None, "the longer lease still stands");
    }

    fn up_probe(reachable: Option<bool>) -> ServingProbe {
        ServingProbe {
            running: true,
            reachable,
            ..Default::default()
        }
    }

    fn up_unserved() -> Observation {
        Observation::Up(up_probe(Some(false)))
    }

    fn up_served() -> Observation {
        Observation::Up(up_probe(Some(true)))
    }

    #[test]
    fn a_serving_site_is_never_touched() {
        let mut s = Supervisor::default();
        for t in (0..100_000).step_by(300) {
            assert_eq!(s.observe(t, &up_served()), None);
        }
        assert_eq!(s.verdict(), Serving::Yes);
    }

    #[test]
    fn onionpress_gets_the_whole_grace_window_to_itself() {
        // The subsidiarity rule: every rung of the container watchdog's ladder
        // runs to completion before moss touches anything.
        let mut s = Supervisor::default();
        for t in (0..SELF_HEAL_GRACE).step_by(60) {
            assert_eq!(s.observe(t, &up_unserved()), None, "moss acted at t={t}");
        }
        assert_eq!(s.observe(SELF_HEAL_GRACE, &up_unserved()), Some(RecoveryTier::Start));
    }

    #[test]
    fn a_recovery_that_works_ends_the_outage_and_resets_the_rung() {
        let mut s = Supervisor::default();
        assert_eq!(s.observe(0, &up_unserved()), None);
        assert_eq!(s.observe(SELF_HEAL_GRACE, &up_unserved()), Some(RecoveryTier::Start));
        assert_eq!(s.observe(SELF_HEAL_GRACE + 60, &up_served()), None);

        // A LATER outage starts from the bottom rung again — the cheap verb is
        // the right first move every time, not just the first time.
        let t = SELF_HEAL_GRACE + 120;
        assert_eq!(s.observe(t, &up_unserved()), None);
        assert_eq!(
            s.observe(t + SELF_HEAL_GRACE + INTERVENTION_COOLDOWN, &up_unserved()),
            Some(RecoveryTier::Start)
        );
    }

    #[test]
    fn a_fresh_watch_gives_onionpress_its_grace_again() {
        // The watch starts and stops with the open folder. An outage clock
        // carried over from a folder closed mid-outage would let the reopen
        // restart a stack the on-open warm-up has only just brought up, while
        // Tor is still bootstrapping.
        let mut s = Supervisor::default();
        s.observe(0, &up_unserved());
        s.clear_outage();
        assert_eq!(s.observe(SELF_HEAL_GRACE, &up_unserved()), None);
        assert_eq!(
            s.observe(2 * SELF_HEAL_GRACE, &up_unserved()),
            Some(RecoveryTier::Start)
        );
    }

    #[test]
    fn clearing_the_outage_keeps_the_intervention_rate_limit() {
        // Three restarts in three hours is the cap on moss, not on one folder
        // open — reopening the folder must not hand out three more.
        let mut s = Supervisor::default();
        let mut t = 0;
        s.observe(t, &up_unserved());
        let mut acted = 0;
        while acted < MAX_INTERVENTIONS {
            t += SELF_HEAL_GRACE.max(INTERVENTION_COOLDOWN);
            if s.observe(t, &up_unserved()).is_some() {
                acted += 1;
            }
        }
        s.clear_outage();
        t += SELF_HEAL_GRACE;
        assert_eq!(s.observe(t, &up_unserved()), None);
        t += SELF_HEAL_GRACE;
        assert_eq!(s.observe(t, &up_unserved()), None);
        assert!(s.gave_up());
    }

    #[test]
    fn a_recovery_that_did_not_work_escalates_to_a_full_restart() {
        let mut s = Supervisor::default();
        s.observe(0, &up_unserved());
        assert_eq!(s.observe(SELF_HEAL_GRACE, &up_unserved()), Some(RecoveryTier::Start));
        // Still down, and the cooldown has passed: same outage, next rung.
        assert_eq!(
            s.observe(SELF_HEAL_GRACE + INTERVENTION_COOLDOWN, &up_unserved()),
            Some(RecoveryTier::Restart)
        );
    }

    #[test]
    fn interventions_are_rate_limited() {
        let mut s = Supervisor::default();
        s.observe(0, &up_unserved());
        assert!(s.observe(SELF_HEAL_GRACE, &up_unserved()).is_some());
        for t in (SELF_HEAL_GRACE + 60..SELF_HEAL_GRACE + INTERVENTION_COOLDOWN).step_by(60) {
            assert_eq!(s.observe(t, &up_unserved()), None, "moss acted again at t={t}");
        }
    }

    #[test]
    fn moss_stops_pulling_the_lever_but_never_stops_watching() {
        let mut s = Supervisor::default();
        let mut t = 0;
        s.observe(t, &up_unserved());
        let mut acted = 0;
        while acted < MAX_INTERVENTIONS {
            t += SELF_HEAL_GRACE.max(INTERVENTION_COOLDOWN);
            if s.observe(t, &up_unserved()).is_some() {
                acted += 1;
            }
        }
        t += INTERVENTION_COOLDOWN;
        assert_eq!(s.observe(t, &up_unserved()), None);
        assert!(s.gave_up());
        // The verdict is still true, and the watch is still running.
        assert_eq!(s.verdict(), Serving::No);
        assert_eq!(s.next_tick(t), WATCHFUL_TICK);
    }

    #[test]
    fn an_unknown_verdict_is_never_acted_on() {
        // An older receiver sends no reachability at all. Treating silence as
        // failure would restart a healthy stack forever, on every machine.
        let mut s = Supervisor::default();
        for t in (0..100_000).step_by(300) {
            assert_eq!(s.observe(t, &Observation::Up(up_probe(None))), None);
        }
        assert_eq!(s.verdict(), Serving::Unknown);
    }

    #[test]
    fn a_stack_that_is_down_still_counts_as_not_serving() {
        // Down is not "unknown": moss installed the stack and knows it should
        // be answering. This is the case `start` exists for.
        let mut s = Supervisor::default();
        s.observe(0, &Observation::Down);
        assert_eq!(s.verdict(), Serving::No);
        assert_eq!(s.observe(SELF_HEAL_GRACE, &Observation::Down), Some(RecoveryTier::Start));
    }

    #[test]
    fn nothing_restarts_the_stack_while_a_publish_is_in_flight() {
        // Restarting Tor mid-upload would fail the publish moss is supposed to
        // be delivering.
        let mut s = Supervisor::default();
        s.observe(0, &up_unserved());
        s.note_publish(SELF_HEAL_GRACE - 1);
        for t in (SELF_HEAL_GRACE..SELF_HEAL_GRACE + PUBLISH_LEASE).step_by(20) {
            assert_eq!(s.observe(t, &up_unserved()), None, "restarted mid-publish at t={t}");
        }
        // The lease EXPIRES — a publish that died without telling anyone must
        // not disable recovery for the rest of the session.
        assert!(s
            .observe(SELF_HEAL_GRACE + PUBLISH_LEASE, &up_unserved())
            .is_some());
    }

    #[test]
    fn the_cadence_matches_what_is_being_watched() {
        let mut s = Supervisor::default();
        s.observe(0, &Observation::NotInstalled);
        assert_eq!(s.next_tick(0), ABSENT_TICK);

        s.observe(0, &up_served());
        assert_eq!(s.next_tick(0), IDLE_TICK);

        s.observe(0, &up_unserved());
        assert_eq!(s.next_tick(0), WATCHFUL_TICK);

        s.note_publish(0);
        assert_eq!(s.next_tick(0), ATTENTIVE_TICK);
        assert_eq!(s.next_tick(PUBLISH_LEASE), WATCHFUL_TICK);
    }

    /// `get_publish_verdict`'s target routing: `Moss` must read
    /// ONLY the stash the caller hands it, never the OnionPress supervisor;
    /// every other target must read ONLY the supervisor, never the moss
    /// stash. The onionpress branch's closure panics if called at all, so a
    /// routing bug that reads the wrong side is a failure, not a wrong value.
    #[test]
    fn get_publish_verdict_routes_moss_to_the_stash_and_leaves_onionpress_untouched() {
        let stashed = PublishVerdict {
            target: PublishTarget::Moss,
            folder: "/vault/a".to_string(),
            state: PublishVerdictState::Live,
            origin: PublishVerdictOrigin::Publish,
            generation: "gen1".to_string(),
            url: "https://example.mosspub.com/".to_string(),
            http_code: Some("200".to_string()),
            bootstrap_pct: None,
            pages: Vec::new(),
        };
        assert_eq!(
            route_publish_verdict(PublishTarget::Moss, || Some(stashed.clone())),
            Some(stashed)
        );

        assert_eq!(
            route_publish_verdict(PublishTarget::Onionpress, || {
                panic!("onionpress must never read the moss stash")
            }),
            None,
            "a fresh supervisor with nothing armed answers None, same as before this command took a target"
        );
    }
}
