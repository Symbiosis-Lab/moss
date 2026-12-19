//! The quiet line the launcher keeps: in settings always the running version,
//! then the announced update until it is installed, or that the checks have
//! been failing for days; on home only the update. Worded in [`feedback`]; the
//! launcher only draws what [`update_line`] returns and asks again on
//! [`UPDATE_LINE_SIGNAL`].

use super::{feedback, installer_ready, record, Install, PendingUpdateState};
use crate::infra::app_config::{AppLanguage, AutoUpdatePreference};
use tauri::Manager;

/// Tells the launcher to read [`update_line`] again.
pub const UPDATE_LINE_SIGNAL: &str = "update-line-changed";

pub(super) fn line_changed(app: &tauri::AppHandle) {
    crate::events::emit_signal_to(app, crate::startup::launcher::LAUNCHER_LABEL, UPDATE_LINE_SIGNAL);
}

/// Remember whether a check reached the update server, and redraw the line.
pub(super) fn note_check(app: &tauri::AppHandle, ok: bool) {
    record::update(app, |record| record.note_check(ok, record::now_secs()));
    line_changed(app);
}

/// The quiet update line the launcher shows: settings always has one.
#[tauri::command]
#[specta::specta]
pub fn update_line(app: tauri::AppHandle) -> feedback::UpdateLine {
    let lang = crate::infra::app_config::app_language();
    let running = app.package_info().version.to_string();
    let failing = says_failing(crate::infra::app_config::read_auto_update_preference(&app), &record::read(&app));
    let mut result = match app.try_state::<PendingUpdateState>() {
        Some(state) => line(&state, lang, &running, failing),
        None => feedback::version_line(lang, &running),
    };
    let engine = app.try_state::<crate::state::AppState>()
        .and_then(|state| state.project_path())
        .and_then(|folder| crate::preview::takeover::view(&app, &folder));
    let available = app.try_state::<PendingUpdateState>()
        .and_then(|state| state.version.lock().ok().and_then(|v| v.clone()));
    result.settings = version_diagnostics(lang, &running, engine.as_ref(), available.as_deref(), &result.settings);
    result
}

fn version_diagnostics(lang: AppLanguage, interface: &str, engine: Option<&crate::preview::takeover::EngineView>, available: Option<&str>, status: &str) -> String {
    let running = match engine {
        Some(e) if e.mode == crate::preview::takeover::EngineMode::Local => interface,
        Some(e) if e.mode == crate::preview::takeover::EngineMode::Attached => e.engine_version.as_deref().unwrap_or("unknown"),
        Some(_) => "unresponsive",
        None => "none",
    };
    let versions = crate::infra::app_strings::app_t(lang, "engine_versions")
        .replace("{interface}", interface).replace("{engine}", running)
        .replace("{installed}", interface).replace("{available}", available.unwrap_or("none"));
    format!("{versions} · {status}")
}

/// `Never` checks nothing, so a failure recorded before it is no news.
fn says_failing(pref: AutoUpdatePreference, record: &record::UpdateRecord) -> bool {
    !matches!(pref, AutoUpdatePreference::Never) && record.check_failing()
}

/// While an install runs its toast is on screen, so the line says only the
/// version.
pub(super) fn line(state: &PendingUpdateState, lang: AppLanguage, running: &str, check_failing: bool) -> feedback::UpdateLine {
    let ready = match state.install() {
        Install::Running | Install::Restarting => return feedback::version_line(lang, running),
        Install::AwaitingRestart => true,
        Install::NotStarted => false,
    };
    match state.version.lock().unwrap().clone() {
        Some(version) => feedback::ready_line(lang, running, &version, ready || installer_ready(state, &version)),
        None if check_failing => feedback::check_failing_line(lang, running),
        None => feedback::version_line(lang, running),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::spool::spool_installer;

    #[test]
    fn diagnostics_separate_interface_folder_installed_and_available_versions() {
        let engine = crate::preview::takeover::EngineView {
            mode: crate::preview::takeover::EngineMode::Attached,
            preview_port: Some(4321), engine_version: Some("0.15.23".into()), health_version: Some("0.8.0".into()),
        };
        let text = version_diagnostics(AppLanguage::En, "0.15.28", Some(&engine), Some("0.15.29"), "ready");
        assert!(text.contains("Interface 0.15.28"));
        assert!(text.contains("Folder engine 0.15.23"));
        assert!(text.contains("Installed engine 0.15.28 (bundled)"));
        assert!(text.contains("Available update 0.15.29"));
        assert!(!text.contains("0.8.0"));
        assert!(!text.contains("4321"));
    }

    /// Settings always names the version. After it: the announced update, with
    /// a restart once its installer is on disk, until it is installed; failing
    /// checks only when nothing waits; nothing while the install's toast is up.
    #[test]
    fn never_quiets_failing_checks() {
        let mut record = record::UpdateRecord::default();
        record.note_check(false, 0);
        record.note_check(false, 4 * 24 * 60 * 60);
        assert!(says_failing(AutoUpdatePreference::Notify, &record));
        assert!(!says_failing(AutoUpdatePreference::Never, &record), "Never checks nothing");
    }

    #[tokio::test]
    async fn the_line_holds_the_update_until_it_is_installed() {
        let lang = AppLanguage::En;
        let dir = tempfile::tempdir().unwrap();
        let state = PendingUpdateState::new();
        let idle = line(&state, lang, "1.2.2", false);
        assert_eq!((idle.home, idle.settings.as_str(), idle.action.is_none()), (None, "moss 1.2.2", true), "settings names the version");

        let failing = line(&state, lang, "1.2.2", true);
        assert_eq!(failing.settings, "moss 1.2.2 · couldn't check for updates");
        assert_eq!(failing.action.unwrap().event, feedback::RETRY_ACTION);
        assert!(failing.home.is_none(), "only in settings");

        state.remember_announcement("1.2.3", None);
        let out = line(&state, lang, "1.2.2", true);
        assert_eq!(out.home.as_deref(), Some("moss update available"), "a found update outranks failing checks");
        assert_eq!(out.settings, "moss 1.2.2 · 1.2.3 available");
        assert_eq!(out.action.unwrap().label, "Update");

        *state.installer.lock().await = Some(spool_installer(dir.path(), "1.2.3", &[0xAA; 8]).unwrap());
        let ready = line(&state, lang, "1.2.2", false);
        assert_eq!(ready.home.as_deref(), Some("moss update ready"));
        let action = ready.action.unwrap();
        assert_eq!((action.label.as_str(), action.event.as_str()), ("Restart", feedback::INSTALL_ACTION));

        state.press_install();
        let busy = line(&state, lang, "1.2.2", true);
        assert_eq!((busy.home, busy.settings.as_str()), (None, "moss 1.2.2"), "the download toast is up");
    }
}
