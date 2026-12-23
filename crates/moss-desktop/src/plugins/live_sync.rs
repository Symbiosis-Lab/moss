//! When a folder's plugin settings go to the service that applies them: after
//! every build, which a saved setting, a hand edit, a folder sync and opening
//! the folder each cause, after a publish, and again while the service cannot
//! be reached.

use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moss_build::plugins::contributions::live_settings;
use tauri::Manager;

use crate::state::AppState;

/// The newest run; an older one stops at its next wait.
static NEWEST: AtomicU64 = AtomicU64::new(0);

/// Send what the open folder has unsent, in the background. Costs no call when nothing is.
pub(crate) fn kick(app: &tauri::AppHandle, folder: PathBuf) {
    let app = app.clone();
    let open = move |app: &tauri::AppHandle, folder: &PathBuf| app.state::<AppState>().require_project_path().is_ok_and(|now| now == *folder);
    if !open(&app, &folder) {
        return;
    }
    let turn = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    tauri::async_runtime::spawn(async move {
        let path = folder.to_string_lossy().to_string();
        let send = || live_settings::sync_folder(&path, |_| app.state::<AppState>().resolve_identity_for(&folder));
        if until_sent(send, || NEWEST.load(Ordering::Relaxed) == turn && open(&app, &folder)).await {
            crate::events::emit_moss_event(&app, crate::events::MossEvent::LiveSettingsSettled);
        }
    });
}

/// Run `send` until it has nothing left to try, waiting longer each time up to
/// a minute, or until `still` says the work is no longer this run's. `true`
/// when it was this run that finished.
async fn until_sent<F: Future<Output = bool>>(send: impl Fn() -> F, still: impl Fn() -> bool) -> bool {
    let mut wait = Duration::from_secs(5);
    while still() {
        if !send().await {
            return true;
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(Duration::from_secs(60));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::until_sent;
    use std::cell::Cell;

    #[tokio::test(start_paused = true)]
    async fn an_unsent_change_is_tried_within_a_minute_until_it_lands() {
        let (tries, began) = (Cell::new(0), tokio::time::Instant::now());
        let finished = until_sent(
            || async {
                tries.set(tries.get() + 1);
                began.elapsed().as_secs() < 600
            },
            || true,
        )
        .await;
        assert!(finished);
        assert!(began.elapsed().as_secs() <= 660, "sent within a minute of the network's return");
        assert!(tries.get() < 20, "and not hammering before it: {}", tries.get());
    }

    #[tokio::test(start_paused = true)]
    async fn a_run_stops_when_a_newer_change_or_another_folder_takes_over() {
        let tries = Cell::new(0);
        let finished = until_sent(
            || async {
                tries.set(tries.get() + 1);
                true
            },
            || tries.get() < 3,
        )
        .await;
        assert!(!finished, "the run that took over answers for it");
        assert_eq!(tries.get(), 3);
    }
}
