//! OS-native folder picker + last-selected-directory persistence (ex
//! `system/utils.rs`). It stays a sibling here until its final module is decided.

use std::fs;
use std::path::Path;
use tauri::Manager;

/// Gets the last selected directory from app configuration.
///
/// Retrieves the user's previously selected directory from persistent storage
/// for the directory picker dialog. Used to provide a better user experience
/// by remembering the last location.
///
/// # Arguments
/// * `app` - Tauri application handle for configuration access
///
/// # Returns
/// * `Some(String)` - Previously selected directory path
/// * `None` - No previous selection or configuration error
pub fn get_last_selected_directory(app: &tauri::AppHandle) -> Option<String> {
    app.path()
        .app_config_dir()
        .ok()
        .and_then(|config_dir| {
            let pref_file = config_dir.join("directory_preference.txt");
            fs::read_to_string(pref_file).ok()
        })
        .and_then(|content| {
            let path = content.trim();
            if Path::new(path).exists() {
                Some(path.to_string())
            } else {
                None
            }
        })
}

/// Saves the selected directory to app configuration.
///
/// Persists the user's directory selection for future use by the directory
/// picker dialog. Creates the configuration file if it doesn't exist.
///
/// # Arguments
/// * `app` - Tauri application handle for configuration access
/// * `directory` - Directory path to save
///
/// # Returns
/// * `Ok(())` - Successfully saved
/// * `Err(String)` - Failed to save configuration
pub fn save_last_selected_directory(app: &tauri::AppHandle, directory: &str) -> Result<(), String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Failed to get config directory: {}", e))?;

    fs::create_dir_all(&config_dir)
        .map_err(|e| format!("Failed to create config directory: {}", e))?;

    let pref_file = config_dir.join("directory_preference.txt");
    fs::write(pref_file, directory)
        .map_err(|e| format!("Failed to save directory preference: {}", e))?;

    Ok(())
}

/// Probe schedule for "did the native folder picker actually appear?".
/// Front-loaded (first check at 500ms) so a genuinely-failed open errors fast;
/// total ~3.5s before we give up looking.
const PANEL_PROBE_SCHEDULE: [std::time::Duration; 4] = [
    std::time::Duration::from_millis(500),
    std::time::Duration::from_millis(500),
    std::time::Duration::from_millis(1000),
    std::time::Duration::from_millis(1500),
];

/// Resolves ONLY when every probe across `schedule` reports the panel absent —
/// i.e. we are confident the picker failed to open. A single sighting means
/// the picker is up and the user is browsing at their own pace, which is not a
/// failure mode: the future then pends forever and the caller simply awaits
/// the pick. (A wall-clock timeout would race the USER: someone browsing for
/// minutes would have their eventual pick silently dropped.)
async fn panel_never_appeared<F, Fut>(probe: F, schedule: &[std::time::Duration])
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for delay in schedule {
        tokio::time::sleep(*delay).await;
        if probe().await {
            std::future::pending::<()>().await;
        }
    }
}

/// Main-thread probe: is a native open/save panel currently on screen?
/// Dispatch failures resolve `true` (assume present) — the probe must never
/// fail-fast a picker that is actually up.
async fn open_panel_probe(app: tauri::AppHandle) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dispatched = app.run_on_main_thread(move || {
        let _ = tx.send(crate::platform::open_panel_on_screen());
    });
    if dispatched.is_err() {
        return true;
    }
    rx.await.unwrap_or(true)
}

/// Open the OS-native folder picker and return the chosen path, or `None` on cancel.
///
/// Shared kernel for all folder-pick flows (launcher, tray). Handles:
/// - Default directory: last-selected folder (via `get_last_selected_directory`),
///   falling back to `$HOME`.
/// - Dialog placement: the picker sheets off the visible launcher window
///   `rfd` presents a *parented* panel as a sheet
///   (`beginSheetModalForWindow:`); a sheet requires a visible host, and the
///   launcher is the one deliberately-visible home surface. Never parent to the
///   `main` shell — a hidden host would be forced visible as a gray window.
/// - Saves the chosen path via `save_last_selected_directory` on success.
///
/// Callers are responsible for any activation-policy changes (dock-icon dance)
/// and for post-pick window management (close launcher, etc.).
pub async fn pick_folder_dialog(
    app: &tauri::AppHandle,
    title: &str,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let default_dir = get_last_selected_directory(app).unwrap_or_else(|| {
        // Cross-platform home (USERPROFILE on Windows, HOME on Unix).
        dirs::home_dir()
            .and_then(|p| p.to_str().map(String::from))
            .unwrap_or_else(|| ".".to_string())
    });

    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title(title)
        .set_directory(&default_dir);

    // The picker sheets off the VISIBLE launcher window — a
    // sheet requires a visible host, and the launcher is the one deliberately-
    // visible home surface. Every entry point shows the launcher first
    // (launcher CTA: already visible; tray Open Folder…: build_with_directory_picker
    // shows it). If it is somehow hidden, rfd still sheets the panel onto the
    // app's main/first window (rfd 0.16 beginSheetModalForWindow: in both
    // paths) — if THAT host is also hidden the panel never displays, which the
    // appearance probe below turns into a fast, logged error.
    if let Some(ref win) = app.get_webview_window(crate::startup::launcher::LAUNCHER_LABEL) {
        if win.is_visible().unwrap_or(false) {
            // allow:dialog-parent visible launcher window only
            builder = builder.set_parent(win);
        }
    }

    builder.pick_folder(move |path| {
        let _ = sender.send(path);
    });

    // Verify-then-wait: fail fast ONLY if the panel demonstrably never opened
    // (macOS XPC/activation races can make openPanel produce nothing). Once
    // the panel is sighted — or on platforms without a probe — wait
    // indefinitely: cancel/pick always resolves the channel, and the user's
    // browsing time is theirs.
    let app_for_probe = app.clone();
    let mut receiver = receiver;
    let picked = tokio::select! {
        // biased + receiver first: on a tie (pick lands just as the last probe
        // reports absent) the user's answer always wins.
        biased;
        res = &mut receiver => match res {
            Ok(p) => p,
            Err(_) => {
                log::warn!("[picker] dialog channel closed without a pick");
                return Err("The folder picker closed unexpectedly. Please try again.".to_string());
            }
        },
        _ = panel_never_appeared(
            move || open_panel_probe(app_for_probe.clone()),
            &PANEL_PROBE_SCHEDULE,
        ) => {
            log::warn!("[picker] folder picker never appeared — failing fast");
            // A panel that materializes LATER than the probe window would be
            // orphaned with a dead channel — keep the receiver alive so a late
            // pick is at least visible in the log instead of vanishing.
            tokio::spawn(async move {
                if let Ok(Some(p)) = receiver.await {
                    log::warn!(
                        "[picker] late pick arrived after fail-fast (panel appeared >3.5s in): {} — ignored",
                        p
                    );
                }
            });
            return Err(
                "The folder picker did not open. Try again after bringing moss to the front."
                    .to_string(),
            );
        }
    };

    if let Some(ref path) = picked {
        let path_str = path.to_string();
        if let Err(e) = save_last_selected_directory(app, &path_str) {
            log::warn!("Failed to save directory preference: {e}");
        }
        return Ok(Some(path_str));
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── panel_never_appeared (picker verify-then-wait) ──

    #[tokio::test]
    async fn panel_never_appeared_resolves_when_no_probe_ever_sees_the_panel() {
        // All probes report absent → we are confident the picker failed to
        // open, and the future resolves (the caller fails fast).
        let fast = [std::time::Duration::from_millis(1); 3];
        panel_never_appeared(|| async { false }, &fast).await;
    }

    #[tokio::test]
    async fn panel_never_appeared_pends_forever_once_the_panel_is_seen() {
        // One sighting means the picker is up and the user is browsing —
        // browsing is not a failure mode, so the future must never resolve.
        let fast = [std::time::Duration::from_millis(1); 3];
        let seen = std::sync::atomic::AtomicU32::new(0);
        let verdict = tokio::select! {
            _ = panel_never_appeared(
                || async {
                    // absent on the first probe, present from the second on
                    seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 1
                },
                &fast,
            ) => "resolved",
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => "still-pending",
        };
        assert_eq!(verdict, "still-pending");
    }
}
