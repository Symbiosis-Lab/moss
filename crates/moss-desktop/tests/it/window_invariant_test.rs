//! Regression guard: the `main` window is created once and never
//! destroyed. The only race-free way to refresh moss's content is to swap the
//! `preview` *child webview* (whose label frees synchronously), never to
//! `destroy()` + rebuild the `main` window (whose label frees only on the async
//! `Destroyed` round-trip — the `WindowLabelAlreadyExists("main")` race).
//!
//! Scan: walk `crates/moss-desktop/src/**/*.rs`, strip line comments, and flag any
//! `.destroy()` call. Each legitimate destroy must carry an
//! `// allow:window-destroy <reason>` marker on the same line or the line
//! immediately above. The marker forces a human to justify any new destroy.
//!
//! Mirrors `hardlink_invariant_test.rs`.
//!
//! Also guards the two persistent windows: `dialog_parent_only_anchor`
//! ensures the folder picker is never parented to the persistent `main` shell
//! (re-anchored to the launcher window).

use std::fs;
use std::path::{Path, PathBuf};

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read_dir src") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_unmarked_destroy_calls() {
    // Scan src/ only (NOT tests/, unlike hardlink_invariant_test.rs): this
    // test's own assert message below contains the literal `.destroy()` inside
    // a string, so scanning tests/ would make the guard flag itself. Verified:
    // there are zero `.destroy()` calls anywhere under tests/, so src/-only is
    // complete coverage for the real invariant.
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            // Strip line comments so doc/comment examples don't match.
            let code = raw.split("//").next().unwrap_or("");
            if !code.contains(".destroy()") {
                continue;
            }
            let this_marked = raw.contains("allow:window-destroy");
            let prev_marked = i > 0 && lines[i - 1].contains("allow:window-destroy");
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Unmarked `.destroy()` call(s) found — the persistent-window rule forbids destroying the \
         main window; swap the `preview` child instead. If a destroy is \
         legitimate (e.g. a plugin window), add \
         `// allow:window-destroy <reason>`:\n{}",
        violations.join("\n")
    );
}

/// Persistent-window invariant: the ONLY sanctioned callers of `.show()` on either
/// persistent window (`main` or `launcher`) are inside
/// `system::window_controller` (`bring_to_front` / `show_launcher_window`).
/// Every re-show of a live persistent window from outside the controller must
/// go through those two paths.
///
/// Heuristic: flag any `.show()` line outside `window_controller.rs` where
/// `get_window("main")`, `get_webview_window("launcher")`, or
/// `get_webview_window(LAUNCHER_LABEL)` appears within the preceding 3 lines
/// (same function block), without an `// allow:main-show <reason>` escape on
/// that line or the line immediately before it.
///
/// This proximity guard catches the exact "if let Some(window) = app.get_window("main")
/// { window.show() }" pattern. Legitimate `.show()` on OTHER windows
/// (left/right split) never have `get_window("main")` or the
/// launcher getter in their 3-line context, so they are not flagged.
///
/// Note: `.hide()` is NOT flagged by THIS test (e2e close_launcher hides via
/// its own path and does not go through window_controller) — a `main`-only
/// hide invariant is a separate test, `no_main_hide_outside_controller` below.
#[test]
fn no_main_show_outside_controller() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let is_controller = file.ends_with("system/window_controller.rs");
        if is_controller {
            continue; // all show() calls here are sanctioned
        }
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            // Strip line comments so doc/comment examples don't match.
            let code = raw.split("//").next().unwrap_or("");
            if !code.contains(".show()") {
                continue;
            }
            // Check whether a get_window("main") or launcher getter appears in
            // this line or the preceding 3 lines (the "if let Some(window) =
            // app.get_window("main") { window.show() }" pattern, or a
            // one-liner).
            let lookback_start = i.saturating_sub(3);
            let context = &lines[lookback_start..=i];
            let near_main_get = context.iter().any(|l| {
                let c = l.split("//").next().unwrap_or("");
                c.contains(r#"get_window("main")"#)
                    || c.contains(r#"get_webview_window("launcher")"#)
                    || c.contains("get_webview_window(LAUNCHER_LABEL)")
            });
            if !near_main_get {
                continue; // not operating on a persistent window
            }
            // Allow if marked on this line or the line immediately above.
            let this_marked = raw.contains("allow:main-show");
            let prev_marked = i > 0 && lines[i - 1].contains("allow:main-show");
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Unmarked persistent-window `.show()` outside `window_controller` — \
         The persistent-window rule requires all re-shows of both persistent windows (`main`, \
         `launcher`) to go through `window_controller::bring_to_front` or \
         `window_controller::show_launcher_window`. Move the show() call there, \
         or (rare) add `// allow:main-show <reason>`:\n{}",
        violations.join("\n")
    );
}

/// Persistent-window rule: both persistent windows (`main` and `launcher`) are
/// created exactly once, inside `system::window_controller`.
/// - `main` is built by `ensure_main_shell`.
/// - `launcher` is built by `ensure_launcher_window` (a top-level
///   `WebviewWindowBuilder`, NOT a child `WebviewBuilder`).
///
/// No other site may use `WindowBuilder::new` / `WebviewWindowBuilder::new`
/// with the `"main"` or `"launcher"` label — a second `build("main")` is
/// the exact label churn the persistent-shell invariant forbids. A
/// `WebviewWindowBuilder` for `"launcher"` outside the controller would
/// bypass the persistent-window invariant that the launcher is owned exclusively by
/// the controller.
///
/// The test's `is_controller` skip sanctions the one legitimate build site.
///
/// Allow markers: `// allow:main-window-build <reason>` or
/// `// allow:launcher-window-build <reason>`.
#[test]
fn main_window_built_only_in_controller() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let is_controller = file.ends_with("system/window_controller.rs");
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            let code = raw.split("//").next().unwrap_or("");
            // A builder call on the same line as the "main" or "launcher" label literal.
            let builds_window = code.contains("WindowBuilder::new")
                || code.contains("WebviewWindowBuilder::new");
            let has_guarded_label = code.contains("\"main\"")
                || code.contains("\"launcher\"")
                || code.contains("LAUNCHER_LABEL");
            if !(builds_window && has_guarded_label) {
                continue;
            }
            if is_controller {
                continue; // the one sanctioned construction site
            }
            let this_marked = raw.contains("allow:main-window-build")
                || raw.contains("allow:launcher-window-build");
            let prev_marked = i > 0
                && (lines[i - 1].contains("allow:main-window-build")
                    || lines[i - 1].contains("allow:launcher-window-build"));
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Both persistent windows (`main` and `launcher`) must be built only in \
         `system::window_controller` (persistent-window rule — created once, never \
         destroyed; the launcher is a persistent top-level window built by \
         `ensure_launcher_window`). A second `WindowBuilder::new(app, \"main\")` \
         or `WebviewWindowBuilder::new(app, \"launcher\")` outside the controller \
         reintroduces the label-churn race. Move construction into the controller, \
         or (rare) add `// allow:launcher-window-build <reason>`:\n{}",
        violations.join("\n")
    );
}

/// Persistent-window rule: the only sanctioned `set_parent` target for the folder picker
/// is the VISIBLE launcher window. `rfd` presents a *parented* file panel as a
/// document-modal sheet (`beginSheetModalForWindow:`), which forces its host
/// visible — so parenting to the hidden `main` shell would surface it as a gray
/// window behind the picker. Every `set_parent(` on a dialog builder must carry
/// `// allow:dialog-parent <reason>`; the one marked call (in
/// `pick_folder_dialog`) parents to the launcher only when it is visible.
#[test]
fn dialog_parent_only_launcher() {
    // Scan src/ only (NOT tests/): this test's own assert message contains
    // the literal `set_parent(` inside a string, so scanning tests/ would flag
    // itself. Verified: the one sanctioned call is in src/system/utils.rs.
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            let code = raw.split("//").next().unwrap_or("");
            if !code.contains("set_parent(") {
                continue;
            }
            let this_marked = raw.contains("allow:dialog-parent");
            let prev_marked = i > 0 && lines[i - 1].contains("allow:dialog-parent");
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Unmarked `set_parent(` on a file dialog — the folder picker must parent only \
         to the VISIBLE launcher window. A parented panel is a sheet that \
         forces its host visible, so parenting to the hidden `main` shell would \
         surface it as a gray window. Parent to the visible launcher and add \
         `// allow:dialog-parent <reason>`:\n{}",
        violations.join("\n")
    );
}

/// The fullscreen-hide invariant: the ONLY sanctioned
/// caller of `.hide()` on the `main` window is
/// `window_controller::fullscreen_hide::hide_main` (and its completion
/// callback, `complete_pending_main_hide`, which the `did_exit_block`
/// fullscreen-exit observer in `system/utils/chrome.rs` calls back into). A
/// direct `window.hide()` elsewhere is exactly the bug this test exists to
/// catch: `system/shutdown.rs` calling `window.hide()` straight from
/// `begin_shutdown_impl`'s `WorkspaceClose` prologue with no fullscreen
/// check, which leaves a window that closed while fullscreen stuck
/// full-screen-sized on the ordinary desktop with no traffic lights on the
/// next show. `hide_main`/`complete_pending_main_hide` moved out of
/// `window_controller.rs` into the sibling module `window_controller/
/// fullscreen_hide.rs` (the parent file had no size
/// budget left under the `prod_lines_per_file` ratchet) — this test's
/// sanctioned location moved with them.
///
/// Heuristic mirrors `no_main_show_outside_controller`: flag any `.hide()`
/// line outside `fullscreen_hide.rs` where `get_window("main")` appears in
/// the preceding 3 lines, without an `// allow:main-hide <reason>` escape on
/// that line or the line immediately before it. Scoped to `main` only (not
/// the launcher, which never goes fullscreen and has its own dedicated
/// close-handler hide) — the show test's own note above about
/// `.hide()` not being flagged is about the LAUNCHER hide in that test; this
/// is a separate, `main`-only test.
#[test]
fn no_main_hide_outside_controller() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let is_owner = file.ends_with("system/window_controller/fullscreen_hide.rs");
        if is_owner {
            continue; // the one sanctioned owner (hide_main / complete_pending_main_hide)
        }
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            // Strip line comments so doc/comment examples don't match.
            let code = raw.split("//").next().unwrap_or("");
            if !code.contains(".hide()") {
                continue;
            }
            let lookback_start = i.saturating_sub(3);
            let context = &lines[lookback_start..=i];
            let near_main_get = context.iter().any(|l| {
                let c = l.split("//").next().unwrap_or("");
                c.contains(r#"get_window("main")"#)
            });
            if !near_main_get {
                continue; // not operating on the main window
            }
            let this_marked = raw.contains("allow:main-hide");
            let prev_marked = i > 0 && lines[i - 1].contains("allow:main-hide");
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Unmarked main-window `.hide()` outside `window_controller` — the \
         fullscreen-hide invariant (the main window is never hidden while its \
         native fullscreen bit is set) lives entirely in \
         `window_controller::hide_main`. Route the hide through it, or \
         (rare) add `// allow:main-hide <reason>`:\n{}",
        violations.join("\n")
    );
}

/// The launcher is a top-level window — access it only via
/// `get_webview_window("launcher")` / `get_webview_window(LAUNCHER_LABEL)`.
///
/// A `get_webview("launcher")` call is the lethal trap of the old
/// launcher-as-child model: it now resolves to the launcher WINDOW's
/// own webview, and closing/resizing that webview husks the persistent window
/// (blank shell that can never recover — the window survives but its content
/// is gone). Any merge that re-imports child-era code paths must convert these
/// accessors, never keep them.
///
/// Allow marker: `// allow:launcher-webview-read <reason>` on the same line or
/// the line immediately above (none should ever be needed).
#[test]
fn no_launcher_child_webview_accessor() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            // Strip line comments so doc/comment examples don't match.
            let code = raw.split("//").next().unwrap_or("");
            if !(code.contains(r#"get_webview("launcher")"#)
                || code.contains("get_webview(LAUNCHER_LABEL)"))
            {
                continue;
            }
            let this_marked = raw.contains("allow:launcher-webview-read");
            let prev_marked = i > 0 && lines[i - 1].contains("allow:launcher-webview-read");
            if !this_marked && !prev_marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "`get_webview(\"launcher\")` accessor found — the launcher is a \
         top-level window; access it only via `get_webview_window`. \
         A `get_webview` hit resolves to the launcher window's own webview, \
         and closing/resizing it husks the persistent window. Convert to \
         `get_webview_window`, or (never expected) add \
         `// allow:launcher-webview-read <reason>`:\n{}",
        violations.join("\n")
    );
}

/// The launcher is a persistent top-level window, not a child webview
/// of the main shell. Stale "launcher child" prose misleads maintainers into
/// re-adding child-era close/swap logic (the husk bug class). Comments and
/// strings must not describe the launcher as a child.
#[test]
fn no_stale_launcher_child_prose() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let content = fs::read_to_string(file).expect("read source");
        for (i, raw) in content.lines().enumerate() {
            let lower = raw.to_lowercase();
            if lower.contains("launcher child") || lower.contains("launcher as a child")
                || (lower.contains("child webview") && lower.contains("launcher"))
            {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Stale launcher-as-child prose found — the launcher is a persistent \
         top-level window. Reword:\n{}",
        violations.join("\n")
    );
}

/// A webview moss closes while it keeps running goes through
/// `platform::close_webview`, which closes its page first: a plain `.close()`
/// leaves the page and its WebContent process alive on macOS
/// (`scripts/bench/panel-leak-probe.mjs` measures it). Shutdown closes carry
/// `// allow:webview-close <reason>`. The scan matches moss's webview
/// variable names, so a close on a webview named otherwise is not seen.
#[test]
fn webview_closes_release_their_page() {
    const NAMES: [&str; 6] = ["webview", "preview", "panel", "browser", "stale", "window"];
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    let mut violations = Vec::new();
    for file in &files {
        let content = fs::read_to_string(file).expect("read source");
        let lines: Vec<&str> = content.lines().collect();
        for (i, raw) in lines.iter().enumerate() {
            let code = raw.split("//").next().unwrap_or("");
            // `.close().await` is a moss type's own async close, not a webview's.
            if code.contains(".close().await")
                || !NAMES.iter().any(|name| code.contains(&format!("{name}.close()")))
            {
                continue;
            }
            let marked = raw.contains("allow:webview-close")
                || (i > 0 && lines[i - 1].contains("allow:webview-close"));
            if !marked {
                violations.push(format!("{}:{}: {}", file.display(), i + 1, raw.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Webview close(s) that leave the page alive: use \
         `crate::platform::close_webview`, or mark a shutdown close with \
         `// allow:webview-close <reason>`:\n{}",
        violations.join("\n")
    );
}

/// Each webview that shows third-party pages (the browser panel and its
/// pop-ups) is made without the person's own fonts, or a cross-site
/// navigation blocks the main thread while WebKit registers them.
#[test]
fn third_party_webviews_leave_out_user_fonts() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/plugins/runtime");
    for (file, creates) in [("browser.rs", ".add_child("), ("browser/popup.rs", ".build()")] {
        let content = fs::read_to_string(dir.join(file)).expect("read source");
        let code: String = content.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        let made = code.matches(creates).count();
        let isolated = code.matches("isolate_page_from_user_fonts").count();
        assert!(made > 0, "{file}: no `{creates}` found; update this test");
        assert!(
            isolated >= made,
            "{file}: {made} webview(s) made with `{creates}` but {isolated} call(s) to \
             `crate::platform::isolate_page_from_user_fonts`"
        );
    }
}
