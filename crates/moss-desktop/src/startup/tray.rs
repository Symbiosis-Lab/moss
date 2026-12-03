//! System tray wiring.
//!
//! Tray icon embedded at compile time. macOS recolours a template glyph for the
//! menu bar; Windows and Linux draw the icon as given, so a black template would
//! vanish on a dark taskbar or top bar and they get the app icon instead.

#[cfg(target_os = "macos")]
static TRAY_ICON_BYTES: &[u8] = include_bytes!("../../icons/menu-bar/MenuBarIconTemplate@2x.png");
#[cfg(not(target_os = "macos"))]
static TRAY_ICON_BYTES: &[u8] = include_bytes!("../../icons/32x32.png");

/// Build and register the system tray icon with menu.
///
/// Menu = Open Folder… / Show Window / Settings / Quit (Exit on English Windows).
/// App settings live in the launcher, so the tray stays a short list of
/// app-level actions.
pub fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::{image::Image, tray::TrayIconBuilder};
    use crate::system::shutdown::{begin_shutdown, ShutdownOutcome};
    use crate::system::build_with_directory_picker;
    use crate::infra::app_config::app_language;

    // Native tray chrome localizes to the app language (the process-global seeded
    // at startup). A live language switch rebuilds the tray via
    // `set_app_locale` → `build_tray_menu` + `TrayIcon::set_menu` (no restart),
    // so building from the current language here is correct.
    let lang = app_language();
    let menu = build_tray_menu(app, lang)?;

    let icon = Image::from_bytes(TRAY_ICON_BYTES)
        .expect("Embedded tray icon should be valid PNG");

    let tray_result = TrayIconBuilder::with_id("main")
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .menu(&menu)
        .on_menu_event(move |app, event| {
            let event_id = event.id().as_ref();

            match event_id {
                "publish" => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) = build_with_directory_picker(app_handle).await {
                            log::error!("❌ Build failed: {}", error);
                        }
                    });
                }
                "settings" => {
                    // App Settings (App scope) belong in the persistent launcher
                    // window, NOT the per-folder OpenSettingsModal inside the
                    // preview. Same dispatch as the macOS app-menu "Settings" item
                    // (lib.rs): show + focus the launcher over
                    // whatever is open and emit `show-app-settings` (non-destructive
                    // — any open folder stays alive underneath).
                    crate::startup::launcher::open_app_settings(app);
                }
                "show" => {
                    crate::startup::bringup::bring_moss_to_front(app);
                }
                "quit" => {
                    begin_shutdown(&app.clone(), ShutdownOutcome::Quit);
                }
                _ => {}
            }
        })
        // No `on_tray_icon_event` left-click handler: Tauri 2's
        // `menu_on_left_click` defaults to true, so a click already drops the
        // menu down. Adding a click action on top of that fired the bringup
        // pipeline (showing the launcher / rebuilding the window) every time
        // the user just wanted to read the menu — confusing on macOS where a
        // status-item click should drop the menu and nothing else. Actions
        // live in the menu items (`show`, `settings`, `publish`, ...) where
        // the user explicitly picks them.
        .build(app);

    match tray_result {
        Ok(tray) => {
            if let Some(retrieved_tray) = app.tray_by_id(tray.id()) {
                let _ = retrieved_tray.set_tooltip(Some(&tray_tooltip_text(lang)));
            }
            let _tray = tray; // Keep tray alive
        }
        Err(e) => {
            log::error!("❌ Failed to create tray icon: {:?}", e);
        }
    }

    Ok(())
}

/// Build the localized tray menu (Open Folder… / Show / Settings / Quit) for `lang`.
///
/// Generic over `Manager` so it composes with both the startup `&App` and the
/// runtime `&AppHandle` (`set_app_locale`). A live language switch rebuilds this
/// and swaps it via `TrayIcon::set_menu` — no restart.
pub fn build_tray_menu<M: tauri::Manager<tauri::Wry>>(
    manager: &M,
    lang: crate::infra::app_config::AppLanguage,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{MenuBuilder, MenuItem, PredefinedMenuItem};
    use crate::infra::app_strings::app_t;

    let publish_i = MenuItem::with_id(manager, "publish", app_t(lang, "tray_publish"), true, None::<&str>)?;
    // "Show Window" provides secondary interaction for discoverability;
    // tray icon left-click is the primary interaction.
    let show_i = MenuItem::with_id(manager, "show", app_t(lang, "tray_show_window"), true, None::<&str>)?;
    // Only tray entry to settings in tray-only mode (window closed).
    let settings_i = MenuItem::with_id(manager, "settings", app_t(lang, "tray_settings"), true, None::<&str>)?;
    let quit_i = MenuItem::with_id(manager, "quit", app_t(lang, "tray_quit"), true, None::<&str>)?;

    MenuBuilder::new(manager)
        .item(&publish_i)
        .item(&show_i)
        .item(&PredefinedMenuItem::separator(manager)?)
        .item(&settings_i)
        .item(&PredefinedMenuItem::separator(manager)?)
        .item(&quit_i)
        .build()
}

/// The tray tooltip text for `lang`.
///
/// Debug builds keep the `moss dev (PID: …)` tooltip used by the multi-instance
/// dev workflow (routing CLI commands to a running dev instance); release builds
/// show the app's localized name. Used by BOTH `setup_tray` and
/// `set_app_locale` so a live switch never clobbers the debug PID tooltip.
pub fn tray_tooltip_text(lang: crate::infra::app_config::AppLanguage) -> String {
    #[cfg(debug_assertions)]
    {
        let _ = lang;
        format!("moss dev (PID: {})", std::process::id())
    }
    #[cfg(not(debug_assertions))]
    {
        crate::infra::app_strings::app_t(lang, "menu_app_name").to_string()
    }
}
