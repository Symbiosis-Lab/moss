//! App-level configuration for moss.
//!
//! Stores user preferences that apply globally across all sites, such as
//! auto-update behavior and experimental feature flags.
//!
//! # Storage
//!
//! Config is persisted to `<appDataDir>/app-config.json`. A missing file is
//! treated as default config (never auto-update blocking). Writes use a
//! temp-file-then-rename pattern, atomic on POSIX (macOS/Linux). On Windows
//! the rename can fail when the destination exists; moss currently ships
//! macOS-only app builds so this is acceptable for now. If/when Windows support
//! lands, switch to a rename helper that handles overwrite.
//!
//! # Tauri Commands
//!
//! - `get_app_config` — read from disk (returns default on missing file)
//! - `set_app_config` — write to disk atomically, then tell every window the
//!   saved preview-features setting

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::Manager;

/// Auto-update preference controlling how moss handles available updates.
#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AutoUpdatePreference {
    /// Download and install updates automatically in the background.
    Automatic,
    /// Check for updates and notify the user, but do not install automatically.
    #[default]
    Notify,
    /// Never check for or apply updates.
    Never,
}


// Detection and the detect-on-miss fallback are the app's.
pub use moss_build::i18n::{set_app_language, AppLanguage};

/// Detect the app language WITHOUT a Tauri handle — usable pre-builder and in CLI.
pub fn detect_app_language() -> AppLanguage {
    #[cfg(target_os = "macos")]
    {
        language_sans_path_resolver()
    }
    #[cfg(not(target_os = "macos"))]
    {
        AppLanguage::from_bcp47(&sys_locale::get_locale().unwrap_or_default())
    }
}

/// The app language at process startup — IMMUTABLE across a live language switch.
///
/// Used as the last-resort *site build* default language (see
/// [`build_default_language`]). The live-mutable [`app_language`] drives UI chrome
/// and can change mid-session now (live switch, no restart); the site build must
/// NOT follow that toggle — switching the UI to English to read the menus should
/// not change how an ambiguous site builds. So the build fallback reads this
/// startup-fixed value instead.
static INITIAL_APP_LANGUAGE: std::sync::OnceLock<AppLanguage> = std::sync::OnceLock::new();

/// Seed the process-global app language. Call ONCE at the top of `main`.
pub fn init_app_language() -> AppLanguage {
    let lang = detect_app_language();
    set_app_language(lang);
    let _ = INITIAL_APP_LANGUAGE.set(lang);
    lang
}

/// The last-resort default language for a SITE build (a non-English
/// user's empty/ambiguous site defaults to their language, not `en`).
///
/// Fixed at startup and NOT affected by a live UI language switch — a build's
/// content default must stay tied to the site/session, not the app chrome
/// toggle. Falls back to a fresh detection if never seeded (unit tests).
pub fn build_default_language() -> AppLanguage {
    INITIAL_APP_LANGUAGE.get().copied().unwrap_or_else(detect_app_language)
}

/// The process-global app language for backend string resolution.
///
/// Falls back to a fresh detection if never seeded (e.g. a unit test that did
/// not call `init_app_language`) or in the unreachable poisoned-lock case;
/// ultimate default is `En`.
pub fn app_language() -> AppLanguage {
    moss_build::i18n::app_language_seeded().unwrap_or_else(detect_app_language)
}

/// Serializes app-config.json read-modify-write across the config-mutating
/// commands (`set_app_config`, `set_app_locale`). Without this, two concurrent
/// commands could interleave read→write and clobber each other's field on disk
/// — a race that opened up once language switching stopped restarting the app.
static CONFIG_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Acquire the config-write lock, recovering from a poisoned mutex (the guarded
/// section only does file I/O, so a poisoned lock just means a prior writer
/// panicked mid-write — we still want to proceed).
fn config_write_lock() -> std::sync::MutexGuard<'static, ()> {
    CONFIG_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Provenance of [`AppConfig::language`] — did moss auto-detect it, or did the
/// user pick it explicitly in App Settings?
///
/// This is what lets moss both (a) self-correct a stale auto-detected value —
/// e.g. an `en` written on a first launch that predated Chinese localization,
/// or before the Mac's system language was set to Chinese — by re-detecting on
/// every launch, and (b) never override a deliberate choice. Configs that
/// predate this field deserialize as `Auto` (`#[serde(default)]`), so existing
/// installs get the self-correcting behavior; the moment the user touches the
/// language switcher it flips to `User` and detection stops overriding it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSource {
    /// Auto-detected from the system locale; re-detected on each launch.
    #[default]
    Auto,
    /// Explicitly chosen by the user; never overridden by detection.
    User,
}

/// App-level configuration persisted to appDataDir/app-config.json.
#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
pub struct AppConfig {
    /// Controls automatic update checking and installation behavior.
    #[serde(default)]
    pub auto_update: AutoUpdatePreference,

    /// Language for the app shell UI. Detected from the system locale (see
    /// [`ensure_language_detected`]); an auto-detected value is re-checked on
    /// each launch, a user-chosen one is sticky. See [`language_source`].
    #[serde(default)]
    pub language: AppLanguage,

    /// Whether [`language`](Self::language) was auto-detected or explicitly
    /// chosen. Auto values self-correct on each launch; user values stick.
    #[serde(default)]
    pub language_source: LanguageSource,

    /// Experimental feature flags — empty by default until features are defined.
    #[serde(default)]
    pub experimental: HashMap<String, bool>,

    /// The person's answer to the launcher's one question: whether crash
    /// reports and the support log stream may be sent. Absent until they
    /// answer, and absent sends nothing. Written only by [`set_send_reports`]
    /// (file-owned); read by the senders through
    /// [`crate::sentry_integration::consent_enabled`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_reports: Option<bool>,

    /// The theme the person chose over the OS's (the shell's moon toggle), or
    /// none while the shell follows the OS. A window opened before any webview
    /// has drawn starts in its colour ([`shell_background`]). Written only by
    /// [`set_shell_theme`] (file-owned).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell_theme: Option<ShellTheme>,
}

impl AppConfig {
    /// The Preview features switch: unfinished work, shown only when asked for.
    pub fn preview_features(&self) -> bool {
        self.experimental.get("preview_features") == Some(&true)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ShellTheme {
    Light,
    Dark,
}

impl ShellTheme {
    /// `--moss-color-bg` in styles/shared/tokens.css, for this theme.
    pub fn background(self) -> tauri::window::Color {
        match self {
            ShellTheme::Light => tauri::window::Color(0xfa, 0xf8, 0xf5, 0xff),
            ShellTheme::Dark => tauri::window::Color(0x1a, 0x18, 0x16, 0xff),
        }
    }
}

/// The colour a new shell window starts in, by the page's own rule
/// (`@symbiosis-lab/moss-ui/ui/shared/theme`): the chosen theme, else the OS's, which
/// the window reports before it is shown.
pub fn shell_background(window: &tauri::Window) -> tauri::window::Color {
    use tauri::Manager;
    let chosen = read_config(window.app_handle()).ok().and_then(|c| c.shell_theme);
    let os = || match window.theme() {
        Ok(tauri::Theme::Dark) => ShellTheme::Dark,
        _ => ShellTheme::Light,
    };
    chosen.unwrap_or_else(os).background()
}

/// Remember the theme the person chose over the OS's, or that there is none
/// (`apps/desktop/app/app.ts`, on every theme change).
#[tauri::command]
#[specta::specta]
pub fn set_shell_theme(app: tauri::AppHandle, theme: Option<ShellTheme>) -> Result<(), String> {
    let _guard = config_write_lock();
    let mut config = read_config(&app)?;
    if config.shell_theme == theme {
        return Ok(());
    }
    config.shell_theme = theme;
    write_config(&app, &config)?;
    #[cfg(target_os = "macos")]
    if let Some(window) = tauri::Manager::get_window(&app, "main") {
        crate::system::utils::chrome::paint_backing(&window);
    }
    Ok(())
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            auto_update: AutoUpdatePreference::default(),
            language: AppLanguage::default(),
            language_source: LanguageSource::default(),
            experimental: HashMap::new(),
            send_reports: None,
            shell_theme: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Storage helpers
// ---------------------------------------------------------------------------

/// The shipped app's bundle identifier (`tauri.conf.json`). A local release
/// launch bakes its own (`scripts/moss-claude.sh`), so the running app's
/// `config().identifier` is the truth and this only names the shipped one.
pub const SHIPPED_IDENTIFIER: &str = "host.moss.publisher";

/// What Tauri's `app_data_dir()` resolves to for `identifier` —
/// `data_dir()/<identifier>` on every desktop platform — for a caller that
/// holds the identifier but cannot use `app.path()` (the macOS `.menu`
/// closure).
pub fn app_data_dir_for(identifier: &str) -> Option<std::path::PathBuf> {
    dirs::data_dir().map(|d| d.join(identifier))
}

/// For call sites with no app at all. [`app_config_path_early`] is this app's
/// own settings file, under the identifier `main` seeds before anything reads
/// it, so the sentry consent read, the language read and the headless commands
/// all read the file [`config_path`] writes. [`app_data_dir_early`] is the
/// shipped app's directory, which every build shares for the plugin registry
/// and downloads; a per-worktree build reads it and skips the refresh that
/// would write there (`registry_refresh_allowed`).
pub use moss_build::infra::app_data::{app_config_path_early, app_data_dir_early};

/// Whether this app may refresh the plugin registry cache, which moss-build
/// writes under [`app_data_dir_early`] — the shipped app's directory. Only an
/// app under the shipped identifier owns that directory; a per-worktree build
/// reads the cached kill list and leaves the user's directory alone.
pub fn registry_refresh_allowed(identifier: &str) -> bool {
    identifier == SHIPPED_IDENTIFIER
}


/// Read app-config.json through [`app_config_path_early`], for the call sites
/// that have no `AppHandle`. `None` = no config dir, no file, or unparseable —
/// every caller treats all three as "the user has not said", which is why they
/// are not distinguished.
fn read_config_early() -> Option<AppConfig> {
    let path = app_config_path_early()?;
    // allow:raw_read app-support dir, outside any vault — never cloud-synced
    let contents = std::fs::read_to_string(path).ok()?;
    parse_config(&contents).ok()
}

/// Whether anything may be sent at launch.
pub(crate) fn send_reports_early() -> bool {
    says_yes(read_config_early())
}

/// A settings file that is missing, cannot be read or holds no answer is no yes.
fn says_yes(config: Option<AppConfig>) -> bool {
    config.and_then(|c| c.send_reports) == Some(true)
}

/// Carry over from the on-disk config the fields a settings-panel snapshot
/// must never overwrite: the language `set_app_locale` owns, the shell theme,
/// and the answer about sending reports.
fn keep_file_owned_fields(incoming: &mut AppConfig, on_disk: &AppConfig) {
    incoming.language = on_disk.language;
    incoming.language_source = on_disk.language_source;
    incoming.shell_theme = on_disk.shell_theme;
    incoming.send_reports = on_disk.send_reports;
}

/// Path to the config file within the app data directory.
fn config_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data directory: {}", e))?;
    Ok(data_dir.join("app-config.json"))
}

/// Read `AppConfig` from disk. Returns `Default` when the file doesn't exist.
pub(crate) fn read_config(app: &tauri::AppHandle) -> Result<AppConfig, String> {
    let path = config_path(app)?;
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    // allow:raw_read app-support dir, outside any vault — never cloud-synced
    let contents = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read app-config.json: {}", e))?;
    parse_config(&contents).map_err(|e| format!("Failed to parse app-config.json: {}", e))
}

/// A settings file from before the question holds `crash_reporting` (before
/// that, `telemetry`), which was on unless turned off. Off was a choice and
/// stays a no. On may never have been chosen, so it is no answer.
fn parse_config(json: &str) -> serde_json::Result<AppConfig> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    let turned_off = value.get("crash_reporting").or_else(|| value.get("telemetry")) == Some(&false.into());
    let mut config: AppConfig = serde_json::from_value(value)?;
    if turned_off {
        config.send_reports.get_or_insert(false);
    }
    Ok(config)
}

/// Write `AppConfig` to disk atomically (temp file → rename).
pub(crate) fn write_config(app: &tauri::AppHandle, config: &AppConfig) -> Result<(), String> {
    let path = config_path(app)?;
    crate::infra::atomic_write::write_json_atomic(&path, config)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

/// Read the app-level config from disk.
///
/// Returns default config when the file does not exist (first run).
#[tauri::command]
#[specta::specta]
pub fn get_app_config(app: tauri::AppHandle) -> Result<AppConfig, String> {
    read_config(&app)
}

/// Whether new terminals find `moss` (App Settings' Windows-only switch);
/// `None` where the switch does not apply. Not part of `AppConfig`: the state
/// lives in the user's Path itself, which the installer also writes.
#[tauri::command]
#[specta::specta]
pub fn get_terminal_path() -> Option<bool> {
    crate::platform::terminal_path_on()
}

/// Turns the terminal switch on or off.
#[tauri::command]
#[specta::specta]
pub async fn set_terminal_path(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::platform::set_terminal_path(on))
        .await
        .map_err(|e| e.to_string())?
}

/// Write the app-level config to disk atomically.
///
/// The frontend calls this whenever the user changes a global preference.
///
/// The `language` field is owned exclusively by [`set_app_locale`] (the live
/// switch), `shell_theme` by the shell's toggle and `send_reports` by
/// [`set_send_reports`]. This command PRESERVES them from disk and ignores the
/// caller's values, so a stale cached config from a still-open settings panel
/// can't revert a newer choice. Serialized with `set_app_locale` via the config lock.
#[tauri::command]
#[specta::specta]
pub fn set_app_config(
    app: tauri::AppHandle,
    mut config: AppConfig,
) -> Result<(), String> {
    let _guard = config_write_lock();
    config.send_reports = None;
    if let Ok(current) = read_config(&app) {
        keep_file_owned_fields(&mut config, &current);
    }
    log::info!(
        target: "config",
        "set_app_config: auto_update={:?} language={:?} experimental_flags={}",
        config.auto_update,
        config.language,
        config.experimental.len(),
    );
    let outcome = write_then_announce(&config, |c| write_config(&app, c), |on| {
        crate::events::emit_moss_event_all(&app, crate::events::MossEvent::PreviewFeatures { on })
    });
    match &outcome {
        Ok(_) => log::info!(target: "config", "set_app_config ok"),
        Err(e) => log::warn!(target: "config", "set_app_config failed: {e}"),
    }
    outcome
}

/// Save the person's answer about crash reports and the log stream, from the
/// launcher's question or Settings.
#[tauri::command]
#[specta::specta]
pub fn set_send_reports(app: tauri::AppHandle, answer: bool) -> Result<(), String> {
    let _guard = config_write_lock();
    apply_answer(answer, || {
        let mut config = read_config(&app)?;
        config.send_reports = Some(answer);
        write_config(&app, &config)
    })
}

/// A no holds even when it cannot be saved; a yes holds only once it is.
fn apply_answer(answer: bool, save: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let set = |on| {
        crate::sentry_integration::update_consent(on);
        crate::log_report::stream::reread();
    };
    if !answer {
        set(false);
    }
    save()?;
    if answer {
        set(true);
    }
    Ok(())
}

/// Whether a crash report may go right now, for the app shell's own reporter.
#[tauri::command]
#[specta::specta]
pub fn may_send_reports() -> bool {
    crate::sentry_integration::consent_enabled()
}

/// Announce only what was written, so no window follows a save that failed.
/// Called under the config lock, so two quick saves are announced in order.
fn write_then_announce(
    config: &AppConfig,
    write: impl FnOnce(&AppConfig) -> Result<(), String>,
    announce: impl FnOnce(bool),
) -> Result<(), String> {
    write(config)?;
    announce(config.preview_features());
    Ok(())
}

/// Live app-language switch — apply a new UI language WITHOUT restarting.
///
/// 1) persist the new language to app-config.json (preserving other fields),
/// 2) update the process-global language (backend advisory/log strings),
/// 3) rebuild + swap the native menu bar (macOS) and tray from the new language
///    via Tauri 2.10 runtime `set_menu` (both internally dispatch to the main
///    thread, so this is safe from the command thread), and
/// 4) broadcast `LocaleChanged` so every app-chrome webview re-localizes live.
///
/// Supersedes the old `apply_language_restart` — no process restart, the open
/// folder/preview stays untouched.
#[tauri::command]
#[specta::specta]
pub fn set_app_locale(app: tauri::AppHandle, new_lang: AppLanguage) -> Result<(), String> {
    // 1) persist under the config lock so this can't interleave with a
    // concurrent set_app_config read-modify-write. Language switching is live
    // now (no restart), so the settings panel stays alive and can fire both
    // set_app_locale and set_app_config; without serialization the last writer
    // would clobber the other's field on disk.
    let language_changed;
    {
        let _guard = config_write_lock();
        let mut config = read_config(&app)?;
        // Already this language AND already an explicit choice → nothing to do.
        if config.language == new_lang && config.language_source == LanguageSource::User {
            return Ok(());
        }
        language_changed = config.language != new_lang;
        log::info!(
            target: "config",
            "set_app_locale: {:?} ({:?}) -> {:?} (user)",
            config.language, config.language_source, new_lang,
        );
        // A switcher selection is always an explicit choice — mark it so
        // launch-time detection stops overriding it, even when the value is
        // unchanged (the user is locking the current language).
        config.language = new_lang;
        config.language_source = LanguageSource::User;
        write_config(&app, &config)?;
    }

    // If only the provenance changed (user re-affirmed the current language),
    // there's nothing visible to rebuild or broadcast.
    if !language_changed {
        return Ok(());
    }

    // 2) process-global (advisory/progress/log strings read this live)
    set_app_language(new_lang);

    // 3) native chrome — rebuild + swap. The app menu bar is macOS-ONLY (the
    // whole menu block in lib.rs is #[cfg(target_os = "macos")]), so gate the
    // rebuild or Linux CI fails to resolve build_app_menu.
    #[cfg(target_os = "macos")]
    match crate::startup::app_menu::build_app_menu(&app, new_lang) {
        Ok(menu) => {
            if let Err(e) = app.set_menu(menu) {
                log::warn!("set_app_locale: set app menu failed: {e}");
            }
        }
        Err(e) => log::warn!("set_app_locale: build app menu failed: {e}"),
    }
    // Tray is cross-platform (tray.rs has no OS gate). Silently skipped if the
    // tray failed to create at startup (tray_by_id → None).
    if let Some(tray) = app.tray_by_id("main") {
        match crate::startup::tray::build_tray_menu(&app, new_lang) {
            Ok(menu) => {
                if let Err(e) = tray.set_menu(Some(menu)) {
                    log::warn!("set_app_locale: set tray menu failed: {e}");
                }
            }
            Err(e) => log::warn!("set_app_locale: build tray menu failed: {e}"),
        }
        // Preserve the debug-only "moss dev (PID: …)" tooltip via the shared helper.
        let _ = tray.set_tooltip(Some(&crate::startup::tray::tray_tooltip_text(new_lang)));
    }

    // The launcher's native caption, which is the title bar itself on Windows
    // and Linux. The window is hidden rather than destroyed when it closes, so
    // it outlives any number of language switches and would otherwise keep the
    // name it was built with. Same key as the app menu above.
    if let Some(win) = app.get_webview_window(crate::startup::launcher::LAUNCHER_LABEL) {
        let _ = win.set_title(crate::infra::app_strings::app_t(new_lang, "menu_app_name"));
    }

    // 4) broadcast to every app-chrome webview (incl. the editor CHILD webview)
    crate::events::emit_moss_event_all(
        &app,
        crate::events::MossEvent::LocaleChanged {
            locale: new_lang.as_locale_str().to_string(),
        },
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Public helpers for use within Rust (e.g., updater gating)
// ---------------------------------------------------------------------------

/// Read the auto-update preference without going through the Tauri command layer.
///
/// Used by the updater at startup to decide whether to run the background check.
/// Returns the default preference (`Notify`) on any read error.
pub fn read_auto_update_preference(app: &tauri::AppHandle) -> AutoUpdatePreference {
    read_config(app)
        .map(|c| c.auto_update)
        .unwrap_or_default()
}

/// Pure decision for launch-time language resolution: given what's stored
/// (language + its provenance) and a freshly detected system language, return
/// the language to use and whether the stored value should be re-persisted.
///
/// - An explicit `User` choice always wins and is never re-detected over.
/// - An `Auto` value follows detection, persisted only when it actually drifted.
/// - No stored config (first launch, or unreadable) adopts detection + persists.
///
/// Factored out of the I/O wrappers so it can be unit-tested without a Tauri
/// handle. `ensure_language_detected` and `language_sans_path_resolver` are the
/// only callers.
fn resolve_launch_language(
    stored: Option<(AppLanguage, LanguageSource)>,
    detected: AppLanguage,
) -> (AppLanguage, bool) {
    match stored {
        Some((lang, LanguageSource::User)) => (lang, false),
        Some((lang, LanguageSource::Auto)) => (detected, detected != lang),
        // `None` reaches here only when the config file is present but unreadable
        // (the caller passes its parsed config through as `stored`); the caller
        // then has no `cfg` to write, so this `true` is intentionally NOT acted
        // on — we don't overwrite a config we couldn't parse. First-launch
        // persistence is handled by the caller's separate file-absent branch.
        None => (detected, true),
    }
}

/// Ensure `AppConfig.language` holds the right locale, re-detecting when it was
/// auto-detected.
///
/// First launch: detect the system locale, persist it as `Auto`, return it.
/// Later launches: an explicit `User` choice is returned unchanged; an `Auto`
/// value is re-detected against the current system locale and re-persisted if
/// it drifted — so a stale `en` (written before the Mac was set to Chinese, or
/// before Chinese localization shipped) self-corrects to 青苔.
pub fn ensure_language_detected(app: &tauri::AppHandle) -> AppLanguage {
    let path = match config_path(app) {
        Ok(p) => p,
        Err(_) => return AppLanguage::default(),
    };

    let detected = AppLanguage::from_bcp47(&sys_locale::get_locale().unwrap_or_default());

    // This function now persists on drift (re-detecting an Auto value), making it
    // a third config read-modify-write alongside set_app_locale / set_app_config.
    // Hold the same lock across the read+write so a launch-time re-detect can't
    // interleave with a user's language switch (or an answer about sending reports) and
    // clobber it on disk. Not reentrant: no caller holds this lock while calling
    // ensure_language_detected.
    let _guard = config_write_lock();

    if path.exists() {
        let cfg = read_config(app).ok();
        let stored = cfg.as_ref().map(|c| (c.language, c.language_source));
        let (lang, should_persist) = resolve_launch_language(stored, detected);
        if should_persist {
            if let Some(mut cfg) = cfg {
                cfg.language = lang;
                cfg.language_source = LanguageSource::Auto;
                let _ = write_config(app, &cfg);
            }
        }
        return lang;
    }

    // First launch: detect + persist as Auto.
    let config = AppConfig {
        language: detected,
        language_source: LanguageSource::Auto,
        ..AppConfig::default()
    };
    let _ = write_config(app, &config);
    detected
}

/// [`crate::system::window::app_shell_globals`] in the resolved app language.
/// Every app-shell `WebviewBuilder` installs it with `.initialization_script()`:
/// without it a webview renders English whatever the configured language.
pub fn locale_init_script(app: &tauri::AppHandle) -> String {
    crate::system::window::app_shell_globals(ensure_language_detected(app).as_locale_str())
}

/// Read the configured language WITHOUT the Tauri path resolver.
///
/// For call sites that run before plugin setup completes — the macOS
/// `.menu(|app| …)` closure panics on `app.path()` (Tauri 2.10, see the
/// Open Recent submenu comment in lib.rs). Resolves the config via
/// [`app_config_path_early`]. Falls back to system-locale detection
/// (read-only, no config write) on first launch so the menus are correct
/// before `ensure_language_detected` has persisted anything.
#[cfg(target_os = "macos")]
pub fn language_sans_path_resolver() -> AppLanguage {
    let stored = read_config_early();
    let detected = AppLanguage::from_bcp47(&sys_locale::get_locale().unwrap_or_default());
    // Same rule as `resolve_launch_language`, minus the persist (this path runs
    // before `app.path()` is usable, so it's read-only): an explicit `User`
    // choice sticks; an `Auto` (or no/corrupt) config uses fresh detection so
    // the menu bar isn't stuck on a stale value before `ensure_language_detected`
    // re-persists it.
    match stored {
        Some(cfg) if cfg.language_source == LanguageSource::User => cfg.language,
        _ => detected,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_announces_the_saved_preview_features_setting_after_the_write() {
        let mut config = AppConfig::default();
        config.experimental.insert("preview_features".into(), true);
        let steps = std::cell::RefCell::new(Vec::new());
        let saved = write_then_announce(
            &config,
            |_| Ok(steps.borrow_mut().push("write".to_string())),
            |on| steps.borrow_mut().push(format!("announce {on}")),
        );
        assert_eq!(saved, Ok(()));
        assert_eq!(*steps.borrow(), ["write", "announce true"]);
    }

    #[test]
    fn a_failed_save_announces_nothing() {
        let announced = std::cell::Cell::new(false);
        let saved = write_then_announce(&AppConfig::default(), |_| Err("disk full".into()), |_| announced.set(true));
        assert_eq!(saved, Err("disk full".to_string()));
        assert!(!announced.get());
    }

    /// Every open site window follows the setting, not only the one whose
    /// Settings saved it: each window's preview listens for this event alone.
    #[test]
    fn a_save_announces_the_setting_to_every_window() {
        let src = include_str!("app_config.rs");
        let start = src.find("pub fn set_app_config(").expect("set_app_config exists");
        let body = &src[start..start + src[start..].find("\n\u{7d}\n").expect("fn end")];
        assert!(body.contains("emit_moss_event_all(&app, crate::events::MossEvent::PreviewFeatures"), "{body}");
    }

    #[test]
    fn shipped_identifier_is_the_tauri_conf_identifier() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], SHIPPED_IDENTIFIER);
    }

    // set_app_config's caller-label gating moved to the central plugin-panel
    // allowlist (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) —
    // it is not on it (nor is `set_send_reports`: a plugin page must not answer
    // for the person), so a browser-panel caller is refused before this
    // function body ever runs. See window_controller.rs's own gate tests.

    #[test]
    fn early_config_path_matches_tauri_layout() {
        // Must resolve to <platform data dir>/<bundle id>/app-config.json —
        // the same file `config_path` resolves via app.path().app_data_dir().
        // Reads the identifier from tauri.conf.json itself rather than
        // duplicating the literal, so a future bundle-id rename fails this
        // test instead of silently drifting from the hardcoded path.
        let conf_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
        let conf: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(conf_path).unwrap()).unwrap();
        let identifier = conf["identifier"].as_str().unwrap();

        let path = app_config_path_early().expect("data_dir must resolve on all dev platforms");
        assert!(path.ends_with(format!("{identifier}/app-config.json")));
        assert_eq!(
            Some(dirs::data_dir().unwrap().as_path()),
            path.ancestors().nth(2)
        );
    }

    /// `main` seeds moss-build with the identifier of the context it builds
    /// from, so the headless commands read the settings this app writes.
    #[test]
    fn the_context_main_seeds_from_names_this_builds_identifier() {
        let conf_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
        let conf: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(conf_path).unwrap()).unwrap();
        assert_eq!(crate::context().config().identifier, conf["identifier"].as_str().unwrap());
    }

    #[test]
    fn test_app_config_default() {
        let config = AppConfig::default();
        assert_eq!(config.auto_update, AutoUpdatePreference::Notify);
        assert!(config.experimental.is_empty());
        assert_eq!(config.send_reports, None, "nothing is sent until the person answers");
        assert_eq!(
            config.language_source,
            LanguageSource::Auto,
            "a fresh config is auto-detected until the user chooses"
        );
    }

    #[test]
    fn language_source_defaults_to_auto_for_legacy_configs() {
        // A config written before the `language_source` field existed must
        // deserialize as Auto so existing installs get the self-correcting
        // re-detection (the whole point of the field).
        let legacy = r#"{"auto_update":"notify","language":"en","experimental":{},"crash_reporting":true}"#;
        let cfg: AppConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(cfg.language_source, LanguageSource::Auto);
        assert_eq!(cfg.language, AppLanguage::En);
    }

    #[test]
    fn language_source_serializes_snake_case() {
        assert_eq!(serde_json::to_value(LanguageSource::Auto).unwrap(), "auto");
        assert_eq!(serde_json::to_value(LanguageSource::User).unwrap(), "user");
    }

    #[test]
    fn resolve_launch_language_never_overrides_user_choice() {
        // A user who set English on a Chinese Mac stays in English forever.
        assert_eq!(
            resolve_launch_language(Some((AppLanguage::En, LanguageSource::User)), AppLanguage::ZhHans),
            (AppLanguage::En, false)
        );
    }

    #[test]
    fn resolve_launch_language_redetects_stale_auto() {
        // Stale auto `en` on a now-Chinese Mac self-corrects AND asks to persist.
        assert_eq!(
            resolve_launch_language(Some((AppLanguage::En, LanguageSource::Auto)), AppLanguage::ZhHans),
            (AppLanguage::ZhHans, true)
        );
        // Auto value that still matches detection: use it, no rewrite churn.
        assert_eq!(
            resolve_launch_language(
                Some((AppLanguage::ZhHans, LanguageSource::Auto)),
                AppLanguage::ZhHans
            ),
            (AppLanguage::ZhHans, false)
        );
    }

    #[test]
    fn resolve_launch_language_first_launch_adopts_detection() {
        assert_eq!(
            resolve_launch_language(None, AppLanguage::ZhHant),
            (AppLanguage::ZhHant, true)
        );
    }

    #[test]
    fn only_a_stored_yes_is_a_yes_and_an_old_off_stays_a_no() {
        for (json, answer) in [
            (r#"{}"#, None),
            (r#"{"crash_reporting": true}"#, None),
            (r#"{"telemetry": true}"#, None),
            (r#"{"crash_reporting": false}"#, Some(false)),
            (r#"{"telemetry": false}"#, Some(false)),
            (r#"{"crash_reporting": true, "telemetry": false}"#, None),
            (r#"{"send_reports": true, "crash_reporting": false}"#, Some(true)),
            (r#"{"send_reports": false}"#, Some(false)),
        ] {
            let config = parse_config(json).unwrap();
            assert_eq!(config.send_reports, answer, "{json}");
            assert_eq!(says_yes(Some(config.clone())), answer == Some(true), "{json}");
            let saved = serde_json::to_string(&config).unwrap();
            assert_eq!(parse_config(&saved).unwrap().send_reports, answer, "{json} saved as {saved}");
        }
        assert!(!says_yes(None));
    }

    #[test]
    fn a_settings_panels_snapshot_cannot_change_the_answer() {
        let mut stale = AppConfig { send_reports: Some(true), ..AppConfig::default() };
        keep_file_owned_fields(&mut stale, &AppConfig { send_reports: Some(false), ..AppConfig::default() });
        assert_eq!(stale.send_reports, Some(false));
    }

    #[test]
    fn a_no_holds_when_it_cannot_be_saved_and_a_yes_waits_for_the_save() {
        use crate::sentry_integration::{consent_enabled, tests::with_consent};
        let full = || Err("disk full".to_string());
        with_consent(false, || {
            assert!(apply_answer(true, full).is_err());
            assert!(!consent_enabled());
            apply_answer(true, || { assert!(!consent_enabled()); Ok(()) }).unwrap();
            assert!(consent_enabled());
            assert!(apply_answer(false, full).is_err());
            assert!(!consent_enabled());
        });
    }

    #[test]
    fn test_auto_update_preference_default_is_notify() {
        let pref = AutoUpdatePreference::default();
        assert_eq!(pref, AutoUpdatePreference::Notify);
    }

    #[test]
    fn test_app_config_roundtrip_json() {
        let mut config = AppConfig::default();
        config.auto_update = AutoUpdatePreference::Automatic;
        config.experimental.insert("new_ui".to_string(), true);

        let json = serde_json::to_string(&config).unwrap();
        let restored: AppConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.auto_update, AutoUpdatePreference::Automatic);
        assert_eq!(restored.experimental.get("new_ui"), Some(&true));
    }

    #[test]
    fn test_app_config_missing_fields_deserialize_as_default() {
        // Simulate an older config file that lacks newer fields
        let json = r#"{}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.auto_update, AutoUpdatePreference::Notify);
        assert!(config.experimental.is_empty());
        assert_eq!(config.send_reports, None, "nothing is sent until the person answers");
    }

    #[test]
    fn test_auto_update_preference_serialization() {
        let cases = [
            (AutoUpdatePreference::Automatic, "\"automatic\""),
            (AutoUpdatePreference::Notify, "\"notify\""),
            (AutoUpdatePreference::Never, "\"never\""),
        ];
        for (pref, expected) in cases {
            assert_eq!(serde_json::to_string(&pref).unwrap(), expected);
        }
    }

    #[test]
    fn test_app_language_default_is_en() {
        let lang = AppLanguage::default();
        assert_eq!(lang, AppLanguage::En);
    }

    #[test]
    fn test_app_language_serialization() {
        let cases = [
            (AppLanguage::En, "\"en\""),
            (AppLanguage::ZhHans, "\"zh_hans\""),
            (AppLanguage::ZhHant, "\"zh_hant\""),
            (AppLanguage::De, "\"de\""),
        ];
        for (lang, expected) in cases {
            assert_eq!(serde_json::to_string(&lang).unwrap(), expected);
        }
    }

    #[test]
    fn test_app_config_language_field_round_trips() {
        let config = AppConfig {
            language: AppLanguage::ZhHans,
            ..AppConfig::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        let restored: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.language, AppLanguage::ZhHans);
    }

    #[test]
    fn test_app_language_round_trips_through_serde() {
        for lang in AppLanguage::ALL {
            let json = serde_json::to_string(&lang).unwrap();
            assert_eq!(serde_json::from_str::<AppLanguage>(&json).unwrap(), lang);
        }
        assert_eq!(
            serde_json::from_str::<AppLanguage>("\"de\"").unwrap(),
            AppLanguage::De
        );
    }

    #[test]
    fn test_app_config_unknown_language_still_parses_as_en() {
        let config: AppConfig = serde_json::from_str(r#"{"language": "fr"}"#).unwrap();
        assert_eq!(config.language, AppLanguage::En);
    }

    #[test]
    fn test_app_config_missing_language_deserializes_as_en() {
        let json = r#"{"auto_update": "notify"}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.language, AppLanguage::En);
    }

    #[test]
    fn test_app_language_as_locale_str() {
        assert_eq!(AppLanguage::En.as_locale_str(), "en");
        assert_eq!(AppLanguage::ZhHans.as_locale_str(), "zh-hans");
        assert_eq!(AppLanguage::ZhHant.as_locale_str(), "zh-hant");
        assert_eq!(AppLanguage::De.as_locale_str(), "de");
    }

    #[test]
    fn set_app_language_updates_the_global() {
        // Mutates a process-global; kept in one test to avoid cross-test races.
        // Restore En at the end so other tests reading app_language() are stable.
        // The site-build default (build_default_language) is startup-fixed and
        // must NOT follow a live UI switch — assert it here in the same test that
        // owns the global mutation.
        let build_default = build_default_language();
        set_app_language(AppLanguage::ZhHans);
        assert_eq!(app_language(), AppLanguage::ZhHans);
        assert_eq!(
            build_default_language(),
            build_default,
            "site build default must not change on a live UI switch"
        );
        set_app_language(AppLanguage::ZhHant);
        assert_eq!(app_language(), AppLanguage::ZhHant);
        set_app_language(AppLanguage::En);
        assert_eq!(app_language(), AppLanguage::En);
    }

    #[test]
    fn test_resolve_app_language_from_bcp47() {
        let cases = [
            ("en-US", AppLanguage::En),
            ("en-GB", AppLanguage::En),
            ("zh-Hans-CN", AppLanguage::ZhHans),
            ("zh-CN", AppLanguage::ZhHans),
            ("zh-TW", AppLanguage::ZhHant),
            ("zh-HK", AppLanguage::ZhHant),
            ("de-DE", AppLanguage::De),
            ("de-AT", AppLanguage::De),
            ("fr-FR", AppLanguage::En),
            ("", AppLanguage::En),
        ];
        for (tag, expected) in cases {
            assert_eq!(AppLanguage::from_bcp47(tag), expected, "tag: {tag}");
        }
    }

    /// The window's first colour must be the page's, or the frame before
    /// the page draws flashes a different one.
    #[test]
    fn shell_backgrounds_are_the_tokens_colour_bg() {
        let tokens = include_str!("../../../../apps/desktop/node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css");
        let declared: Vec<&str> = tokens
            .lines()
            .filter_map(|l| l.trim().strip_prefix("--moss-color-bg:"))
            .map(|v| v.trim().trim_end_matches(';'))
            .collect();
        let hex = |c: tauri::window::Color| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
        assert_eq!(declared, vec![hex(ShellTheme::Light.background()), hex(ShellTheme::Dark.background())]);
    }

    #[test]
    fn shell_theme_is_file_owned() {
        let on_disk = AppConfig { shell_theme: Some(ShellTheme::Dark), ..AppConfig::default() };
        let mut incoming = AppConfig::default();
        keep_file_owned_fields(&mut incoming, &on_disk);
        assert_eq!(incoming.shell_theme, Some(ShellTheme::Dark));
    }
}
