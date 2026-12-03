//! What the preview page is showing for: the open's folder, or its failure.
//!
//! The page starts on the shell init script alone, which knows no folder, and
//! any document can be replaced by another: the reload button, Vite, and the
//! runtime's own reload after the web content process dies. So the message is
//! kept here and given to every document that finishes loading.

use serde_json::Value;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Manager};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Message {
    /// `window.__MOSS_BUILD_CONFIG__`, and the payload of the event that announces it.
    Folder(Value),
    /// `window.__MOSS_OPEN_FAILED__`.
    Failed(Value),
}

#[derive(Debug)]
struct Page {
    loaded: bool,
    message: Option<Message>,
}

impl Page {
    const fn new() -> Self {
        Page { loaded: false, message: None }
    }

    /// Keep `message`; returns it when the current document can take it now.
    fn tell(&mut self, message: Message) -> Option<Message> {
        self.message = Some(message);
        self.due()
    }

    /// Returns what a document that just finished loading must be given.
    fn on_load(&mut self, event: PageLoadEvent) -> Option<Message> {
        self.loaded = event == PageLoadEvent::Finished;
        self.due()
    }

    /// A document still loading gets its message when it finishes.
    fn due(&self) -> Option<Message> {
        self.message.clone().filter(|_| self.loaded)
    }
}

static PAGE: Mutex<Page> = Mutex::new(Page::new());

fn page() -> MutexGuard<'static, Page> {
    PAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A new preview webview is about to load: it knows nothing yet.
pub(crate) fn reset() {
    *page() = Page::new();
}

/// The preview's `on_page_load`.
pub(crate) fn on_load(app: &tauri::AppHandle, event: PageLoadEvent) {
    let due = page().on_load(event);
    if let Some(message) = due {
        deliver(app, &message, "config-ready");
    }
}

/// Give the page its folder. `event` announces it to a document already
/// loaded: `config-ready`, or `build-config-changed` for a folder switch.
pub(crate) fn open_folder(app: &tauri::AppHandle, folder: Value, event: &str) {
    tell(app, Message::Folder(folder), event);
}

/// Show the page why its folder did not open (`PreviewManager`).
pub(crate) fn open_failed(app: &tauri::AppHandle, failure: Value) {
    tell(app, Message::Failed(failure), "config-ready");
}

fn tell(app: &tauri::AppHandle, message: Message, event: &str) {
    let due = page().tell(message);
    if let Some(message) = due {
        deliver(app, &message, event);
    }
}

/// The global first, then the event: a page that has not read the global yet
/// has not missed it, and one that has is already listening.
fn deliver(app: &tauri::AppHandle, message: &Message, folder_event: &str) {
    let Some(preview) = app.get_webview(crate::system::window_controller::PREVIEW_LABEL) else {
        return;
    };
    let (script, folder) = match message {
        Message::Folder(folder) => (format!("window.__MOSS_BUILD_CONFIG__ = {folder};"), Some(folder)),
        Message::Failed(failure) => (
            format!("window.__MOSS_OPEN_FAILED__ = {failure}; window.dispatchEvent(new Event('moss-open-failed'));"),
            None,
        ),
    };
    if let Err(e) = preview.eval(&script) {
        log::error!("preview page: could not be given its folder: {e}");
    }
    let Some(folder) = folder else { return };
    // `app.emit`, since `window.emit` does not reach child webviews.
    match app.emit(folder_event, folder) {
        Ok(()) => log::info!("preview page: {folder_event} sent"),
        Err(e) => log::error!("preview page: {folder_event} failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> Message {
        Message::Folder(serde_json::json!({ "folder_path": path }))
    }

    #[test]
    fn a_page_that_reloads_gets_its_folder_again() {
        let mut page = Page::new();
        page.on_load(PageLoadEvent::Finished);
        assert_eq!(page.tell(folder("/a")), Some(folder("/a")));
        assert_eq!(page.on_load(PageLoadEvent::Started), None);
        assert_eq!(page.on_load(PageLoadEvent::Finished), Some(folder("/a")));
    }

    #[test]
    fn a_folder_told_to_a_loading_page_reaches_it_once() {
        let mut page = Page::new();
        page.on_load(PageLoadEvent::Started);
        assert_eq!(page.tell(folder("/a")), None);
        assert_eq!(page.on_load(PageLoadEvent::Finished), Some(folder("/a")));
    }

    #[test]
    fn a_page_that_reloads_after_a_switch_gets_the_new_folder() {
        let mut page = Page::new();
        page.on_load(PageLoadEvent::Finished);
        page.tell(folder("/a"));
        page.tell(folder("/b"));
        page.on_load(PageLoadEvent::Started);
        assert_eq!(page.on_load(PageLoadEvent::Finished), Some(folder("/b")));
    }

    #[test]
    fn a_page_with_no_folder_yet_is_given_none() {
        assert_eq!(Page::new().on_load(PageLoadEvent::Finished), None);
    }
}
