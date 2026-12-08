//! Activation policy owner. Native reads/writes run together on the main thread.

use tauri::Manager;
use super::LAUNCHER_LABEL;

use std::time::{Duration, Instant};

/// Successful native applications only, never a queued request: the policy
/// last applied, and when AppKit last really changed it.
struct PolicyRecord {
    applied: Option<DesiredPolicy>,
    changed_at: Option<Instant>,
}

static POLICY: std::sync::Mutex<PolicyRecord> =
    std::sync::Mutex::new(PolicyRecord { applied: None, changed_at: None });

fn policy_record() -> std::sync::MutexGuard<'static, PolicyRecord> {
    POLICY.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn last_applied_policy() -> &'static str {
    match policy_record().applied {
        Some(DesiredPolicy::Regular) => "Regular",
        Some(DesiredPolicy::Accessory) => "Accessory",
        None => "Unknown",
    }
}

/// Desired activation policy, derived purely from surface visibility.
/// Regular ⇔ anything user-facing is up, or detached work needs a
/// dock surface; Accessory ⇔ tray-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesiredPolicy {
    Regular,
    Accessory,
}

/// Pure derivation — exhaustively tested, no Tauri runtime.
pub fn policy_for(
    main_visible_with_content: bool,
    launcher_visible: bool,
    detached_live: bool,
) -> DesiredPolicy {
    if main_visible_with_content || launcher_visible || detached_live {
        DesiredPolicy::Regular
    } else {
        DesiredPolicy::Accessory
    }
}

fn apply_on_main_thread(desired: DesiredPolicy) -> Result<(), String> {
    let changed = crate::platform::apply_dock_visibility(desired == DesiredPolicy::Regular)?;
    let mut record = policy_record();
    record.applied = Some(desired);
    if changed {
        record.changed_at = Some(Instant::now());
    }
    Ok(())
}

/// Wait for the native transition before the caller shows a surface. Tauri
/// runs the closure inline when already on the main thread; workers wait for it.
/// AppKit sometimes refuses: the surface is then shown without a Dock icon,
/// and the next reconcile tries again.
pub(super) fn apply_policy(app: &tauri::AppHandle, desired: DesiredPolicy) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let applied = app
        .run_on_main_thread(move || { let _ = tx.send(apply_on_main_thread(desired)); })
        .map_err(|e| format!("dispatch failed: {e}"))
        .and_then(|()| rx.recv().map_err(|e| format!("response failed: {e}"))?);
    if let Err(e) = applied {
        log::warn!("activation policy: {e}");
    }
}

/// Existing XPC settle interval for child webviews and the native folder picker.
pub const ACTIVATION_POLICY_DELAY_MS: u64 = 100;

/// What is left of the settle after the last real policy change: none when the
/// policy never changed or changed long enough ago, whichever surface changed it.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn settle_left(changed_at: Option<Instant>, now: Instant) -> Duration {
    changed_at.map_or(Duration::ZERO, |at| {
        Duration::from_millis(ACTIVATION_POLICY_DELAY_MS).saturating_sub(now.saturating_duration_since(at))
    })
}

pub async fn prepare_to_show(app: &tauri::AppHandle) {
    apply_policy(app, DesiredPolicy::Regular);
    #[cfg(target_os = "macos")]
    {
        let left = settle_left(policy_record().changed_at, Instant::now());
        if !left.is_zero() {
            tokio::time::sleep(left).await;
        }
    }
}

/// Derive visibility when the main-thread task executes, so a delayed hide
/// request cannot demote a surface that has since reopened.
pub fn reconcile_activation_policy(app: &tauri::AppHandle) {
    let app_for_policy = app.clone();
    if let Err(e) = app.run_on_main_thread(move || {
        let app = &app_for_policy;
        let main_visible_with_content = app.get_window("main")
            .map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false)
            && (app.get_webview("preview").is_some() || app.get_webview("action-panel").is_some());
        let launcher_visible = app.get_webview_window(LAUNCHER_LABEL)
            .map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false);
        let detached_live = app.try_state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>()
            .map(|s| s.has_detached()).unwrap_or(false);
        if let Err(e) = apply_on_main_thread(policy_for(main_visible_with_content, launcher_visible, detached_live)) {
            log::error!("activation policy reconciliation failed: {e}");
        }
    }) {
        log::error!("activation policy dispatch failed: {e}");
    }
}

#[cfg(test)]
#[path = "activation_tests.rs"]
mod tests;
