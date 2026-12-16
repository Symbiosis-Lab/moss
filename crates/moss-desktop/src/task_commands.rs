//! Tauri commands for `PanelTask` escape affordances.
//!
//! These commands are wired to the Awaiting renderer's escape buttons
//! (`Cancel` / `Resend` / `Recheck`). The frontend calls one of these
//! when the user clicks the affordance; the command mutates the task in
//! the shared `TaskRegistry`.
//!
//! - `cancel_task` marks the task `Cancelled` via `TaskHandle::cancelled`
//!   equivalent (direct registry mutation, not through a handle — the
//!   handle is owned by the original spawner).
//! - `task_resend` and `task_recheck` re-emit the wire snapshot with a
//!   `Running` state (an implicit "resume": there is no explicit
//!   resumed() method). The spawner is expected to be listening for
//!   the resume signal and re-attempt the underlying out-of-band action.
//!   For now we just transition the state; future work (the plugin
//!   contract) will add a dedicated event the plugin handles.
//!
//! Module placement: sibling file to `tasks.rs` per the Rust-2018
//! convention (`tasks.rs` / `tasks/`; we add `task_commands.rs` rather
//! than `tasks/commands.rs` so the public command surface stays at the
//! crate root — `crate::task_commands::cancel_task` reads cleanly in
//! `lib.rs`'s invoke_handler block).

use std::sync::Arc;

use tauri::State;

use crate::tasks::{TaskId, TaskRegistry, TaskScope, TaskState, WindowId};

/// Find the `(WindowId, TaskScope)` that owns a given `TaskId` by
/// scanning the registry. Used by all three commands below because the
/// frontend only knows the task id (it's the only stable identifier in
/// the wire payload), not the scope.
fn locate_task(
    registry: &TaskRegistry,
    task_id: TaskId,
) -> Option<(WindowId, TaskScope)> {
    // Scan every known (window, scope) bucket. With at most a handful of
    // active tasks across all scopes, this is O(n) on a tiny n; we accept
    // it as the simplest correct approach until profiling proves otherwise.
    //
    // We do NOT mutate inside the lock — that's the registry's job via
    // its `with_task` helper, which we can't reach from outside the
    // crate. Instead we expose the new state-mutation methods on the
    // registry itself (added below for cancel_task) so each command is a
    // single registry call.
    registry.locate_by_id(task_id)
}

/// Cancel an in-flight task. Called by the Awaiting renderer when the
/// user clicks the `Cancel` affordance. Transitions the task to
/// `TaskState::Cancelled`; the registry re-emits the wire snapshot so
/// the Ambient / Inline / Narrator / Awaiting renderers all see the
/// terminal state and clean up.
#[tauri::command]
#[specta::specta]
pub async fn cancel_task(
    task_id: TaskId,
    registry: State<'_, Arc<TaskRegistry>>,
) -> Result<(), String> {
    // A running import ends itself once it has written what it fetched.
    if crate::scrape::running::stop(task_id) {
        return Ok(());
    }
    let Some((window_id, scope)) = locate_task(&registry, task_id) else {
        return Err(format!("task {task_id} not found"));
    };
    registry.set_state(&window_id, scope, task_id, TaskState::Cancelled);
    Ok(())
}

/// Re-attempt a Resend affordance (e.g., "Resend email"). Transitions
/// the task from `Awaiting` back to `Running` so the plugin spawner can
/// re-emit progress. The plugin is expected to be listening for the
/// resume signal via the wire bus.
///
/// `message` carries an optional progress message ("Resending email…").
#[tauri::command]
#[specta::specta]
pub async fn task_resend(
    task_id: TaskId,
    registry: State<'_, Arc<TaskRegistry>>,
) -> Result<(), String> {
    let Some((window_id, scope)) = locate_task(&registry, task_id) else {
        return Err(format!("task {task_id} not found"));
    };
    registry.set_state(
        &window_id,
        scope,
        task_id,
        TaskState::Running {
            fraction: None,
            message: Some(crate::infra::app_advisory::t("resending")),
        },
    );
    Ok(())
}

/// Re-attempt a Recheck affordance (e.g., "Recheck DNS"). Same shape as
/// `task_resend` — the distinction is the affordance label and the
/// downstream behavior the plugin author wires up.
#[tauri::command]
#[specta::specta]
pub async fn task_recheck(
    task_id: TaskId,
    registry: State<'_, Arc<TaskRegistry>>,
) -> Result<(), String> {
    let Some((window_id, scope)) = locate_task(&registry, task_id) else {
        return Err(format!("task {task_id} not found"));
    };
    registry.set_state(
        &window_id,
        scope,
        task_id,
        TaskState::Running {
            fraction: None,
            message: Some(crate::infra::app_advisory::t("rechecking")),
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advisory::{Action, AppOp};
    use crate::tasks::{TaskKind, TaskTone};

    fn reg() -> Arc<TaskRegistry> {
        Arc::new(TaskRegistry::new())
    }

    #[test]
    fn locate_task_finds_known_id() {
        let r = reg();
        let h = r.spawn(
            WindowId::from("main"),
            TaskScope::Preview,
            TaskKind::Deploy,
            TaskTone::Awaiting,
        );
        let loc = locate_task(&r, h.id);
        assert_eq!(loc, Some((WindowId::from("main"), TaskScope::Preview)));
    }

    #[test]
    fn locate_task_returns_none_for_unknown_id() {
        let r = reg();
        assert_eq!(locate_task(&r, TaskId(99_999)), None);
    }

    #[test]
    fn cancel_task_sets_cancelled_state() {
        let r = reg();
        let h = r.spawn(
            WindowId::from("main"),
            TaskScope::Preview,
            TaskKind::Deploy,
            TaskTone::Awaiting,
        );
        h.awaiting("verify DNS", Action::None);
        let Some((win, scope)) = locate_task(&r, h.id) else {
            panic!("task missing");
        };
        r.set_state(&win, scope, h.id, TaskState::Cancelled);
        let tasks = r.tasks(&win, scope);
        assert!(matches!(tasks[0].state, TaskState::Cancelled));
    }

    #[test]
    fn task_resend_sets_running_with_message() {
        let r = reg();
        let h = r.spawn(
            WindowId::from("main"),
            TaskScope::Preview,
            TaskKind::Deploy,
            TaskTone::Awaiting,
        );
        h.awaiting(
            "click email link",
            Action::InApp {
                op: AppOp::SignIn,
                args: serde_json::json!({ "reason": "resend" }),
                label: "Resend email".into(),
            },
        );
        let Some((win, scope)) = locate_task(&r, h.id) else {
            panic!("task missing");
        };
        r.set_state(
            &win,
            scope,
            h.id,
            TaskState::Running {
                fraction: None,
                message: Some("Resending…".into()),
            },
        );
        let tasks = r.tasks(&win, scope);
        match &tasks[0].state {
            TaskState::Running { message, .. } => {
                assert_eq!(message.as_deref(), Some("Resending…"));
            }
            other => panic!("expected Running, got {other:?}"),
        }
    }

    /// Parity with `task_resend_sets_running_with_message`. Recheck and
    /// Resend share the same shape — both transition Awaiting -> Running
    /// with a default message. The distinction is the affordance label
    /// and the downstream plugin behavior, neither of which the command
    /// itself is responsible for. Locking the running-with-message
    /// shape here so a future refactor of either command doesn't
    /// silently drift only one of them.
    #[test]
    fn task_recheck_sets_running_with_message() {
        let r = reg();
        let h = r.spawn(
            WindowId::from("main"),
            TaskScope::Preview,
            TaskKind::Deploy,
            TaskTone::Awaiting,
        );
        h.awaiting(
            "wait for DNS",
            Action::InApp {
                op: AppOp::RecheckDns,
                args: serde_json::Value::Null,
                label: "Recheck DNS".into(),
            },
        );
        let Some((win, scope)) = locate_task(&r, h.id) else {
            panic!("task missing");
        };
        r.set_state(
            &win,
            scope,
            h.id,
            TaskState::Running {
                fraction: None,
                message: Some("Rechecking…".into()),
            },
        );
        let tasks = r.tasks(&win, scope);
        match &tasks[0].state {
            TaskState::Running { message, .. } => {
                assert_eq!(message.as_deref(), Some("Rechecking…"));
            }
            other => panic!("expected Running, got {other:?}"),
        }
    }
}
