//! Tauri commands for the editor action panel.
//!
//! These commands wire `moss_core` modules to the frontend.
//! All filesystem I/O happens here — `moss_core` is pure Rust, zero I/O.
//!
//! Implementation helpers live in the sibling modules:
//! - `content`     — the tauri-free pure cores these commands wrap (the
//!                   editor-backend split line)
//! - `frontmatter` — YAML read/write and JSON↔YAML conversion
//! - `links`       — link resolution, URL↔source mapping
//! - `validation`  — schema composition and diagnostic generation
//! - `filesystem`  — directory listing, file tree, file/folder CRUD

use crate::state::AppState;
use crate::tasks::{TaskKind, TaskRegistry, TaskScope, TaskTone, WindowId};
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

// ── catch_unwind safety net ────────────────────────────────────────────────
//
// Wraps each sync editor command so a panic deep in moss-core or a sibling
// helper turns into `Err(String)` instead of unwinding across the FFI/async
// boundary that triggers the secondary "fatal runtime error: failed to
// initiate panic, error 5" abort users have seen on UTF-8 splice bugs.
//
// Release builds unwind as dev builds do, so this net holds in shipped builds.
//
// We use `AssertUnwindSafe` internally so callers can pass closures that
// capture Tauri `State<'_, T>` and other reference types that don't
// implement `RefUnwindSafe`. The trade-off is that we trust callers not
// to leave invariants broken across a panic.
//
// Soft spots in that trust:
// - `ManagerCache` is similarly per-project and guards its own map; these
//   commands only look a manager up.

use super::content::SaveResult;
#[cfg(test)]
use moss_build::editor::validation::EditorDiagnostic;
pub use super::filesystem::{CopiedFile, CopyReport, ImportSkipReason, SkippedImport};

// The panic boundary every wrapper (and, via the carrier, every HTTP arm)
// inherits. It lives with the cores in moss-build so the crossing carried
// containment along; `completions.rs` imports it through here.
pub(crate) use super::content::run_safely;


// ── Commands ───────────────────────────────────────────────────────────────

/// Get the composed content schema (builtin + plugin-contributed fields).
///
/// Returns the schema that drives the frontmatter form and validation.
/// Plugin-contributed fields are merged with the builtin schema at runtime,
/// following the VS Code `contributes.configuration` pattern.
#[tauri::command]
#[specta::specta]
pub fn get_schema(
    state: State<'_, crate::state::AppState>,
    plugin_state: State<'_, std::sync::Arc<crate::plugins::manager::ManagerCache>>,
) -> Result<moss_core::schema::ContentSchema, String> {
    run_safely("get_schema", move || Ok(resolve_schema(&state, &plugin_state)))
}

/// The ONE schema resolution: composed (builtin + plugin-contributed) when the
/// open project's plugin manager is reachable, builtin otherwise. Both the
/// form (`get_schema`) and validation (`validate_content`) call this, so what
/// the editor displays and what it validates against cannot diverge.
pub(crate) fn resolve_schema(
    state: &crate::state::AppState,
    plugin_state: &crate::plugins::manager::ManagerCache,
) -> moss_core::schema::ContentSchema {
    let Some(path) = state.project_path() else {
        return super::validation::compose_schema(&[], &Default::default());
    };
    // Before the site's plugins load, the built-ins and its own declarations.
    let plugins = plugin_state.get_existing(&path.to_string_lossy()).map(|manager| manager.plugins()).unwrap_or_default();
    super::validation::compose_schema(&plugins, &super::validation::SiteDeclarations::read(&path))
}

/// Runs a save of `file_path` as the window's "Saving …" task: silent when it
/// succeeds (no receipt, so the Inline renderer shows nothing), a lasting
/// failure badge when it fails (recoverable, `fade_after` cleared), and a
/// failure, not an unwind, when `save` panics.
pub(crate) fn save_with_task(
    registry: &Arc<TaskRegistry>,
    window_id: WindowId,
    file_path: &str,
    save: impl FnOnce() -> Result<SaveResult, String>,
) -> Result<SaveResult, String> {
    // Spawn the Save PanelTask BEFORE invoking run_safely so the
    // "Saving …" Inline status is visible the moment the IPC
    // arrives, even if the body work panics. The catch_unwind path
    // below converts any panic into Err and marks the task failed.
    let mut handle = registry.spawn(
        window_id,
        TaskScope::ActionPanel,
        TaskKind::Save,
        TaskTone::Inline,
    );
    // 30-second fade for the inline renderer: terminal receipts
    // ("Saved · 2s ago") linger briefly then dissolve. Set BEFORE the
    // terminal transition so the wire snapshot carries `fade_after_ms`
    // to the renderer in the same emission as the Succeeded state.
    handle.set_fade_after(Some(Duration::from_secs(30)));
    let title = format!("Saving {}", filename_for_title(file_path));
    handle.title(&title);

    let result = run_safely("save_editor_content", save);

    match &result {
        // Silent-save: success lights no surface (no receipt → inline-status
        // renders nothing). Failure persists (fade_after=None) as the sole
        // signal. A file
        // that is gone or changed by another writer is not a failure either:
        // nothing was written and the editor keeps the text.
        Ok(_) => handle.succeeded(None),
        Err(err) => {
            handle.set_fade_after(None);
            handle.failed(err.clone(), true);
        }
    }

    result
}

/// Extract a display filename from a save target path. Falls back to the
/// full path when no filename component is extractable (root path, empty
/// string). Used by `save_editor_content` to populate the PanelTask title
/// ("Saving index.md") that the Inline renderer surfaces in tooltips.
fn filename_for_title(file_path: &str) -> String {
    std::path::Path::new(file_path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| file_path.to_string())
}

/// Build the editor webview URL with the resolved node baked in as query
/// params. Pure (no Tauri deps) so it is unit-tested. Param order is fixed:
/// source, is_root, takeover — only present params are appended. The
/// takeover rides as JSON so the editor can mount the recipe's pane at init
/// without a resolve round trip.
fn build_editor_url(
    base_with_trailing_slash: String,
    source_path: Option<&str>,
    is_root: bool,
    takeover: Option<&super::resolve::takeover::Takeover>,
) -> String {
    let mut url = format!(
        "{}{}",
        base_with_trailing_slash.trim_end_matches('/').to_owned() + "/",
        crate::editor::panel::EDITOR_SURFACE_MARKER,
    );
    let mut params: Vec<String> = Vec::new();
    if let Some(src) = source_path {
        params.push(format!("source={}", urlencoding::encode(src)));
    }
    if is_root {
        params.push("is_root=1".to_string());
    }
    if let Some(t) = takeover {
        let json = serde_json::to_string(t).unwrap_or_default();
        params.push(format!("takeover={}", urlencoding::encode(&json)));
    }
    if !params.is_empty() {
        url.push('?');
        url.push_str(&params.join("&"));
    }
    url
}

/// Open the editor action panel, warm when a pre-warmed panel exists.
///
/// Common path: the pre-warmed hidden editor panel exists → present it
/// collapsed (the shell's animateEditorOpen grows it — show() replaces
/// create at the open edge) and deliver the resolved node via the
/// EVAL-driven entry point. Eval, not emit: hidden WKWebViews park
/// spontaneous timer work, while eval executes via evaluateJavaScript
/// regardless, and we show() before the eval anyway, so the wake window is
/// moot.
///
/// Fallbacks, in order:
///  - a live browser-panel is destroyed first (single-slot); a
///    non-editor action-panel surface (defensive, unreachable) is destroyed
///    without re-warm;
///  - no panel at all → legacy collapsed-create with the baked URL;
///  - eval transport error → navigate-in-place to the baked URL,
///    which remains fully supported.
#[tauri::command]
#[specta::specta]
pub async fn open_editor(
    app: tauri::AppHandle,
    source_path: Option<String>,
    is_root: bool,
    takeover: Option<super::resolve::takeover::Takeover>,
) -> Result<(), String> {
    use tauri::Manager;

    // Single-slot, the editor direction: opening the
    // editor destroys the ephemeral browser-panel. The browser-closed
    // contract fires (Programmatic — a plugin awaiting BrowserHandle.closed
    // resolves), and restore_preview_full_width emits ActionPanelClosed so
    // the shell tears down the browser chrome (titlebar title,
    // below-titlebar body class, spinner) before the editor's
    // ActionPanelOpened rebuilds the split. The warm editor document
    // survives a browser-panel visit untouched.
    let _ = crate::plugins::runtime::browser::close_browser_panel(&app, None).await;

    let panel_exists = app
        .get_webview(crate::plugins::commands::ACTION_PANEL_LABEL)
        .is_some();
    let existing_is_editor = crate::editor::panel::panel_is_editor_surface(&app);

    // Defensive only: plugin URLs never load into the action panel, so a
    // non-editor action-panel surface is destroyed without a re-warm.
    if panel_exists && !existing_is_editor {
        crate::plugins::runtime::close_action_panel_inner(app.clone(), false)
            .await
            .ok();
    }

    let base = crate::editor::panel::editor_base_url(&app);
    let editor_url = build_editor_url(
        base,
        source_path.as_deref(),
        is_root,
        takeover.as_ref(),
    );

    if crate::editor::panel::panel_is_editor_surface(&app) {
        // ── Warm open ────────────────────────────────────────────────────
        // This path reuses the existing panel by eval (it does NOT route through
        // `open_action_panel_impl`), so record the plain-editor surface here —
        // reopening a document over a live composer flips the slot back to
        // Editor. Keeps `current_slot_occupant_full` correct without reading
        // `webview.url()` (which crashes a mid-navigation panel).
        if let Some(state) = app.try_state::<crate::system::utils::DividerState>() {
            state.set_panel_is_composer(false);
        }
        // Present FIRST (show() before the open eval — the post-eval wake
        // window is not contractual; a visible panel runs normally). No-op
        // when the editor is already visible.
        crate::editor::panel::present_editor_panel_collapsed(&app);

        let node = serde_json::json!({
            "sourcePath": source_path,
            "isRoot": is_root,
            "takeover": takeover,
        });
        // eval-or-stash: if editor-main's init hasn't defined the entry
        // point yet (panel still warming), stash the node on the document —
        // init consumes window.__moss_pending_open at its end (same
        // document, globals persist).
        let script = format!(
            "(function(n){{ if (window.__moss_editor_open) {{ window.__moss_editor_open(n); }} else {{ window.__moss_pending_open = n; }} }})({node});"
        );
        let evald = app
            .get_webview(crate::plugins::commands::ACTION_PANEL_LABEL)
            .ok_or_else(|| "action-panel vanished during warm open".to_string())
            .and_then(|w| w.eval(&script).map_err(|e| e.to_string()));
        if let Err(e) = evald {
            // Navigate in place: a real document load with the node
            // baked into the URL — always correct, never racy.
            log::warn!(
                "[editor-panel] warm-open eval failed ({e}); falling back to navigate"
            );
            if let Some(w) =
                app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL)
            {
                let parsed: url::Url = editor_url
                    .parse()
                    .map_err(|e| format!("Invalid URL: {}", e))?;
                w.navigate(parsed)
                    .map_err(|e| format!("Failed to navigate: {}", e))?;
            }
        }

        // Re-assert the split on the shell: ActionPanelOpened drives
        // showDivider() + the grow morph when the divider is closed, or a
        // plain width re-assert when already open (app.ts).
        let width = {
            let window = app.get_window("main").ok_or("Main window not found")?;
            crate::editor::panel::open_layout(&app, crate::platform::content_logical_size(&window)?.0).1
        };
        crate::events::emit_moss_event(
            &app,
            crate::events::MossEvent::ActionPanelOpened(
                crate::plugins::runtime::window::opened_for_occupant(
                    width,
                    "Editor".to_string(),
                    crate::system::utils::PanelOccupant::Editor,
                ),
            ),
        );
        // The grow morph is Rust-driven by default (spawn_morph via present_panel /
        // create_action_panel_multiwebview). spawn_collapsed_open_backstop is the
        // JS-path safety net — it is a no-op when rust_morph_enabled() is true
        // (the default), because the Rust clock already grew the panel.
        crate::plugins::runtime::window::spawn_collapsed_open_backstop(&app);
        return Ok(());
    }

    // ── Legacy collapsed-create (no panel; prewarm raced/displaced) ──────
    // animate_open = true: create collapsed so animateEditorOpen() grows it.
    crate::plugins::runtime::open_action_panel_impl(
        app,
        editor_url,
        Some("Editor".to_string()),
        true,
        crate::system::utils::PanelOccupant::Editor,
    )
    .await
}

/// The marker-plus-query tail shared by every `editor.html` surface. Keeping
/// the `editor/editor.html` base is load-bearing — the navigate-in-place
/// reuse keys on that substring, so switching between surfaces navigates the
/// same webview instead of tearing it down. `webview.navigate()` is a true
/// document load, so editor-main.ts init() re-runs with the new query and
/// mounts the surface it names.
fn editor_surface_url(base_with_trailing_slash: String, params: &[String]) -> String {
    let mut url = format!(
        "{}{}",
        base_with_trailing_slash.trim_end_matches('/').to_owned() + "/",
        crate::editor::panel::EDITOR_SURFACE_MARKER,
    );
    if !params.is_empty() {
        url.push('?');
        url.push_str(&params.join("&"));
    }
    url
}

/// Build the email-composer webview URL: the `editor.html` surface branched on
/// `compose`. Pure (unit-tested).
fn build_composer_url(
    base_with_trailing_slash: String,
    article_id: &str,
    deployed_url: Option<&str>,
) -> String {
    let mut params = vec![format!("compose={}", urlencoding::encode(article_id))];
    if let Some(u) = deployed_url {
        params.push(format!("deployed_url={}", urlencoding::encode(u)));
    }
    editor_surface_url(base_with_trailing_slash, &params)
}

/// Navigate the action-panel slot to an editor.html surface: close a live
/// browser panel, destroy a plugin occupant without the re-warm, open at
/// `url`. The composer is its one tenant.
async fn open_editor_surface(
    app: tauri::AppHandle,
    url: String,
    occupant: crate::system::utils::PanelOccupant,
) -> Result<(), String> {
    // Single-slot: both surfaces are editor.html
    // surfaces in the action-panel — a live browser-panel must close first,
    // same as open_editor.
    let _ = crate::plugins::runtime::browser::close_browser_panel(&app, None).await;

    // editor.html is already loaded -> navigate in place (no teardown/morph).
    // A plugin panel holding the slot is destroyed WITHOUT the destroy-path
    // re-warm (rewarm=false, same as open_editor): the create below builds the
    // target panel itself — a queued re-warm could win the macOS 100ms
    // activation sleep inside create_action_panel_multiwebview, whose
    // pre-add_child re-check would then no-op the create and the URL would
    // never load into the (hidden) re-warmed panel.
    let existing_is_editor = crate::editor::panel::panel_is_editor_surface(&app);
    if !existing_is_editor {
        crate::plugins::runtime::close_action_panel_inner(app.clone(), false)
            .await
            .ok();
    }

    // Both surfaces own their own header in the frontend — pass no shell
    // title so the shell does not paint the plugin-titlebar strip
    // (shows_plugin_titlebar is false for Composer; Editor never shows one
    // either. The title here is dead unless that flag is re-enabled).
    crate::plugins::runtime::open_action_panel_impl(app, url, None, true, occupant).await
}

/// Open the email composer in the action panel (an `editor.html` surface).
#[tauri::command]
#[specta::specta]
pub async fn open_email_composer(
    app: tauri::AppHandle,
    article_id: String,
    deployed_url: Option<String>,
) -> Result<(), String> {
    let base = crate::editor::panel::editor_base_url(&app);
    let url = build_composer_url(base, &article_id, deployed_url.as_deref());
    open_editor_surface(app, url, crate::system::utils::PanelOccupant::Composer).await
}

/// Get the current project root path from AppState.
#[tauri::command]
#[specta::specta]
pub fn get_project_path(state: State<'_, AppState>) -> Result<String, String> {
    run_safely("get_project_path", move || {
        let path = state.require_project_path()?;
        Ok(path.to_string_lossy().to_string())
    })
}


/// Reveal `target` in the OS file manager. Containment is the caller's:
/// [`reveal_entry`] validates a vault-relative path first, and the history
/// store's fixed subpath has nothing to validate.
pub(crate) use moss_build::system::reveal::reveal_path;

/// Open the OS file manager and highlight the given path.
#[tauri::command]
#[specta::specta]
pub fn reveal_entry(path: String, state: State<'_, AppState>) -> Result<(), String> {
    run_safely("reveal_entry", move || {
        let project_root = state.require_editor_root()?;
        // Fast pre-check: traversal guard + raw starts_with.
        let target = crate::vault::fs::validate_entry_path(&project_root, &path)?;
        if !target.exists() {
            return Err(format!("Path does not exist: {}", target.display()));
        }
        crate::vault::fs::recheck_canonical(&project_root, &target)?;
        reveal_path(&target)
    })
}

/// Copy external files (or directories) into a target directory within the
/// project, reporting what landed AND what did not, and asking for the build
/// that draws what landed: a page may already name a file the copy brings.
///
/// `CopyReport` carries the skips explicitly so no caller can mistake a short
/// list for a complete one.
///
/// `async` for the same reason as `list_tree`: this waits on a cloud-evicted
/// source (see `copy_file_into_vault`), and Tauri runs a synchronous command
/// on the thread that paints.
#[tauri::command]
#[specta::specta]
pub async fn copy_files_to_project(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    source_paths: Vec<String>,
    target_dir: String,
) -> Result<CopyReport, String> {
    run_safely("copy_files_to_project", move || {
        let window = WindowId::from(webview.label().to_string());
        let host = super::engine_host::DesktopHost::for_ui(&app, "copy_files_to_project", window)?;
        moss_build::commands::files::copy_in(&host, &source_paths, &target_dir)
    })
}

// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    /// A page save through `save_with_task`.
    fn save_page(
        registry: &Arc<TaskRegistry>,
        window_id: WindowId,
        file_path: String,
        frontmatter: serde_json::Value,
        body: String,
        expected_hash: String,
        keep_displaced: bool,
    ) -> Result<SaveResult, String> {
        let path = file_path.clone();
        save_with_task(registry, window_id, &path, move || {
            super::super::content::persist_editor_content(&file_path, &frontmatter, &body, &expected_hash, keep_displaced)
        })
    }

    use super::*;
    use std::sync::Mutex;

    // delete_entry/copy_files_to_project's caller-label gating moved to the
    // central plugin-panel allowlist
    // (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) — neither
    // is on it (copy_files_to_project's `source_paths` are arbitrary host
    // paths, not vault-scoped — a plugin page could otherwise read any file
    // the OS user can read into the vault, where it gets built into the
    // published site), so a browser-panel caller is refused before either
    // function body ever runs. `batch::delete_entries`
    // is the multi-entry equivalent. See window_controller.rs's own gate
    // tests.

    /// Create a temp directory inside `target/test-tmp/` (project convention).
    /// Never uses `/tmp` or `$HOME`.
    fn make_test_tmpdir() -> tempfile::TempDir {
        let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .unwrap()
            .join("target/test-tmp");
        std::fs::create_dir_all(&tmp_root).expect("could not create target/test-tmp");
        tempfile::Builder::new()
            .tempdir_in(&tmp_root)
            .expect("could not create temp dir in target/test-tmp")
    }

    #[test]
    fn build_editor_url_bakes_source_only() {
        let url = build_editor_url(
            "tauri://localhost/".to_string(),
            Some("posts/a.md"), false, None,
        );
        assert_eq!(url, "tauri://localhost/editor/editor.html?source=posts%2Fa.md");
    }


    #[test]
    fn build_editor_url_bakes_root_no_source() {
        let url = build_editor_url("tauri://localhost/".to_string(), None, true, None);
        assert_eq!(url, "tauri://localhost/editor/editor.html?is_root=1");
    }

    #[test]
    fn build_editor_url_bakes_the_takeover_as_json() {
        use super::super::resolve::takeover::{NewFile, Takeover, TakeoverKind};
        let t = Takeover {
            folder_empty: None,
            kind: TakeoverKind::FolderHome,
            display: "My Blog".into(),
            field: None,
            files: vec![NewFile { dir: "/abs/My Blog".into(), name: "My Blog.md".into(), frontmatter: serde_json::json!({ "home": true }).as_object().cloned().unwrap() }],
        };
        let url = build_editor_url("tauri://localhost/".to_string(), None, false, Some(&t));
        let (_, query) = url.split_once("?takeover=").expect("one takeover param");
        let back: Takeover = serde_json::from_str(&urlencoding::decode(query).unwrap()).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn composer_url_bakes_article_and_deployed() {
        let u = build_composer_url(
            "tauri://localhost/".to_string(),
            "posts/a.md",
            Some("https://x.com/posts/a/"),
        );
        assert_eq!(
            u,
            "tauri://localhost/editor/editor.html?compose=posts%2Fa.md&deployed_url=https%3A%2F%2Fx.com%2Fposts%2Fa%2F",
        );
    }

    #[test]
    fn composer_url_is_an_editor_html_surface() {
        // Load-bearing for navigate-in-place reuse.
        let u = build_composer_url("tauri://localhost/".to_string(), "a.md", None);
        assert!(u.contains("editor/editor.html"));
        assert!(u.contains("compose=a.md"));
    }

    #[test]
    fn editor_and_composer_urls_bake_the_surface_marker() {
        // Both action-panel surfaces are `editor.html` — the marker is the SSOT
        // both builders emit (and the reuse keys on). The composer adds the
        // `?compose=` query; the editor never does. The runtime no longer sniffs
        // these from `webview.url()` (it tracks `DividerState.panel_is_composer`),
        // but this contract still governs navigate-in-place + editor-main.ts init.
        let marker = crate::editor::panel::EDITOR_SURFACE_MARKER;
        let editor = build_editor_url(
            "tauri://localhost/".to_string(),
            Some("a.md"),
            false,
            None,
        );
        let composer = build_composer_url("tauri://localhost/".to_string(), "a.md", None);
        assert!(editor.contains(marker), "editor url must contain the marker");
        assert!(composer.contains(marker), "composer url must contain the marker");
        assert!(!editor.contains("compose="), "plain editor is never a composer");
        assert!(composer.contains("compose="), "composer must carry ?compose=");
    }

    use moss_build::editor::copy_in::{copy_dir_for_import, prepare_copy_target};
    use super::super::filesystem::{list_directory_inner, list_tree_inner, resolve_collision};
    use super::super::frontmatter::{json_to_yaml_map, yaml_map_to_json};
    use super::super::resolve::links::resolve_url_for_file_inner;

    #[test]
    fn test_yaml_map_to_json_basic() {
        let mut map = std::collections::HashMap::new();
        map.insert("title".to_string(), serde_yaml::Value::String("Hello".to_string()));
        map.insert("draft".to_string(), serde_yaml::Value::Bool(false));
        let json = yaml_map_to_json(&map).expect("convert");
        assert_eq!(json["title"], "Hello");
        assert_eq!(json["draft"], false);
    }

    #[test]
    fn test_yaml_map_to_json_array() {
        let mut map = std::collections::HashMap::new();
        map.insert("tags".to_string(), serde_yaml::Value::Sequence(vec![
            serde_yaml::Value::String("rust".to_string()),
            serde_yaml::Value::String("wasm".to_string()),
        ]));
        let json = yaml_map_to_json(&map).expect("convert");
        let tags = json["tags"].as_array().expect("array");
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0], "rust");
        assert_eq!(tags[1], "wasm");
    }

    #[test]
    fn test_yaml_map_to_json_empty() {
        let map = std::collections::HashMap::new();
        let json = yaml_map_to_json(&map).expect("convert");
        assert!(json.is_object());
        assert_eq!(json.as_object().unwrap().len(), 0);
    }

    #[test]
    fn test_editor_diagnostic_from_validation() {
        let diag = moss_core::validation::Diagnostic {
            severity: moss_core::validation::Severity::Error,
            message: "required field 'title' is missing".to_string(),
            path: Some("title".to_string()),
            line: None,
            column: None,
        };
        let ed: EditorDiagnostic = diag.into();
        assert_eq!(ed.severity, 1);
        assert_eq!(ed.message, "required field 'title' is missing");
        assert_eq!(ed.path.as_deref(), Some("title"));
    }

    #[test]
    fn test_editor_diagnostic_severity_mapping() {
        use moss_core::validation::Severity;
        let cases = vec![(Severity::Error, 1u8), (Severity::Warning, 2u8), (Severity::Info, 3u8), (Severity::Hint, 4u8)];
        for (severity, expected) in cases {
            let diag = moss_core::validation::Diagnostic { severity, message: "test".to_string(), path: None, line: None, column: None };
            let ed: EditorDiagnostic = diag.into();
            assert_eq!(ed.severity, expected, "severity {:?} should map to {}", severity, expected);
        }
    }

    #[test]
    fn test_json_to_yaml_map_basic() {
        let json = serde_json::json!({"title": "Hello", "draft": false, "weight": 42});
        let map = json_to_yaml_map(&json).expect("convert");
        assert_eq!(map.get("title").and_then(|v| v.as_str()), Some("Hello"));
        assert_eq!(map.get("draft").and_then(|v| v.as_bool()), Some(false));
    }

    #[test]
    fn test_json_to_yaml_map_with_array() {
        let json = serde_json::json!({"tags": ["rust", "wasm"]});
        let map = json_to_yaml_map(&json).expect("convert");
        let tags = map.get("tags").and_then(|v| v.as_sequence()).expect("sequence");
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].as_str(), Some("rust"));
        assert_eq!(tags[1].as_str(), Some("wasm"));
    }

    #[test]
    fn test_json_to_yaml_map_empty() {
        let json = serde_json::json!({});
        let map = json_to_yaml_map(&json).expect("convert");
        assert!(map.is_empty());
    }

    // ── list_directory tests ────────────────────────────────────────────────

    #[test]
    fn test_list_directory_hides_moss_when_show_internal_false() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        std::fs::create_dir(root.join(".moss")).unwrap();
        std::fs::write(root.join(".moss").join("config.toml"), "").unwrap();
        std::fs::write(root.join("index.md"), "").unwrap();
        let entries = list_directory_inner(root.to_str().unwrap(), root.to_str().unwrap(), false).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(!names.contains(&".moss"), "expected .moss hidden, got {:?}", names);
        assert!(names.contains(&"index.md"));
    }

    #[test]
    fn test_list_directory_shows_moss_when_show_internal_true() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        std::fs::create_dir(root.join(".moss")).unwrap();
        std::fs::write(root.join("index.md"), "").unwrap();
        let entries = list_directory_inner(root.to_str().unwrap(), root.to_str().unwrap(), true).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&".moss"), "expected .moss visible, got {:?}", names);
        assert!(names.contains(&"index.md"));
    }

    #[test]
    fn test_list_directory_moss_children_curated() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        let moss = root.join(".moss");
        std::fs::create_dir(&moss).unwrap();
        std::fs::write(moss.join("config.toml"), "").unwrap();
        std::fs::create_dir(moss.join("theme")).unwrap();
        std::fs::create_dir(moss.join("data")).unwrap();
        std::fs::write(moss.join("state.toml"), "").unwrap();
        std::fs::create_dir(moss.join("build.nosync")).unwrap();
        std::fs::create_dir(moss.join("cache")).unwrap();
        std::fs::create_dir(moss.join("identity")).unwrap();
        std::fs::create_dir(moss.join("plugins")).unwrap();
        std::fs::create_dir(moss.join("assets")).unwrap();
        std::fs::write(moss.join("hashes.json"), "").unwrap();
        std::fs::write(moss.join("article-map.json"), "").unwrap();
        let entries = list_directory_inner(moss.to_str().unwrap(), root.to_str().unwrap(), true).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names.iter().copied().collect::<std::collections::HashSet<_>>(),
            ["config.toml", "theme"].into_iter().collect::<std::collections::HashSet<_>>(),
            "expected only allowlisted children, got {:?}", names
        );
    }

    #[test]
    fn test_list_directory_other_dotfiles_always_hidden() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::create_dir(root.join(".hidden")).unwrap();
        std::fs::create_dir(root.join("node_modules")).unwrap();
        let entries = list_directory_inner(root.to_str().unwrap(), root.to_str().unwrap(), true).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(!names.contains(&".git"));
        assert!(!names.contains(&".hidden"));
        assert!(!names.contains(&"node_modules"));
    }

    #[test]
    fn test_list_directory_theme_children_all_visible() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        let theme = root.join(".moss").join("theme");
        std::fs::create_dir_all(&theme).unwrap();
        std::fs::write(theme.join("style.css"), "").unwrap();
        std::fs::write(theme.join("script.js"), "").unwrap();
        let entries = list_directory_inner(theme.to_str().unwrap(), root.to_str().unwrap(), true).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"style.css"));
        assert!(names.contains(&"script.js"));
    }

    #[test]
    fn test_list_directory_sorts_folders_first() {
        use filetime::FileTime;
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::write(dir_path.join("zebra.md"), "").unwrap();
        std::fs::write(dir_path.join("apple.md"), "").unwrap();
        std::fs::create_dir(dir_path.join("posts")).unwrap();
        std::fs::create_dir(dir_path.join("assets")).unwrap();
        let same_time = FileTime::from_unix_time(5000, 0);
        filetime::set_file_mtime(dir_path.join("zebra.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("apple.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("posts"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("assets"), same_time).unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].name, "assets");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "posts");
        assert!(entries[1].is_dir);
        assert_eq!(entries[2].name, "apple.md");
        assert!(!entries[2].is_dir);
        assert_eq!(entries[3].name, "zebra.md");
        assert!(!entries[3].is_dir);
    }

    #[test]
    fn test_list_directory_filters_hidden_entries() {
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::create_dir(dir_path.join(".moss")).unwrap();
        std::fs::create_dir(dir_path.join(".git")).unwrap();
        std::fs::create_dir(dir_path.join("node_modules")).unwrap();
        std::fs::create_dir(dir_path.join("target")).unwrap();
        std::fs::write(dir_path.join(".DS_Store"), "").unwrap();
        std::fs::write(dir_path.join(".hidden-file"), "").unwrap();
        std::fs::write(dir_path.join("index.md"), "").unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "index.md");
    }

    #[test]
    fn test_list_directory_mtime_descending_sort() {
        use filetime::FileTime;
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::write(dir_path.join("Banana.md"), "").unwrap();
        std::fs::write(dir_path.join("apple.md"), "").unwrap();
        std::fs::write(dir_path.join("Cherry.md"), "").unwrap();
        filetime::set_file_mtime(dir_path.join("apple.md"), FileTime::from_unix_time(3000, 0)).unwrap();
        filetime::set_file_mtime(dir_path.join("Cherry.md"), FileTime::from_unix_time(2000, 0)).unwrap();
        filetime::set_file_mtime(dir_path.join("Banana.md"), FileTime::from_unix_time(1000, 0)).unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "apple.md");
        assert_eq!(entries[1].name, "Cherry.md");
        assert_eq!(entries[2].name, "Banana.md");
    }

    #[test]
    fn test_list_directory_alphabetical_tiebreaker() {
        use filetime::FileTime;
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::write(dir_path.join("Cherry.md"), "").unwrap();
        std::fs::write(dir_path.join("apple.md"), "").unwrap();
        std::fs::write(dir_path.join("Banana.md"), "").unwrap();
        let same_time = FileTime::from_unix_time(5000, 0);
        filetime::set_file_mtime(dir_path.join("Cherry.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("apple.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("Banana.md"), same_time).unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].name, "apple.md");
        assert_eq!(entries[1].name, "Banana.md");
        assert_eq!(entries[2].name, "Cherry.md");
    }

    #[test]
    fn test_list_directory_empty_dir() {
        let dir = make_test_tmpdir();
        let entries = list_directory_inner(dir.path().to_str().unwrap(), dir.path().to_str().unwrap(), false).unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn test_list_directory_not_a_directory() {
        let dir = make_test_tmpdir();
        let file_path = dir.path().join("file.txt");
        std::fs::write(&file_path, "content").unwrap();
        let result = list_directory_inner(file_path.to_str().unwrap(), file_path.to_str().unwrap(), false);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("is not a directory"));
    }

    #[test]
    fn test_list_directory_nonexistent() {
        let result = list_directory_inner("/nonexistent/path/that/should/not/exist", "/nonexistent/path/that/should/not/exist", false);
        assert!(result.is_err());
    }

    #[test]
    fn test_list_directory_returns_absolute_paths() {
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::write(dir_path.join("readme.md"), "").unwrap();
        std::fs::create_dir(dir_path.join("docs")).unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        for entry in &entries {
            assert!(entry.path.starts_with(dir_path.to_str().unwrap()), "Path '{}' should be absolute", entry.path);
        }
    }

    #[test]
    fn test_list_directory_shows_all_file_types() {
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::write(dir_path.join("article.md"), "").unwrap();
        std::fs::write(dir_path.join("image.png"), "").unwrap();
        std::fs::write(dir_path.join("style.css"), "").unwrap();
        std::fs::write(dir_path.join("data.json"), "").unwrap();
        let entries = list_directory_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        assert_eq!(entries.len(), 4);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"article.md"));
        assert!(names.contains(&"image.png"));
        assert!(names.contains(&"style.css"));
        assert!(names.contains(&"data.json"));
    }

    // ── list_tree tests ──────────────────────────────────────────────────────

    #[test]
    fn test_list_tree_recursive() {
        use filetime::FileTime;
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::create_dir_all(dir_path.join("posts")).unwrap();
        std::fs::create_dir_all(dir_path.join("assets")).unwrap();
        std::fs::write(dir_path.join("posts/hello.md"), "").unwrap();
        std::fs::write(dir_path.join("posts/world.md"), "").unwrap();
        std::fs::write(dir_path.join("assets/img.png"), "").unwrap();
        std::fs::write(dir_path.join("index.md"), "").unwrap();
        let same_time = FileTime::from_unix_time(5000, 0);
        filetime::set_file_mtime(dir_path.join("posts"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("assets"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("posts/hello.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("posts/world.md"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("assets/img.png"), same_time).unwrap();
        filetime::set_file_mtime(dir_path.join("index.md"), same_time).unwrap();
        let tree = list_tree_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        let children = tree.children.as_ref().unwrap();
        assert_eq!(children.len(), 3);
        // Five-zone sort: home-md (index.md) → folders (posts, assets — alpha tiebreak) → non-md.
        assert_eq!(children[0].name, "index.md");
        assert!(!children[0].is_dir);
        assert_eq!(children[1].name, "assets");
        assert!(children[1].is_dir);
        assert_eq!(children[2].name, "posts");
        assert!(children[2].is_dir);
        let posts_children = children[2].children.as_ref().unwrap();
        assert_eq!(posts_children.len(), 2);
        let assets_children = children[1].children.as_ref().unwrap();
        assert_eq!(assets_children.len(), 1);
        assert!(children[0].children.is_none());
        assert!(tree.modified.is_some());
        assert!(children[1].modified.is_some());
        assert!(children[0].modified.is_some());
    }

    #[test]
    fn test_list_tree_recursive_mtime_propagation() {
        use filetime::FileTime;
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::create_dir_all(dir_path.join("newer_dir")).unwrap();
        std::fs::create_dir_all(dir_path.join("older_dir")).unwrap();
        std::fs::write(dir_path.join("newer_dir/old_file.md"), "").unwrap();
        std::fs::write(dir_path.join("older_dir/new_file.md"), "").unwrap();
        filetime::set_file_mtime(dir_path.join("newer_dir"), FileTime::from_unix_time(9000, 0)).unwrap();
        filetime::set_file_mtime(dir_path.join("older_dir"), FileTime::from_unix_time(1000, 0)).unwrap();
        filetime::set_file_mtime(dir_path.join("newer_dir/old_file.md"), FileTime::from_unix_time(2000, 0)).unwrap();
        filetime::set_file_mtime(dir_path.join("older_dir/new_file.md"), FileTime::from_unix_time(8000, 0)).unwrap();
        let tree = list_tree_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        let children = tree.children.as_ref().unwrap();
        assert_eq!(children.len(), 2);
        assert!(children[0].is_dir);
        assert!(children[1].is_dir);
        assert_eq!(children[0].name, "older_dir", "directory with newest child file should sort first");
        assert_eq!(children[1].name, "newer_dir");
        let older_mtime = children[0].modified.unwrap();
        let newer_mtime = children[1].modified.unwrap();
        assert!(older_mtime > newer_mtime, "older_dir's recursive mtime ({}) should be > newer_dir's ({})", older_mtime, newer_mtime);
    }

    #[test]
    fn test_list_tree_filters_hidden() {
        let dir = make_test_tmpdir();
        let dir_path = dir.path();
        std::fs::create_dir_all(dir_path.join(".git")).unwrap();
        std::fs::create_dir_all(dir_path.join(".moss")).unwrap();
        std::fs::create_dir_all(dir_path.join("node_modules")).unwrap();
        std::fs::write(dir_path.join("visible.md"), "").unwrap();
        let tree = list_tree_inner(dir_path.to_str().unwrap(), dir_path.to_str().unwrap(), false).unwrap();
        let children = tree.children.as_ref().unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].name, "visible.md");
    }

    #[test]
    fn test_list_tree_recursive_with_show_internal() {
        let dir = make_test_tmpdir();
        let root = dir.path();
        let moss = root.join(".moss");
        std::fs::create_dir_all(moss.join("theme")).unwrap();
        std::fs::write(moss.join("theme").join("style.css"), "/* */").unwrap();
        std::fs::write(moss.join("config.toml"), "").unwrap();
        std::fs::create_dir(moss.join("build.nosync")).unwrap();
        std::fs::write(root.join("index.md"), "").unwrap();
        let tree = list_tree_inner(root.to_str().unwrap(), root.to_str().unwrap(), true).unwrap();
        let children = tree.children.as_ref().unwrap();
        let top_names: Vec<_> = children.iter().map(|n| n.name.as_str()).collect();
        assert!(top_names.contains(&".moss"));
        assert!(top_names.contains(&"index.md"));
        let moss_node = children.iter().find(|n| n.name == ".moss").unwrap();
        let moss_children = moss_node.children.as_ref().unwrap();
        let moss_names: Vec<_> = moss_children.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            moss_names.iter().copied().collect::<std::collections::HashSet<_>>(),
            ["config.toml", "theme"].into_iter().collect::<std::collections::HashSet<_>>(),
        );
        let theme_node = moss_children.iter().find(|n| n.name == "theme").unwrap();
        assert!(theme_node.children.as_ref().unwrap().iter().any(|n| n.name == "style.css"));
    }

    // ── JSON/YAML roundtrip tests ────────────────────────────────────────────

    #[test]
    fn test_json_yaml_roundtrip() {
        let mut original = std::collections::HashMap::new();
        original.insert("title".to_string(), serde_yaml::Value::String("Hello World".to_string()));
        original.insert("draft".to_string(), serde_yaml::Value::Bool(true));
        original.insert("tags".to_string(), serde_yaml::Value::Sequence(vec![
            serde_yaml::Value::String("rust".to_string()),
            serde_yaml::Value::String("web".to_string()),
        ]));
        let json = yaml_map_to_json(&original).expect("to json");
        let roundtripped = json_to_yaml_map(&json).expect("back to yaml");
        assert_eq!(roundtripped.get("title").and_then(|v| v.as_str()), Some("Hello World"));
        assert_eq!(roundtripped.get("draft").and_then(|v| v.as_bool()), Some(true));
        let tags = roundtripped.get("tags").and_then(|v| v.as_sequence()).expect("tags");
        assert_eq!(tags.len(), 2);
    }

    // ── shared project fixture ─────────────────────────────────────────────────

    fn setup_temp_project(articles: &[(&str, &str)], source_files: &[&str]) -> tempfile::TempDir {
        let dir = make_test_tmpdir();
        let project = dir.path();
        std::fs::create_dir_all(project.join(".moss")).unwrap();
        let article_map_path = moss_build::moss_paths::MossPaths::new(project).article_map();
        std::fs::create_dir_all(article_map_path.parent().unwrap()).unwrap();
        let mut article_map = std::collections::HashMap::new();
        for (url_key, src_path) in articles {
            article_map.insert(url_key.to_string(), serde_json::json!({
                "source_path": src_path, "title": "Test", "content": "", "url_path": url_key, "date": null, "tags": []
            }));
        }
        let map_json = serde_json::json!({ "articles": article_map });
        std::fs::write(&article_map_path, serde_json::to_string_pretty(&map_json).unwrap()).unwrap();
        for file in source_files {
            let path = project.join(file);
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).unwrap(); }
            std::fs::write(&path, "---\ntitle: Test\n---\n# Test").unwrap();
        }
        dir
    }

    // create_file / create_folder tests live in the "hardening" block at the
    // end of this module (basic create / empty-name / already-exists cases
    // were folded into it when the guards landed — one block, one story).

    // ── resolve_url_for_file tests ─────────────────────────────────────────────

    #[test]
    fn test_resolve_url_for_file_slugified_chinese_source_path() {
        let dir = setup_temp_project(
            &[("writings/reviews/slow-reading/", "文字/书评/慢慢读一本旧书.md")],
            &["文字/书评/慢慢读一本旧书.md"],
        );
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result =
            resolve_url_for_file_inner("文字/书评/慢慢读一本旧书.md", dir.path(), &served_dir);
        assert_eq!(result.unwrap(), Some("/writings/reviews/slow-reading/".to_string()), "Should resolve Chinese source path to slugified URL via source_path lookup");
    }

    #[test]
    fn test_resolve_url_for_file_direct_match_still_works() {
        let dir = setup_temp_project(&[("posts/hello/", "posts/hello.md")], &["posts/hello.md"]);
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result = resolve_url_for_file_inner("posts/hello.md", dir.path(), &served_dir);
        assert_eq!(result.unwrap(), Some("/posts/hello/".to_string()));
    }

    // ── resolve_url_for_file_inner: index.md tests ───────────────────────────

    fn setup_temp_project_with_site(articles: &[(&str, &str)], source_files: &[&str], site_files: &[&str]) -> tempfile::TempDir {
        let dir = setup_temp_project(articles, source_files);
        let project = dir.path();
        // Write files into a frozen generation dir, then point current_ptr at it.
        let gen_dir = moss_build::moss_paths::MossPaths::new(project).generation_dir("test-gen");
        std::fs::create_dir_all(&gen_dir).unwrap();
        for file in site_files {
            let path = gen_dir.join(file);
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).unwrap(); }
            std::fs::write(&path, "<html></html>").unwrap();
        }
        // Point `current` at the generation via the SSOT helper, which
        // is cross-platform (unix symlink / windows copy) — a bare
        // `std::os::unix::fs::symlink` here would not compile on Windows.
        moss_build::moss_paths::MossPaths::new(project)
            .set_current_ptr("test-gen")
            .unwrap();
        // A generation serves only once its list of withheld pages exists.
        std::fs::write(moss_build::moss_paths::MossPaths::new(project).generations_dir().join(".test-gen.withheld.json"), "[]").unwrap();
        dir
    }

    #[test]
    fn test_resolve_url_for_file_root_index_md() {
        let dir = setup_temp_project_with_site(&[], &["index.md"], &["index.html"]);
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result = resolve_url_for_file_inner("index.md", dir.path(), &served_dir).unwrap();
        assert_eq!(result, Some("/".to_string()), "Root index.md should resolve to /");
    }

    #[test]
    fn test_resolve_url_for_file_subfolder_index_md() {
        let dir = setup_temp_project_with_site(&[], &["posts/index.md"], &["posts/index.html"]);
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result = resolve_url_for_file_inner("posts/index.md", dir.path(), &served_dir).unwrap();
        assert_eq!(result, Some("/posts/".to_string()), "Subfolder index.md should resolve to /posts/");
    }

    #[test]
    fn test_resolve_url_for_file_nested_subfolder_index_md() {
        let dir = setup_temp_project_with_site(&[], &["blog/2024/index.md"], &["blog/2024/index.html"]);
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result = resolve_url_for_file_inner("blog/2024/index.md", dir.path(), &served_dir).unwrap();
        assert_eq!(result, Some("/blog/2024/".to_string()), "Nested index.md should resolve to /blog/2024/");
    }

    #[test]
    fn test_resolve_url_for_file_regular_article_still_works() {
        let dir = setup_temp_project_with_site(&[("posts/hello/", "posts/hello.md")], &["posts/hello.md"], &["posts/hello/index.html"]);
        let served_dir = moss_build::moss_paths::MossPaths::new(dir.path()).initial_serve_dir();
        let result = resolve_url_for_file_inner("posts/hello.md", dir.path(), &served_dir).unwrap();
        assert_eq!(result, Some("/posts/hello/".to_string()));
    }

    // Traversal/containment coverage for rename and delete lives in
    // vault::fs_tests, against the shared cores both commands funnel through.

    // ── copy_files_to_project helper tests ──────────────────────────────────

    /// A symlink inside the vault
    /// pointing outside it must not become a writable copy destination. The
    /// lexical guard alone cannot see it; the canonical recheck must.
    #[cfg(unix)]
    #[test]
    fn copy_target_symlink_escape_is_refused() {
        let project = make_test_tmpdir();
        let outside = make_test_tmpdir();
        std::os::unix::fs::symlink(outside.path(), project.path().join("leak")).unwrap();
        let err = prepare_copy_target(
            project.path(),
            &project.path().join("leak").to_string_lossy(),
        )
        .unwrap_err();
        assert!(err.contains("within the project"), "got: {err}");
        // And an honest in-vault dir still passes, returning the original spelling.
        std::fs::create_dir(project.path().join("images")).unwrap();
        let ok = prepare_copy_target(
            project.path(),
            &project.path().join("images").to_string_lossy(),
        )
        .unwrap();
        assert_eq!(ok, project.path().join("images"));
        // A FILE inside the vault clears containment and must still be refused:
        // the copy would write its children into a non-directory.
        std::fs::write(project.path().join("note.md"), "x").unwrap();
        let err = prepare_copy_target(
            project.path(),
            &project.path().join("note.md").to_string_lossy(),
        )
        .unwrap_err();
        assert!(err.contains("is not a directory"), "got: {err}");
    }

    #[test]
    fn test_resolve_collision_no_conflict() {
        let dir = make_test_tmpdir();
        let path = dir.path().join("photo.png");
        let result = resolve_collision(&path);
        assert_eq!(result, path);
    }

    #[test]
    fn test_resolve_collision_with_conflict() {
        // Dash suffix: photo.png → photo-2.png (starts at 2, not 1).
        let dir = make_test_tmpdir();
        let path = dir.path().join("photo.png");
        std::fs::write(&path, "existing").unwrap();
        let result = resolve_collision(&path);
        assert_eq!(result.file_name().unwrap().to_str().unwrap(), "photo-2.png");
        assert_eq!(result.parent().unwrap(), dir.path());
    }

    #[test]
    fn test_resolve_collision_multiple_conflicts() {
        // Dash suffix chain: photo.png → photo-2.png → photo-3.png → photo-4.png.
        let dir = make_test_tmpdir();
        std::fs::write(dir.path().join("photo.png"), "").unwrap();
        std::fs::write(dir.path().join("photo-2.png"), "").unwrap();
        std::fs::write(dir.path().join("photo-3.png"), "").unwrap();
        let result = resolve_collision(&dir.path().join("photo.png"));
        assert_eq!(result.file_name().unwrap().to_str().unwrap(), "photo-4.png");
    }

    #[test]
    fn test_resolve_collision_no_extension() {
        // Dash suffix, no extension: Makefile → Makefile-2.
        let dir = make_test_tmpdir();
        let path = dir.path().join("Makefile");
        std::fs::write(&path, "").unwrap();
        let result = resolve_collision(&path);
        assert_eq!(result.file_name().unwrap().to_str().unwrap(), "Makefile-2");
    }

    #[test]
    fn test_copy_dir_recursive_copies_tree() {
        // copy_dir_for_import: the skip-list-aware helper copy_files_to_project uses.
        let src_dir = make_test_tmpdir();
        let dest_parent = make_test_tmpdir();
        std::fs::write(src_dir.path().join("a.txt"), "aaa").unwrap();
        std::fs::create_dir(src_dir.path().join("sub")).unwrap();
        std::fs::write(src_dir.path().join("sub/b.txt"), "bbb").unwrap();
        let dest = dest_parent.path().join("copied");
        copy_dir_for_import(src_dir.path(), &dest, std::time::Instant::now(), &mut Vec::new());
        assert_eq!(std::fs::read_to_string(dest.join("a.txt")).unwrap(), "aaa");
        assert_eq!(std::fs::read_to_string(dest.join("sub/b.txt")).unwrap(), "bbb");
    }

    #[test]
    fn test_copy_files_basic() {
        let project = make_test_tmpdir();
        let target = project.path().join("images");
        std::fs::create_dir(&target).unwrap();
        let external = make_test_tmpdir();
        std::fs::write(external.path().join("photo.png"), "PNG_DATA").unwrap();
        let src = external.path().join("photo.png");
        let dest = resolve_collision(&target.join("photo.png"));
        std::fs::copy(&src, &dest).unwrap();
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "PNG_DATA");
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "photo.png");
    }

    #[test]
    fn test_copy_files_name_collision() {
        // Dash suffix: photo.png collision → photo-2.png.
        let project = make_test_tmpdir();
        let target = project.path().join("images");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("photo.png"), "OLD").unwrap();
        let external = make_test_tmpdir();
        std::fs::write(external.path().join("photo.png"), "NEW").unwrap();
        let src = external.path().join("photo.png");
        let dest = resolve_collision(&target.join("photo.png"));
        std::fs::copy(&src, &dest).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("photo.png")).unwrap(), "OLD");
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "photo-2.png");
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "NEW");
    }

    #[test]
    fn test_copy_files_directory_copy() {
        // copy_dir_for_import: the skip-list-aware helper copy_files_to_project uses.
        let project = make_test_tmpdir();
        let target = project.path().join("assets");
        std::fs::create_dir(&target).unwrap();
        let external = make_test_tmpdir();
        let src_folder = external.path().join("icons");
        std::fs::create_dir(&src_folder).unwrap();
        std::fs::write(src_folder.join("logo.svg"), "<svg/>").unwrap();
        std::fs::create_dir(src_folder.join("sub")).unwrap();
        std::fs::write(src_folder.join("sub/icon.svg"), "<svg/>").unwrap();
        let dest = resolve_collision(&target.join("icons"));
        copy_dir_for_import(&src_folder, &dest, std::time::Instant::now(), &mut Vec::new());
        assert!(dest.join("logo.svg").exists());
        assert!(dest.join("sub/icon.svg").exists());
        assert_eq!(std::fs::read_to_string(dest.join("logo.svg")).unwrap(), "<svg/>");
    }

    #[test]
    fn copy_files_to_project_skips_dot_moss_node_modules_git() {
        // A folder dropped on the editor skips .moss / node_modules / .git.
        // We test copy_dir_for_import directly (copy_files_to_project needs a Tauri AppHandle).
        let src_root = make_test_tmpdir();
        let dst_root = make_test_tmpdir();

        let folder = src_root.path().join("project");
        std::fs::create_dir(&folder).unwrap();
        // A real file that must be copied
        std::fs::write(folder.join("readme.md"), b"hello").unwrap();
        // Skip-listed directories that must NOT be copied
        for skip in [".moss", "node_modules", ".git"] {
            let skip_dir = folder.join(skip);
            std::fs::create_dir(&skip_dir).unwrap();
            std::fs::write(skip_dir.join("secret.txt"), b"should not appear").unwrap();
        }

        let dest = dst_root.path().join("project");
        let file_count = copy_dir_for_import(&folder, &dest, std::time::Instant::now(), &mut Vec::new());

        assert_eq!(file_count, 1, "only readme.md should be counted");
        assert!(dest.join("readme.md").exists(), "readme.md must be copied");
        assert!(!dest.join(".moss").exists(), ".moss must be skipped");
        assert!(!dest.join("node_modules").exists(), "node_modules must be skipped");
        assert!(!dest.join(".git").exists(), ".git must be skipped");
    }

    #[test]
    fn a_save_returns_the_hash_of_the_bytes_it_wrote() {
        let dir = make_test_tmpdir();
        let path = dir.path().join("test.md");
        std::fs::write(&path, "---\nx: 1\n---\nbody").unwrap();

        let registry = Arc::new(TaskRegistry::new());
        let result = save_page(
            &registry,
            WindowId::from("action-panel"),
            path.to_string_lossy().to_string(),
            serde_json::json!({"x": 2}),
            "body".to_string(),
            base(&path),
            false,
        ).expect("save");
        assert_eq!(result, SaveResult::Saved { hash: base(&path), displaced: None }, "the next base is what is on disk");
    }

    // ── PanelTask wiring on save_editor_content ─────────────────────
    //
    // These tests assert the *additive* PanelTask wiring added on
    // top of save_editor_content. The pre-existing save behavior
    // (SaveResult.mtime_ms, frontmatter serialization, error paths) is
    // already covered by the test above; the assertions below focus on
    // PanelTask lifecycle observable through a captured emitter.
    //
    // Writes use the workspace's
    // `target/test-tmp/save-task-XXX/` directory so tests stay inside the
    // repo and survive across runs without trashing the system /tmp.

    use crate::tasks::{PanelTaskWire, TaskRegistry, TaskState};

    /// Allocate a per-test directory under `target/test-tmp/` so test
    /// artifacts stay inside the repo. Each call mints a fresh subdirectory.
    fn test_tmp_dir(tag: &str) -> std::path::PathBuf {
        // CARGO_TARGET_DIR honors workspace overrides; falls back to
        // crates/moss-desktop/target which is gitignored.
        let base = std::env::var("CARGO_TARGET_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
                manifest.join("target")
            });
        // Unique per call so concurrent tests don't trip on each other.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join("test-tmp").join(format!("{tag}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Build a registry whose emitter feeds a captured Vec so tests can
    /// assert exactly which wire snapshots fired and in what order.
    fn registry_with_capture() -> (Arc<TaskRegistry>, Arc<Mutex<Vec<PanelTaskWire>>>) {
        let captured: Arc<Mutex<Vec<PanelTaskWire>>> = Arc::new(Mutex::new(Vec::new()));
        let registry = Arc::new(TaskRegistry::new());
        let captured_emit = Arc::clone(&captured);
        registry.set_emitter(Box::new(move |wire| {
            captured_emit.lock().unwrap().push(wire);
        }));
        (registry, captured)
    }

    #[test]
    fn save_with_task_emits_panel_task_lifecycle_on_success() {
        let dir = test_tmp_dir("save-success");
        let path = dir.join("index.md");
        std::fs::write(&path, "---\nx: 1\n---\nbody").unwrap();

        let (registry, captured) = registry_with_capture();
        let result = save_page(
            &registry,
            WindowId::from("action-panel"),
            path.to_string_lossy().to_string(),
            serde_json::json!({"x": 2}),
            "body".to_string(),
            base(&path),
            false,
        );
        assert!(result.is_ok(), "save should succeed: {:?}", result);

        let snaps = captured.lock().unwrap();
        // spawn + set_fade_after + title + succeeded = 4 emissions.
        assert_eq!(
            snaps.len(),
            4,
            "expected spawn + set_fade_after + title + succeeded emissions, got {:?}",
            snaps.iter().map(|s| format!("{:?}", s.state)).collect::<Vec<_>>(),
        );

        // First emission: spawn → Running with no progress.
        assert!(matches!(
            snaps[0].state,
            TaskState::Running { fraction: None, message: None }
        ));
        assert_eq!(snaps[0].scope, TaskScope::ActionPanel);
        assert_eq!(snaps[0].tone, TaskTone::Inline);
        assert_eq!(snaps[0].kind, TaskKind::Save);
        assert_eq!(snaps[0].window_id, WindowId::from("action-panel"));

        // Second emission carries the 30s fade_after (title not yet set).
        assert_eq!(
            snaps[1].fade_after_ms,
            Some(30_000),
            "fade_after_ms must be 30s for Inline save receipts",
        );

        // Third emission carries the title ("Saving index.md").
        assert_eq!(
            snaps[2].title.as_deref(),
            Some("Saving index.md"),
            "title should be derived from the filename",
        );
        assert_eq!(
            snaps[2].fade_after_ms,
            Some(30_000),
            "fade_after must persist across mutations",
        );

        // Fourth emission: Succeeded with NO receipt (silent-save — success
        // lights no surface).
        match &snaps[3].state {
            TaskState::Succeeded { receipt, .. } => {
                assert_eq!(receipt.as_deref(), None, "silent-save emits no 'Saved' receipt");
            }
            other => panic!("expected Succeeded, got {other:?}"),
        }
    }

    #[test]
    fn save_with_task_emits_failed_recoverable_on_write_error() {
        // Point at a folder, which a save can neither read nor replace — exercises the
        // error branch without faking up filesystem perms. (A path that does not
        // exist is not a failure: see the next test.)
        let dir = test_tmp_dir("save-fail");
        let bogus = dir.join("a-folder.md");
        std::fs::create_dir_all(&bogus).unwrap();

        let (registry, captured) = registry_with_capture();
        let result = save_page(
            &registry,
            WindowId::from("action-panel"),
            bogus.to_string_lossy().to_string(),
            serde_json::json!({}),
            "body".to_string(),
            String::new(),
            false,
        );
        assert!(result.is_err(), "a save onto a folder should fail");

        let snaps = captured.lock().unwrap();
        // Last emission must be Failed with recoverable=true (autosave retries)
        // AND fade_after_ms=None so the inline badge persists until the next
        // save (silent-save: failure is the sole surviving signal).
        let last = snaps.last().expect("at least one emission");
        assert_eq!(
            last.fade_after_ms, None,
            "failed save badge must persist (no fade) — it is the only signal",
        );
        match &last.state {
            TaskState::Failed { advisory } => {
                assert!(
                    matches!(advisory.severity, crate::advisory::Severity::NeedsAction),
                    "save failures are recoverable (NeedsAction, retry on next debounce)",
                );
                assert!(
                    advisory.what.contains("Failed to write file"),
                    "advisory.what should mention the write failure, got: {}",
                    advisory.what,
                );
            }
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    /// A file renamed or deleted outside moss a moment before an autosave is
    /// not a failed save: no persistent badge, and the old name stays gone.
    #[test]
    fn save_with_task_reports_a_gone_file_without_a_badge() {
        let dir = test_tmp_dir("save-gone");
        let path = dir.join("note.md");

        let (registry, captured) = registry_with_capture();
        let result = save_page(
            &registry,
            WindowId::from("action-panel"),
            path.to_string_lossy().to_string(),
            serde_json::json!({}),
            "typed".to_string(),
            String::new(),
            false,
        );
        assert_eq!(result, Ok(SaveResult::Gone));
        assert!(!path.exists(), "the old name must not come back");
        let snaps = captured.lock().unwrap();
        assert!(
            !snaps.iter().any(|s| matches!(s.state, TaskState::Failed { .. })),
            "a gone file raises no failure badge",
        );
    }

    /// Another writer changed the file since the editor's base: nothing is
    /// written and, like a gone file, it is not a failed save.
    #[test]
    fn save_with_task_reports_a_conflict_without_a_badge() {
        let dir = test_tmp_dir("save-conflict");
        let path = dir.join("note.md");
        std::fs::write(&path, "read by the editor").unwrap();
        let read = base(&path);
        std::fs::write(&path, "written by an agent").unwrap();

        let (registry, captured) = registry_with_capture();
        let result = save_page(
            &registry,
            WindowId::from("action-panel"),
            path.to_string_lossy().to_string(),
            serde_json::json!({}),
            "typed".to_string(),
            read,
            false,
        );
        assert!(matches!(result, Ok(SaveResult::Conflict { .. })), "got {result:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "written by an agent");
        let snaps = captured.lock().unwrap();
        assert!(
            !snaps.iter().any(|s| matches!(s.state, TaskState::Failed { .. })),
            "a conflict raises no failure badge",
        );
    }

    fn base(path: &std::path::Path) -> String {
        moss_build::editor::content::content_hash(&std::fs::read(path).unwrap())
    }

    #[test]
    fn save_with_task_uses_window_id_from_caller() {
        let dir = test_tmp_dir("save-window");
        let path = dir.join("post.md");
        std::fs::write(&path, "body").unwrap();

        let (registry, captured) = registry_with_capture();
        // Use a non-default window_id to assert the caller value flows
        // through to the wire snapshot rather than being hardcoded.
        save_page(
            &registry,
            WindowId::from("launcher"),
            path.to_string_lossy().to_string(),
            serde_json::json!({}),
            "x".to_string(),
            base(&path),
            false,
        ).expect("save");

        let snaps = captured.lock().unwrap();
        assert!(
            snaps.iter().all(|s| s.window_id == WindowId::from("launcher")),
            "every emission must carry the caller's window_id",
        );
    }

    #[test]
    fn save_with_task_title_falls_back_to_path_when_no_filename() {
        // Empty file_path has no filename component — the title fallback
        // path should kick in rather than emitting "Saving " with a blank.
        let (registry, captured) = registry_with_capture();
        let _ = save_page(
            &registry,
            WindowId::from("action-panel"),
            "".to_string(),
            serde_json::json!({}),
            "x".to_string(),
            String::new(),
            false,
        );
        let snaps = captured.lock().unwrap();
        // Find the title-bearing emission.
        let titled = snaps.iter().find(|s| s.title.is_some()).expect("title set");
        assert_eq!(
            titled.title.as_deref(),
            Some("Saving "),
            "empty path → title falls back to empty string, kept as 'Saving '",
        );
    }

    #[test]
    fn filename_for_title_strips_leading_directories() {
        assert_eq!(filename_for_title("/Users/me/blog/posts/hello.md"), "hello.md");
        assert_eq!(filename_for_title("posts/hello.md"), "hello.md");
        assert_eq!(filename_for_title("hello.md"), "hello.md");
        // No filename component → returns the input as-is so the title
        // never silently becomes "Saving ".
        assert_eq!(filename_for_title(""), "");
    }

    // create_file / create_folder guards are exercised in
    // `vault/fs_tests.rs`, where the inner fns live.

    fn project_with_config(config: &str) -> tempfile::TempDir {
        let dir = make_test_tmpdir();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), config).unwrap();
        dir
    }

    fn no_plugin_host() -> crate::plugins::manager::ManagerCache {
        crate::plugins::manager::ManagerCache::new(|| unreachable!("no manager is loaded"))
    }

    #[test]
    fn the_editor_schema_includes_what_the_site_declares() {
        let dir = project_with_config("[terms.performers]\nfields = [\"conductor\"]\n[fields.venue]\ntype = \"page\"\n");
        let state = AppState::new();
        state.set_project(dir.path().to_path_buf());

        let schema = resolve_schema(&state, &no_plugin_host());
        assert!(schema.frontmatter.fields.contains_key("conductor"));
        assert!(schema.frontmatter.fields.contains_key("venue"), "and its [fields] declarations");
    }

    #[test]
    fn an_unreadable_config_gives_the_builtin_schema_without_declared_fields() {
        let dir = project_with_config("[terms.performers\n");
        let state = AppState::new();
        state.set_project(dir.path().to_path_buf());

        let schema = resolve_schema(&state, &no_plugin_host());
        assert!(!schema.frontmatter.fields.contains_key("conductor"));
        assert!(schema.frontmatter.fields.contains_key("author"));
    }
}
