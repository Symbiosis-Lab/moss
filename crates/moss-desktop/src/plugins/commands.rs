//! Tauri commands for plugin discovery and management
//!
//! This module defines shared types used across plugin commands and re-exports
//! all command functions from the focused sub-modules:
//!
//! - [`plugin_install`] — Install, uninstall, process/enhance hook commands
//! - [`plugin_config`] — Configuration, data I/O, project file, generator commands
//! - [`plugin_runtime`] — Action panel, browser, HTTP, binary, messaging commands

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;


use crate::plugins::install::registry_client::enforce::Refusal;
use moss_build::plugins::types::PluginManifest;

// ============================================================================
// Shared Types — used by multiple sub-modules and external consumers
// ============================================================================

// The file-tree entry type and home-file annotation moved to `project_files`
// (moss-build, so the moss CLI can run it headless); re-exported so
// `commands::…` spellings keep resolving.
pub use super::project_files::{
    annotate_home_files, annotate_home_files_marked, ProjectFileEntry,
};


// Settings-side writes to the plugin credential store. See commands/secrets.rs.
pub mod publish_setup;
pub mod secrets;
pub mod site_secret;
pub mod site_settings;
pub use moss_build::plugins::hook_state::{CompletionResult, PersonWaitGuard, PluginHookState};
pub mod credential_prompt;


// ============================================================================
// Plugin Message Types
// ============================================================================

/// Plugin information for frontend consumption
#[derive(Debug, Clone, Serialize, Type)]
pub struct PluginInfo {
    /// Plugin name
    pub name: String,

    /// Plugin version (semver)
    pub version: String,

    /// Human-readable description
    pub description: Option<String>,

    /// Absolute path to icon file (if found)
    pub icon_path: Option<String>,

    /// Domain for syndication URL matching (e.g., "matters.town")
    pub domain: Option<String>,

    /// The user must connect an account before this plugin works, so its
    /// settings section renders a connection row. Resolved from the FOLDED
    /// manifest — the frontend must not re-derive it by reading
    /// manifest.json, which would miss `contributes.channel`.
    pub login_capable: bool,

    /// Why the loader refused this installed version, if it did — withdrawn
    /// by the registry, or built for a newer moss. A channel in this state is
    /// listed and DISABLED rather than dropped: leaving it out made the
    /// user's publish button vanish mid-session with the explanation living in
    /// a settings tab they had no reason to open. The kind rides along
    /// because the remedy differs — update moss, or remove the plugin.
    #[serde(default)]
    pub refusal: Option<Refusal>,

    /// The name to show when moss has no `channels.name.<id>` string. See
    /// [`crate::plugins::registry::published_name`], which is the one place
    /// that decides it — the catalog row asks it too.
    #[serde(default)]
    pub display_name: Option<String>,
}

impl PluginInfo {
    /// The row both listing paths build — the plugins `discover_plugins`
    /// loaded, and the ones `refused` found the loader would not run.
    ///
    /// Everything but the refusal comes from the manifest and the folder, so
    /// the two paths cannot describe the same plugin differently. They did:
    /// the refused path hardcoded `icon.svg`, which is neither the only
    /// convention nor necessarily a file that exists, so a plugin shipping
    /// `icon.png` or a manifest `icon` got a path to nothing.
    pub fn from_manifest(manifest: &PluginManifest, dir: &std::path::Path) -> Self {
        Self {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            description: manifest.description.clone(),
            icon_path: moss_build::plugins::types::icon_path_in(dir, manifest.icon.as_deref())
                .and_then(|p| p.to_str().map(String::from)),
            domain: manifest.domain.clone(),
            login_capable: manifest.has_capability(&moss_build::plugins::Capability::Login),
            refusal: None,
            display_name: crate::plugins::registry::installed_display_name(manifest, dir),
        }
    }
}


/// Plugin state information
#[derive(Debug, Clone, Serialize, Type)]
pub struct PluginState {
    /// Plugin configuration as JSON string
    pub config: String,
}

/// Everything the settings page for one installed plugin renders from.
///
/// Every installed plugin has one, whatever it does — capability decides what a
/// plugin RUNS, never whether the user can reach its settings. Capabilities
/// still drive rendering elsewhere (syndicators get control-panel icons);
/// never hardcode plugin names.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct PluginConfigInfo {
    /// Unique plugin identifier (e.g., "comment")
    pub plugin_id: String,

    /// Display name (e.g., "Comment")
    pub plugin_name: String,

    /// Every field the manifest declares, in draw order — the folded
    /// `settings[]` of the setup contract, whatever surface the manifest
    /// wrote them on. Labels are always filled (the fold title-cases a
    /// missing one), so the page never invents a name.
    pub settings: Vec<moss_build::plugins::contributions::Field>,

    /// The settings moss's sign-in row asks for (`at_sign_in`), left out of
    /// `settings` so the page never draws them again.
    #[serde(default)]
    pub sign_in_asks: Vec<moss_build::plugins::contributions::Field>,

    /// Current config values for this plugin
    pub config_values: HashMap<String, serde_json::Value>,

    /// The visible `secret` fields of `settings`, as prompts — the same list
    /// the publish gate reads, filtered by this vault's resolved settings.
    ///
    /// Without these the settings page had no place a stored-but-wrong token
    /// could be corrected: the gate asks only for what is MISSING, so a token
    /// typed wrong once was stored and never asked for again.
    ///
    /// Each prompt carries `stored`, answered by the same scan that listed
    /// it, so the page paints each field in its right state without a
    /// round trip per credential.
    pub declared_credentials: Vec<moss_build::deploy::publish_setup::CredentialPrompt>,

    /// Whether this plugin declares the `login` capability and can be
    /// connected via `connect_account`.  When `true`, the plugin's settings
    /// section renders a connection-status row ("Connected as @x" / "Connect"
    /// button) in addition to the schema config fields.
    pub login_capable: bool,

    /// The executables this plugin may run, by basename, from the `requires`
    /// of the manifest installed in this folder.
    ///
    /// `requires` is the only declared field the host enforces — the
    /// `execute_binary` gate is fail-closed on it — and it is deliberately NOT
    /// part of the trust question, which stays one answerable question about
    /// the code as a whole (and the folder question's `trust.body`).
    /// This page is where a user who wants the detail is told it.
    ///
    /// Read from the installed manifest, the same bytes discovery snapshots
    /// into the `GrantRegistry` the gate consults. The two can differ only if
    /// the file is edited between discovery and this read; the grant that runs
    /// is the snapshot's, never this one.
    pub runs_binaries: Vec<String>,

    /// The manifest carries the deprecated blanket `execute_binary` token, so
    /// the gate admits every executable rather than the named list.
    pub runs_any_binary: bool,

    /// Settings drawn from and written into the plugin's own table of the
    /// site's config, with the actions beside them.
    pub site_settings: Option<moss_build::plugins::contributions::site_settings::SiteSettingsContribution>,

    /// How the person signs in to the plugin's one account.
    pub account: Option<moss_build::plugins::contributions::provider::SignIn>,

    /// The `provider` entries the plugin declares; its host and channels are
    /// read from `deploy_target` and `channel` in `contributions`.
    pub provider: Vec<moss_build::plugins::contributions::provider::ProviderEntry>,

    /// What the manifest contributes (`channel`, `deploy_target`, `stack`, …),
    /// which decides the part of settings that draws this plugin.
    pub contributions: Vec<String>,

    /// The manifest's own words by locale, keyed by the English text.
    pub translations: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

// ============================================================================
// Browser Closed Event Types
// ============================================================================

/// Payload for the `browser-closed` event emitted when the action panel closes.
///
/// This event is emitted to the frontend so the SDK can detect window closure
/// and perform any necessary cleanup.
#[derive(Clone, Serialize)]
pub struct BrowserClosedPayload {
    /// The reason why the browser was closed
    pub reason: BrowserCloseReason,
}

/// Reason for action panel closure.
///
/// Used to distinguish between different closure scenarios so the SDK
/// can respond appropriately.
#[derive(Clone, Serialize)]
#[serde(tag = "type")]
pub enum BrowserCloseReason {
    /// User closed the browser (directly or by closing the main window)
    #[serde(rename = "user")]
    User,
    /// Browser was closed programmatically (e.g., by the plugin)
    #[serde(rename = "programmatic")]
    Programmatic,
}

// The HTTP/download/binary wire types moved to `runtime::portable` (moss-build, so the moss CLI can run it headless);
// re-exported so `commands::…`
// spellings and the specta export registry keep resolving.
pub use super::runtime::portable::{
    BinaryExecutionResult, DownloadAssetResult, FetchResult, MultipartFilePart,
    MultipartTextField,
};

/// Input for setting a cookie on a plugin's domain
#[derive(Debug, Clone, Deserialize, Type)]
pub struct CookieInput {
    /// Cookie name
    pub name: String,
    /// Cookie value
    pub value: String,
    /// Accepted but ignored — manifest domain is always enforced for security
    #[allow(dead_code)]
    pub domain: Option<String>,
    /// Optional path (defaults to "/")
    pub path: Option<String>,
}

// ============================================================================
// Action Panel Constants
// ============================================================================

/// Label for the action panel webview
pub const ACTION_PANEL_LABEL: &str = "action-panel";

/// Label for the ephemeral browser-panel webview.
/// Hosts everything plugins open that is NOT editor/editor.html — external
/// URLs (Matters drafts, OAuth/login) and moss-plugin:// HTML pages. The
/// persistent ACTION_PANEL_LABEL webview is editor-only. e2e windowId
/// "action-panel" keeps meaning the editor; "browser-panel" is this one.
pub const BROWSER_PANEL_LABEL: &str = "browser-panel";

/// Initialization script for the browser-panel: a reload key (Cmd/Ctrl+R, F5)
/// never reloads the plugin page, which WebView2 would otherwise do (its
/// browser keys are on and Tauri has no switch), dropping what the author
/// typed there. Windows only (`runtime/browser.rs` `panel_scripts`). The same
/// keys as `apps/desktop/app/platform/reload-keys.ts`, which this page cannot import.
pub const RELOAD_KEYS_SCRIPT: &str = r#"
document.addEventListener('keydown', function (e) {
    var r = e.key === 'r' || e.key === 'R';
    if (e.key === 'F5' || ((e.metaKey || e.ctrlKey) && !e.altKey && r)) e.preventDefault();
}, true);
"#;

/// Injected into the browser-panel on every page load. Reports the page URL to
/// the host whenever it changes — covering Matters' Next.js client-side routing
/// (history.pushState/replaceState + popstate) that native on_navigation misses.
/// The matters plugin consumes `browser-url-changed` directly as a latency
/// optimisation: it triggers an immediate `fetchDraft` verify rather than waiting
/// for the next API-poll cycle (≤5 s). The poll remains the source of truth;
/// if this event never arrives, the poll still confirms within 5 s.
///
/// The setInterval backstop is guarded to `matters.town` pages only
/// and runs at 3000 ms — the pushState/popstate hooks cover all primary routing.
pub const URL_OBSERVER_SCRIPT: &str = r#"
(function () {
  if (window.__moss_url_observer__) return;
  window.__moss_url_observer__ = true;
  var last = "";
  function report() {
    var href = window.location.href;
    if (href === last) return;
    last = href;
    try {
      if (window.__TAURI__ && window.__TAURI__.event) {
        window.__TAURI__.event.emit("browser-url-changed", { url: href });
      }
    } catch (e) {}
  }
  var wrap = function (name) {
    var orig = history[name];
    history[name] = function () { var r = orig.apply(this, arguments); report(); return r; };
  };
  wrap("pushState");
  wrap("replaceState");
  window.addEventListener("popstate", report);
  // Backstop for any SPA frame that bypasses history API — only on matters.town
  // pages where the trigger is meaningful (3000 ms, matters.town guard).
  if (location.href.indexOf("matters.town") !== -1 || location.href.indexOf("matters.icu") !== -1) {
    setInterval(report, 3000);
  }
  report();
})();
"#;

/// Blank-DOM detection init-script for the login browser-panel.
///
/// Injected into the login `browser-panel` only (guarded by `is_login` in
/// `browser.rs`).  After DOM is ready, waits 3 s for SPA hydration, then
/// counts `document.body.children`.  An empty body (0 children) fires the
/// `login-browser-dom-empty` Tauri event, which the shell forwards to
/// `probe_login_reachability`.
///
/// **Conservative** — matters.town/matters.icu is a client-hydrated Next.js
/// SPA whose `<body>` is near-empty until the JS bundle downloads and hydrates.
/// A single fixed-delay snapshot races hydration on a slow network and fires a
/// false "blank". Instead we POLL for a non-empty body and bail the instant it
/// fills, only concluding "blank" if the body is STILL empty at a longer
/// deadline. A genuinely blank page (stalled/blocked load that delivered an
/// empty document) stays empty past the deadline and still fires — the
/// real-failure signal is preserved.
///
/// Mirror of URL_OBSERVER_SCRIPT: fire-and-forget
/// `emit`, no `eval_with_callback` (not available in tauri 2.10.x).
pub const BLANK_DOM_CHECK_SCRIPT: &str = r#"
(function() {
  if (window.__moss_blank_check__) return;
  window.__moss_blank_check__ = true;

  function emit(name, payload) {
    try {
      if (window.__TAURI__ && window.__TAURI__.event) {
        window.__TAURI__.event.emit(name, payload);
      }
    } catch (e) { /* ignore — cross-origin eval; Tauri IPC is always available */ }
  }

  // matters.town/matters.icu is a client-hydrated Next.js SPA: the <body> is
  // near-empty until the JS bundle downloads and hydrates. A single fixed-delay
  // snapshot races hydration on a slow network and fires a false "blank".
  // Instead, POLL for a non-empty body and bail the instant it fills; only
  // conclude "blank" if the body is STILL empty at a longer deadline.
  var BLANK_POLL_INTERVAL_MS = 250;
  var BLANK_POLL_DEADLINE_MS = 12000;

  function isBodyNonEmpty() {
    return !!(document.body && document.body.children.length > 0);
  }

  function startBlankPoll() {
    if (isBodyNonEmpty()) return; // hydrated already — nothing to do
    var deadline = Date.now() + BLANK_POLL_DEADLINE_MS;
    var timer = setInterval(function () {
      if (isBodyNonEmpty()) {
        clearInterval(timer); // page filled in — not blank
      } else if (Date.now() >= deadline) {
        clearInterval(timer);
        emit('login-browser-dom-empty', { count: 0 });
      }
    }, BLANK_POLL_INTERVAL_MS);
  }

  // A document reached DOM-ready ⇒ the navigation delivered a page (transport
  // OK). Tell the shell so it cancels its no-load navigation watchdog. (The
  // primary GFW failure RSTs the connection so no document is ever created and
  // THIS SCRIPT NEVER RUNS — that case is covered by the shell-side watchdog.)
  function onReady() {
    emit('login-browser-loaded', {});
    // Poll up to the deadline for a non-empty body; only fire blank if still empty.
    startBlankPoll();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', onReady);
  } else {
    onReady();
  }
})();
"#;

/// Initialization script for the action panel's bump SVGs.
/// Creates two fixed-position SVGs: one at the right edge (main bump when
/// dragging left) and one at the left edge (consequence bump signaling snap).
/// Exposes `window.__moss_bump(pathD, fillD, stroke, strokeWidth, fillColor, visible)`
/// and `window.__moss_conseq(pathD, fillD, stroke, strokeWidth, fillColor, visible)`.
/// The preview's divider.ts computes all Gaussian math and sends pre-built
/// SVG path data via the `update_action_panel_bump` Tauri command.
pub const DIVIDER_BUMP_SCRIPT: &str = r#"
(function() {
    function makeSvg(id, css) {
        var s = document.createElementNS('http://www.w3.org/2000/svg','svg');
        s.id = id;
        s.style.cssText = css;
        s.setAttribute('aria-hidden','true');
        var p = document.createElementNS('http://www.w3.org/2000/svg','path');
        p.setAttribute('fill','none');
        p.setAttribute('stroke-linecap','round');
        var f = document.createElementNS('http://www.w3.org/2000/svg','path');
        f.setAttribute('stroke','none');
        s.appendChild(p);
        s.appendChild(f);
        return {s:s, p:p, f:f};
    }
    var bump = makeSvg('__moss_bump',
        'position:fixed;top:0;right:0;width:200px;height:100%;pointer-events:none;z-index:99999;overflow:visible;display:none');
    var conseq = makeSvg('__moss_conseq',
        'position:fixed;top:0;left:0;width:200px;height:100%;pointer-events:none;z-index:99999;overflow:visible;display:none');

    function attach() {
        if (document.body) {
            document.body.appendChild(bump.s);
            document.body.appendChild(conseq.s);
        }
    }
    if (document.body) attach();
    else document.addEventListener('DOMContentLoaded', attach);

    function render(o, pd, fd, st, sw, fc, vis) {
        if (!document.getElementById(o.s.id)) {
            if (document.body) document.body.appendChild(o.s);
        }
        o.s.style.display = vis ? 'block' : 'none';
        if (vis) {
            o.s.setAttribute('viewBox', '0 0 200 ' + window.innerHeight);
            o.p.setAttribute('d', pd);
            o.p.setAttribute('stroke', st);
            o.p.setAttribute('stroke-width', String(sw));
            o.f.setAttribute('d', fd);
            o.f.setAttribute('fill', fc);
        }
    }
    window.__moss_bump = function(pd, fd, st, sw, fc, vis) { render(bump, pd, fd, st, sw, fc, vis); };
    window.__moss_conseq = function(pd, fd, st, sw, fc, vis) { render(conseq, pd, fd, st, sw, fc, vis); };
})();
"#;

/// The editor's own side of the line, injected after `DIVIDER_BUMP_SCRIPT`: the
/// edge light, the grab strip, and the reset `present_panel` evals. A web page
/// gets none of it: the shell's line lights there by itself and
/// `platform::place_divider_grab` takes the presses.
pub const DIVIDER_EDGE_SCRIPT: &str = r#"
(function() {
    // Thin accent line mirroring the preview's divider hover/drag state.
    // Sits at the right edge of the action panel (adjacent to the preview)
    // so both sides of the divider glow together.
    var edge = document.createElement('div');
    edge.id = '__moss_edge';
    edge.setAttribute('aria-hidden', 'true');
    edge.style.cssText = 'position:fixed;top:0;right:0;width:2px;height:100%;background:transparent;pointer-events:none;transition:background 0.15s ease;z-index:99998';

    // Input only: capture belongs to the browser; all gesture state lives in
    // the shell's divider controller. Outside this strip events stay untouched.
    var STRIP = '12px';
    var strip = document.createElement('div');
    strip.id = '__moss_divider_input';
    strip.setAttribute('aria-hidden', 'true');
    strip.style.cssText = 'position:fixed;top:0;right:0;width:' + STRIP + ';height:100%;background:transparent;cursor:col-resize;touch-action:none;z-index:100000;display:none';
    // Off while the panel is hidden or fills the window (`sync_input`).
    var enabled = false;
    function relay(phase, e) {
        var ipc = window.__TAURI_INTERNALS__;
        if (enabled && ipc) ipc.invoke('relay_divider_pointer', { input: {
            phase: phase, screenX: e.screenX || 0, clientY: e.clientY || 0
        }}).catch(function(err) { console.warn('[moss divider] relay failed', err); });
    }
    strip.addEventListener('pointerdown', function(e) {
        if (e.button !== 0 || e.isPrimary === false) return;
        e.preventDefault();
        e.stopPropagation();
        strip.setPointerCapture(e.pointerId);
        relay('down', e);
    });
    strip.addEventListener('pointerenter', function(e) { relay('enter', e); });
    strip.addEventListener('pointerleave', function(e) { relay('leave', e); });
    // Also feed a shell-started drag that crosses into this native webview.
    // No preventDefault here: ordinary editor selection remains native.
    document.addEventListener('pointermove', function(e) {
        if (e.isPrimary !== false && (e.buttons & 1)) relay('move', e);
    }, true);
    document.addEventListener('pointerup', function(e) {
        if (e.button === 0 && e.isPrimary !== false) relay('up', e);
    }, true);
    strip.addEventListener('lostpointercapture', function(e) { if (e.buttons & 1) relay('cancel', e); });
    document.addEventListener('pointercancel', function(e) { relay('cancel', e); }, true);
    window.addEventListener('blur', function(e) { relay('cancel', e); });
    // The strip's width is kept out of the page, so a scrollbar at its right
    // edge lands beside the strip rather than under it.
    var gutter = document.createElement('style');
    gutter.textContent = ':root{--moss-divider-strip:' + STRIP + ';padding-right:' + STRIP + '!important}';
    window.__moss_divider_enabled = function(on) {
        enabled = !!on;
        strip.style.display = enabled ? 'block' : 'none';
        if (enabled) document.documentElement.appendChild(gutter);
        else gutter.remove();
    };

    function attach() {
        document.body.appendChild(edge);
        document.body.appendChild(strip);
    }
    if (document.body) attach();
    else document.addEventListener('DOMContentLoaded', attach);

    window.__moss_edge = function(visible, color) {
        edge.style.background = visible ? color : 'transparent';
    };
    // Level-triggered reset of ALL transient divider paint. The shell's
    // one-shot clear evals can be lost (interrupted morph, ordering race);
    // a persistent warm panel would then carry a stranded membrane stroke
    // into its next show. present_panel evals this on EVERY show so the
    // panel re-derives "no membrane, no edge" from scratch.
    window.__moss_reset_transients = function() {
        window.__moss_bump('', '', '', 0, '', false);
        window.__moss_conseq('', '', '', 0, '', false);
        window.__moss_edge(false, '');
    };
})();
"#;

// ============================================================================
// Re-exports from sub-modules
//
// All command functions are re-exported so that `plugins::commands::foo`
// continues to work everywhere (main.rs, editor/commands.rs, system/utils.rs).
// ============================================================================

// Re-exports from sub-modules so that `plugins::commands::X` paths continue
// to work in editor/commands.rs, system/utils.rs, and external consumers via
// lib.rs. main.rs uses direct module paths for Tauri command registration
// (required by the `#[tauri::command]` proc macro), so some of these re-exports
// appear unused within the binary crate itself.

#[allow(unused_imports)]
pub use super::plugin_install::{
    get_syndicator_plugins,
    set_folder_trust,
    install_plugin,
    uninstall_plugin,
    update_plugin,
    refresh_slot_content,
    refresh_slot_content_impl,
};

#[allow(unused_imports)]
pub use publish_setup::{check_publish_setup, run_publish_setup_check};

#[allow(unused_imports)]
pub use secrets::{clear_plugin_secret, set_plugin_secret};

#[allow(unused_imports)]
pub use super::plugin_config::{
    get_bundled_plugin_icon,
    get_plugin_state,
    get_installed_plugin_configs,
    read_plugin_file,
    write_plugin_file,
    plugin_file_exists,
    read_project_file,
    read_site_file,
    list_project_files,
    list_project_tree,
    install_builtin_channel,
    uninstall_builtin_channel,
    is_builtin_channel_installed,
};

#[allow(unused_imports)]
pub use super::plugin_runtime::{
    fetch_url,
    http_post,
    http_get,
    download_tool,
    resolve_git_path,
    get_plugin_cookie,
    set_plugin_cookie,
    clear_plugin_cookies,
    open_action_panel,
    set_action_panel_html,
    open_system_browser,
    close_action_panel,
    set_divider_position,
    update_action_panel_bump,
    set_action_panel_edge,
    set_panel_full_width,
    plugin_message,
    parse_browser_url,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_info_serialization() {
        let info = PluginInfo {
            name: "test-plugin".to_string(),
            version: "1.0.0".to_string(),
            description: Some("Test description".to_string()),
            icon_path: Some("/path/to/icon.svg".to_string()),
            domain: Some("test.example.com".to_string()),
            login_capable: false,
            refusal: None,
            display_name: None,
        };

        // Should serialize to JSON without errors
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("test-plugin"));
        assert!(json.contains("1.0.0"));
    }

    /// URL_OBSERVER_SCRIPT shape invariants.
    ///
    /// Documents the design contract so a later refactor cannot silently break
    /// delivery of `browser-url-changed`:
    /// - emits the correct event name
    /// - guards the setInterval backstop to matters.town AND matters.icu
    /// - uses the 3000 ms backstop interval
    /// - wraps history.pushState to catch Next.js SPA routing
    #[test]
    fn url_observer_script_invariants() {
        assert!(
            URL_OBSERVER_SCRIPT.contains("browser-url-changed"),
            "URL_OBSERVER_SCRIPT must emit 'browser-url-changed'"
        );
        assert!(
            URL_OBSERVER_SCRIPT.contains("matters.town"),
            "URL_OBSERVER_SCRIPT must guard the setInterval to matters.town pages"
        );
        assert!(
            URL_OBSERVER_SCRIPT.contains("matters.icu"),
            "URL_OBSERVER_SCRIPT must also guard the setInterval to matters.icu pages"
        );
        assert!(
            URL_OBSERVER_SCRIPT.contains("3000"),
            "URL_OBSERVER_SCRIPT backstop interval must be 3000 ms"
        );
        assert!(
            URL_OBSERVER_SCRIPT.contains("pushState"),
            "URL_OBSERVER_SCRIPT must wrap history.pushState for Next.js SPA routing"
        );
    }

    /// The init script must expose a level-triggered reset for ALL transient
    /// divider paint (bump + consequence SVGs, edge line). `present_panel`
    /// evals it on every show: a re-shown warm panel re-derives "no membrane,
    /// no edge" from scratch instead of trusting that every past one-shot
    /// clear eval landed (a stranded membrane stroke).
    #[test]
    fn divider_edge_script_defines_reset_transients() {
        assert!(
            DIVIDER_EDGE_SCRIPT.contains("window.__moss_reset_transients = function"),
            "DIVIDER_EDGE_SCRIPT must define window.__moss_reset_transients"
        );
        assert!(
            crate::editor::panel::PRESENT_RESET_TRANSIENTS_SCRIPT
                .contains("__moss_reset_transients"),
            "present-time reset script must invoke __moss_reset_transients"
        );
    }
}
