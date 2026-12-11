//! Single owner of BOTH persistent windows' lifecycles — `main` (workspace),
//! and `launcher` (home).
//!
//! Both windows are created exactly once and never destroyed — only hidden and
//! shown. Opening, switching, or re-entering a folder mounts a fresh `preview`
//! *child webview* into the persistent `main` shell. This is race-free where
//! destroy+rebuild is not: `Webview::close()` frees its label synchronously,
//! while `Window::destroy()` frees the `main` label only when the async
//! `Destroyed` event round-trips — the `WindowLabelAlreadyExists("main")`
//! race.

use crate::system::MainWindowState;
use crate::startup::launcher::{LAUNCHER_LABEL, LAUNCHER_WIDTH, LAUNCHER_HEIGHT};
// Launcher placement (centered vs offset-toward-preview) lives in `system::launcher_placement` — this
// module stays the only one that SHOWS the launcher; that one owns only
// where it lands.
use crate::system::launcher_placement::{keep_launcher, place_launcher};

/// The main window's narrowest width, on every platform: half of a 1920 px
/// screen at 150 % scaling, so Windows Snap and a split macOS screen can give
/// moss half the display. Below two panes a panel fills the window
/// (`utils::panel_fills_window`).
pub(crate) const MIN_WINDOW_WIDTH: f64 = 640.0;

// Fullscreen-safe hide state machine,
// split out to stay under the `prod_lines_per_file` ratchet — see its own doc.
mod fullscreen_hide;
mod activation;
pub use activation::{last_applied_policy, prepare_to_show, reconcile_activation_policy, ACTIVATION_POLICY_DELAY_MS};
pub use fullscreen_hide::{complete_pending_main_hide, hide_main, main_hide_pending_label};

/// What to do when a folder is opened/switched/re-entered. There is
/// deliberately NO `DestroyAndRebuild` variant — the racy transition is
/// unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountPlan {
    /// Same folder, with a target file, preview already live: just emit a
    /// navigate event into the existing preview. No rebuild, no remount.
    NavigateInPlace,
    /// Main + preview live, different folder (or no target): reuse the live
    /// preview by re-evaluating the build init script + emitting
    /// `build-config-changed`.
    ReuseLivePreview,
    /// Dormant shell (post-close) or no main yet: ensure the shell exists and
    /// mount a fresh `preview` child into it. Never destroys the window.
    MountFreshPreview,
}

/// Decide how to open `folder` given the current main-window liveness, whether
/// it is the same folder already open, and whether a target file was given.
/// Pure — no Tauri runtime, exhaustively testable.
pub fn plan_open(state: MainWindowState, same_folder: bool, has_target: bool) -> MountPlan {
    match state {
        MainWindowState::Interactive if same_folder && has_target => MountPlan::NavigateInPlace,
        MainWindowState::Interactive => MountPlan::ReuseLivePreview,
        // A document window has a panel but no preview, so there is nothing to
        // reuse or navigate — it needs a preview mounted beside the editor. That
        // IS the conversion moment: the user accepted the invitation
        // to make this folder a site. Reaching the same plan as `Dormant` is the
        // right outcome by a DIFFERENT route, which is why the arm is spelled
        // out rather than folded in — the two must be able to diverge, and
        // before `Document` existed a document window took the Dormant path by
        // accident, tearing the editor down to rebuild it as a site window.
        MainWindowState::Document => MountPlan::MountFreshPreview,
        MainWindowState::Dormant | MainWindowState::Absent => MountPlan::MountFreshPreview,
    }
}

impl MountPlan {
    /// Whether opening under this plan must replace the folder's session
    /// (cancel + reconstruct `FolderSession`, re-register the rebuild
    /// worker and sweep, kill stale ffmpeg children, and drain every
    /// *other* folder's watcher) via `open::replace_folder_session`. False
    /// only for `NavigateInPlace`, which reuses all of it untouched —
    /// The promise is "reuse live preview"; this is what
    /// makes `build_with_preview_window` honor it. Exhaustive match, no
    /// wildcard arm, so a new `MountPlan` variant must decide this
    /// explicitly at compile time.
    pub fn replaces_folder_session(self) -> bool {
        match self {
            MountPlan::NavigateInPlace => false,
            MountPlan::ReuseLivePreview => true,
            MountPlan::MountFreshPreview => true,
        }
    }
}

/// What the app-shell webviews (`launcher`, `preview`) should load. Pure
/// decision — `shell_url` is the wired-up version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellLoad {
    /// The normal shell: `WebviewUrl::App(page)` — devUrl (Vite) in dev
    /// builds, tauri://localhost (bundled dist/) in custom-protocol builds.
    AppShell,
    /// Dev build with no reachable Vite: an inline data: page explaining what
    /// to run, instead of a silently blank webview.
    DevServerMissingNotice,
}

/// Decide what a shell webview loads. In a custom-protocol build (release or
/// `npm run qa`) `is_dev` is compile-time false, so the dev-server probe
/// result is irrelevant — the shell always loads the bundled assets.
pub fn plan_shell_load(is_dev: bool, dev_server_reachable: bool) -> ShellLoad {
    if is_dev && !dev_server_reachable {
        ShellLoad::DevServerMissingNotice
    } else {
        ShellLoad::AppShell
    }
}

/// True when the configured devUrl (tauri.conf.json `build.devUrl`, port
/// overridable via `tauri dev --config` — see apps/desktop/scripts/dev.cjs) accepts a TCP
/// connection. The 250ms cap keeps the worst case (dev build, Vite down) a
/// one-off blip at webview creation; a missing or unresolvable devUrl reads
/// as reachable so this can never false-trigger the notice.
fn dev_server_reachable(app: &tauri::AppHandle) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let Some(dev_url) = app.config().build.dev_url.as_ref() else {
        return true;
    };
    let host = dev_url.host_str().unwrap_or("localhost");
    let Some(port) = dev_url.port_or_known_default() else {
        return true;
    };
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return true;
    };
    // localhost usually resolves to both ::1 and 127.0.0.1; a down server
    // refuses instantly, so trying each is cheap. Reachable if ANY connects.
    addrs.into_iter().any(|addr| {
        TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(250)).is_ok()
    })
}

/// The inline notice a dev binary shows instead of a blank shell when Vite is
/// unreachable (a plain `cargo build`
/// binary loads devUrl, and with no Vite the shell had nothing to load and no
/// error surfaced anywhere). Percent-encoded into a data: URL — no server
/// needed, works before any moss infrastructure is up.
pub(crate) fn dev_server_missing_url(dev_url: &str) -> tauri::Url {
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>moss — dev server not running</title>
<style>body{{font-family:-apple-system,system-ui,sans-serif;max-width:34rem;margin:15vh auto;padding:0 2rem;line-height:1.6;color:#333;background:#faf8f5}}
code{{background:#eee8e0;padding:.15em .4em;border-radius:4px;font-size:.95em}}
h1{{font-size:1.3rem}}@media(prefers-color-scheme:dark){{body{{color:#ddd;background:#1e1c1a}}code{{background:#3a3632}}}}</style></head>
<body><h1>Vite dev server is not running</h1>
<p>This is a dev build of moss: the app shell loads from <code>{dev_url}</code>, which is not reachable.</p>
<p>Run <code>npm run dev</code> for HMR development, or <code>npm run qa -- &lt;folder&gt;</code> for a self-contained QA build (bundled assets, no Vite).</p>
</body></html>"#
    );
    let data = format!("data:text/html;charset=utf-8,{}", urlencoding::encode(&html));
    tauri::Url::parse(&data).expect("data: URL from fixed HTML always parses")
}

/// Resolve the URL for an app-shell webview (`page` = "index.html" or
/// "launcher/launcher.html"). Normally `WebviewUrl::App(page)`; a dev build
/// whose devUrl port is dead gets the setup-notice data: page instead of a
/// silent blank webview. The probe runs ONLY in dev builds — `tauri::is_dev()`
/// is a compile-time const (`!cfg!(feature = "custom-protocol")`), so
/// release/QA builds never touch the network here.
fn shell_url(app: &tauri::AppHandle, page: &str) -> tauri::WebviewUrl {
    let reachable = !tauri::is_dev() || dev_server_reachable(app);
    match plan_shell_load(tauri::is_dev(), reachable) {
        ShellLoad::AppShell => tauri::WebviewUrl::App(page.into()),
        ShellLoad::DevServerMissingNotice => {
            let dev_url = app
                .config()
                .build
                .dev_url
                .as_ref()
                .map(|u| u.to_string())
                .unwrap_or_else(|| "http://localhost:1420/".to_string());
            log::warn!(
                "dev shell: Vite dev server unreachable at {dev_url}; \
                 loading setup notice instead of a blank shell (page={page})"
            );
            tauri::WebviewUrl::External(dev_server_missing_url(&dev_url))
        }
    }
}

/// Return the persistent `main` window, building it once if absent. Never
/// destroys. The window's visibility/focus follow MOSS_NO_FOCUS exactly as the
/// the old builder did; `mount_preview` then shows + focuses it. The
/// close/resize handlers are installed exactly once here, so they must NOT
/// capture per-folder state (see `install_handlers`).
pub fn ensure_main_shell(app: &tauri::AppHandle) -> Result<tauri::Window, String> {
    use tauri::Manager;
    if let Some(window) = app.get_window("main") {
        return Ok(window);
    }

    let avoid_focus = std::env::var("MOSS_NO_FOCUS").is_ok();
    let (initial_width, initial_height) = crate::system::utils::initial_window_size(app);

    // Build hidden ALWAYS: the mount_* fns own the first show() AFTER sizing
    // the content child, so the shell never flashes empty/at-wrong-size
    // (eager shell: "create visible:false, show after paint").
    let mut window_builder = tauri::window::WindowBuilder::new(app, "main")
        .title(crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), "menu_app_name"))
        .inner_size(initial_width, initial_height)
        .min_inner_size(MIN_WINDOW_WIDTH, 600.0)
        .center()
        .fullscreen(false) // Start windowed so overlay title bar works correctly
        .resizable(true)
        .focused(!avoid_focus)
        .visible(false);

    // macOS-only: overlay title bar
    #[cfg(target_os = "macos")]
    {
        window_builder = window_builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }

    // Windows: moss draws this caption too. `.moss-titlebar` is the caption row (wired in
    // utils/fullscreen-class.ts; the editor draws it when no page shows). Resizable, so maximize
    // is real and the Snap overlay backs it; shadow(true) restores the frame and Win11 corners.
    #[cfg(target_os = "windows")]
    {
        window_builder = window_builder.decorations(false).shadow(true);
    }

    let window = window_builder
        .build()
        .map_err(|e| format!("Failed to create window: {}", e))?;
    crate::platform::adopt_client_titlebar(&window);
    // Still hidden: the empty frame before the page draws is the waiting
    // screen's colour, from the OS theme this window now reports.
    let _ = window.set_background_color(Some(crate::infra::app_config::shell_background(&window)));
    #[cfg(target_os = "macos")]
    crate::system::utils::chrome::paint_backing(&window);

    // macOS: position traffic lights immediately after window creation.
    // Windows: sync the Snap Layouts overlay HWND — same reconciler, both
    // platforms.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::system::window_chrome::reconcile_chrome(&window);

    // macOS: observe fullscreen WILL-change so the frontend moves chrome at the
    // START of the transition (before the traffic lights reveal/hide). Once —
    // the shell is created once and never destroyed; the observer
    // tokens are leaked for the app lifetime. `FullscreenChanged` (Resized)
    // remains the backstop.
    #[cfg(target_os = "macos")]
    crate::system::utils::observe_fullscreen_transitions(&window);

    install_handlers(app, &window);
    Ok(window)
}

/// "Open App Settings on the next launcher init" — set by `show_launcher_window`
/// before the launcher is surfaced, read+cleared by the launcher's
/// `launcher_take_pending_settings` command on its own init (a race-free pull,
/// prod-safe). Covers the sub-second boot race where the show-app-settings emit
/// arrives before launcher.ts initialized.
static PENDING_LAUNCHER_SETTINGS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Read + clear the pending "open App Settings" flag (the launcher calls this on
/// init via the `launcher_take_pending_settings` command).
pub fn take_pending_launcher_settings() -> bool {
    PENDING_LAUNCHER_SETTINGS.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// Return the persistent `launcher` window, building it once if absent
/// (both top-level windows are create-once, never destroyed; close =
/// hide). Built HIDDEN at setup so its webview is loaded before any Settings
/// open; `show_launcher_window` owns every show. Close handler installed
/// exactly once here — `prevent_close + hide + policy reconcile`, never the
/// shutdown funnel (the launcher hosts no workspace). This is the only
/// launcher close handler; the May-2026 quit-on-close class is locked out.
pub fn ensure_launcher_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window(LAUNCHER_LABEL) {
        return Ok(win);
    }
    // shell_url: devUrl (Vite) in dev, tauri://localhost in prod/QA; a dev
    // binary with no reachable Vite gets the setup-notice page, not a blank.
    let url = shell_url(app, "launcher/launcher.html");
    // Locale must be injected into EVERY app-shell webview (the launcher
    // shipped without it once and stayed English in zh configs) — see
    // app_config::locale_init_script.
    let init_script = crate::infra::app_config::locale_init_script(app);
    // The webview draws the title bar on every platform; each hides its native
    // caption its own way: macOS empties it (Overlay + hidden_title below),
    // Windows drops it (`decorations(false)` below), Linux gives GTK an empty
    // titlebar (`platform::adopt_client_titlebar`). The `.title()` is the
    // app's name for the taskbar and window switcher, the same key as the
    // macOS app menu; `set_app_locale` re-titles it when the language changes.
    let lang = crate::infra::app_config::ensure_language_detected(app);
    #[allow(unused_mut)]
    let mut builder = webview_window_builder(app, LAUNCHER_LABEL, url)
        .initialization_script(&init_script)
        .title(crate::infra::app_strings::app_t(lang, "menu_app_name"))
        .inner_size(LAUNCHER_WIDTH, LAUNCHER_HEIGHT)
        .resizable(false)
        .center()
        .visible(false);
    // Paired with body.own-titlebar above: the frame stays native (traffic
    // lights, drag, shadow) and only the title text is hidden, so the webview's
    // `[icon] moss` is the only one on screen.
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }
    // resizable(false) keeps this one cheap: no maximize, so no Snap overlay.
    #[cfg(target_os = "windows")]
    {
        builder = builder.decorations(false).shadow(true);
    }
    let win = builder
        .build()
        .map_err(|e| format!("Failed to create launcher window: {e}"))?;
    crate::platform::adopt_client_titlebar(&win.as_ref().window());

    // macOS: inset the traffic lights so their vertical center lines up with the
    // launcher's settings-titlebar title / moss-mark icon (~y=22-23) instead of
    // macOS's default ~y=6. ensure_main_shell does the same via reconcile_chrome;
    // the launcher (a WebviewWindow built with the webview already attached) only
    // needs the inset and a quiet titlebar — its corners/opacity stay the macOS
    // default. Same TRAFFIC_LIGHT_X/Y the main window uses, so both windows match.
    #[cfg(target_os = "macos")]
    crate::system::window_chrome::inset_launcher_traffic_lights(&win.as_ref().window());

    // ...and drop the zoom button: it is dead on a non-resizable window, and it
    // visibly jumped during the recents ⇄ settings morph.
    #[cfg(target_os = "macos")]
    crate::system::window_chrome::hide_zoom_button(&win.as_ref().window());

    let app_for_close = app.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(w) = app_for_close.get_webview_window(LAUNCHER_LABEL) {
                let _ = w.hide();
            }
            reconcile_activation_policy(&app_for_close);
        }
    });
    Ok(win)
}

/// Surface the launcher window: show + focus, place
/// it if it was hidden (else keep where it is), reconcile policy, optionally open App Settings.
/// The webview loaded at setup, so the emit normally has a live listener; the
/// PENDING_LAUNCHER_SETTINGS flag covers the sub-second boot race where the
/// open arrives before launcher.ts initialized (read on its init).
pub fn show_launcher_window(app: &tauri::AppHandle, open_settings: bool) -> Result<(), String> {
    let win = ensure_launcher_window(app)?;
    // CF3: store unconditionally — a plain (false) show CLEARS a stale flag, so
    // a later launcher-webview reload can't auto-open App Settings unrequested
    // (restores the old launcher-mount contract from the child-webview era).
    PENDING_LAUNCHER_SETTINGS.store(open_settings, std::sync::atomic::Ordering::Release);
    activation::apply_policy(app, activation::DesiredPolicy::Regular);
    let on_screen = win.is_visible().unwrap_or(false);
    surface(&win.as_ref().window());
    crate::startup::mark_first_show("launcher");
    if on_screen {
        keep_launcher(&win);
    } else {
        place_launcher(app, &win, open_settings);
    }
    reconcile_activation_policy(app);
    if open_settings {
        use tauri::Emitter;
        let _ = app.emit_to(LAUNCHER_LABEL, "show-app-settings", ());
    }
    Ok(())
}

/// After any successful folder-open, the launcher yields to the workspace
/// (main is fronted first, THEN the launcher hides — no gap).
///
/// Belt-and-suspenders against the "launcher stuck on screen with a dead Open
/// button" bug: hide UNCONDITIONALLY (no `is_visible()` gate — `hide()` is
/// idempotent, and a transient `is_visible()` read of `Ok(false)`/`Err(_)` must
/// not skip the hide), then re-read visibility and, if it STILL reads visible,
/// hide once more and `warn!` instead of silently swallowing. This is a
/// best-effort server-side belt; the JS-side watchdog in `launcher.ts`
/// (`OPEN_WATCHDOG_MS`) is the real safety net. We do NOT loop or spawn threads
/// here — one retry only, on the calling thread.
pub fn hide_launcher_after_open(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window(LAUNCHER_LABEL) {
        let _ = win.hide();
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            log::warn!(
                "launcher still visible after hide_after_open; retried once (label={LAUNCHER_LABEL})"
            );
        }
    }
    reconcile_activation_policy(app);
}


/// Label of the `preview` child webview — the main content surface inside the
/// persistent shell. Used for targeted event delivery and webview lookup.
pub const PREVIEW_LABEL: &str = "preview";

/// Refuse an app command that only moss's own shell may issue.
///
/// Every webview moss opens reaches the same Tauri command set — a plugin's
/// action panel and `plugin-runtime` included (`nested_site_guard::wire`
/// documents that, and `plugins::runtime::binary` guards `execute_binary` the
/// same way). So a command whose authority is "moss is the one asking" has to
/// check the CALLER'S LABEL; there is nothing else to check. `preview` is the
/// only webview that renders moss's own chrome, so it is the only one allowed.
///
/// `what` names the refused action, so the message says which door closed.
pub fn require_app_shell(label: &str, what: &str) -> Result<(), String> {
    if label == PREVIEW_LABEL {
        Ok(())
    } else {
        Err(format!("{what} is not accepted from webview '{label}'"))
    }
}

/// One of moss's own shell surfaces: `preview`, `launcher` or the editor
/// `action-panel`. moss creates and navigates these only through its own
/// origin-controlled call sites (`shell_url`, `editor_base_url`), and
/// `action-panel` hosts only `editor.html` (plugin and external pages go to
/// `browser-panel`; see `editor::panel::panel_is_editor_surface`), so the
/// label alone proves the content. Read the label, never `webview.url()`:
/// wry unwraps a nil `WKWebView.URL` mid-navigation and that panic is not
/// caught.
pub(crate) fn is_app_ui_label(label: &str) -> bool {
    matches!(
        label,
        PREVIEW_LABEL | LAUNCHER_LABEL | crate::plugins::commands::ACTION_PANEL_LABEL
    )
}

// ── Webview creation ────────────────────────────────────────────────────
//
// Every webview starts from `webview_builder` or `webview_window_builder`
// (clippy disallows tauri's constructors elsewhere), so all carry the same
// browser arguments: WebView2 refuses a second environment with different
// options on one user data folder.

/// wry's defaults (wry 0.55.1 `src/webview2/mod.rs:294`), then
/// `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` when set. WebView2 ignores that
/// variable once an app passes arguments of its own, and wry always does, so
/// without this msedgedriver's debug port never reaches a webview.
fn webview_browser_args() -> String {
    let mut args = String::from(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --autoplay-policy=no-user-gesture-required",
    );
    if let Ok(extra) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        args.push(' ');
        args.push_str(&extra);
    }
    args
}

#[allow(clippy::disallowed_methods, reason = "the one owner of webview creation")]
pub(crate) fn webview_builder<R: tauri::Runtime>(
    label: impl Into<String>,
    url: tauri::WebviewUrl,
) -> tauri::webview::WebviewBuilder<R> {
    tauri::webview::WebviewBuilder::new(label, url).additional_browser_args(&webview_browser_args())
}

#[allow(clippy::disallowed_methods, reason = "the one owner of webview creation")]
pub(crate) fn webview_window_builder<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    manager: &'a M,
    label: impl Into<String>,
    url: tauri::WebviewUrl,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    tauri::WebviewWindowBuilder::new(manager, label, url).additional_browser_args(&webview_browser_args())
}

// ── Deny-by-default gate for plugin-hosting webviews ────────────────────
//
// A `moss-plugin://` page in `browser-panel` holds the real Tauri invoke key
// (the app defines no command ACL, and Tauri skips its ACL check for
// app-defined commands from a local origin), so a per-command gate leaves
// every ungated command reachable. For any webview that can render content
// moss did not author, everything is refused unless named on
// [`PLUGIN_PANEL_ALLOWED_COMMANDS`].

/// Webview labels that can host `moss-plugin://` HTML or a plugin-chosen
/// remote URL, enumerated from every webview/window creation site in this
/// crate (the callers of `webview_builder` / `webview_window_builder`):
///
/// * `browser-panel` — `plugins::runtime::browser::open_browser_panel`
///   loads any `moss-plugin://` page OR an arbitrary external URL there
///   (matters.town login, a syndication draft room, OAuth).
///
/// `preview` is deliberately excluded even though its content can embed a
/// remote iframe — that gap is a CSP/ACL problem, not
/// a caller-label one.
///
/// [`guard_plugin_hosting_caller`] does not read this list directly — it
/// gates on `!is_app_ui_label(label)`, so any other non-AppUi webview is
/// refused by default too, without anyone having to remember to extend this
/// constant. It exists for documentation and so the test below can assert it
/// names only labels `is_app_ui_label` excludes.
pub const PLUGIN_HOSTING_LABELS: [&str; 1] = [crate::plugins::commands::BROWSER_PANEL_LABEL];

/// Every Tauri command a plugin-hosting webview may legitimately invoke.
///
/// Derived from real usage, not from command definitions: every `.invoke(...)`
/// call reachable from plugin-authored code that actually crosses Tauri's IPC —
/// see below for the ones that look like they should qualify and don't.
///
/// * `packages/moss-api/src/utils/*.ts` — the plugin SDK every
///   bundled and third-party plugin's own page links against. Its
///   `invoke(...)` calls are this list, minus the last entry, minus the
///   exclusions below.
/// * `plugins/terrarium/src/gallery.ts` — a bundled dev/test-only plugin
///   whose browser-panel-hosted `<script>` calls `dev_simulate_panel_task`
///   directly, bypassing moss-api. Harmless to list: that command is
///   compiled out of release builds (`#[cfg(any(debug_assertions,
///   feature = "dev-tools"))]`, `tasks_dev.rs`), so naming it here is a
///   release no-op and a debug-build necessity (terrarium's visual-
///   regression suite drives it from exactly this webview).
///
/// **Deliberately excluded** despite a matching `invoke(...)` call in
/// moss-api: `keystore.ts` (`key_get_or_create`, `key_list`, `key_sign`,
/// `get_plugin_secret`, `reject_plugin_secret`), `binary.ts`
/// (`execute_binary`), `filesystem.ts`'s writes (`write_project_file`,
/// `write_project_file_binary`) and `http.ts`'s `download_asset`. moss-api
/// runs in two different hosts — a build-time `process`/`enhance` hook inside
/// the rquickjs engine, and a live webview panel — and `getTauriCore()`
/// returns a different bridge in each. These nine names are dispatched by
/// `crates/moss-build/src/engine/host_fns.rs`'s `DispatchBridge` (the
/// engine host-function table), never by Tauri's `invoke_handler`; no
/// `#[tauri::command]` by these names exists. Naming them here would gate a
/// door that isn't there.
/// `set_plugin_secret` has BOTH a same-named engine host function AND a real
/// Tauri command (`plugins::commands::secrets::set_plugin_secret`), but that
/// command is the SETTINGS PAGE writing on a plugin's behalf and is
/// `require_app_shell`-gated to `preview` only, so it stays off this list too.
/// `plugin-storage.ts` (`read_plugin_file`, `write_plugin_file`,
/// `plugin_file_exists`) is the same shape: the engine's host functions serve
/// plugins, and the same-named Tauri commands serve moss's settings page,
/// which is app UI and never passes through this gate.
///
/// Exhaustive BY CONSTRUCTION: [`guard_plugin_hosting_caller`] refuses any
/// command not named here, so a command added anywhere in the tree starts
/// refused from a plugin-hosting webview until a plugin surface is
/// actually wired to call it — see
/// `plugin_panel_gate_denies_an_unlisted_command_by_default` below.
pub const PLUGIN_PANEL_ALLOWED_COMMANDS: &[&str] = &[
    // messaging.ts
    "plugin_message",
    "report_plugin_task_lifecycle_command",
    // cookies.ts
    "get_plugin_cookie",
    "set_plugin_cookie",
    "clear_plugin_cookies",
    // http.ts
    "fetch_url",
    "http_post",
    "http_post_multipart",
    "http_get",
    "html_to_markdown",
    // filesystem.ts
    "read_project_file",
    "list_project_files",
    "list_project_tree",
    "read_site_file",
    "list_site_files_with_sizes",
    // browser.ts
    "open_action_panel",
    "close_action_panel",
    "return_to_editor",
    "open_system_browser",
    "set_action_panel_html",
    // env.ts
    "get_plugin_env_var",
    // plugins/terrarium/src/gallery.ts — see the doc comment above.
    "dev_simulate_panel_task",
];

/// Refuse an app command invoked from a plugin-hosting webview unless it is
/// on [`PLUGIN_PANEL_ALLOWED_COMMANDS`]. Called once, centrally, from the
/// `invoke_handler` composition in `lib.rs`, before a command's own body
/// runs, so a command added anywhere in the tree needs no gate of its own
/// to stay refused here. A no-op for app UI (`is_app_ui_label`).
pub fn guard_plugin_hosting_caller(label: &str, command: &str) -> Result<(), String> {
    if is_app_ui_label(label) {
        return Ok(());
    }
    if PLUGIN_PANEL_ALLOWED_COMMANDS.contains(&command) {
        return Ok(());
    }
    // Observable: names the exact command and webview refused, at the same
    // `target: "plugin"` the rest of the plugin-runtime log lines use.
    log::warn!(
        target: "plugin",
        "[plugin-panel-gate] refused '{command}' from webview '{label}' — not on PLUGIN_PANEL_ALLOWED_COMMANDS"
    );
    Err(format!("'{command}' is not accepted from webview '{label}'"))
}

/// Mount a fresh `preview` child webview into `window`, replacing any stale
/// one. Closing the old child frees its label synchronously, so the
/// subsequent `add_child("preview", ...)` cannot collide. The page has no
/// folder until `preview_page::open_folder` gives it one. Applies macOS
/// chrome + initial layout, then shows + focuses the window.
pub fn mount_preview(
    app: &tauri::AppHandle,
    window: &tauri::Window,
) -> Result<tauri::Webview, String> {
    use tauri::Manager; // get_webview lives on the Manager trait

    if let Some(stale) = app.get_webview("preview") { let _ = crate::platform::close_webview(&stale); }

    let (logical_width, logical_height) = crate::platform::content_logical_size(&window)?;

    crate::system::utils::preview_page::reset();
    let lang = crate::infra::app_config::ensure_language_detected(app);
    let init_script = crate::system::window::generate_shell_init_script(
        lang.as_locale_str(),
        &app.package_info().version.to_string(),
    );
    add_preview_child(window, &init_script, logical_width, logical_height)
}

/// Build + add the `preview` child webview at the given logical size, re-apply
/// macOS chrome, show + focus the shell, and force the initial layout. The
/// core of `mount_preview` (size derived from the live window). The caller
/// owns closing any stale children and resizing the shell BEFORE calling this
/// — this helper only adds the preview child.
fn add_preview_child(
    window: &tauri::Window,
    init_script: &str,
    logical_width: f64,
    logical_height: f64,
) -> Result<tauri::Webview, String> {
    use tauri::Manager;
    // shell_url: devUrl (Vite) in dev, tauri://localhost in prod/QA; a dev
    // binary with no reachable Vite gets the setup-notice page, not a blank.
    let webview_url = {
        use tauri::Manager;
        shell_url(window.app_handle(), "index.html")
    };
    // Before the page draws, the webview shows the window's own colour
    // (`shell_background`, set in `ensure_main_shell`). WebView2 honours only
    // a fully transparent background; elsewhere the colour is given directly.
    #[cfg(target_os = "windows")]
    let before_paint = tauri::window::Color(0, 0, 0, 0);
    #[cfg(not(target_os = "windows"))]
    let before_paint = crate::infra::app_config::shell_background(window);
    let preview_builder = webview_builder("preview", webview_url)
        .background_color(before_paint)
        .initialization_script(init_script)
        .on_page_load(crate::system::utils::preview_page_load_layout)
        .on_navigation(|url| {
            crate::preview::watchdog::note_navigation(url.as_str());
            true
        });

    let preview_webview = window
        .add_child(
            preview_builder,
            tauri::LogicalPosition::new(0.0, 0.0),
            tauri::LogicalSize::new(logical_width, logical_height),
        )
        .map_err(|e| format!("Failed to add preview webview: {}", e))?;
    crate::platform::place_new_child_webview(&preview_webview, crate::system::utils::logical_rect(0.0, 0.0, logical_width, logical_height));

    // macOS: adding a child WKWebView can reset titleVisibility and traffic
    // light positions. Re-apply both, plus rounded window corners. Windows:
    // adding a child re-raises to HWND_TOP (wry) and can bury the overlay —
    // resync its z-order.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::system::window_chrome::reconcile_chrome(window);

    // show()+set_focus() unconditionally — does NOT gate on MOSS_NO_FOCUS. Under MCP the window was built hidden (above) but
    // still shown here, exactly as before.
    activation::apply_policy(window.app_handle(), activation::DesiredPolicy::Regular);
    let _ = window.show();
    crate::startup::mark_first_show("main");
    let _ = window.set_focus();

    // Force correct initial layout (Tauri multi-webview positioning bug — the
    // webview may not respect its initial position until after show()).
    let _ = crate::platform::set_child_webview_bounds(&preview_webview, crate::system::utils::logical_rect(0.0, 0.0, logical_width, logical_height));

    // The preview spans the window's content bounds, and only the window
    // changes them: auto_resize tracks it natively, and the full-bounds set in
    // `place_children` is the idempotent backstop.
    let _ = preview_webview.set_auto_resize(true);

    Ok(preview_webview)
}

// The hide state machine lives in `fullscreen_hide.rs`; `bring_to_front`
// stays here — it owns a live `Window`, beside show/create/destroy.

/// Bring a window up from wherever it is: hidden, behind, or minimized,
/// which `show` alone leaves as it is on Windows.
fn surface(win: &tauri::Window) {
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

/// Reshow + focus the persistent shell — the SINGLE sanctioned site for
/// `main.show()` of an already-mounted shell. Asserts a
/// content child is present (`Interactive` or `Document`); a content-less
/// `Dormant` shell must be surfaced via `mount_preview` instead. Also cancels
/// a pending `hide_main` deferral and heals a window found
/// hidden-while-fullscreen — see `fullscreen_hide::prepare_bring_to_front`.
pub fn bring_to_front(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_window("main") {
        // The assert is about CONTENT, not about the preview specifically: a
        // document window is a legitimate steady state whose only
        // child is the action panel, and showing it is exactly right.
        // Asserting on `preview` alone would fire on every tray "Show Window"
        // over an open loose file.
        debug_assert!(
            crate::system::main_window::main_window_state(app).has_content(),
            "bring_to_front on a content-less shell — mount_preview first"
        );
        activation::apply_policy(app, activation::DesiredPolicy::Regular);
        let plan = fullscreen_hide::prepare_bring_to_front(&window);
        surface(&window);
        crate::startup::mark_first_show("main");
        log::info!(
            "[window] main window shown (is_fullscreen={})",
            window.is_fullscreen().unwrap_or(false)
        );
        if plan.recovering_from_hidden_fullscreen {
            let _ = window.set_fullscreen(false);
        }
        reconcile_activation_policy(app);
        if plan.reconcile_chrome {
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            crate::system::window_chrome::reconcile_chrome(&window);
        }
    }
}

/// Install the window close and content-resize handlers exactly once, at shell creation.
/// The close handler reads the *active* folder from `AppState` rather than
/// capturing a folder path — the shell outlives any single folder, so a
/// captured path would go stale on folder switch (and tear down the wrong
/// folder's resources).
fn install_handlers(app: &tauri::AppHandle, window: &tauri::Window) {
    let relayout = app.clone();
    crate::platform::on_content_resized(window, move || place_children(&relayout));
    let app_clone = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            // Keep the window alive (tray-only-after-close) either way.
            api.prevent_close();
            // A page in the panel sits under the window's close button and reads
            // as its own, so a close shuts that page first, as a browser's closes a tab.
            if crate::plugins::runtime::browser::close_browser_panel(&app_clone, None) {
                log::info!("[window] close requested (main): closed the page in the panel");
                return;
            }
            log::info!("[window] close requested (main)");
            crate::system::shutdown::begin_shutdown(&app_clone, crate::system::shutdown::ShutdownOutcome::WorkspaceClose);
        }
    });
}

/// Place the main window's children for its content size; the platform calls
/// it each time that size changes.
pub(crate) fn place_children(app: &tauri::AppHandle) {
    use crate::system::utils::{DividerState, DEFAULT_ACTION_PANEL_WIDTH};
    use tauri::Manager;

    let Some(main) = app.get_window("main") else { return };
    let Ok((logical_width, logical_height)) = crate::platform::content_logical_size(&main) else { return };

    // One view occupies the left slot. A browser panel keeps MIN_PANEL_WIDTH of
    // preview; the editor is clamped the same way and tells the shell only when
    // visible (a hidden warm panel keeps its bounds, never the inset).
    let divider = app.try_state::<DividerState>();
    let (view, is_browser) = if let Some(view) = app.get_webview("browser-panel") {
        (view, true)
    } else if let Some(view) = app.get_webview("action-panel") {
        (view, false)
    } else {
        return crate::system::preview_tiling::apply_preview_placement(app);
    };
    // One lock: a coherent triple.
    let (width, full_width, visible) = divider
        .as_ref()
        .map(|s| s.snapshot())
        .map(|s| (s.position, s.is_full_width, s.panel_visible))
        .unwrap_or((DEFAULT_ACTION_PANEL_WIDTH, false, false));
    let visible = visible || is_browser;
    match crate::system::utils::plan_panel_resize(visible, full_width, width, logical_width) {
        crate::system::utils::PanelResizeAction::FullWindow => {}
        crate::system::utils::PanelResizeAction::Split { clamped, emit } => {
            if clamped < width {
                // A shrink that forces a smaller panel is the new chosen split.
                if let Some(state) = &divider {
                    state.set_position(clamped);
                }
            }
            let (x, y, w, h) = crate::system::utils::panel_slot_geometry(is_browser, clamped, logical_height);
            let _ = crate::platform::set_child_webview_bounds(&view, crate::system::utils::logical_rect(x, y, w, h));
            if emit {
                crate::events::emit_moss_event(
                    app,
                    crate::events::MossEvent::DividerPositionChanged { position: clamped },
                );
            }
        }
    }

    // Last, so it reads the post-clamp DividerState.
    crate::system::preview_tiling::apply_preview_placement(app);
}

/// Window/webview lifecycle ops, modelling exactly the two Tauri label-free
/// semantics this module relies on (verified against https://github.com/tauri-apps/tauri/pull/8280,
/// Tauri 2.x): `DestroyMainAsync` frees the `main` label only on the async
/// `Destroyed` round-trip; `CloseChildSync` frees a child-webview label
/// synchronously. There is deliberately no `BuildMain` op for any post-launch
/// transition — `main` is built once and never rebuilt (the unrepresentable
/// racy transition).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    BuildMainOnce,                // first launch only
    CloseChildSync(&'static str), // Webview::close — label frees synchronously
    AddChild(&'static str),       // Window::add_child — needs label free NOW
    NavigateExisting(&'static str),
    ReuseScript,
}

/// The op-list a given MountPlan performs against the persistent shell, expressed
/// as a label-focused sequence for the lifecycle simulator. `plan_open` is the
/// shared production source; `ops_for` mirrors `mount_preview`'s label semantics
/// for the test registry. Production executes `mount_preview` directly; the
/// test runs `ops_for` through the in-memory registry to assert no label
/// collision. `window_invariant_test` is the source-level backstop if these
/// two drift (it catches any `.destroy()` in source).
///
/// `MountFreshPreview` does NOT emit `BuildMainOnce`. The `main` shell is
/// ensured once (`ensure_main_shell`) and is already persistent by the
/// time any plan runs; `mount_preview` closes the stale `preview` child
/// (sync-free), then adds the new `preview`. Shell construction is
/// simulator test-setup, not a per-plan op.
pub fn ops_for(plan: MountPlan) -> Vec<Op> {
    match plan {
        MountPlan::NavigateInPlace => vec![Op::NavigateExisting("preview")],
        MountPlan::ReuseLivePreview => vec![Op::ReuseScript],
        // mount_preview: close the stale preview (sync free, race-free),
        // THEN add the new preview child.
        MountPlan::MountFreshPreview => {
            vec![Op::CloseChildSync("preview"), Op::AddChild("preview")]
        }
    }
}

/// One top-level function's source by its signature, up to the next closing
/// brace at column 0: enough for the structural tests over handlers that no
/// unit test can drive (there is no mock-app harness here).
#[cfg(test)]
fn function_source<'a>(src: &'a str, signature: &str) -> &'a str {
    let start = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &src[start..];
    let end = rest.find("\n}").unwrap_or_else(|| panic!("no top-level closing brace after {signature}"));
    &rest[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sign-in page in the panel sits under the window's close button, so a
    /// close shuts that page and returns before the folder's teardown.
    #[test]
    fn a_close_with_a_page_in_the_panel_closes_only_the_page() {
        let handler = function_source(include_str!("window_controller.rs"), "fn install_handlers(");
        let page = handler.find("close_browser_panel(&app_clone, None)").expect("the close handler must close the page in the panel");
        let teardown = handler.find("ShutdownOutcome::WorkspaceClose").expect("the close handler must still close the workspace");
        assert!(page < teardown && handler[page..teardown].contains("return;"), "a close with a page open must close only the page");
    }

    // The fullscreen-safe-hide pure-function tests (`plan_hide_main`,
    // `plan_bring_to_front`) moved to `fullscreen_hide.rs`'s own `mod tests`
    // with the code they test.

    #[test]
    fn the_window_floor_fits_a_snap_half_of_common_laptop_screens() {
        // Logical half-widths: 1366 px at 100 %, 1920 px at 125 % and at 150 %.
        for half in [683.0, 768.0, 640.0] {
            assert!(MIN_WINDOW_WIDTH <= half, "a {half} px half is narrower than the {MIN_WINDOW_WIDTH} px floor");
        }
    }

    #[test]
    fn interactive_same_folder_with_target_navigates_in_place() {
        assert_eq!(
            plan_open(MainWindowState::Interactive, true, true),
            MountPlan::NavigateInPlace
        );
    }

    /// `NavigateInPlace` is the one plan that must NOT tear down and replace
    /// the folder's session — it is what makes `build_with_preview_window`
    /// honor the "reuse live preview" promise. Ablate by hardcoding
    /// `replaces_folder_session` to always return `true`/`false` — this goes
    /// red either way.
    #[test]
    fn navigate_in_place_is_the_only_plan_that_keeps_its_folder_session() {
        assert!(!MountPlan::NavigateInPlace.replaces_folder_session());
        assert!(MountPlan::ReuseLivePreview.replaces_folder_session());
        assert!(MountPlan::MountFreshPreview.replaces_folder_session());
    }

    #[test]
    fn interactive_same_folder_without_target_reuses_live_preview() {
        // No target file → fall through to a normal reuse (re-eval config),
        // not an in-place navigate.
        assert_eq!(
            plan_open(MainWindowState::Interactive, true, false),
            MountPlan::ReuseLivePreview
        );
    }

    #[test]
    fn interactive_different_folder_reuses_live_preview() {
        assert_eq!(
            plan_open(MainWindowState::Interactive, false, false),
            MountPlan::ReuseLivePreview
        );
        // Even with a target file: a folder SWITCH must re-eval config, never
        // navigate-in-place against the previous folder's preview.
        assert_eq!(
            plan_open(MainWindowState::Interactive, false, true),
            MountPlan::ReuseLivePreview
        );
    }

    #[test]
    fn document_window_mounts_a_preview_beside_the_editor() {
        // The conversion moment: a loose file is open, the user accepts
        // the "preview this folder as a website" invitation. There is no preview
        // to reuse or navigate, so a fresh one is mounted — and crucially the
        // editor panel is NOT torn down on the way, which is what happened while
        // a document window still classified as Dormant.
        for same in [true, false] {
            for target in [true, false] {
                assert_eq!(
                    plan_open(MainWindowState::Document, same, target),
                    MountPlan::MountFreshPreview
                );
            }
        }
    }

    #[test]
    fn dormant_always_mounts_fresh_preview() {
        // The post-close shell: the racy old path destroyed + rebuilt. Now we
        // mount a fresh preview into the held window. Never depends on
        // same_folder / has_target.
        for same in [true, false] {
            for target in [true, false] {
                assert_eq!(
                    plan_open(MainWindowState::Dormant, same, target),
                    MountPlan::MountFreshPreview
                );
            }
        }
    }

    #[test]
    fn absent_main_mounts_fresh_preview() {
        for same in [true, false] {
            for target in [true, false] {
                assert_eq!(
                    plan_open(MainWindowState::Absent, same, target),
                    MountPlan::MountFreshPreview
                );
            }
        }
    }

    #[test]
    fn plan_shell_load_exhaustive_table() {
        use ShellLoad::*;
        // The notice fires ONLY for a dev build with a dead dev server. A
        // custom-protocol build (is_dev=false) NEVER shows it — the probe
        // result is irrelevant there (and never taken in production, but the
        // planner must still be total).
        let cases = [
            (true, true, AppShell),
            (true, false, DevServerMissingNotice),
            (false, true, AppShell),
            (false, false, AppShell),
        ];
        for (is_dev, reachable, want) in cases {
            assert_eq!(
                plan_shell_load(is_dev, reachable),
                want,
                "is_dev={is_dev} reachable={reachable}"
            );
        }
    }

    #[test]
    fn dev_server_missing_notice_is_a_valid_data_url_with_instructions() {
        let url = dev_server_missing_url("http://localhost:1420/");
        assert_eq!(url.scheme(), "data");
        let decoded = urlencoding::decode(url.as_str()).expect("percent-decodes");
        // The whole point of the page: tell the user the two ways out.
        assert!(decoded.contains("npm run dev"), "missing dev hint: {decoded}");
        assert!(decoded.contains("npm run qa"), "missing qa hint: {decoded}");
        assert!(
            decoded.contains("http://localhost:1420/"),
            "missing the configured devUrl: {decoded}"
        );
    }

    // ── guard_plugin_hosting_caller (the default-deny gate) ─────────────

    #[test]
    fn plugin_hosting_labels_are_exactly_the_non_app_ui_webviews() {
        // Sanity: the documentation constant and the gate's actual
        // predicate (`!is_app_ui_label`) must agree, or the doc comment on
        // PLUGIN_HOSTING_LABELS lies about what the gate does.
        for label in PLUGIN_HOSTING_LABELS {
            assert!(!is_app_ui_label(label), "label={label}");
        }
        for label in [PREVIEW_LABEL, LAUNCHER_LABEL, crate::plugins::commands::ACTION_PANEL_LABEL] {
            assert!(!PLUGIN_HOSTING_LABELS.contains(&label), "label={label}");
        }
    }

    #[test]
    fn plugin_panel_gate_refuses_get_hosting_environment_and_names_the_door_and_command() {
        // A command a plugin page can reach: `get_hosting_environment` is ungated at the per-command
        // level (it takes no `webview` param at all) and is not on
        // PLUGIN_PANEL_ALLOWED_COMMANDS.
        for label in PLUGIN_HOSTING_LABELS {
            let err = guard_plugin_hosting_caller(label, "get_hosting_environment")
                .expect_err("a plugin-hosting webview must never reach an unlisted command");
            assert!(err.contains(label), "{err}");
            assert!(err.contains("get_hosting_environment"), "{err}");
        }
    }

    #[test]
    fn plugin_panel_gate_denies_an_unlisted_command_by_default() {
        // Exhaustive-by-construction: a command that does not exist yet
        // (never added to the allowlist) is refused, not allowed by
        // default — proving the gate is deny-by-default rather than an
        // allowlist of refusals in disguise.
        for label in PLUGIN_HOSTING_LABELS {
            guard_plugin_hosting_caller(label, "some_future_command_nobody_added_yet")
                .expect_err("an unlisted command must be refused, never allowed by default");
        }
    }

    #[test]
    fn plugin_panel_gate_allows_every_command_on_the_allowlist() {
        for label in PLUGIN_HOSTING_LABELS {
            for command in PLUGIN_PANEL_ALLOWED_COMMANDS {
                assert!(
                    guard_plugin_hosting_caller(label, command).is_ok(),
                    "label={label} command={command}"
                );
            }
        }
    }

    #[test]
    fn plugin_panel_gate_is_a_noop_for_app_ui_callers() {
        // preview/launcher/action-panel may call anything — including a
        // command nowhere near the plugin allowlist — exactly as before
        // this change.
        for label in [PREVIEW_LABEL, LAUNCHER_LABEL, crate::plugins::commands::ACTION_PANEL_LABEL] {
            assert!(
                guard_plugin_hosting_caller(label, "get_hosting_environment").is_ok(),
                "label={label}"
            );
            assert!(
                guard_plugin_hosting_caller(label, "delete_entries").is_ok(),
                "label={label}"
            );
        }
    }
}
