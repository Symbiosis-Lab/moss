//! Application startup subsystems extracted from `main.rs`.
//!
//! - [`run_mode`] — CLI argument parsing and run-mode dispatch
//! - [`headless`] — running a CLI build without constructing the Tauri app
//! - [`deep_link`] — `moss://` deep-link registration and URL handling
//! - [`tray`] — system tray icon wiring
//! - [`launcher`] — "no folder yet" launcher window + auto-open dispatch
//! - [`bringup`] — tray-driven "bring moss back from Accessory mode" path
//! - [`open`] — putting a target on screen: preview, edit, or loose document

pub mod run_mode;
pub mod headless;
pub mod deep_link;
pub mod open;
/// Native app menu bar (macOS-only) — built at startup and rebuilt on live
/// language switch. macOS-gated because moss's app menu is macOS-only.
#[cfg(target_os = "macos")]
pub mod app_menu;
pub mod tray;
pub mod launcher;
pub mod launcher_commands;
pub mod recent_folders;
pub mod bringup;
pub mod first_surface;
pub mod gui_setup;

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static MAIN_ENTRY: OnceLock<Instant> = OnceLock::new();
static FIRST_SHOW_LOGGED: OnceLock<()> = OnceLock::new();

/// Logs `startup.first_show` the first time any window is shown, in ms since
/// `main` was entered; `scripts/startup-paint.mjs` reads it.
pub fn mark_first_show(window: &str) {
    let Some(entry) = MAIN_ENTRY.get() else { return };
    if FIRST_SHOW_LOGGED.set(()).is_err() {
        return;
    }
    log::info!("startup.first_show window={window} ms={}", entry.elapsed().as_millis());
}

/// One process-local timing record, kept until Tauri's setup callback can log it.
pub struct StartupTimeline {
    main_entry_unix_ms: u128,
    started: Instant,
    milestones: Vec<(&'static str, u128)>,
}

impl StartupTimeline {
    pub fn new() -> Self {
        let started = Instant::now();
        let _ = MAIN_ENTRY.set(started);
        let main_entry_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let mut milestones = Vec::with_capacity(16);
        milestones.push(("main_entry", 0));

        Self { main_entry_unix_ms, started, milestones }
    }

    pub fn mark(&mut self, name: &'static str) {
        self.milestones.push((name, self.started.elapsed().as_millis()));
    }

    pub(crate) fn finish(mut self) {
        self.mark("tauri_runtime_to_setup");
        log::info!("{}", self.log_line(std::process::id()));
    }

    fn log_line(&self, pid: u32) -> String {
        let mut phases = Vec::with_capacity(self.milestones.len() - 1);
        for pair in self.milestones.windows(2) {
            phases.push(format!("{}:{}", pair[1].0, pair[1].1 - pair[0].1));
        }

        let elapsed_ms = self.started.elapsed().as_millis();
        format!(
            "startup.timing pid={pid} main_entry_unix_ms={} elapsed_ms={elapsed_ms} phases_ms={}",
            self.main_entry_unix_ms,
            phases.join(",")
        )
    }
}

/// Everything moss-build needs from the app before anything emits a
/// user-facing string or speaks to the network, in one place so a new seed
/// cannot be forgotten on one startup path. Called from `main` BEFORE
/// `run_mode::dispatch`, because a CLI verb exits from inside dispatch and
/// never reaches `run`, and before the Tauri builder, so nothing here may
/// touch the path resolver. Idempotent — every cell is a `OnceLock`.
pub fn seed_open_half() {
    // The process-global app language from $HOME config / system locale, so it
    // is correct in CLI/Deploy mode too — where no webview ever runs
    // `ensure_language_detected`. Backend advisory / progress / Verb strings
    // read it via `app_config::app_language()`; the render fallback
    // reads moss_build's cell, seeded with the same value.
    let startup_lang = crate::infra::app_config::init_app_language();
    moss_build::i18n::seed_build_default_language(startup_lang.to_language());
    // The app's version (plugin floors and the User-Agent read it — moss-build's
    // own is a different number) and the bundled set baked by crates/moss-desktop's
    // build script, which the engine's hook-config reader defaults `deploy` to.
    crate::plugins::bundled_embed::seed();
}
