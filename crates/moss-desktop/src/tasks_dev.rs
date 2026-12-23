//! Dev-only Tauri commands for driving the PanelTask renderers from the
//! frontend without a real plugin or build pipeline. Used by the
//! visual-regression Playwright suite and for manual prototype-style
//! exploration of the Ambient hairlines.
//!
//! The module declaration in `lib.rs` is gated behind
//! `#[cfg(any(debug_assertions, feature = "dev-tools"))]`, and the
//! `invoke_handler!` / `collect_commands!` registrations carry the same
//! `cfg`. As a result `dev_simulate_panel_task` is absent from the
//! release binary's command surface — frontend callers must guard their
//! invocation behind `__DEV__` (the symbol simply will not exist in
//! release).

use std::sync::Arc;

use serde::Deserialize;
use specta::Type;
use tauri::State;

use crate::advisory::Advisory;
use crate::tasks::{
    escape_spec_to_action, TaskHandle, TaskId, TaskKind, TaskRegistry, TaskScope,
    TaskTone, WindowId,
};

/// One step in a synthesized PanelTask script. The frontend constructs
/// these inline (`{ kind: "progress", fraction: 0.42 }`) so a Playwright
/// spec can deterministically drive the hairline through its lifecycle
/// without depending on a build pipeline or plugin.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SimulatedStep {
    /// Single progress event. `delay_ms` schedules the *next* step; this
    /// step fires immediately on receipt.
    Progress {
        fraction: Option<f32>,
        message: Option<String>,
        delay_ms: Option<u64>,
    },
    /// Pause for an out-of-band user action.
    Awaiting {
        directive: String,
        /// "cancel" | "resend:Affordance label" | "recheck:Affordance label"
        escape: String,
        delay_ms: Option<u64>,
    },
    /// Terminal success. `advisories` lets the harness drive the
    /// done-with-advisories surfaces: an empty list is a clean success
    /// (`succeeded`), a non-blocking `ShippedDegraded` rides the success
    /// (e.g. the quiet info toast on a Workspace Job), and a
    /// `Blocking` advisory flips the run to `Failed` through the smart
    /// constructor (the severity gavel) — so a "succeeded"
    /// step can render the gavel without a real plugin.
    Succeeded {
        receipt: Option<String>,
        #[serde(default)]
        advisories: Vec<Advisory>,
    },
    /// Terminal failure. With `advisory` set, the harness drives the typed
    /// root cause and its recovery `action` (the toast /
    /// NeedsAction interrupt); without it, the bare `error` synthesizes one.
    Failed {
        error: String,
        recoverable: bool,
        #[serde(default)]
        advisory: Option<Advisory>,
    },
    Cancelled,
}

/// Args for `dev_simulate_panel_task`. The caller picks scope/tone
/// directly, then enumerates the lifecycle steps.
#[derive(Debug, Deserialize, Type)]
pub struct DevSimulateArgs {
    pub window_id: String,
    pub scope: TaskScope,
    pub tone: TaskTone,
    pub kind: TaskKind,
    pub title: Option<String>,
    pub steps: Vec<SimulatedStep>,
}

fn apply_step(handle: &TaskHandle, step: &SimulatedStep) {
    match step {
        SimulatedStep::Progress {
            fraction, message, ..
        } => handle.progress(*fraction, message.clone()),
        SimulatedStep::Awaiting {
            directive, escape, ..
        } => handle.awaiting(directive.clone(), escape_spec_to_action(escape)),
        SimulatedStep::Succeeded { receipt, advisories } => {
            if advisories.is_empty() {
                handle.succeeded(receipt.clone());
            } else {
                // `done` is the smart constructor: a Blocking advisory flips
                // to Failed; otherwise it's a success
                // carrying the advisories.
                handle.done(receipt.clone(), advisories.clone());
            }
        }
        SimulatedStep::Failed {
            error,
            recoverable,
            advisory,
        } => match advisory {
            Some(adv) => handle.failed_with(adv.clone()),
            None => handle.failed(error.clone(), *recoverable),
        },
        SimulatedStep::Cancelled => handle.cancelled(),
    }
}

/// Drive a synthetic PanelTask through a scripted lifecycle. Returns the
/// spawned task id so the caller can correlate with `MossEvent::PanelTaskUpdate`
/// payloads.
///
/// Steps fire on a tokio timer thread; the command returns as soon as
/// the task is spawned so the Playwright spec can interleave assertions
/// with later step arrivals.
#[tauri::command]
#[specta::specta]
pub async fn dev_simulate_panel_task(
    args: DevSimulateArgs,
    registry: State<'_, Arc<TaskRegistry>>,
) -> Result<TaskId, String> {
    let registry_clone = Arc::clone(&registry);
    let mut handle = registry_clone.spawn(
        WindowId::from(args.window_id),
        args.scope,
        args.kind,
        args.tone,
    );
    if let Some(title) = args.title.as_deref() {
        handle.title(title);
    }
    let id = handle.id;

    // Schedule the steps on a tokio task so the command can return early.
    // The handle is moved into the spawned task; each step's `delay_ms`
    // (if present) gates the NEXT step's arrival.
    let steps = args.steps;
    tokio::spawn(async move {
        for step in steps.iter() {
            apply_step(&handle, step);
            let delay = match step {
                SimulatedStep::Progress { delay_ms, .. }
                | SimulatedStep::Awaiting { delay_ms, .. } => *delay_ms,
                _ => None,
            };
            if let Some(ms) = delay {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            }
        }
    });

    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_spec_maps_to_typed_actions() {
        // The shared `escape_spec_to_action` boundary helper (in
        // `crate::tasks`) maps the simulator's stringly escape dialect to a
        // typed `Action`, the same mapping the plugin lifecycle router uses.
        use crate::advisory::{Action, AppOp};
        assert!(matches!(escape_spec_to_action("cancel"), Action::None));
        match escape_spec_to_action("recheck:Recheck DNS") {
            Action::InApp { op: AppOp::RecheckDns, label, .. } => {
                assert_eq!(label, "Recheck DNS")
            }
            other => panic!("expected InApp(RecheckDns), got {other:?}"),
        }
        match escape_spec_to_action("resend:Resend email") {
            Action::InApp { op: AppOp::SignIn, label, .. } => {
                assert_eq!(label, "Resend email")
            }
            other => panic!("expected InApp(SignIn), got {other:?}"),
        }
        // Unknown prefix → safe default (bare cancel).
        assert!(matches!(escape_spec_to_action("garbage"), Action::None));
    }

    /// The Step-3 advisory-carrying steps drive the same smart constructors a
    /// real producer uses: a Blocking advisory on a `Succeeded` step flips to
    /// `Failed` (the gavel), and a non-blocking `ShippedDegraded` rides the
    /// success (the path that surfaces the quiet info toast). This is
    /// what lets the advisory-review harness reproduce every advisory window
    /// without a real plugin or build.
    #[test]
    fn simulated_success_advisories_drive_the_gavel_and_degraded_paths() {
        use crate::advisory::{Action, Advisory, Scope, Severity};
        use crate::tasks::{TaskRegistry, TaskState};

        let registry = Arc::new(TaskRegistry::new());
        let win = WindowId::from("main");

        // Blocking advisory on a "success" => Failed (the gavel).
        let blocking = registry.spawn(
            win.clone(),
            TaskScope::Workspace,
            TaskKind::Syndicate,
            TaskTone::Ambient,
        );
        let blocking_id = blocking.id;
        apply_step(
            &blocking,
            &SimulatedStep::Succeeded {
                receipt: Some("done".into()),
                advisories: vec![Advisory {
                    scope: Scope::Account,
                    severity: Severity::Blocking,
                    item: None,
                    what: "subscription required".into(),
                    action: Action::None,
                }],
            },
        );

        // Non-blocking ShippedDegraded rides the success.
        let degraded = registry.spawn(
            win.clone(),
            TaskScope::Workspace,
            TaskKind::Syndicate,
            TaskTone::Ambient,
        );
        let degraded_id = degraded.id;
        apply_step(
            &degraded,
            &SimulatedStep::Succeeded {
                receipt: Some("Syndicated · 2 posts".into()),
                advisories: vec![Advisory {
                    scope: Scope::Environment,
                    severity: Severity::ShippedDegraded,
                    item: None,
                    what: "1 post could not be syndicated".into(),
                    action: Action::None,
                }],
            },
        );

        let tasks = registry.tasks(&win, TaskScope::Workspace);
        let blocked = tasks.iter().find(|t| t.id == blocking_id).unwrap();
        assert!(
            matches!(blocked.state, TaskState::Failed { .. }),
            "a Blocking advisory on a simulated success must flip to Failed",
        );
        let shipped = tasks.iter().find(|t| t.id == degraded_id).unwrap();
        match &shipped.state {
            TaskState::Succeeded { advisories, .. } => {
                assert_eq!(advisories.len(), 1);
                assert!(matches!(advisories[0].severity, Severity::ShippedDegraded));
            }
            other => panic!("expected Succeeded carrying the advisory, got {other:?}"),
        }
    }
}
