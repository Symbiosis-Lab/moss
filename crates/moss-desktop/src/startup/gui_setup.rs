//! One-time GUI wiring at setup — NSServices, deep-link registration, tray,
//! the persistent launcher.
//!
//! Extracted from `lib.rs`, which stays composition-only; this was a setup body living
//! inline. Called once from the `.setup(...)` closure for GUI run modes.

/// Wire everything a windowed moss needs at setup.
pub fn setup_gui_elements(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // NSServices Finder "Preview Website" handler + AppKit terminate hook (macOS-only
    // behavior; no-ops on other platforms via the platform boundary).
    if let Err(e) = crate::platform::register_services(&app.handle()) {
        log::warn!("Failed to register NSServices: {}", e);
    }
    crate::platform::install_terminate_delegate(&app.handle());
    crate::platform::install_divider_drag(&app.handle());
    crate::platform::remember_window_button_layout();

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        if let Err(e) = app.deep_link().register_all() {
            log::error!("❌ Failed to register deep links: {}", e);
        }
    }

    let args: Vec<String> = std::env::args().collect();
    for arg in &args[1..] {
        if arg.starts_with("moss://") {
            crate::startup::deep_link::handle_deep_link_url(&app.handle(), arg);
        }
    }

    #[cfg(not(debug_assertions))]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        let app_handle = app.handle().clone();
        app.deep_link().on_open_url(move |event| {
            let urls = event.urls();
            for url in &urls {
                let url_str = url.as_str();
                crate::startup::deep_link::handle_deep_link_url(&app_handle, url_str);
            }
        });
    }

    #[cfg(target_os = "macos")]
    {
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }

    crate::startup::tray::setup_tray(app)?;
    // The persistent launcher window, built hidden at setup so its
    // webview is loaded before any Settings/picker open. It is also the host
    // the folder picker sheets off.
    let _ = crate::system::window_controller::ensure_launcher_window(&app.handle())?;

    if let Ok(data) = tauri::Manager::path(app.handle()).app_data_dir() {
        tauri::async_runtime::spawn_blocking(move || crate::vault::ghost_import::bundle::sweep_handoffs(&data));
    }

    Ok(())
}
