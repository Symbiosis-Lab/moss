//! The threshold screen's wire contract — the ONE wire-shaped type family the
//! nested-site guard hands across to the frontend (the interception
//! rule), plus the rendezvous the guard awaits its answer on.
//!
//! The shapes mirror `node_modules/@symbiosis-lab/moss-ui/src/ui/preview/threshold/seam.ts` exactly; that
//! module re-exports the generated bindings types, so the two sides cannot
//! drift without a compile error over there. The moss-build detector structs
//! (`moss_build::nested_roots`) stay serialization-free on purpose — the wire
//! form is an app-side choice, converted at the seam.
//!
//! Rendezvous: `prompt` events go out on the typed bus
//! (`MossEvent::ThresholdPrompt`); the screen answers through the
//! `submit_threshold_decision` command, which resolves the oneshot the guard
//! parked in [`PENDING`]. `await_decision` also watches the surface's
//! liveness so a closed window resolves to `Cancel` — the open funnel never
//! hangs, and never defaults to a destructive answer.
//!
//! Every question carries a generation **token** (minted per guard pass).
//! It exists because two opens can overlap — a second folder opened while a
//! question is up — and the token is what keeps the passes from answering
//! or cleaning up each other: a decision must quote its prompt's token or
//! it is refused (the same stance the decision mapping takes for unknown
//! paths), `clear_pending` only clears its own generation, and the frontend
//! ignores a `ThresholdResolved` for a prompt it is not showing.

use moss_build::nested_roots;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

// moss-build owns these types because `ThresholdPrompt` rides
// `MossEvent::ThresholdPrompt`; only the app waits for the answer (PENDING below).
pub use moss_build::types::events::{
    NestedRootInfo, NestedRootsReport, RootClass, SuggestedSite, ThresholdPrompt,
    ThresholdPromptKind,
};

/// Map the decision layer's index-vocabulary guess to the wire form —
/// `ThresholdPrompt::owned` now takes the wire type (its impl crossed;
/// `SiteSuggestion` stays app-side with the GUI guard).
pub fn suggested_site(
    report: &nested_roots::NestedRootsReport,
    suggestion: Option<super::SiteSuggestion>,
) -> Option<SuggestedSite> {
    suggestion.and_then(|s| match s {
        super::SiteSuggestion::Outer => Some(SuggestedSite::Outer),
        super::SiteSuggestion::Nested(i) => report
            .nested
            .get(i)
            .map(|n| SuggestedSite::Nested { abs_path: n.abs_path.clone() }),
    })
}

/// The screen's one answer (`seam.ts` `GuardDecision`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuardDecision {
    OpenHere,
    OpenNested { abs_path: String },
    Cancel,
}

/// One parked question: its generation token, whether the frontend transport
/// acknowledged receiving it, and the channel its answer resolves.
struct Pending {
    token: u32,
    acked: bool,
    tx: tokio::sync::oneshot::Sender<GuardDecision>,
}

/// The one in-flight question's answer slot. One guard runs per open; a
/// NEWER pass replaces (and thereby cancels) a stale predecessor — dropping
/// the old sender resolves its receiver to `Cancel` — while an older pass
/// can never displace or clean up a newer one (the supersede rule).
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// Generation counter; every guard pass mints one token from it, so tokens
/// order passes even when their futures interleave.
static NEXT_TOKEN: AtomicU32 = AtomicU32::new(1);

/// The two refusal texts, shared with the frontend's error classification
/// (threshold-pass.ts tells "this question is dead" from a transient error
/// by these words).
pub(crate) const ERR_NOT_AWAITING: &str = "no threshold question is awaiting a decision";
pub(crate) const ERR_STALE: &str = "stale threshold decision: a newer question replaced this one";

pub(crate) fn mint_token() -> u32 {
    NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)
}

/// Park an answer slot for the prompt about to be emitted. If a NEWER pass
/// already owns the slot, this pass lost the race before it asked: the
/// returned receiver resolves `Cancel` immediately (its sender is dropped
/// here), and the newer question is left untouched.
pub(crate) fn register_pending(token: u32) -> tokio::sync::oneshot::Receiver<GuardDecision> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut slot = PENDING.lock().unwrap();
    match slot.as_ref() {
        Some(p) if p.token > token => drop(tx),
        _ => *slot = Some(Pending { token, acked: false, tx }),
    }
    rx
}

/// Forget the slot once the guard stopped listening — but only its OWN
/// generation: a predecessor's cleanup running late must not drop the
/// question a newer pass just parked (the supersede-survives-cleanup rule).
pub(crate) fn clear_pending(token: u32) {
    let mut slot = PENDING.lock().unwrap();
    if matches!(slot.as_ref(), Some(p) if p.token == token) {
        *slot = None;
    }
}

/// Only the app shell that renders the threshold screen may answer (or ack)
/// a question. The old folder's plugin webview is alive exactly while an
/// owned prompt is pending. The invoke handler already refuses it every command
/// off its allow list; this also refuses any other webview that is not the shell.
pub(crate) fn refuse_wrong_caller(label: &str) -> Result<(), String> {
    crate::system::window_controller::require_app_shell(label, "threshold decisions")
}

/// The frontend transport saw the prompt event — the guard's proof that a
/// surface is actually showing the question (a webview HANDLE existing says
/// nothing about a mounted listener). Unblocks [`await_ack`].
#[tauri::command]
#[specta::specta]
pub fn acknowledge_threshold_prompt(webview: tauri::Webview, token: u32) -> Result<(), String> {
    refuse_wrong_caller(webview.label())?;
    let mut slot = PENDING.lock().unwrap();
    match slot.as_mut() {
        Some(p) if p.token == token => {
            p.acked = true;
            Ok(())
        }
        Some(_) => Err(ERR_STALE.to_string()),
        None => Err(ERR_NOT_AWAITING.to_string()),
    }
}

/// The threshold screen's decision, handed back to the awaiting guard. The
/// quoted token has to be the parked question's own — an answer meant for an
/// older prompt is refused rather than resolved against a newer one, because
/// `OpenHere`/`Cancel` carry no path for the decision mapping to validate.
#[tauri::command]
#[specta::specta]
pub fn submit_threshold_decision(
    webview: tauri::Webview,
    decision: GuardDecision,
    token: u32,
) -> Result<(), String> {
    refuse_wrong_caller(webview.label())?;
    submit_decision_inner(decision, token)
}

/// Token-checked resolve, separated from the command so it is testable
/// without a `tauri::Webview`.
pub(crate) fn submit_decision_inner(decision: GuardDecision, token: u32) -> Result<(), String> {
    let mut slot = PENDING.lock().unwrap();
    match slot.as_ref() {
        Some(p) if p.token == token => {
            let p = slot.take().expect("checked Some above");
            // A send can only fail when the guard already resolved (window
            // gone → Cancel); the open is settled either way.
            let _ = p.tx.send(decision);
            Ok(())
        }
        Some(_) => Err(ERR_STALE.to_string()),
        None => Err(ERR_NOT_AWAITING.to_string()),
    }
}

/// Ask, again every `poll` until the transport acks: an event sent before a
/// fresh window's listener is mounted is lost, and showing the same question
/// twice changes nothing on screen. `true` = the question is on a
/// real surface (acked), or already answered/superseded — either way the
/// decision channel will resolve. `false` = nobody showed it within the
/// deadline (listener not mounted, JS error pre-transport, renderer crash
/// behind a live handle) or the surface died — fall back to the dialog
/// chain instead of awaiting an answer that can never come.
pub(crate) async fn await_ack(
    token: u32,
    ask: impl Fn(),
    alive: impl Fn() -> bool,
    deadline: Duration,
    poll: Duration,
) -> bool {
    let started = std::time::Instant::now();
    loop {
        {
            let slot = PENDING.lock().unwrap();
            match slot.as_ref() {
                Some(p) if p.token == token => {
                    if p.acked {
                        return true;
                    }
                }
                // Taken (answered) or replaced (superseded): the receiver
                // resolves on its own either way.
                _ => return true,
            }
        }
        if started.elapsed() >= deadline || !alive() {
            return false;
        }
        ask();
        tokio::time::sleep(poll).await;
    }
}

/// Await the screen's answer, resolving to `Cancel` — never a destructive
/// default, never a hang — when the surface dies first: a dropped sender
/// (superseded prompt) or `alive()` turning false (window closed/destroyed,
/// checked every `poll`).
pub(crate) async fn await_decision(
    mut rx: tokio::sync::oneshot::Receiver<GuardDecision>,
    alive: impl Fn() -> bool,
    poll: Duration,
) -> GuardDecision {
    loop {
        tokio::select! {
            answer = &mut rx => return answer.unwrap_or(GuardDecision::Cancel),
            _ = tokio::time::sleep(poll) => {
                if !alive() {
                    return GuardDecision::Cancel;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
