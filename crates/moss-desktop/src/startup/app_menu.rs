//! Native app menu bar (macOS-only).
//!
//! Extracted from the startup `.menu(|app| …)` closure so it can be built at
//! startup AND rebuilt at runtime when the app UI language changes live
//! (`set_app_locale` → `AppHandle::set_menu`). The whole module is macOS-only:
//! moss's app-wide menu bar is a macOS feature (the `.menu(...)` wiring in
//! `lib.rs` is `#[cfg(target_os = "macos")]`), so gating here keeps Linux CI
//! (`cargo build`/`cargo test` on ubuntu) resolving.
//!
//! CONSTRAINT: called from inside the Tauri `.menu(|app| …)` closure at startup,
//! where `app.path()` panics ("state() called before manage() for PathResolver",
//! Tauri 2.10). MUST NOT call `app.path()` / `app.config()` — resolve the
//! language via the `lang` parameter only, and derive paths from `$HOME`.

use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem, Submenu, SubmenuBuilder};

use crate::infra::app_config::AppLanguage;
use crate::infra::app_strings::app_t;

/// One payload-less signal to every listener, once. Not `emit_to` per webview
/// label: that reaches every untargeted listener per call, so N webviews meant
/// N deliveries.
fn emit_once<R: tauri::Runtime>(app: &tauri::AppHandle<R>, signal: &str) {
    use tauri::Emitter;
    let _ = app.emit(signal, ());
}

/// Deliver an Edit ▸ Undo/Redo/Insert/Show Embed/Select All click (or its accelerator) to the
/// webview the author is looking at. Returns true if `id` was one of ours.
///
/// Broadcast once, not once per webview: `emit_to(label)` reaches every webview
/// that listens without a target, so a loop over the labels delivered the signal
/// to the focused editor once per webview and one Undo undid that many steps.
/// Only the focused webview acts on it
/// (`@symbiosis-lab/moss-ui/ui/utils/edit-history.ts`). See the menu items for why
/// these are moss's own commands rather than the system's.
pub fn route_edit_history<R: tauri::Runtime>(app: &tauri::AppHandle<R>, id: &tauri::menu::MenuId) -> bool {
    let signal = match id.as_ref() {
        "edit_undo" => "menu:edit-undo",
        "edit_redo" => "menu:edit-redo",
        "edit_insert" => "menu:edit-insert",
        "edit_embed" => "menu:edit-embed",
        "edit_select_all" => {
            // What the system's item does, so every other surface (preview, outside
            // sites, native fields, sheets) acts as before; the editor then widens
            // its own selection to the whole page when its text has the focus.
            crate::platform::send_select_all_to_first_responder();
            "menu:edit-select-all"
        }
        _ => return false,
    };
    emit_once(app, signal);
    true
}

/// Deliver a View ▸ Reload Preview / Zoom In / Zoom Out / Actual Size click
/// to the frontend. Returns true if `id` was one of ours.
///
/// Only the shell webview subscribes (`app.ts`): every item acts on the
/// PREVIEW, and the shell owns the preview iframe — no focus arbitration
/// needed. Zoom is emitted once like `route_edit_history`; Reload uses
/// `refresh-preview`, the channel plugin installs and settings saves use too.
pub fn route_view<R: tauri::Runtime>(app: &tauri::AppHandle<R>, id: &tauri::menu::MenuId) -> bool {
    use tauri::Emitter;
    let signal = match id.as_ref() {
        "view_reload" => {
            let _ = app.emit("refresh-preview", ());
            return true;
        }
        "view_zoom_in" => "menu:view-zoom-in",
        "view_zoom_out" => "menu:view-zoom-out",
        "view_zoom_actual" => "menu:view-zoom-actual",
        _ => return false,
    };
    emit_once(app, signal);
    true
}

/// Build the full localized app menu bar for `lang`.
///
/// Called at startup (`builder.menu(|app| build_app_menu(app, …))`) and at
/// runtime by `set_app_locale` for a live language switch. See module docs for
/// the `app.path()` constraint.
pub fn build_app_menu(app: &tauri::AppHandle, lang: AppLanguage) -> tauri::Result<Menu<tauri::Wry>> {
    let t = |key: &str| app_t(lang, key);

    // "Settings" → App Settings (App scope). NO ⌘, accelerator: a menu
    // accelerator would intercept ⌘, globally and break the in-folder,
    // view-bound folder-settings shortcut (a frontend keydown).
    let settings_item = MenuItem::with_id(app, "app_settings", t("menu_settings"), true, None::<&str>)?;
    let check_updates = MenuItem::with_id(app, "check_for_updates", t("menu_check_updates"), true, None::<&str>)?;
    // Enabled whenever a signed upload is possible: a folder is open, OR a
    // recent folder already has an identity to vouch for the upload
    // (`log_report::send_logs_available` — the launcher user most needs Send
    // Logs exactly when a folder failed to open). Only a true first run (no
    // identity anywhere) builds it disabled; `set_send_logs_enabled(true)` from
    // every `state.set_project()` site then enables it on first folder-open.
    //
    // app_data_dir derived from the identifier, NOT `app.path()` — this closure runs
    // before the path plugin is managed and `app.path()` panics here (Tauri
    // 2.10 regression; see the identical workaround at the Open Recent block
    // below). No folder can be open at menu-build time, so open_project=None.
    let send_logs_enabled = {
        let app_data_dir = crate::infra::app_config::app_data_dir_for(&app.config().identifier);
        crate::log_report::send_logs_available(None, app_data_dir.as_deref())
    };
    let send_logs =
        MenuItem::with_id(app, "send_logs", t("menu_send_logs"), send_logs_enabled, None::<&str>)?;
    crate::system::menu_gates::init_send_logs_item(send_logs.clone());
    // Custom Quit (NOT PredefinedMenuItem::quit): the predefined item terminates
    // immediately, bypassing every hook (verified on-device). The custom item
    // routes ⌘Q / app-menu Quit through begin_shutdown(Quit) so the editor flush
    // is awaited first.
    let quit_item = MenuItem::with_id(app, "quit", t("menu_quit"), true, Some("Cmd+Q"))?;

    // Bold app-menu title: English brand "moss", Chinese calque 青苔 (app's
    // in-app language). The About-dialog internal app name + Dock/Finder name are
    // localized separately via Info.plist CFBundleDisplayName + .lproj.
    let app_submenu = SubmenuBuilder::new(app, t("menu_app_name"))
        .item(&PredefinedMenuItem::about(app, Some(t("menu_about")), None)?)
        .item(&settings_item)
        .separator()
        .item(&check_updates)
        .item(&send_logs)
        .separator()
        .item(&PredefinedMenuItem::services(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, Some(t("menu_hide")))?)
        .item(&PredefinedMenuItem::hide_others(app, Some(t("menu_hide_others")))?)
        .item(&PredefinedMenuItem::show_all(app, Some(t("menu_show_all")))?)
        .separator()
        .item(&quit_item)
        .build()?;

    // File → Open Recent, refilled whenever the list changes (`refresh_open_recent`).
    let open_recent_submenu = SubmenuBuilder::new(app, t("menu_open_recent")).build()?;
    fill_open_recent(app, &open_recent_submenu, lang)?;
    let _ = OPEN_RECENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(open_recent_submenu.clone());

    let import = MenuItem::with_id(app, "import_from_url", t("menu_import_from_url"), true, None::<&str>)?;
    let file_submenu = SubmenuBuilder::new(app, t("menu_file"))
        .item(&import)
        .item(&open_recent_submenu)
        .build()?;

    // Undo / Redo are CUSTOM items, NOT PredefinedMenuItem::undo/redo.
    //
    // The system's Undo only knows about letters the author typed by hand.
    // Everything moss writes on their behalf — an insert-bar block, a chip
    // toggle, ⌘B — is invisible to it, so ⌘Z did nothing at all after those
    // edits: muda builds menus with `autoenablesItems = NO`, so the predefined
    // item claimed the keystroke anyway and sent `undo:` to WebKit's edit
    // stack, leaving CodeMirror's own history no chance to answer. Routing the
    // accelerator to the focused webview instead puts the surface that made
    // the change in charge of reversing it (`route_edit_history` above).
    //
    // The trade-off: pages moss does not author — a plugin panel, the
    // matters.town login browser — run none of our JS, so the broadcast finds
    // no listener and ⌘Z in their form fields now does nothing where the
    // system's item would answer. That is the smaller loss: those surfaces
    // are typed into rarely, moss's own are typed into constantly, and the
    // system's item could not serve both. Reach them by injecting a shim
    // through `initialization_script` if it ever matters.
    //
    // Select All is custom too, so the editor can answer it (`cm/select-all.ts`):
    // the system's item makes WebKit select the DOM it can see, and the editor
    // draws only the lines near the screen, so ⌘A took a part of a long page. The
    // handler still sends the system's own `selectAll:` first.
    //
    // Cut / Copy / Paste stay predefined: they act on a selection, which the
    // system can see, so they were never broken.
    let select_all_item =
        MenuItem::with_id(app, "edit_select_all", t("menu_select_all"), true, Some("CmdOrCtrl+A"))?;
    let undo_item = MenuItem::with_id(app, "edit_undo", t("menu_undo"), true, Some("CmdOrCtrl+Z"))?;
    let redo_item =
        MenuItem::with_id(app, "edit_redo", t("menu_redo"), true, Some("Shift+CmdOrCtrl+Z"))?;

    // Insert opens the editor's insert menu and Show Embed the popover of the embed at the
    // caret; the accelerators reach them through the same broadcast.
    let insert_item =
        MenuItem::with_id(app, "edit_insert", t("menu_insert"), true, Some("CmdOrCtrl+J"))?;
    let embed_item =
        MenuItem::with_id(app, "edit_embed", t("menu_show_embed"), true, Some("Shift+CmdOrCtrl+Y"))?;

    let edit_submenu = SubmenuBuilder::new(app, t("menu_edit"))
        .item(&undo_item)
        .item(&redo_item)
        .separator()
        .item(&insert_item)
        .item(&embed_item)
        .separator()
        .item(&PredefinedMenuItem::cut(app, Some(t("menu_cut")))?)
        .item(&PredefinedMenuItem::copy(app, Some(t("menu_copy")))?)
        .item(&PredefinedMenuItem::paste(app, Some(t("menu_paste")))?)
        .item(&select_all_item)
        .build()?;

    // View ▸ Zoom In / Zoom Out / Actual Size act on the PREVIEW — a viewing
    // lens, never the site. They are
    // routed to the shell webview (`route_view` above), which drives
    // previewManager.adjustZoom.
    //
    // Deliberately NO accelerators, same reasoning as the Settings item above.
    // A menu accelerator claims its key equivalent globally, BEFORE any
    // webview keydown handler runs. ⌘+/−/0 are focus-routed today — preview
    // zoom when the shell/preview owns focus (app.ts + the iframe bridge),
    // editor FONT SIZE when the editor webview owns focus — and a menu
    // accelerator would collapse that to "always preview", killing the
    // editor's font keys. The menu rows are the discoverability surface; the
    // keys keep answering to the focused pane.
    //
    // ⌘R is the exception: it reloads the preview from every pane, so there is
    // no focus routing to lose. Never a global shortcut instead: the OS sends a
    // menu key equivalent only to the active app.
    let reload = MenuItem::with_id(app, "view_reload", t("menu_reload"), true, Some("CmdOrCtrl+R"))?;
    let zoom_in = MenuItem::with_id(app, "view_zoom_in", t("menu_zoom_in"), true, None::<&str>)?;
    let zoom_out = MenuItem::with_id(app, "view_zoom_out", t("menu_zoom_out"), true, None::<&str>)?;
    let zoom_actual =
        MenuItem::with_id(app, "view_zoom_actual", t("menu_zoom_actual"), true, None::<&str>)?;

    let view_submenu = SubmenuBuilder::new(app, t("menu_view"))
        .item(&reload)
        .separator()
        .item(&zoom_in)
        .item(&zoom_out)
        .item(&zoom_actual)
        .separator()
        .item(&PredefinedMenuItem::fullscreen(app, Some(t("menu_fullscreen")))?)
        .build()?;

    let window_submenu = SubmenuBuilder::new(app, t("menu_window"))
        .item(&PredefinedMenuItem::minimize(app, Some(t("menu_minimize")))?)
        .item(&PredefinedMenuItem::maximize(app, Some(t("menu_zoom")))?)
        .item(&PredefinedMenuItem::close_window(app, Some(t("menu_close")))?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_submenu)
        .item(&file_submenu)
        .item(&edit_submenu)
        .item(&view_submenu)
        .item(&window_submenu)
        .build()
}

/// File → Open Recent, kept so the site list can refill it alone: rebuilding
/// the whole bar would recreate Send Logs in its startup state.
static OPEN_RECENT: std::sync::Mutex<Option<Submenu<tauri::Wry>>> = std::sync::Mutex::new(None);

/// Fill File → Open Recent with the newest sites. Reads the list from disk
/// through the identifier-derived app-data path, because at startup this runs
/// before `app.path()` is usable (see the module docs).
fn fill_open_recent(app: &tauri::AppHandle, submenu: &Submenu<tauri::Wry>, lang: AppLanguage) -> tauri::Result<()> {
    let t = |key| app_t(lang, key);
    let app_data_dir = crate::infra::app_config::app_data_dir_for(&app.config().identifier);
    let recents = app_data_dir
        .as_deref()
        .map(crate::startup::recent_folders::load_recent_folder_paths)
        .unwrap_or_default();
    if recents.is_empty() {
        // Disabled placeholder mirrors macOS Finder's "(Empty)" item.
        submenu.append(&MenuItem::with_id(app, "open_recent_empty", t("menu_no_recent"), false, None::<&str>)?)?;
        return Ok(());
    }
    for (idx, path) in recents.iter().take(crate::startup::recent_folders::MENU_RECENT_LIMIT).enumerate() {
        // Display name = the root name; falls back to the full path for `/`.
        let label = crate::vault::paths::VaultRoot::resolve(path)
            .name_opt()
            .map_or_else(|| path.clone(), str::to_string);
        submenu.append(&MenuItem::with_id(app, format!("open_recent_{idx}"), &label, true, None::<&str>)?)?;
    }
    submenu.append(&PredefinedMenuItem::separator(app)?)?;
    submenu.append(&MenuItem::with_id(app, "open_recent_clear", t("menu_clear_menu"), true, None::<&str>)?)?;
    Ok(())
}

/// Refill File → Open Recent after the site list changed, so it never
/// disagrees with the launcher. The refill runs on the main thread: off it,
/// every menu call waits for the main thread, so holding `OPEN_RECENT` there
/// deadlocks against a sync command waiting for the same lock on it.
pub fn refresh_open_recent(app: &tauri::AppHandle) {
    let handle = app.clone();
    let dispatched = app.run_on_main_thread(move || {
        let guard = OPEN_RECENT.lock().unwrap_or_else(|e| e.into_inner());
        let Some(submenu) = guard.as_ref() else { return };
        let refill = || -> tauri::Result<()> {
            for item in submenu.items()? {
                submenu.remove(&item)?;
            }
            fill_open_recent(&handle, submenu, crate::infra::app_config::app_language())
        };
        if let Err(e) = refill() {
            log::warn!("refresh_open_recent: {e}");
        }
    });
    if let Err(e) = dispatched {
        log::warn!("refresh_open_recent: {e}");
    }
}
