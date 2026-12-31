//! The toasts of an update: the manual check and its outcomes, the offer, and
//! the install the offer's button starts; and the quiet line the launcher
//! keeps for an update until it is installed.
//!
//! They are worded and built here, in Rust, so every window draws the same
//! thing: the launcher, the preview shell and the editor panel only render a
//! finished [`ToastPayload`]. All of them share one id, so each step replaces
//! the one before it in place.

use super::NetworkFailureClass;
use crate::advisory::Severity;
use crate::infra::app_config::AppLanguage;
use crate::infra::app_strings::app_t;
use crate::system::utils::{ToastAction, ToastActionVariant, ToastDot, ToastPayload};

/// The id every update toast carries.
pub const TOAST_ID: &str = "update-check";

/// Key of the failed toast's Retry button. A click sends it back through
/// `feedback_router::toast_action`, which starts a new check.
pub const RETRY_ACTION: &str = "update:check";

/// "Checking for updates…", shown before the network round trip.
pub fn checking(lang: AppLanguage) -> ToastPayload {
    ToastPayload::ack(app_t(lang, "update_checking"))
        .with_id(TOAST_ID)
        .with_dot(ToastDot::Yellow)
        .persistent()
}

pub fn up_to_date(lang: AppLanguage, version: &str) -> ToastPayload {
    ToastPayload::ack(app_t(lang, "update_up_to_date").replace("{v}", version))
        .with_id(TOAST_ID)
        .with_dot(ToastDot::Green)
        .with_duration(3000)
}

/// The check could not reach the update server. Sent once as a fresh toast,
/// and again as an update when the slower network diagnosis names a more
/// specific cause: an update never brings back a toast the user dismissed.
pub fn check_failed(lang: AppLanguage, class: NetworkFailureClass) -> ToastPayload {
    with_retry(lang, ToastPayload::advisory(app_t(lang, check_failed_key(class)), Severity::NeedsAction).with_id(TOAST_ID))
        .with_duration(8000)
}

fn with_retry(lang: AppLanguage, toast: ToastPayload) -> ToastPayload {
    ToastPayload {
        actions: Some(vec![ToastAction::new(app_t(lang, "update_retry"), RETRY_ACTION)]),
        dismissible: Some(true),
        ..toast
    }
}

/// Id of the toasts about a folder that needs a newer moss: apart from
/// [`TOAST_ID`], so the update's own offer does not replace them.
pub const SITE_NEEDS_TOAST_ID: &str = "site-needs-moss";

/// A folder needs a newer moss and a release that meets it is found: the
/// folder's notice carries the update. `needed` is `None` when the folder's
/// settings were saved by a newer moss, which names no version.
pub fn site_needs_update(lang: AppLanguage, needed: Option<&str>, ready: bool) -> ToastPayload {
    let text = match needed {
        Some(v) => app_t(lang, "update_site_needs").replace("{v}", v),
        None => app_t(lang, "update_site_needs_newer").to_string(),
    };
    ToastPayload {
        actions: Some(vec![install_action(lang, ready).with_variant(ToastActionVariant::Primary)]),
        dismissible: Some(true),
        ..ToastPayload::advisory(text, Severity::NeedsAction).with_id(SITE_NEEDS_TOAST_ID).persistent()
    }
}

/// "Restart" when the installer is on disk, else "Update", which downloads it
/// first.
fn install_action(lang: AppLanguage, ready: bool) -> ToastAction {
    ToastAction::new(app_t(lang, if ready { "update_line_restart" } else { "update_line_update" }), INSTALL_ACTION)
}

/// The quiet line, worded here so the launcher only draws it. Settings
/// always names the running version, where a person or support looks it up,
/// and adds what waits; home shows only an update, and names no version.
#[derive(serde::Serialize, specta::Type, Debug, Clone)]
pub struct UpdateLine {
    /// `None`: nothing on home.
    pub home: Option<String>,
    pub settings: String,
    /// `event` is a key for `toast_action`, like a toast button's.
    pub action: Option<ToastAction>,
}

/// "moss update ready", or "moss update available" while the installer is
/// not on disk: the offer's sentence, and the line on home.
fn ready_text(lang: AppLanguage, ready: bool) -> &'static str {
    app_t(lang, if ready { "update_line_ready" } else { "update_line_available" })
}

/// "moss 0.15.19", then " · " and what waits, if anything does.
fn settings_text(lang: AppLanguage, running: &str, status: Option<String>) -> String {
    let version = app_t(lang, "update_line_version").replace("{running}", running);
    match status {
        Some(status) => format!("{version} · {status}"),
        None => version,
    }
}

/// Nothing waits: settings names the running version, home shows nothing.
pub fn version_line(lang: AppLanguage, running: &str) -> UpdateLine {
    UpdateLine { home: None, settings: settings_text(lang, running, None), action: None }
}

/// "moss update ready · Restart" on home, "moss 0.15.19 · 0.15.21 ready ·
/// Restart" in settings; "available" and Update before the download.
pub fn ready_line(lang: AppLanguage, running: &str, version: &str, ready: bool) -> UpdateLine {
    let status = app_t(lang, if ready { "update_line_ready_status" } else { "update_line_available_status" });
    UpdateLine {
        home: Some(ready_text(lang, ready).to_string()),
        settings: settings_text(lang, running, Some(status.replace("{v}", version))),
        action: Some(install_action(lang, ready)),
    }
}

/// Checks have failed for days: said in settings, never on home.
pub fn check_failing_line(lang: AppLanguage, running: &str) -> UpdateLine {
    UpdateLine {
        home: None,
        settings: settings_text(lang, running, Some(app_t(lang, "update_line_check_failing").to_string())),
        action: Some(ToastAction::new(app_t(lang, "update_retry"), RETRY_ACTION)),
    }
}

/// The site needs a moss no published release is yet. `needed` is `None` when
/// the site's settings were saved by a newer moss, which names no version.
pub fn site_needs_unreleased(lang: AppLanguage, needed: Option<&str>) -> ToastPayload {
    let text = match needed {
        Some(v) => app_t(lang, "update_site_needs_unreleased").replace("{v}", v),
        None => app_t(lang, "update_site_needs_newer_unreleased").to_string(),
    };
    ToastPayload { dismissible: Some(true), ..ToastPayload::advisory(text, Severity::NeedsAction).with_id(SITE_NEEDS_TOAST_ID) }
}

/// The site needs a newer moss and the check for one did not get through.
pub fn site_needs_check_failed(lang: AppLanguage) -> ToastPayload {
    with_retry(
        lang,
        ToastPayload::advisory(app_t(lang, "update_site_needs_check_failed"), Severity::NeedsAction).with_id(SITE_NEEDS_TOAST_ID),
    )
}

fn check_failed_key(class: NetworkFailureClass) -> &'static str {
    use NetworkFailureClass as C;
    match class {
        C::Offline => "update_check_failed_offline",
        C::Dns => "update_check_failed_dns",
        C::Timeout => "update_check_failed_timeout",
        C::ConnectionRefused => "update_check_failed_refused",
        C::Tls => "update_check_failed_tls",
        C::HttpBlocked => "update_check_failed_blocked",
        C::CaptivePortal => "update_check_failed_captive_portal",
        C::Unknown => "update_check_failed",
    }
}

/// Key of the offer's install button. A click sends it back through
/// `feedback_router::toast_action`, which starts the install.
pub const INSTALL_ACTION: &str = "update:install";

/// What the release workflow writes into `latest.json`'s `notes` for every
/// release: a pointer, not a body. Shown as a link to the release page rather
/// than as English text inside an otherwise translated sentence. Matched
/// exactly, so a real release body is summarized instead.
const SEE_RELEASE_NOTES: &str = "See release notes on GitHub";

/// The offer, worded as the quiet line is on home ("moss update ready ·
/// Restart"), with a one-line summary of the release when it has one.
///
/// `ready` says the installer is already on disk, so the button promises a
/// plain restart rather than a download. It is fixed when the offer is built:
/// an offer whose button changes under the user is how a dismissed toast used
/// to come back.
pub fn offer(lang: AppLanguage, version: &str, notes: Option<&str>, ready: bool) -> ToastPayload {
    let pointer = notes == Some(SEE_RELEASE_NOTES);
    let summary = notes.filter(|_| !pointer).map(first_line).filter(|line| !line.is_empty());
    let line = ready_text(lang, ready);
    let what = match summary {
        Some(summary) => app_t(lang, "update_available_notes").replace("{line}", line).replace("{notes}", &summary),
        None => line.to_string(),
    };

    let mut actions = vec![install_action(lang, ready).with_variant(ToastActionVariant::Primary)];
    if pointer {
        actions.push(
            ToastAction::new(
                app_t(lang, "update_see_release_notes"),
                format!("open-url:https://github.com/Symbiosis-Lab/moss/releases/tag/v{version}"),
            )
            .with_variant(ToastActionVariant::Secondary),
        );
    }

    ToastPayload {
        actions: Some(actions),
        dismissible: Some(true),
        ..ToastPayload::advisory(what, Severity::ShippedDegraded).with_id(TOAST_ID).persistent()
    }
}

/// The first line of a release body, without its heading marks, cut to fit a
/// toast.
fn first_line(notes: &str) -> String {
    let line = notes.lines().next().unwrap_or("").trim_start_matches('#').trim();
    if line.chars().count() <= 60 {
        return line.to_string();
    }
    format!("{}...", line.chars().take(57).collect::<String>())
}

/// The download the install button started. `percent` is `None` until the
/// server has said how much there is. It cannot be closed: the download runs on
/// either way, and closing it would hide the only sign of that.
pub fn downloading(lang: AppLanguage, percent: Option<u8>) -> ToastPayload {
    ToastPayload {
        dismissible: Some(false),
        ..ToastPayload::advisory(app_t(lang, "update_downloading"), Severity::ShippedDegraded)
            .with_id(TOAST_ID)
            .persistent()
            .with_progress(percent.map_or(-1, i32::from))
    }
}

/// The installer has run and moss is about to restart.
pub fn installing(lang: AppLanguage) -> ToastPayload {
    ToastPayload {
        dismissible: Some(false),
        ..ToastPayload::advisory(app_t(lang, "update_installing"), Severity::ShippedDegraded)
            .with_id(TOAST_ID)
            .persistent()
    }
}

/// The installer has run but moss did not restart, because the editor could
/// not save. Replaces [`installing`], which would otherwise never leave, and
/// offers the restart again.
pub fn restart_deferred(lang: AppLanguage) -> ToastPayload {
    ToastPayload {
        actions: Some(vec![install_action(lang, true).with_variant(ToastActionVariant::Primary)]),
        dismissible: Some(true),
        ..ToastPayload::advisory(app_t(lang, "update_restart_deferred"), Severity::NeedsAction)
            .with_id(TOAST_ID)
            .persistent()
    }
}

/// The download or the install failed. Every failed install ends here: one
/// that only wrote to the log would look like a dead button.
pub fn install_failed(lang: AppLanguage) -> ToastPayload {
    ToastPayload {
        dismissible: Some(true),
        ..ToastPayload::advisory(app_t(lang, "update_failed"), Severity::Blocking)
            .with_id(TOAST_ID)
            .with_duration(5000)
    }
}

/// An update is out, but moss runs where it cannot be replaced
/// ([`super::place`]). Stands in for the offer and answers the install button:
/// nothing is downloaded.
pub fn move_to_applications(lang: AppLanguage) -> ToastPayload {
    ToastPayload {
        dismissible: Some(true),
        ..ToastPayload::advisory(app_t(lang, "update_move_to_applications"), Severity::NeedsAction)
            .with_id(TOAST_ID)
            .persistent()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings gate measures the German failing-checks line as the
    /// longest the form carries (`launcher-settings-geometry.spec.ts`); a CJK
    /// character counts as two Latin ones.
    #[test]
    fn the_german_failing_line_is_the_longest_settings_line() {
        let width = |line: UpdateLine| {
            let text = format!("{} · {}", line.settings, line.action.map(|a| a.label).unwrap_or_default());
            text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum::<usize>()
        };
        let longest = width(check_failing_line(AppLanguage::De, "0.15.21"));
        for lang in AppLanguage::ALL {
            for line in [
                check_failing_line(lang, "0.15.21"),
                ready_line(lang, "0.15.21", "0.15.22", true),
                ready_line(lang, "0.15.21", "0.15.22", false),
            ] {
                assert!(width(line.clone()) <= longest, "{lang:?}: {}", line.settings);
            }
        }
    }

    /// The folder's own notice carries the update: "Update" downloads first,
    /// "Restart" once the installer is on disk, both through the install key.
    #[test]
    fn a_folder_that_needs_an_update_carries_its_button() {
        let toast = site_needs_update(AppLanguage::En, Some("0.15.19"), false);
        assert_eq!(toast.what, "This folder needs moss 0.15.19.");
        assert_eq!(toast.id.as_deref(), Some(SITE_NEEDS_TOAST_ID));
        let action = &toast.actions.as_ref().unwrap()[0];
        assert_eq!((action.label.as_str(), action.event.as_str()), ("Update", INSTALL_ACTION));
        // It waits for the person: no countdown, and a close button.
        for waits in [&toast, &offer(AppLanguage::En, "0.15.19", None, true)] {
            assert_eq!((waits.persistent, waits.dismissible, waits.duration), (Some(true), Some(true), None));
        }

        let zh = site_needs_update(AppLanguage::ZhHans, None, true);
        assert_eq!(zh.what, "这个文件夹需要更新版本的青苔。");
        assert_eq!(zh.actions.unwrap()[0].label, "重启");
    }

    #[test]
    fn every_outcome_replaces_the_checking_toast() {
        let lang = AppLanguage::En;
        for toast in [
            checking(lang),
            up_to_date(lang, "1.2.3"),
            check_failed(lang, NetworkFailureClass::Dns),
            offer(lang, "1.2.3", None, false),
            downloading(lang, Some(40)),
            installing(lang),
            restart_deferred(lang),
            install_failed(lang),
            move_to_applications(lang),
        ] {
            assert_eq!(toast.id.as_deref(), Some(TOAST_ID));
        }
    }

    /// The spinner stays until an outcome replaces it; the outcomes leave by
    /// themselves, and a failure can also be closed by hand.
    #[test]
    fn the_spinner_waits_and_the_outcomes_leave() {
        let lang = AppLanguage::En;
        assert_eq!(checking(lang).persistent, Some(true));
        assert_eq!(up_to_date(lang, "1.2.3").duration, Some(3000));
        let failed = check_failed(lang, NetworkFailureClass::Unknown);
        assert_eq!(failed.duration, Some(8000));
        assert_eq!(failed.dismissible, Some(true));
        assert!(!failed.ack, "a failure is an advisory, not a confirmation");
    }

    #[test]
    fn up_to_date_names_the_running_version() {
        assert_eq!(up_to_date(AppLanguage::En, "1.2.3").what, "You're up to date (v1.2.3)");
    }

    #[test]
    fn a_failed_check_offers_retry_and_names_its_cause() {
        let toast = check_failed(AppLanguage::En, NetworkFailureClass::CaptivePortal);
        assert!(toast.what.contains("sign in to this Wi-Fi"), "{}", toast.what);
        let actions = toast.actions.expect("a Retry button");
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].event, RETRY_ACTION);
        assert_eq!(actions[0].label, "Retry");
    }

    /// `app_t` returns the key itself for a key it does not know, so a class
    /// mapped to a missing string would show its key in the toast.
    #[test]
    fn every_failure_class_has_a_sentence_in_every_language() {
        use NetworkFailureClass as C;
        let classes = [
            C::Offline, C::Dns, C::Timeout, C::ConnectionRefused,
            C::Tls, C::HttpBlocked, C::CaptivePortal, C::Unknown,
        ];
        for lang in AppLanguage::ALL {
            for class in classes {
                let key = check_failed_key(class);
                assert_ne!(app_t(lang, key), key, "{lang:?} {class:?}");
            }
            for key in [
                "update_up_to_date", "update_retry", "update_checking",
                "update_available_notes", "update_see_release_notes",
                "update_line_version", "update_line_ready", "update_line_available", "update_line_ready_status",
                "update_line_available_status", "update_line_restart", "update_line_update",
                "update_line_check_failing", "update_site_needs", "update_site_needs_newer",
                "update_downloading", "update_installing", "update_restart_deferred", "update_failed", "update_move_to_applications",
            ] {
                assert_ne!(app_t(lang, key), key, "{lang:?} {key}");
            }
        }
    }

    /// The offer stays until it is answered or closed, and its one primary
    /// button installs.
    #[test]
    fn the_offer_waits_for_an_answer_and_its_button_installs() {
        let toast = offer(AppLanguage::En, "1.2.3", None, false);
        assert_eq!(toast.what, "moss update available");
        assert_eq!(toast.persistent, Some(true));
        assert_eq!(toast.dismissible, Some(true));
        let actions = toast.actions.expect("an install button");
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].event, INSTALL_ACTION);
        assert_eq!(actions[0].label, "Update");
        assert_eq!(actions[0].variant, Some(ToastActionVariant::Primary));
    }

    /// With the installer already on disk the button only has to restart, and
    /// says so.
    #[test]
    fn a_downloaded_update_is_offered_as_a_restart() {
        let toast = offer(AppLanguage::En, "1.2.3", None, true);
        let line = ready_line(AppLanguage::En, "1.2.2", "1.2.3", true);
        assert_eq!(Some(&toast.what), line.home.as_ref(), "the toast reads as the line does on home");
        assert_eq!(toast.what, "moss update ready");
        assert_eq!(line.settings, "moss 1.2.2 · 1.2.3 ready", "settings names both versions");
        assert_eq!(ready_line(AppLanguage::ZhHans, "1.2.2", "1.2.3", false).settings, "青苔 1.2.2 · 1.2.3 可更新");
        let actions = toast.actions.unwrap();
        assert_eq!(actions[0].label, line.action.unwrap().label);
        assert_eq!(actions[0].label, "Restart");
        assert_eq!(offer(AppLanguage::ZhHans, "1.2.3", None, true).what, "青苔更新已就绪");
        assert_eq!(offer(AppLanguage::ZhHans, "1.2.3", None, false).what, "青苔有可用更新");
        assert_eq!(actions[0].event, INSTALL_ACTION);
    }

    /// The release workflow's fixed English pointer becomes a translated link
    /// to that version's release page, never text in the sentence.
    #[test]
    fn the_release_notes_pointer_becomes_a_link() {
        let toast = offer(AppLanguage::ZhHans, "1.2.3", Some(SEE_RELEASE_NOTES), false);
        assert!(!toast.what.contains("GitHub"), "{}", toast.what);
        let actions = toast.actions.unwrap();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[1].label, "更新说明");
        assert_eq!(actions[1].event, "open-url:https://github.com/Symbiosis-Lab/moss/releases/tag/v1.2.3");
        assert_eq!(actions[1].variant, Some(ToastActionVariant::Secondary));
    }

    /// A real release body is summarized by its first line, in the sentence.
    #[test]
    fn real_release_notes_are_summarized_by_their_first_line() {
        let toast = offer(AppLanguage::En, "1.2.3", Some("## Faster builds\n\nDetails follow."), false);
        assert_eq!(
            toast.what,
            "moss update available. Faster builds."
        );
        assert_eq!(toast.actions.unwrap().len(), 1, "no link without the pointer");

        let long = "新".repeat(80);
        assert_eq!(first_line(&long), format!("{}...", "新".repeat(57)));
        assert_eq!(offer(AppLanguage::En, "1.2.3", Some(""), false).what, offer(AppLanguage::En, "1.2.3", None, false).what);
    }

    /// The bar is indeterminate until the download has a total, cannot be
    /// closed while it runs, and is gone once the installer has run.
    #[test]
    fn the_download_shows_a_bar_the_install_does_not() {
        let lang = AppLanguage::En;
        assert_eq!(downloading(lang, None).progress, Some(-1));
        assert_eq!(downloading(lang, Some(40)).progress, Some(40));
        assert_eq!(downloading(lang, Some(40)).dismissible, Some(false));
        assert!(downloading(lang, Some(40)).actions.is_none(), "the install button is gone");
        assert_eq!(installing(lang).progress, None);
        assert_eq!(installing(lang).persistent, Some(true));
        assert_eq!(installing(lang).dismissible, Some(false), "the restart is seconds away");
    }

    /// When the restart is called off, the toast that replaces "Restarting"
    /// stays until read and can be closed.
    #[test]
    fn a_deferred_restart_says_when_the_update_starts() {
        let toast = restart_deferred(AppLanguage::En);
        assert!(toast.what.contains("next time moss starts"), "{}", toast.what);
        assert_eq!(toast.persistent, Some(true));
        assert_eq!(toast.dismissible, Some(true));
        let actions = toast.actions.expect("a way to restart once the text is saved");
        assert_eq!((actions[0].label.as_str(), actions[0].event.as_str()), ("Restart", INSTALL_ACTION));
    }

    #[test]
    fn a_failed_install_says_so_and_leaves() {
        let toast = install_failed(AppLanguage::En);
        assert_eq!(toast.severity, Severity::Blocking);
        assert_eq!(toast.duration, Some(5000));
        assert_eq!(toast.dismissible, Some(true));
    }
}
