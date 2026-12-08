//! Sync test: `announce_deploy_success` must DELIVER to a live surface, never
//! merely enqueue.
//!
//! ## Why this exists
//!
//! A toast that lands AFTER the surface already mounted must still reach the
//! user: the workspace feedback queue drains on surface *mount*, so a bare
//! enqueue with no mounted listener left to re-drain it is silently lost. The
//! fix is `queue_workspace_feedback_and_ping`: it always enqueues, then pings
//! the preview shell (`WORKSPACE_FEEDBACK_PING` via `emit_signal_to`). A
//! shell already mounted drains immediately on the ping; a shell that mounts
//! later catches up via its own mount-time drain (enqueue always precedes
//! the ping). The frontend registers the ping listener before its mount
//! drain, and draining is take-once, so the two paths can never
//! double-render or drop.
//!
//! The invariant this pins is specifically NOT "route through
//! `present_toast_feedback`" — that can summon the launcher, a home surface
//! that knows nothing about the open folder, for what is a workspace-scoped
//! result. It is: route through the pull-only deliverer that enqueues AND
//! pings a live shell.
//!
//! ## Why a source scan rather than a behavioral test
//!
//! Delivering the toast needs a real `tauri::AppHandle` (a live webview + a
//! mounted preview shell that drains on the ping) to exercise — unavailable
//! in a unit test. The queue/ping mechanism itself
//! (`enqueue_workspace_feedback` / `drain_workspace_feedback` /
//! `queue_workspace_feedback_and_ping`) is unit-tested directly, but those
//! tests keep passing even if `announce_deploy_success` stops calling them —
//! mutation testing confirmed reverting it to enqueue-only leaves the whole
//! suite green. So this pins the wiring textually, in the same spirit as
//! `webview_url_invariant_test`. If `announce_deploy_success` ever grows a
//! real behavioral test against a live AppHandle + mounted shell, this can
//! retire.

use std::path::Path;

/// Native AppHandle/dialog execution needs a landing gate. Here the live
/// command wiring is paired with owner_takeover_test's real-process admission
/// and lease-drain tests: neither public publish entry may skip that admission.
#[test]
fn native_publish_entries_hold_ownership_before_preparation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (file, command, preparation) in [
        ("deploy.rs", "push_site", "let sink ="),
        ("deploy.rs", "ready_to_publish_folder", "ready_to_publish(&app"),
        ("preview/commands.rs", "deploy_site", "let sink ="),
    ] {
        let src = std::fs::read_to_string(root.join(file)).unwrap();
        let body = fn_body(&src, command);
        let (admission, rest) = body.split_once(".await?;").expect(command);
        assert!(admission.contains("let _owner =") && admission.contains("require_runtime(") && admission.contains("RuntimeAction::Publish"), "{command} must await runtime admission first");
        assert!(!admission.contains(preparation), "{command} prepared before admission");
        assert!(rest.contains(preparation), "{command} must retain its preparation");
        assert!(!rest.contains("drop(_owner)"), "{command} must retain the owner through completion");
        if command == "push_site" {
            assert!(rest.contains("push_site_command_body(&state, &app, &sink, folder_path)"));
            assert!(!fn_body(&src, "push_site_command_body").contains("require_project_path"), "preparation must use the admitted folder, even after a switch");
        }
        if command == "deploy_site" {
            assert!(rest.contains("deploy_site_body(state, app_for_body, &sink, folder_path)"));
            assert!(!fn_body(&src, "deploy_site_body").contains("require_project_path"), "plugin preparation and deployment must use the admitted folder");
        }
    }
}

/// The click-time readiness is silent: the push re-runs it inside its publish
/// guard with the real sink. Reported from here, a click that ends before any
/// push would leave the panel on Preparing with no exit.
#[test]
fn click_time_readiness_reports_no_progress() {
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/deploy.rs")).unwrap();
    let body = fn_body(&src, "ready_to_publish_folder");
    assert!(body.contains("&progress::silent()"), "ready_to_publish_folder must pass a silent sink");
    assert!(!body.contains("for_app("), "ready_to_publish_folder must not report to the window");
}

#[test]
fn runtime_actions_do_not_reselect_the_active_folder_after_admission() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (file, commands) in [
        ("deploy.rs", &["push_site", "ready_to_publish_folder"][..]),
        ("preview/commands.rs", &["deploy_site"][..]),
        ("plugins/plugin_install.rs", &["install_plugin", "update_plugin", "uninstall_plugin", "set_folder_trust", "refresh_slot_content", "sign_in_account"][..]),
        ("plugins/plugin_config.rs", &["install_builtin_channel", "uninstall_builtin_channel"][..]),
    ] {
        let src = std::fs::read_to_string(root.join(file)).unwrap();
        for command in commands {
            let body = fn_body(&src, command);
            let (_, after_admission) = body.split_once("require_runtime(").expect(command);
            assert!(!after_admission.contains("require_project_path("), "{command} must capture its folder before runtime admission");
            assert!(!after_admission.contains(".project_path()"), "{command} must not select the current folder after runtime admission");
        }
    }
    let src = std::fs::read_to_string(root.join("deploy.rs")).unwrap();
    assert!(fn_body(&src, "push_site_command_body").contains("state.publish_identity(&folder_path,"), "identity must belong to the admitted publish folder too");
}

/// Native callbacks need a live AppHandle; the startup fold is exercised
/// behaviorally in takeover_tests. Pin both callers to that tested owner.
#[test]
fn open_and_takeover_share_session_startup() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let takeover = std::fs::read_to_string(root.join("preview/takeover.rs")).unwrap();
    let runtime = fn_body(&takeover, "require_runtime");
    assert!(runtime.contains("start_local_session(app, &guard, session, StartupStage::Takeover).await?"));
    assert!(!runtime.contains("was_local"), "ownership alone does not mean startup completed");
    let startup = fn_body(&takeover, "start_local_session");
    assert!(startup.find("ensure_rebuild_worker").unwrap() < startup.find("start_sweep").unwrap());
    assert!(startup.contains("build_folder(") && startup.contains("stack_serving::watch("));
    let open = std::fs::read_to_string(root.join("system/utils/open.rs")).unwrap();
    assert!(fn_body(&open, "replace_folder_session").contains("StartupStage::Prepare"));
    assert!(fn_body(&open, "open_with_preview_window").contains("StartupStage::Opened"));
    assert!(!open.contains("stack_serving::watch(") && !open.contains("watch::start_sweep("));
}

/// Extract the body of `fn <name>` from Rust source by brace matching.
fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
    let sig = format!("fn {name}(");
    let start = src
        .find(&sig)
        .unwrap_or_else(|| panic!("`fn {name}` not found — was it renamed? Update this invariant."));
    let open = src[start..]
        .find('{')
        .unwrap_or_else(|| panic!("no body brace for `fn {name}`"))
        + start;
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    for i in open..bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open..=i];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces in `fn {name}`");
}

#[test]
fn announce_publish_receipt_delivers_live_and_does_not_only_enqueue() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/system/feedback_router.rs");
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let body = fn_body(&src, "announce_publish_receipt");

    assert!(
        body.contains("queue_workspace_feedback_and_ping"),
        "announce_publish_receipt must deliver through `queue_workspace_feedback_and_ping` \
         (pull-only workspace delivery): it ALWAYS enqueues the confirmation AND pings the \
         preview shell, so a live shell drains on the ping (post-mount case) and a booting/absent \
         shell catches up via its mount-time drain. Body was:\n{body}\n\n\
         A bare enqueue is never rendered: the queue is drained on surface MOUNT, so a publish \
         that finishes AFTER the mount lands in a queue nobody re-drains. \
         The ping — not `present_toast_feedback` — is what closes that window; do not revert to a \
         push/launcher deliverer, which would render a workspace result on the app's home surface."
    );
    assert!(
        !body.contains("enqueue_pending_feedback"),
        "announce_publish_receipt must NOT call `enqueue_pending_feedback` directly — that queue is \
         the APP-LEVEL / launcher queue (wrong scope: a publish receipt is about the open \
         folder, never the launcher) AND a bare enqueue is a dead drop (no ping, so a \
         post-mount publish is never re-drained). A publish receipt is workspace-scoped: route \
         it through `queue_workspace_feedback_and_ping`. Body was:\n{body}"
    );
}

#[test]
fn publish_receipt_announce_is_reachable_from_the_publish_path() {
    // The invariant above is worthless if nothing calls the function. Pin that
    // the deploy path actually announces, so a refactor cannot silently drop
    // the confirmation entirely.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/deploy.rs");
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(
        src.contains("announce_publish_receipt"),
        "deploy.rs must announce publish success; otherwise a successful publish shows no \
         confirmation at all."
    );
}
