//! Holding the open panel's page through the transition that closes it.

use tauri::Manager;

use super::{destroy_browser_panel, with_panel_load, BrowserCloseReason, BROWSER_PANEL_LABEL, PANEL};

/// The open panel's instance, which changes with every panel opened; `None` when closed.
fn panel_instance() -> Option<u64> {
    let instance = PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.instance;
    (instance != 0).then_some(instance)
}

/// The plugin whose page `instance` shows, while `instance` is still the open
/// panel (a page opened since then is not its to close). The sign-in countdown
/// closes as that plugin, so its copy is kept.
pub(crate) fn open_panel_opener(instance: u64) -> Option<Option<String>> {
    PANEL.lock().unwrap_or_else(|e| e.into_inner()).opener_at(instance)
}

/// Keep the open panel's page as it is until it closes: a later Finished,
/// deadline or failure report no longer changes it. Returns the panel's
/// instance, `None` when no panel is open.
pub(crate) fn hold_browser_panel(app: &tauri::AppHandle) -> Option<u64> {
    app.get_webview(BROWSER_PANEL_LABEL)?;
    let instance = panel_instance()?;
    with_panel_load(|s| s.hold());
    Some(instance)
}

/// The page in the open panel, `None` when closed.
pub(super) fn open_page() -> Option<(u64, u64)> {
    let page = PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.page();
    (page.0 != 0).then_some(page)
}

pub(super) fn is_open_page(page: (u64, u64)) -> bool {
    open_page() == Some(page)
}

/// Slide the held page's panel shut and close that page on the last frame, as
/// the editor closes. False when it should close at once instead
/// (`panel_animator::try_slide_shut`). `closer` closes it, as for `destroy_browser_panel`.
pub(crate) fn slide_shut(app: &tauri::AppHandle, closer: Option<String>) -> bool {
    let Some(page) = open_page() else { return false };
    crate::system::panel_animator::try_slide_shut(app, Box::new(move |app| finish_slide(app, page, closer.as_deref())))
}

/// A page opened since the slide began, in place or as a new panel, is not the
/// slide's to close.
fn finish_slide(app: &tauri::AppHandle, page: (u64, u64), closer: Option<&str>) {
    if is_open_page(page) && destroy_browser_panel(app, BrowserCloseReason::Programmatic, closer) {
        super::super::window::restore_preview_full_width(app);
    }
}

/// A page opened in place while the panel slides shut stops the slide and
/// grows the panel back to `width`.
pub(crate) fn regrow_if_sliding(app: &tauri::AppHandle, width: f64) {
    use crate::system::panel_animator::{is_closing, spawn_morph};
    if is_closing() {
        let from = crate::plugins::runtime::live_panel_logical_width(app).unwrap_or(0.0);
        spawn_morph(app, from, width);
    }
}

/// Tests that write the process-wide panel record take this first.
#[cfg(test)]
pub(super) static RECORD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_panel_and_page_still_open_count_as_open() {
        let _record = RECORD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let is_open = |n| open_panel_opener(n).is_some();
        let set = |n| PANEL.lock().unwrap_or_else(|e| e.into_inner()).identity.instance = n;
        set(0);
        assert!(!is_open(0), "no panel is open");
        set(7);
        assert!(is_open(7));
        set(8);
        assert!(!is_open(7), "a panel opened during the count is another one");
        set(0);
        assert!(!is_open(8), "the counted panel was closed");

        let open_in_place = |url: &str| {
            let mut record = PANEL.lock().unwrap_or_else(|e| e.into_inner());
            record.open(Some(url.into()), None, None);
            record.identity.instance = 9;
        };
        open_in_place("https://example.org/signed-in");
        let sliding = open_page().expect("a page is open");
        assert!(is_open_page(sliding));
        open_in_place("https://example.org/next");
        assert!(!is_open_page(sliding), "a page opened in place during the slide is not the slide's to close");
        PANEL.lock().unwrap_or_else(|e| e.into_inner()).close();
        assert!(!is_open_page(sliding), "the slid page was closed");
    }
}
