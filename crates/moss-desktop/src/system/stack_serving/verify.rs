//! The publish-verification slot: is the site actually serving THIS publish?
//!
//! Upload commit only means the receiver holds the bytes; nothing there checks
//! that the `.onion` is serving them. This module is a single supervisor slot
//! armed by `deploy_site`, folded on every serving probe, that announces `live`
//! — or `unreachable`, a resting diagnosis that keeps watching and is reversed
//! by the first live probe.
//!
//! ## A live claim is held, not spent
//!
//! The claim `live` puts on screen lasts until something takes it down, so the
//! slot is RETAINED past live, latched, and watched — the announcement is once
//! per transition, but the claim is revocable. (A consumed slot could take
//! nothing down: a site that died after verification would stay "live"
//! indefinitely.)
//!
//! Revocation reads two failure shapes and refuses to collapse them:
//!
//! - **The stack is gone** — the loopback receiver answers on no
//!   [`RECEIVER_PORTS`](crate::system::stack_install) entry. Nothing is being
//!   served, and that is not a maybe: revoke on the first such probe.
//! - **The onion is unreachable right now** — the receiver answers, its own
//!   Tor-routed fetch does not. Could be jitter, and a lamp that flaps on Tor
//!   jitter is its own bug: revoke only after [`LIVE_REVOKE_SUSTAINED`] of
//!   uninterrupted failure.
//!
//! Pure like the recovery ladder it lives beside: every decision is a function
//! of one observation and two clocks passed in. The wiring — probes, events,
//! persistence — stays in the parent module.

use super::{Observation, Supervisor};
use crate::system::stack_install::ServingProbe;

/// Wall-clock seconds since `last_deployment_at` before the terminal verdict
/// may fire. One threshold for every failure code — transport, takeover, down,
/// and sustained null all wait out the same 5 minutes (descriptor propagation
/// is ~30s–2min; the receiver's own recovery ladder starts at 180s).
pub const VERIFY_TERMINAL_ELAPSED: u64 = 300;
/// Monotonic seconds since the slot was armed IN THIS PROCESS before the
/// terminal may fire, so a relaunch resuming an hours-old check cannot flash
/// "unreachable" at startup before a single probe cycle has run.
pub const VERIFY_ARM_GRACE: u64 = 60;
/// A receiver verdict older than this (per `status_updated_at`, when the
/// receiver reports it) is NO verdict, in either direction — a frozen
/// `status.json` must neither confirm nor deny a publish.
pub const VERDICT_FRESHNESS_MAX: u64 = 600;
/// How long the receiver's own Tor-routed check must keep failing —
/// consecutively, while the receiver itself is still answering — before a
/// STANDING live claim is withdrawn.
///
/// Deliberately the same number as [`VERIFY_TERMINAL_ELAPSED`], because it is
/// the same judgment: how long "the onion did not answer" has to hold before
/// it stops being weather. Only the anchor differs — the pre-live terminal
/// counts from the deploy, this counts from the first failing probe after a
/// confirmation. Kept as its own name because the two roles drift apart the
/// moment either threshold is tuned.
pub const LIVE_REVOKE_SUSTAINED: u64 = VERIFY_TERMINAL_ELAPSED;
/// Response codes that mean OnionHeaven's failover answered, not the site.
/// Ported from the plugin's `liveness.ts` belt: failover keeps a link from
/// 404ing, but it is a strictly weaker promise than "your site is live", and
/// live must never be claimed off it whatever the boolean says.
pub const FAILOVER_CODES: &[&str] = &["takeover"];

/// The publish the supervisor is verifying — armed by `deploy_site`'s
/// onionpress success arm, re-armed on folder open while the persisted
/// generation is still unverified.
#[derive(Debug, Clone)]
pub struct VerifyTarget {
    /// The plugin's generation id (`moss-<unix_seconds>`) this publish shipped.
    /// The receiver-id namespace on BOTH sides of every compare — never the
    /// moss seal id (`last_deployed_generation_id`), which is `None` on
    /// sealless publishes.
    pub generation: String,
    /// The public URL ("View site" on the live announcement).
    pub url: String,
    /// The folder whose `state.toml` records `last_verified_generation` when
    /// the live verdict lands.
    pub folder_path: String,
    /// Whether this session was armed by a publish that just landed or by a
    /// folder-open resume — carried onto every [`PublishVerdict`] this target
    /// announces while it stays armed, since a probe-driven live/unreachable
    /// transition answers the same question the arm itself asked.
    pub origin: PublishVerdictOrigin,
    /// Unix seconds of the deploy commit (`last_deployment_at`), so displayed
    /// elapsed and the terminal threshold survive a relaunch.
    pub deployed_at_wall: u64,
    /// Monotonic stamp of arming IN THIS PROCESS — the terminal's 60s grace.
    pub armed_at_mono: u64,
    /// Latched when the amber terminal has been announced, so the diagnosis is
    /// announced once and a later live still announces exactly once.
    terminal_announced: bool,
    /// Latched while a `live` claim STANDS for this generation — set by the
    /// live transition, and set at arm time for a claim inherited from
    /// `last_verified_generation` when a folder re-opens. While it holds, the
    /// fold announces nothing and asks one question instead: is it still true?
    live_announced: bool,
    /// Monotonic stamp of a live observation made IN THIS PROCESS; `None` for
    /// an inherited claim. It is what separates "the receiver was demonstrably
    /// answering seconds ago, so its absence means something" from "moss just
    /// launched and the stack may still be starting" — see the arm grace on
    /// the stack-gone revoke.
    live_seen_mono: Option<u64>,
    /// Monotonic stamp of the first non-live observation since the last live
    /// one — the hysteresis anchor for [`LIVE_REVOKE_SUSTAINED`]. Cleared by
    /// any live observation, so the window measures UNINTERRUPTED failure.
    not_live_since: Option<u64>,
    /// Diagnostics from the last effective observation, for the pull command
    /// and the terminal payload. `None` when the last verdict was stale or the
    /// receiver was down.
    last_http_code: Option<String>,
    last_bootstrap_pct: Option<u8>,
}

// They ride `MossEvent::PublishVerdict`; the supervisor here produces them.
pub use moss_build::types::events::{
    PublishTarget, PublishVerdict, PublishVerdictOrigin, PublishVerdictState,
};


/// Sentinel `http_code` for "the receiver itself is not answering" — a code
/// the receiver can never send (its own are HTTP numerics, `takeover`, and
/// `000:rc=N` curl sentinels), so the frontend's diagnosis table can tell
/// "OnionPress isn't running" apart from "the status check isn't reporting".
pub const STACK_DOWN_CODE: &str = "down";

/// The fold's output: one transition to announce — and, when live, the folder
/// whose `state.toml` records the verified generation.
///
/// Internal to the supervisor: [`PublishVerdict`] is the wire type, so a field
/// here costs no binding regeneration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyTransition {
    pub verdict: PublishVerdict,
    pub folder_path: String,
    /// This `unreachable` withdraws a live claim moss had already made, rather
    /// than closing a check that never confirmed. Same payload, same amber —
    /// the caller logs it differently because "we were wrong a minute ago" and
    /// "it never came up" are different events to read in a log.
    pub revoked: bool,
}

/// The still-unverified generation a folder's persisted deployment derives,
/// if any. Pending is DERIVED, never stored: `deploy_method == "onionpress"`
/// ∧ `metadata.generation` present ∧ generation ≠ `last_verified_generation`.
/// A later moss-hosted deploy changes both method and metadata, cleanly
/// cancelling it; an absent generation (a pre-verification deploy record)
/// means legacy behavior — never armed.
pub fn pending_verification(
    config: &crate::domain::types::DomainDeploymentConfig,
) -> Option<String> {
    if config.deploy_method.as_deref() != Some(crate::system::stack_install::ONIONPRESS_CHANNEL_ID)
    {
        return None;
    }
    let generation = config.metadata.as_ref()?.get("generation")?.trim();
    if generation.is_empty() {
        return None;
    }
    if config.last_verified_generation.as_deref() == Some(generation) {
        return None;
    }
    Some(generation.to_string())
}

/// The already-verified generation a folder's persisted deployment derives —
/// the exact complement of [`pending_verification`], and the reason a live
/// claim stays revocable across a relaunch.
///
/// Without it, honesty lasted only as long as the process: `last_verified_
/// generation` is what the rail reads to paint a published site, so a moss
/// that restarts after the stack died re-asserts "live" from a file and arms
/// nothing that could ever take it back. Arming a live-latched watch here
/// costs one loopback GET at the idle cadence and makes the claim answerable.
pub fn verified_generation(
    config: &crate::domain::types::DomainDeploymentConfig,
) -> Option<String> {
    if config.deploy_method.as_deref() != Some(crate::system::stack_install::ONIONPRESS_CHANNEL_ID)
    {
        return None;
    }
    let generation = config.metadata.as_ref()?.get("generation")?.trim();
    if generation.is_empty() {
        return None;
    }
    if config.last_verified_generation.as_deref() != Some(generation) {
        return None;
    }
    Some(generation.to_string())
}

impl Supervisor {
    /// Arm (or re-arm) publish verification. Newest-wins across generations —
    /// the local receiver serves one site, so a re-publish during checking
    /// replaces the target wholesale. A re-arm of the SAME generation is a
    /// no-op, so a folder re-open can neither reset the terminal grace nor
    /// un-latch a standing diagnosis.
    ///
    /// `already_live` arms the slot with the claim ALREADY standing — the
    /// folder-open path for a generation `last_verified_generation` says was
    /// confirmed in some earlier session. Nothing is announced (the claim is
    /// not news; it is what the rail is already painting), and the slot exists
    /// solely so the claim can be taken back.
    ///
    /// Returns the `checking` transition to announce when the slot newly
    /// points at this generation, `None` on the idempotent re-arm and on every
    /// `already_live` arm.
    pub fn arm_verification(
        &mut self,
        now: u64,
        generation: String,
        url: String,
        folder_path: String,
        deployed_at_wall: u64,
        already_live: bool,
        origin: PublishVerdictOrigin,
    ) -> Option<PublishVerdict> {
        if let Some(v) = &self.verify {
            if v.generation == generation {
                return None;
            }
        }
        self.verify = Some(VerifyTarget {
            generation: generation.clone(),
            url: url.clone(),
            folder_path: folder_path.clone(),
            origin,
            deployed_at_wall,
            armed_at_mono: now,
            terminal_announced: false,
            live_announced: already_live,
            // Inherited, not observed here: the stack-gone revoke waits out the
            // arm grace so a login that races the stack's own startup cannot
            // flash amber before moss has seen the machine settle.
            live_seen_mono: None,
            not_live_since: None,
            last_http_code: None,
            last_bootstrap_pct: None,
        });
        if already_live {
            return None;
        }
        Some(PublishVerdict {
            target: PublishTarget::Onionpress,
            folder: folder_path,
            state: PublishVerdictState::Checking,
            origin,
            generation,
            url,
            http_code: None,
            bootstrap_pct: None,
            // The per-URL page burst is moss-hosting only;
            // OnionPress's own Supervisor never populates this.
            pages: Vec::new(),
        })
    }

    /// Fold one completed observation into the verification slot.
    ///
    /// Returns the transition to announce (and, for live, persist), or `None`
    /// — the answer on every tick that changes nothing. `now` is the
    /// process-monotonic clock shared with [`Supervisor::observe`]; `now_wall`
    /// is unix seconds, because the terminal threshold spans relaunches and
    /// the freshness gate compares a receiver-stamped wall time.
    ///
    /// Live ⇔ from one `/status` body: the receiver's own Tor-routed fetch
    /// succeeded (address-level proof) ∧ the serving generation is THIS
    /// publish (origin-level proof) ∧ the code is not a failover answer ∧ the
    /// verdict is fresh. `null` reachability is never a verdict in either
    /// direction. `degraded:*` true is accepted deliberately — it is the
    /// receiver's own judgment, and refusing it would pin every publish on
    /// "checking" for the whole of any hub outage; the code rides in the
    /// payload and is logged by the caller (documented residual).
    ///
    /// The amber terminal is observation-gated: it needs the wall-clock
    /// elapsed ([`VERIFY_TERMINAL_ELAPSED`]), the in-process arm grace
    /// ([`VERIFY_ARM_GRACE`]) — so a relaunch resuming an hours-old check
    /// cannot flash "unreachable" before probing — and this very fold, which
    /// only runs when a probe completed. It latches: announced once, and the
    /// slot keeps watching for the live evidence that reverses it.
    ///
    /// Once live has been announced the slot switches from proving a claim to
    /// holding one, and the question inverts: not "may moss say live yet" but
    /// "is live still true". See [`Self::revoke_live`] for that half.
    pub fn observe_verification(
        &mut self,
        now: u64,
        now_wall: u64,
        obs: &Observation,
    ) -> Option<VerifyTransition> {
        let target = self.verify.as_mut()?;

        // The effective verdict. A stale receiver verdict is NO verdict, in
        // either direction — a frozen status.json must neither confirm nor
        // deny a publish. The generation is deliberately NOT aged out: it
        // reads the live symlink, not the watchdog-written verdict file.
        let (reachable, http_code, bootstrap_pct, generation_match) = match obs {
            Observation::Up(p) => {
                let fresh = p
                    .status_updated_at
                    .map_or(true, |t| now_wall.saturating_sub(t) <= VERDICT_FRESHNESS_MAX);
                let (reachable, code) = if fresh {
                    (p.reachable, p.http_code.clone())
                } else {
                    (None, None)
                };
                let gen_match =
                    p.current_generation.as_deref() == Some(target.generation.as_str());
                (reachable, code, p.bootstrap_pct, gen_match)
            }
            // The receiver itself is not answering: no verdict, and the one
            // diagnosis moss can make on its own.
            Observation::Down | Observation::NotInstalled => {
                (None, Some(STACK_DOWN_CODE.to_string()), None, false)
            }
        };
        target.last_http_code = http_code.clone();
        target.last_bootstrap_pct = bootstrap_pct;

        let takeover = http_code
            .as_deref()
            .is_some_and(|c| FAILOVER_CODES.contains(&c));
        let live = reachable == Some(true) && !takeover && generation_match;
        // The hysteresis anchor, maintained on every probe in both halves of
        // the machine: any live observation clears it, so the window it feeds
        // always measures UNINTERRUPTED failure.
        if live {
            target.not_live_since = None;
        } else if target.not_live_since.is_none() {
            target.not_live_since = Some(now);
        }

        let (generation, url, folder_path, origin) = (
            target.generation.clone(),
            target.url.clone(),
            target.folder_path.clone(),
            target.origin,
        );
        let amber = |revoked: bool| {
            Some(VerifyTransition {
                folder_path: folder_path.clone(),
                revoked,
                verdict: PublishVerdict {
                    target: PublishTarget::Onionpress,
                    folder: folder_path.clone(),
                    state: PublishVerdictState::Unreachable,
                    origin,
                    generation: generation.clone(),
                    url: url.clone(),
                    http_code: http_code.clone(),
                    bootstrap_pct,
                    pages: Vec::new(),
                },
            })
        };

        // A claim already stands. Nothing to announce while it holds; the only
        // question left is whether it is still true.
        if target.live_announced {
            if live {
                return None;
            }
            if !target.revoke_live(now, obs) {
                return None;
            }
            target.live_announced = false;
            target.live_seen_mono = None;
            // Latch as a standing diagnosis, so the pre-live half the slot
            // falls back into re-announces nothing until live reverses it.
            target.terminal_announced = true;
            return amber(true);
        }

        let terminal_due = !live
            && !target.terminal_announced
            && now_wall.saturating_sub(target.deployed_at_wall) >= VERIFY_TERMINAL_ELAPSED
            && now.saturating_sub(target.armed_at_mono) >= VERIFY_ARM_GRACE;
        if terminal_due {
            target.terminal_announced = true;
        }

        if live {
            // The success moment. The slot is RETAINED — see the module header:
            // a consumed slot cannot take its own claim back, which is the
            // whole bug. `terminal_announced` clears because live is the
            // answer to a standing diagnosis, so a later outage may speak
            // again.
            target.live_announced = true;
            target.live_seen_mono = Some(now);
            target.terminal_announced = false;
            return Some(VerifyTransition {
                folder_path: folder_path.clone(),
                revoked: false,
                verdict: PublishVerdict {
                    target: PublishTarget::Onionpress,
                    folder: folder_path.clone(),
                    state: PublishVerdictState::Live,
                    origin,
                    generation: generation.clone(),
                    url: url.clone(),
                    http_code: http_code.clone(),
                    bootstrap_pct,
                    pages: Vec::new(),
                },
            });
        }
        if terminal_due {
            return amber(false);
        }
        None
    }

    /// The slot's current announcable state, for the frontend's mount-time
    /// drain. `None` when nothing is being verified — including while a live
    /// claim stands: a drained live is nothing to show, the persisted
    /// `last_verified_generation` carries it, and the retained slot exists to
    /// revoke rather than to report.
    pub fn publish_verdict(&self) -> Option<PublishVerdict> {
        let v = self.verify.as_ref()?;
        if v.live_announced {
            return None;
        }
        Some(PublishVerdict {
            target: PublishTarget::Onionpress,
            folder: v.folder_path.clone(),
            state: if v.terminal_announced {
                PublishVerdictState::Unreachable
            } else {
                PublishVerdictState::Checking
            },
            origin: v.origin,
            generation: v.generation.clone(),
            url: v.url.clone(),
            http_code: v.last_http_code.clone(),
            bootstrap_pct: v.last_bootstrap_pct,
            pages: Vec::new(),
        })
    }

    /// The generation currently being VERIFIED, if any — a slot holding an
    /// already-confirmed claim is not one, so the `Verifying` deploy stage is
    /// never emitted over a publish that has nothing left to check.
    pub fn verifying_generation(&self) -> Option<String> {
        let v = self.verify.as_ref()?;
        if v.live_announced {
            return None;
        }
        Some(v.generation.clone())
    }
}

impl VerifyTarget {
    /// Is this slot holding a confirmed claim rather than chasing one? Read by
    /// the cadence, which has nothing to hurry for in that state.
    pub fn holds_live_claim(&self) -> bool {
        self.live_announced
    }

    /// Is a standing live claim no longer supportable?
    ///
    /// The two failure shapes are answered differently on purpose, because
    /// they carry different amounts of doubt:
    ///
    /// - **Stack gone.** The receiver answered on none of `RECEIVER_PORTS`.
    ///   moss installed that stack and knows it should be answering, so this
    ///   is not weather — nothing is being served, and the claim goes at once.
    ///   The one exception is an INHERITED claim inside its arm grace: at
    ///   launch, moss and the user's OnionPress menu-bar app race each other,
    ///   and a stack that is merely still starting must not read as a stack
    ///   that died. A claim confirmed in this process has no such doubt — the
    ///   receiver was demonstrably answering moments ago — so it skips the
    ///   grace entirely.
    /// - **Onion unreachable.** The receiver answers and reports its own
    ///   Tor-routed fetch failing. Tor jitter, a rotating circuit and a
    ///   genuinely dead site all look like this for the first minute, so the
    ///   claim stands until the failure has run [`LIVE_REVOKE_SUSTAINED`]
    ///   uninterrupted. A lamp that flaps on jitter teaches the user to ignore
    ///   it, which costs more than the delay.
    fn revoke_live(&self, now: u64, obs: &Observation) -> bool {
        if matches!(obs, Observation::Down | Observation::NotInstalled) {
            return self.live_seen_mono.is_some()
                || now.saturating_sub(self.armed_at_mono) >= VERIFY_ARM_GRACE;
        }
        self.not_live_since
            .is_some_and(|t| now.saturating_sub(t) >= LIVE_REVOKE_SUSTAINED)
    }
}

/// The control probe's outcome: what moss's own backend — the same server
/// that accepted the publish seconds earlier — says about which generation
/// it is currently serving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlProbe {
    /// The backend confirms this generation is now live.
    ServingNewGeneration,
    /// The backend is still serving an older generation than the one just
    /// published — the publish did not complete.
    ServingOlderGeneration,
    /// The call itself failed: this computer is offline or blocked, and
    /// nothing about the site can be concluded.
    Unreachable,
}

/// The public fetch's outcome: what a direct GET of the published home page
/// found, once the control probe has confirmed the generation.
/// "public fetch" column in the verdict table.
///
/// The control probe knows which generation the server holds; only this fetch
/// knows what a visitor gets, since a copy cached in front of the server can
/// outlive the publish that replaced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicFetch {
    /// The public address answered 2xx with a page moss built, and every page
    /// this publish changed is there as published.
    Reachable,
    /// The site answers, but a page this publish changed is not there as
    /// published.
    Outdated,
    /// The fetch failed: transport (timeout, DNS, TLS), a non-2xx answer, or
    /// a body no moss build could have produced.
    Unreachable,
}

/// Fold a control probe and a public fetch into one moss-hosting verdict,
/// implementing the verdict table exactly. Pure —
/// the caller runs the real `live_generation` control probe and home-page
/// GET, then calls this beside (not inside) [`Supervisor`], which stays
/// OnionPress's.
pub fn classify_moss_verification(
    control: ControlProbe,
    public: PublicFetch,
) -> PublishVerdictState {
    match control {
        ControlProbe::Unreachable => PublishVerdictState::Offline,
        ControlProbe::ServingOlderGeneration => PublishVerdictState::Incomplete,
        ControlProbe::ServingNewGeneration => match public {
            PublicFetch::Reachable => PublishVerdictState::Live,
            PublicFetch::Outdated => PublishVerdictState::Outdated,
            PublicFetch::Unreachable => PublishVerdictState::UnreachableHere,
        },
    }
}

/// Announce one verification transition: persist on live, then emit. The
/// transitions-only contract is structural — the fold returns at most one
/// transition per probe, and live consumes the slot, so exactly one success
/// announcement can exist per verified generation.
pub(super) fn announce(app: &tauri::AppHandle, transition: VerifyTransition) {
    let VerifyTransition { verdict, folder_path, revoked } = transition;
    match verdict.state {
        PublishVerdictState::Live => {
            if let Some(code) = verdict.http_code.as_deref() {
                if code.starts_with("degraded:") {
                    // Accepted (the receiver's own judgment during a hub
                    // outage), logged for the documented residual.
                    log::warn!(
                        "[stack-serving] publish {} verified live on a degraded verdict ({code})",
                        verdict.generation
                    );
                }
            }
            log::info!(
                "[stack-serving] publish {} verified live at {}",
                verdict.generation,
                verdict.url
            );
            // Persist the verdict (the field doc in `DomainDeploymentConfig`
            // names this the one writer). The announcement still goes out on
            // failure — the cost of a lost write is one redundant resumed
            // check next launch, never a lie.
            let persisted = crate::domain::config::get_domain_config(&folder_path).and_then(|mut c| {
                c.last_verified_generation = Some(verdict.generation.clone());
                crate::domain::config::save_domain_config(&folder_path, &c)
            });
            if let Err(e) = persisted {
                log::warn!("[stack-serving] could not persist last_verified_generation: {e}");
            }
        }
        PublishVerdictState::Unreachable if revoked => {
            // moss said this was live and is now taking that back. Logged as
            // its own event: "we were wrong a minute ago" and "it never came
            // up" are different things to find in a log at 2am.
            log::warn!(
                "[stack-serving] publish {} was verified live and is no longer being served \
                 (code {:?}) — withdrawing the live claim, still watching",
                verdict.generation,
                verdict.http_code
            );
        }
        PublishVerdictState::Unreachable => {
            log::warn!(
                "[stack-serving] publish {} has no live confirmation after \
                 {VERIFY_TERMINAL_ELAPSED}s (code {:?}) — announcing, still watching",
                verdict.generation,
                verdict.http_code
            );
        }
        PublishVerdictState::Checking => {}
        // The moss-hosting states never originate from this
        // OnionPress-specific `Supervisor` fold — the caller emits
        // `MossEvent::PublishVerdict` directly for that target instead of
        // routing through `announce`. Named here only so the match stays
        // exhaustive as the shared enum grows.
        PublishVerdictState::UnreachableHere
        | PublishVerdictState::Outdated
        | PublishVerdictState::Offline
        | PublishVerdictState::Incomplete => {}
    }
    // `emit_moss_event_all`, not the single-webview `emit_moss_event`: the
    // receipt this verdict feeds renders in the action-panel CHILD webview,
    // and the moss-hosting burst's own `PublishVerdict` producer
    // (`deploy/app_seam.rs`) already used the all-webviews function.
    crate::events::emit_moss_event_all(app, crate::events::MossEvent::PublishVerdict(verdict));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::stack_install::RecoveryTier;
    use crate::system::stack_serving::{
        ATTENTIVE_TICK, IDLE_TICK, PUBLISH_LEASE, SELF_HEAL_GRACE, VERIFYING_TICK,
        VERIFYING_WINDOW, WATCHFUL_TICK,
    };

    /// A wall-clock base for verification tests: `deployed_at` in unix
    /// seconds, far from zero so `saturating_sub` never masks a bug.
    const WALL: u64 = 1_700_000_000;

    fn arm(s: &mut Supervisor, now: u64, generation: &str) -> Option<PublishVerdict> {
        s.arm_verification(
            now,
            generation.to_string(),
            "http://x.onion".to_string(),
            "/site".to_string(),
            WALL,
            false,
            PublishVerdictOrigin::Publish,
        )
    }

    /// The folder-open arm for a generation an earlier session already
    /// verified: the claim stands, nothing is announced, the watch exists only
    /// to take it back.
    fn arm_inherited(s: &mut Supervisor, now: u64, generation: &str) -> Option<PublishVerdict> {
        s.arm_verification(
            now,
            generation.to_string(),
            "http://x.onion".to_string(),
            "/site".to_string(),
            WALL,
            true,
            PublishVerdictOrigin::Resume,
        )
    }

    /// Arm and take the slot straight to a standing live claim, the way a
    /// healthy publish does — live lands on the first probe, seconds in.
    fn armed_live(generation: &str) -> Supervisor {
        let mut s = Supervisor::default();
        arm(&mut s, 0, generation);
        let t = s
            .observe_verification(2, WALL + 2, &probe_for(generation))
            .expect("live");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
        assert!(!t.revoked);
        s
    }

    fn up_probe(reachable: Option<bool>) -> ServingProbe {
        ServingProbe {
            running: true,
            reachable,
            ..Default::default()
        }
    }

    /// A healthy receiver answer serving `generation`.
    fn probe_for(generation: &str) -> Observation {
        Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("200".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some(generation.to_string()),
            status_updated_at: None,
        })
    }

    /// A receiver answer whose Tor-routed self-check failed with `code`,
    /// while serving `generation`.
    fn failing_probe(generation: &str, code: &str) -> Observation {
        Observation::Up(ServingProbe {
            running: true,
            reachable: Some(false),
            http_code: Some(code.to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some(generation.to_string()),
            status_updated_at: None,
        })
    }

    #[test]
    fn a_reachable_site_serving_this_generation_is_live_exactly_once() {
        let mut s = Supervisor::default();
        let armed = arm(&mut s, 0, "moss-1").expect("newly armed announces checking");
        assert_eq!(armed.state, PublishVerdictState::Checking);

        let t = s
            .observe_verification(2, WALL + 2, &probe_for("moss-1"))
            .expect("first matching probe goes live");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
        assert_eq!(t.folder_path, "/site");

        // The claim now STANDS rather than being spent: nothing to pull, and
        // no later probe announces the same success again — but the slot stays
        // behind to watch it (see the revocation tests below).
        assert_eq!(s.publish_verdict(), None);
        assert_eq!(s.observe_verification(3, WALL + 3, &probe_for("moss-1")), None);
    }

    /// Every verdict this supervisor produces — the arm-time
    /// `Checking`, the `Live` transition, the terminal `Unreachable` amber,
    /// and the mount-time drain — names its own target, so `deploy-handler.ts`
    /// can dispatch on `target` instead of reading OnionPress's states as the
    /// implicit "not moss" signal.
    #[test]
    fn every_onionpress_verdict_targets_onionpress() {
        let mut s = Supervisor::default();
        let checking = arm(&mut s, 0, "moss-1").expect("checking");
        assert_eq!(checking.target, PublishTarget::Onionpress);

        let live = s
            .observe_verification(2, WALL + 2, &probe_for("moss-1"))
            .expect("live");
        assert_eq!(live.verdict.target, PublishTarget::Onionpress);

        let mut s2 = Supervisor::default();
        arm(&mut s2, 0, "moss-2");
        let unreachable = s2
            .observe_verification(
                VERIFY_ARM_GRACE,
                WALL + VERIFY_TERMINAL_ELAPSED,
                &probe_for("moss-9"),
            )
            .expect("terminal amber");
        assert_eq!(unreachable.verdict.target, PublishTarget::Onionpress);

        let mut s3 = Supervisor::default();
        arm(&mut s3, 0, "moss-3");
        let drained = s3.publish_verdict().expect("checking drain");
        assert_eq!(drained.target, PublishTarget::Onionpress);
    }

    #[test]
    fn a_reachable_site_serving_an_older_generation_is_not_live() {
        // Address-level reachability alone must not confirm THIS publish —
        // the exact lie the old flow told when new content never landed.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-2");
        assert_eq!(s.observe_verification(5, WALL + 5, &probe_for("moss-1")), None);
        let t = s
            .observe_verification(
                VERIFY_ARM_GRACE,
                WALL + VERIFY_TERMINAL_ELAPSED,
                &probe_for("moss-1"),
            )
            .expect("still on the old generation at the threshold");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
    }

    #[test]
    fn a_takeover_answer_is_never_live() {
        // The onion answers because the emergency mirror answered for it.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let takeover = Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("takeover".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some("moss-1".to_string()),
            status_updated_at: None,
        });
        assert_eq!(s.observe_verification(5, WALL + 5, &takeover), None);
        let t = s
            .observe_verification(VERIFY_ARM_GRACE, WALL + VERIFY_TERMINAL_ELAPSED, &takeover)
            .expect("terminal");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(t.verdict.http_code.as_deref(), Some("takeover"));
    }

    #[test]
    fn a_degraded_reachability_verdict_still_counts_as_live() {
        // The receiver's own judgment during a hub outage; refusing it would
        // pin every publish on "checking" for the whole outage.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let degraded = Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("degraded:hub-timeout".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some("moss-1".to_string()),
            status_updated_at: None,
        });
        let t = s.observe_verification(2, WALL + 2, &degraded).expect("live");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
        assert_eq!(t.verdict.http_code.as_deref(), Some("degraded:hub-timeout"));
    }

    #[test]
    fn silence_is_never_a_verdict_and_the_terminal_needs_both_clocks() {
        // An older receiver reports no reachability at all: never live, and
        // unreachable only after BOTH the wall-clock threshold since deploy
        // and the in-process arm grace — a relaunch resuming an hours-old
        // check must probe before it may diagnose.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let silent = Observation::Up(ServingProbe {
            running: true,
            reachable: None,
            http_code: None,
            bootstrap_pct: None,
            current_generation: Some("moss-1".to_string()),
            status_updated_at: None,
        });
        // Wall threshold met, arm grace not: no diagnosis yet.
        assert_eq!(
            s.observe_verification(VERIFY_ARM_GRACE - 1, WALL + VERIFY_TERMINAL_ELAPSED, &silent),
            None
        );
        // Arm grace met, wall threshold not: no diagnosis yet.
        assert_eq!(
            s.observe_verification(VERIFY_ARM_GRACE, WALL + VERIFY_TERMINAL_ELAPSED - 1, &silent),
            None
        );
        let t = s
            .observe_verification(VERIFY_ARM_GRACE + 1, WALL + VERIFY_TERMINAL_ELAPSED, &silent)
            .expect("both clocks passed with a completed failing observation");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(t.verdict.http_code, None);
    }

    #[test]
    fn a_stale_receiver_verdict_neither_confirms_nor_denies() {
        // A wedged watchdog leaves status.json frozen; its `true` must not
        // green a new publish, and its failure code must not be reported.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let stale = Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("200".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some("moss-1".to_string()),
            status_updated_at: Some(WALL - VERDICT_FRESHNESS_MAX),
        });
        assert_eq!(s.observe_verification(5, WALL + 5, &stale), None, "stale true is not live");
        let t = s
            .observe_verification(VERIFY_ARM_GRACE, WALL + VERIFY_TERMINAL_ELAPSED, &stale)
            .expect("no live confirmation by the threshold");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(t.verdict.http_code, None, "a stale code is no code");

        // The same answer with a fresh stamp IS the confirmation.
        let fresh = Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("200".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some("moss-1".to_string()),
            status_updated_at: Some(WALL + VERIFY_TERMINAL_ELAPSED + 60),
        });
        let t = s
            .observe_verification(
                VERIFY_ARM_GRACE + 65,
                WALL + VERIFY_TERMINAL_ELAPSED + 65,
                &fresh,
            )
            .expect("fresh matching probe goes live");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
    }

    #[test]
    fn the_terminal_latches_and_live_evidence_still_reverses_it() {
        // "Unreachable" is a resting diagnosis, not an end state: announced
        // once, watched forever, reversed by the first live probe.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let failing = failing_probe("moss-1", "000:rc=28");
        let t = s
            .observe_verification(VERIFY_ARM_GRACE, WALL + VERIFY_TERMINAL_ELAPSED, &failing)
            .expect("terminal");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(t.verdict.http_code.as_deref(), Some("000:rc=28"));

        // Latched: the diagnosis is not re-announced on every later probe.
        for i in 1..10 {
            assert_eq!(
                s.observe_verification(
                    VERIFY_ARM_GRACE + i * 60,
                    WALL + VERIFY_TERMINAL_ELAPSED + i * 60,
                    &failing,
                ),
                None,
                "re-announced at probe {i}"
            );
        }

        // Tor settles hours later: the one success moment still fires.
        let t = s
            .observe_verification(10_000, WALL + 10_000, &probe_for("moss-1"))
            .expect("late live");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
        assert_eq!(s.publish_verdict(), None, "a standing claim is nothing to show");
    }

    // ── Revocation: the claim is held, not spent ───────────────────────────
    //
    // Everything below exists because a `live` that consumed the slot would
    // make the verdict a one-way latch: moss would keep asserting "live" after
    // the stack died, for as long as the window stayed open.

    #[test]
    fn a_stack_that_disappears_takes_the_live_claim_with_it() {
        // Real timings: verified at t=2, receiver gone at
        // t=16. Nothing is being served and moss knows it — no grace, no
        // hysteresis, no waiting for the recovery ladder (which does not
        // stir for SELF_HEAL_GRACE and is not in the honesty business anyway).
        let mut s = armed_live("moss-1");
        let t = s
            .observe_verification(16, WALL + 16, &Observation::Down)
            .expect("the claim is withdrawn on the first dead probe");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(t.verdict.http_code.as_deref(), Some(STACK_DOWN_CODE));
        assert!(t.revoked, "this withdraws a claim rather than closing a check");

        // Latched: a dead stack is announced once, not once per probe.
        for i in 1..10 {
            assert_eq!(
                s.observe_verification(16 + i * 60, WALL + 16 + i * 60, &Observation::Down),
                None,
                "re-announced at probe {i}"
            );
        }
        // And the drain agrees, so a reload does not repaint green.
        assert_eq!(
            s.publish_verdict().map(|v| v.state),
            Some(PublishVerdictState::Unreachable)
        );
    }

    #[test]
    fn a_site_that_dies_hours_later_loses_the_claim_just_the_same() {
        // The defect is a claim outliving its evidence — NOT anything about
        // the minute after a publish. The stack that exposed it happened to
        // die seconds in, but a site stops being served for a hundred
        // unrelated reasons and a green lamp is a lie in all of them, so
        // nothing in the revocation may key off the publish lease or
        // proximity to a deploy.
        let mut s = armed_live("moss-1");
        let healthy = probe_for("moss-1");
        let idle = IDLE_TICK.as_secs();
        for t in (idle..6 * 3600).step_by(idle as usize) {
            assert_eq!(
                s.observe_verification(t, WALL + t, &healthy),
                None,
                "re-announced a standing claim at t={t}"
            );
        }
        let t = 6 * 3600;
        let done = s
            .observe_verification(t, WALL + t, &Observation::Down)
            .expect("six hours on, a dead receiver still withdraws the claim");
        assert!(done.revoked);
        assert_eq!(done.verdict.http_code.as_deref(), Some(STACK_DOWN_CODE));
    }

    #[test]
    fn the_claim_returns_when_the_stack_does_without_a_republish() {
        // Whatever the rail shows has to be recoverable: the user restarts
        // OnionPress and the lamp goes back to live on its own.
        let mut s = armed_live("moss-1");
        s.observe_verification(16, WALL + 16, &Observation::Down)
            .expect("withdrawn");

        let t = s
            .observe_verification(120, WALL + 120, &probe_for("moss-1"))
            .expect("the stack came back");
        assert_eq!(t.verdict.state, PublishVerdictState::Live);
        assert!(!t.revoked);
        assert_eq!(s.publish_verdict(), None, "back to a standing claim");

        // And the round trip can happen again — nothing about this is one-shot.
        let t = s
            .observe_verification(200, WALL + 200, &Observation::Down)
            .expect("withdrawn again");
        assert!(t.revoked);
    }

    #[test]
    fn tor_jitter_does_not_flap_the_claim() {
        // The other failure shape: the receiver ANSWERS and reports its own
        // Tor-routed fetch failing. That is weather for the first few minutes,
        // and a lamp that blinks on it teaches the user to ignore the lamp.
        let mut s = armed_live("moss-1");
        let failing = failing_probe("moss-1", "000:rc=28");
        for t in (10..LIVE_REVOKE_SUSTAINED).step_by(60) {
            assert_eq!(
                s.observe_verification(t, WALL + t, &failing),
                None,
                "claim withdrawn on jitter at t={t}"
            );
        }

        // One good probe resets the window: what withdraws a claim is
        // UNINTERRUPTED failure, not failure that happened to total up.
        assert_eq!(
            s.observe_verification(LIVE_REVOKE_SUSTAINED, WALL + LIVE_REVOKE_SUSTAINED, &probe_for("moss-1")),
            None,
            "already live — nothing to re-announce"
        );
        let t = LIVE_REVOKE_SUSTAINED + 10;
        assert_eq!(s.observe_verification(t, WALL + t, &failing), None);
        let t = LIVE_REVOKE_SUSTAINED * 2;
        assert_eq!(
            s.observe_verification(t, WALL + t, &failing),
            None,
            "the window restarted at the good probe"
        );
    }

    #[test]
    fn an_onion_that_stays_dark_does_lose_the_claim() {
        // Hysteresis is a delay, not a veto.
        let mut s = armed_live("moss-1");
        let failing = failing_probe("moss-1", "504");
        assert_eq!(s.observe_verification(10, WALL + 10, &failing), None);
        let t = 10 + LIVE_REVOKE_SUSTAINED;
        let done = s
            .observe_verification(t, WALL + t, &failing)
            .expect("sustained failure withdraws the claim");
        assert_eq!(done.verdict.state, PublishVerdictState::Unreachable);
        assert_eq!(done.verdict.http_code.as_deref(), Some("504"));
        assert!(done.revoked);
    }

    #[test]
    fn a_takeover_answer_cannot_hold_a_claim_up_either() {
        // The onion answers, but it is OnionHeaven's failover answering, so
        // the site is not being served — the same rule as at verification
        // time, applied to a claim that already stands.
        let mut s = armed_live("moss-1");
        let takeover = Observation::Up(ServingProbe {
            running: true,
            reachable: Some(true),
            http_code: Some("takeover".to_string()),
            bootstrap_pct: Some(100),
            current_generation: Some("moss-1".to_string()),
            status_updated_at: None,
        });
        assert_eq!(s.observe_verification(10, WALL + 10, &takeover), None, "not yet");
        let t = 10 + LIVE_REVOKE_SUSTAINED;
        let done = s.observe_verification(t, WALL + t, &takeover).expect("withdrawn");
        assert_eq!(done.verdict.http_code.as_deref(), Some("takeover"));
        assert!(done.revoked);
    }

    #[test]
    fn an_inherited_claim_is_silent_but_still_revocable() {
        // Folder open on a generation an earlier session verified. Nothing is
        // announced — the claim is not news — but the watch now exists, which
        // is the only reason a relaunched moss can ever stop saying "live".
        let mut s = Supervisor::default();
        assert_eq!(arm_inherited(&mut s, 0, "moss-1"), None, "not news");
        assert_eq!(s.publish_verdict(), None, "nothing to paint");
        assert_eq!(s.verifying_generation(), None, "nothing is being verified");

        let t = VERIFY_ARM_GRACE;
        let done = s
            .observe_verification(t, WALL + t, &Observation::Down)
            .expect("withdrawn once the machine has settled");
        assert!(done.revoked);
        assert_eq!(done.verdict.generation, "moss-1");
    }

    #[test]
    fn a_launch_that_races_the_stacks_own_startup_does_not_flash_amber() {
        // moss and the user's OnionPress menu-bar app both come up at login.
        // An INHERITED claim has no in-process evidence behind it, so a
        // receiver that is merely still starting must not read as one that
        // died — it waits out the same arm grace the terminal does.
        let mut s = Supervisor::default();
        arm_inherited(&mut s, 0, "moss-1");
        for t in (0..VERIFY_ARM_GRACE).step_by(5) {
            assert_eq!(
                s.observe_verification(t, WALL + t, &Observation::Down),
                None,
                "flashed amber at t={t}"
            );
        }
        // The stack finishes starting: the claim was never disturbed, so this
        // is not an announcement either.
        let t = VERIFY_ARM_GRACE - 1;
        assert_eq!(s.observe_verification(t, WALL + t, &probe_for("moss-1")), None);
        assert_eq!(s.publish_verdict(), None, "still a standing claim");
    }

    #[test]
    fn a_claim_confirmed_in_this_process_skips_that_grace() {
        // The complement: live was observed at
        // t=2, so the receiver was demonstrably answering seconds ago and its
        // absence at t=16 means something. Waiting out a startup grace here
        // would be waiting for doubt that does not exist.
        let mut s = armed_live("moss-1");
        assert!(VERIFY_ARM_GRACE > 16, "the point of this test is being inside it");
        let done = s
            .observe_verification(16, WALL + 16, &Observation::Down)
            .expect("no grace applies to a claim moss watched land");
        assert!(done.revoked);
    }

    #[test]
    fn a_republish_over_a_standing_claim_starts_a_fresh_check() {
        // The slot living past live must not make a re-publish idempotent.
        let mut s = armed_live("moss-1");
        let armed = arm(&mut s, 100, "moss-2").expect("a new generation is a new check");
        assert_eq!(armed.state, PublishVerdictState::Checking);
        assert_eq!(s.verifying_generation().as_deref(), Some("moss-2"));
        // And the standing claim is gone with it: the old generation's
        // reachability says nothing about the publish now on the wire.
        assert_eq!(
            s.publish_verdict().map(|v| v.state),
            Some(PublishVerdictState::Checking)
        );
    }

    #[test]
    fn a_standing_claim_costs_the_idle_cadence_and_no_more() {
        // The header promises one loopback GET per IDLE_TICK while the site
        // serves. A retained slot must not quietly turn that into 60s forever.
        let mut s = armed_live("moss-1");
        s.observe(1_000, &Observation::Up(up_probe(Some(true))));
        assert_eq!(s.next_tick(1_000), IDLE_TICK);

        // Once the site is down the base cadence tightens on its own — the
        // timeline matters again, and that is the not-serving ladder's rule,
        // not a verification one.
        s.observe(1_100, &Observation::Down);
        assert_eq!(s.next_tick(1_100), WATCHFUL_TICK);
    }

    #[test]
    fn the_two_config_derivations_are_complements() {
        // `pending_verification` and `verified_generation` read the same three
        // fields and must never both answer, or a folder open would arm the
        // wrong half of the machine.
        let mut config = crate::domain::types::DomainDeploymentConfig {
            deploy_method: Some(crate::system::stack_install::ONIONPRESS_CHANNEL_ID.to_string()),
            metadata: Some(
                [("generation".to_string(), "moss-1".to_string())]
                    .into_iter()
                    .collect(),
            ),
            ..Default::default()
        };
        assert_eq!(pending_verification(&config).as_deref(), Some("moss-1"));
        assert_eq!(verified_generation(&config), None);

        config.last_verified_generation = Some("moss-1".to_string());
        assert_eq!(pending_verification(&config), None);
        assert_eq!(verified_generation(&config).as_deref(), Some("moss-1"));

        // A publish to anywhere else cancels both: the OnionPress stack is not
        // where this site lives any more.
        config.deploy_method = Some("moss".to_string());
        assert_eq!(pending_verification(&config), None);
        assert_eq!(verified_generation(&config), None);
    }

    #[test]
    fn a_newer_publish_supersedes_the_one_being_verified() {
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let armed = arm(&mut s, 30, "moss-2").expect("new generation re-announces checking");
        assert_eq!(armed.generation, "moss-2");
        assert_eq!(s.verifying_generation().as_deref(), Some("moss-2"));

        // The receiver still serving the OLD publish no longer counts.
        assert_eq!(s.observe_verification(35, WALL + 35, &probe_for("moss-1")), None);
        let t = s
            .observe_verification(40, WALL + 40, &probe_for("moss-2"))
            .expect("live on the superseding generation");
        assert_eq!(t.verdict.generation, "moss-2");
    }

    #[test]
    fn re_arming_the_same_generation_is_a_no_op() {
        // Resume-on-folder-open races the running check; the slot must not
        // restart, and the arm grace must keep counting from the FIRST arm.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        assert_eq!(arm(&mut s, 50, "moss-1"), None, "no duplicate checking announcement");
        let t = s
            .observe_verification(
                VERIFY_ARM_GRACE + 1,
                WALL + VERIFY_TERMINAL_ELAPSED,
                &failing_probe("moss-1", "504"),
            )
            .expect("grace counts from the first arm, not the re-arm");
        assert_eq!(t.verdict.state, PublishVerdictState::Unreachable);
    }

    #[test]
    fn the_recovery_ladder_is_untouched_by_a_pending_verification() {
        // Freshness and verification gate the PREDICATE only; the not-serving
        // ladder keeps its own clocks and still intervenes on schedule.
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        let unserved = Observation::Up(up_probe(Some(false)));
        for t in (0..SELF_HEAL_GRACE).step_by(60) {
            assert_eq!(s.observe(t, &unserved), None, "moss acted at t={t}");
        }
        assert_eq!(s.observe(SELF_HEAL_GRACE, &unserved), Some(RecoveryTier::Start));
    }

    #[test]
    fn when_the_stack_is_down_the_diagnosis_says_so() {
        // A dead receiver is the one failure moss can name on its own:
        // distinguishable from "the status check isn't reporting".
        let mut s = Supervisor::default();
        arm(&mut s, 0, "moss-1");
        assert_eq!(s.observe_verification(5, WALL + 5, &Observation::Down), None);
        let t = s
            .observe_verification(VERIFY_ARM_GRACE, WALL + VERIFY_TERMINAL_ELAPSED, &Observation::Down)
            .expect("terminal");
        assert_eq!(t.verdict.http_code.as_deref(), Some(STACK_DOWN_CODE));
    }

    #[test]
    fn verification_tightens_the_cadence_while_a_check_is_open() {
        let mut s = Supervisor::default();
        s.observe(0, &Observation::Up(up_probe(Some(true))));
        arm(&mut s, 0, "moss-1");
        // The eager window: a healthy publish confirms in seconds.
        assert_eq!(s.next_tick(1), VERIFYING_TICK);
        // Window over, no lease: the pending slot keeps the watch at 60s even
        // though the serving machine alone would idle at 300s.
        assert_eq!(s.next_tick(VERIFYING_WINDOW), WATCHFUL_TICK);
        s.note_publish(VERIFYING_WINDOW);
        assert_eq!(s.next_tick(VERIFYING_WINDOW + 1), ATTENTIVE_TICK);

        // The terminal does not loosen the cadence — the diagnosis watches on.
        s.observe_verification(
            VERIFY_ARM_GRACE + VERIFYING_WINDOW,
            WALL + PUBLISH_LEASE + VERIFY_TERMINAL_ELAPSED,
            &failing_probe("moss-1", "504"),
        )
        .expect("terminal");
        assert_eq!(s.next_tick(VERIFYING_WINDOW + PUBLISH_LEASE), WATCHFUL_TICK);
        // What the cadence does once the check CLOSES belongs to
        // `a_standing_claim_costs_the_idle_cadence_and_no_more`.
    }

    #[test]
    fn the_pull_surface_reports_the_slot_as_it_stands() {
        // Reload survival: a mount-time drain must see exactly what the last
        // completed observation established.
        let mut s = Supervisor::default();
        assert_eq!(s.publish_verdict(), None, "idle");

        arm(&mut s, 0, "moss-1");
        let v = s.publish_verdict().expect("armed");
        assert_eq!(v.state, PublishVerdictState::Checking);
        assert_eq!(v.http_code, None, "no observation yet");

        s.observe_verification(5, WALL + 5, &failing_probe("moss-1", "504"));
        let v = s.publish_verdict().expect("still checking");
        assert_eq!(v.state, PublishVerdictState::Checking);
        assert_eq!(v.http_code.as_deref(), Some("504"), "carries the last code");

        s.observe_verification(
            VERIFY_ARM_GRACE,
            WALL + VERIFY_TERMINAL_ELAPSED,
            &failing_probe("moss-1", "504"),
        )
        .expect("terminal");
        assert_eq!(
            s.publish_verdict().map(|v| v.state),
            Some(PublishVerdictState::Unreachable)
        );

        s.observe_verification(
            VERIFY_ARM_GRACE + 60,
            WALL + VERIFY_TERMINAL_ELAPSED + 60,
            &probe_for("moss-1"),
        )
        .expect("live");
        assert_eq!(s.publish_verdict(), None, "verified is nothing to show");
    }

    #[test]
    fn classify_moss_verification_matches_verdict_table() {
        // one case per row of the verdict table.
        assert_eq!(
            classify_moss_verification(ControlProbe::ServingNewGeneration, PublicFetch::Reachable),
            PublishVerdictState::Live,
            "row 1: the origin serves this generation and the public address reaches it"
        );
        assert_eq!(
            classify_moss_verification(
                ControlProbe::ServingNewGeneration,
                PublicFetch::Unreachable
            ),
            PublishVerdictState::UnreachableHere,
            "row 2: confirmed on the server, unreachable from here"
        );
        assert_eq!(
            classify_moss_verification(ControlProbe::ServingNewGeneration, PublicFetch::Outdated),
            PublishVerdictState::Outdated,
            "confirmed on the server, but a visitor still gets an older page"
        );
        assert_eq!(
            classify_moss_verification(ControlProbe::Unreachable, PublicFetch::Reachable),
            PublishVerdictState::Offline,
            "row 3: control probe unreachable outranks any public-fetch outcome"
        );
        assert_eq!(
            classify_moss_verification(
                ControlProbe::ServingOlderGeneration,
                PublicFetch::Unreachable
            ),
            PublishVerdictState::Incomplete,
            "row 4: still serving the previous generation outranks any public-fetch outcome"
        );
    }
}
