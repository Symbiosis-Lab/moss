//! Source invariants for the chrome reconciler.
//!
//! (1) Native chrome primitives are CALLED only from `system/window_chrome.rs`
//!     (the applicator). Defs live in `system/window_chrome.rs`
//!     (`set_traffic_lights_inset_for_window`) or
//!     `system/utils/chrome.rs` (opacity/corner/hidden-title;
//!     `system/utils.rs` is the re-export shim, whose `pub use` lines also
//!     name the primitives) — all three are ALLOWED. Mirrors
//!     `window_invariant_test` (which forbids `.destroy()` on main outside the controller).
//! (2) `reconcile_chrome` is wired into `lib.rs`'s window-event handler, so the
//!     fullscreen-transition reconcile (the bug fix's reachability) can't be
//!     silently deleted while the primitive-grep stays green.

use std::fs;
use std::path::Path;

const PRIMITIVES: &[&str] = &[
    "set_window_opaque",
    "set_window_corner_radius",
    "set_traffic_lights_inset_for_window",
    "reapply_hidden_title",
    "neutralize_native_titlebar",
];
const ALLOWED: &[&str] = &["utils.rs", "chrome.rs", "window_chrome.rs"];

#[test]
fn chrome_primitives_are_called_only_from_the_reconciler() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut violations = Vec::new();
    visit(&src, &mut |path, contents| {
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if ALLOWED.contains(&fname) { return; }
        for (lineno, line) in contents.lines().enumerate() {
            let code = line.split("//").next().unwrap_or(""); // ignore line comments
            for prim in PRIMITIVES {
                if code.contains(prim) {
                    violations.push(format!("{}:{}  {}", path.display(), lineno + 1, line.trim()));
                }
            }
        }
    });
    assert!(violations.is_empty(),
        "Chrome primitives must only be called via reconcile_chrome in window_chrome.rs. \
         Stray call sites:\n{}", violations.join("\n"));
}

#[test]
fn reconcile_chrome_is_wired_to_the_window_event_handler() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let contents = fs::read_to_string(&lib).expect("read lib.rs");
    assert!(contents.contains("reconcile_chrome"),
        "lib.rs must call reconcile_chrome in on_window_event — the fullscreen \
         transition reconcile is what makes the half-fullscreen bug unreachable.");
}

/// (3) The traffic-light inset must be LEVEL-TRIGGERED, not only edge-triggered:
/// AppKit re-lays-out the standard window buttons on any deferred titlebar
/// layout pass (observed landing ~200ms AFTER the folder-switch prewarm's
/// reconcile), so `set_traffic_lights_inset_for_window` must install
/// frame-drift observers that put the buttons back. This gate keeps the heal
/// from being silently deleted (it is unreachable by unit tests — AppKit
/// runtime behavior; verify on-device).
#[test]
fn traffic_light_inset_installs_frame_drift_observers() {
    let contents = native_chrome_source();
    for needle in [
        "NSViewFrameDidChangeNotification",
        "setPostsFrameChangedNotifications",
    ] {
        assert!(
            contents.contains(needle),
            "platform/macos/traffic_light_inset.rs must keep the level-triggered \
             traffic-light drift heal (missing `{needle}`) — without it, any \
             deferred AppKit titlebar layout pass resets the buttons to the \
             macOS default until the next window resize."
        );
    }
}

/// The titlebar-decoration quieting must heal on the SAME deferred AppKit
/// layout pass as the traffic lights, not only on the edges `reconcile_chrome`
/// can see. `isHidden` on `_NSTitlebarDecorationView` is a value AppKit also
/// writes, so this is the identical two-writer shape the chrome owner exists to prevent —
/// dropping the heal leaves the buttons re-asserting while the top-edge
/// hairline quietly comes back in dark theme.
#[test]
fn native_titlebar_quieting_heals_on_the_same_drift_pass_as_the_buttons() {
    let contents = native_chrome_source();
    let drift_block = contents
        .split("RcBlock::new")
        .nth(1)
        .expect("traffic_light_inset.rs must keep the traffic-light drift observer block");
    // CODE only. The block is now bounded by a second `RcBlock::new` whose
    // preceding comment names `quiet_native_titlebar_now` in prose — without
    // this strip, deleting the real call leaves the gate green (mutation-checked),
    // which is precisely the failure a text gate exists to avoid.
    let drift_code: String = drift_block
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        drift_code.contains("quiet_native_titlebar_now"),
        "the drift observer must re-quiet the native titlebar alongside \
         apply_traffic_light_inset_now — otherwise the deferred titlebar layout \
         pass (panel prewarm, ~200ms after the last reconcile, with no Resized \
         behind it) restores the top-edge highlight and nothing heals it."
    );
}

/// (4) The WorkspaceClose resource teardown must be REGISTRY-scoped, never
/// active-project-scoped: an in-flight folder switch mutates
/// `AppState.project` before it mounts, so keying teardown by the "current"
/// project can tear down a never-mounted folder and leak the mounted one's
/// watcher + preview server past close.
#[test]
fn workspace_close_teardown_never_keys_resources_by_active_project() {
    let shutdown = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/system/shutdown.rs");
    let contents = fs::read_to_string(&shutdown).expect("read shutdown.rs");
    let start = contents
        .find("fn teardown_workspace_resources")
        .expect("teardown_workspace_resources exists");
    let rest = &contents[start..];
    let end = rest[1..].find("\nfn ").map(|i| i + 1).unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(
        !body.contains("project_path"),
        "teardown_workspace_resources must tear down what is REGISTERED \
         (session registry / watcher map / server map), never what AppState \
         says is the active project."
    );
}

/// The native half of the chrome owner — where the AppKit observers live.
/// Split out of `window_chrome.rs` (it outgrew
/// the prod-line ratchet); both drift gates follow the code.
fn native_chrome_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/platform/macos/traffic_light_inset.rs");
    fs::read_to_string(&path).expect("read platform/macos/traffic_light_inset.rs")
}

fn visit(dir: &Path, f: &mut impl FnMut(&Path, &str)) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() { visit(&path, f); }
        else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            if let Ok(contents) = fs::read_to_string(&path) { f(&path, &contents); }
        }
    }
}
