//! Invariant: moss registers no system-wide hotkey.
//!
//! moss keeps running in the tray or menu bar after its window closes,
//! so a system-wide hotkey is taken from every other app for as
//! long as moss runs: a global Cmd+R / Ctrl+R made reload in the browser
//! refresh moss's preview instead. Keyboard shortcuts belong to moss's own
//! windows: an in-page keydown handler (`apps/desktop/app/app.ts`) or a menu
//! accelerator (`startup/app_menu.rs`), both of which the OS gives moss only
//! while it is the active app.
//!
//! Every system-wide hotkey in the Tauri stack goes through the `global-hotkey`
//! crate, which `tauri-plugin-global-shortcut` wraps, so the workspace lockfile
//! resolving neither closes the route the Tauri stack offers, including a
//! transitive arrival. A hotkey registered through raw OS calls would not
//! show here.

const FORBIDDEN: &[&str] = &["global-hotkey", "tauri-plugin-global-shortcut"];

fn forbidden_packages(lock_text: &str) -> Vec<&'static str> {
    FORBIDDEN
        .iter()
        .copied()
        .filter(|name| lock_text.lines().any(|l| l.trim() == format!("name = \"{name}\"")))
        .collect()
}

/// The shape the regression produces, plus a `global-hotkey-*` sibling that
/// matches by prefix only and must not count.
const PLUGIN_RESOLVED_FIXTURE: &str = r#"
[[package]]
name = "global-hotkey"
version = "0.7.0"

[[package]]
name = "global-hotkey-derive"
version = "0.1.0"

[[package]]
name = "tauri-plugin-global-shortcut"
version = "2.3.1"
"#;

#[test]
fn a_lockfile_with_the_plugin_is_positively_identified() {
    assert_eq!(
        forbidden_packages(PLUGIN_RESOLVED_FIXTURE),
        ["global-hotkey", "tauri-plugin-global-shortcut"]
    );
    assert!(forbidden_packages("[[package]]\nname = \"global-hotkey-derive\"\n").is_empty());
}

#[test]
fn the_workspace_lockfile_resolves_no_global_hotkey_crate() {
    let lock = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let text = std::fs::read_to_string(&lock).expect("read workspace Cargo.lock");
    let found = forbidden_packages(&text);
    assert!(
        found.is_empty(),
        "Cargo.lock resolves {found:?}: that registers a system-wide hotkey, which takes the key \
         from every other app while moss sits in the tray. Bind the key in moss's own window \
         (app.ts keydown, or a menu accelerator in startup/app_menu.rs) instead."
    );
}
