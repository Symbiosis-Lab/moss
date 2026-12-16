//! A folder this moss is too old for. Opening it starts the update check at
//! once instead of waiting for the next launch, and the folder's toast says
//! what it needs with the update's own button on it, each time the folder is
//! first opened in a session, whether or not the offer was shown before. When
//! no published release meets the folder, or the check does not get through,
//! the toast says that instead: the build's notice already says publishing
//! is refused.

use super::{feedback, CheckOutcome};
use moss_build::build::site_config::{moss_requirement, Unmet};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

pub fn check_on_open(app: &tauri::AppHandle, folder: &str) {
    let app = app.clone();
    let folder = folder.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(unmet) = requirement(&folder) else { return };
        if matches!(
            crate::infra::app_config::read_auto_update_preference(&app),
            crate::infra::app_config::AutoUpdatePreference::Never
        ) {
            return;
        }
        // Once per folder per session: re-opening it asks nothing new.
        static ASKED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        if !ASKED.get_or_init(Default::default).lock().unwrap().insert(folder.clone()) {
            return;
        }
        let needed = match &unmet {
            Unmet::Needs { version, .. } => Some(version.clone()),
            Unmet::SchemaAhead { .. } | Unmet::UnreadableFloor { .. } => None,
        };
        log::info!("[Update] {folder} needs a newer moss ({unmet}); checking now");
        let outcome = super::check_for_updates_background(&app).await;
        let lang = crate::infra::app_config::app_language();
        let toast = match verdict(&outcome, needed.as_deref()) {
            Say::Update(found) => {
                use tauri::Manager;
                let ready = app.try_state::<super::PendingUpdateState>().is_some_and(|state| {
                    // This toast is the offer: the background one stays down.
                    state.claim_offer(super::record::path(&app).as_deref(), &found, super::Offerer::Folder);
                    super::installer_ready(&state, &found)
                });
                feedback::site_needs_update(lang, needed.as_deref(), ready)
            }
            Say::NotReleased => feedback::site_needs_unreleased(lang, needed.as_deref()),
            Say::CheckFailed => feedback::site_needs_check_failed(lang),
        };
        crate::system::feedback_router::present_workspace_toast(&app, crate::events::MossEvent::ShowToast(toast));
    });
}

fn requirement(folder: &str) -> Option<Unmet> {
    let cfg = moss_build::build::site_config::read_project_config(folder).ok()?;
    let plugins_dir = moss_build::moss_paths::MossPaths::new(std::path::Path::new(folder)).plugins_dir();
    moss_requirement(&cfg, &plugins_dir)
}

#[derive(Debug, PartialEq, Eq)]
enum Say {
    /// A release that meets the folder is found: offer it on the folder's toast.
    Update(String),
    NotReleased,
    CheckFailed,
}

/// A found update that is still below what the folder needs is offered as any
/// update is, and it does not unlock publishing, so the folder's toast says the
/// version it needs isn't out. `needed: None` (settings from a newer moss)
/// takes any newer release as the one that may read them.
fn verdict(outcome: &CheckOutcome, needed: Option<&str>) -> Say {
    use moss_build::system::version_core;
    match outcome {
        CheckOutcome::Found(found) => match needed {
            Some(needed) if version_core(found) < version_core(needed) => Say::NotReleased,
            _ => Say::Update(found.clone()),
        },
        CheckOutcome::UpToDate => Say::NotReleased,
        CheckOutcome::Failed => Say::CheckFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_that_meets_the_folder_is_offered_on_its_toast() {
        let found = |v: &str| CheckOutcome::Found(v.to_string());
        let update = |v: &str| Say::Update(v.to_string());
        assert_eq!(verdict(&found("0.15.15"), Some("0.15.15")), update("0.15.15"));
        assert_eq!(verdict(&found("0.16.0"), Some("0.15.15")), update("0.16.0"));
        assert_eq!(verdict(&found("0.15.14"), Some("0.15.15")), Say::NotReleased);
        assert_eq!(verdict(&found("0.15.14"), None), update("0.15.14"));
        assert_eq!(verdict(&CheckOutcome::UpToDate, Some("0.15.15")), Say::NotReleased);
        assert_eq!(verdict(&CheckOutcome::Failed, None), Say::CheckFailed);
    }
}
