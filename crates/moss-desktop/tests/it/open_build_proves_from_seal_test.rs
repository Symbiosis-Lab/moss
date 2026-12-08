//! Opening a folder starts a watch session, and its first build must be allowed
//! to prove from the last seal what changed since (`BuildTrigger::Unobserved`),
//! as `moss preview` does. With `Full`, every open renders every page, even when
//! nothing changed or one page was edited while the app was closed.
//!
//! `build_folder` needs a live `AppHandle`, which these tests do not build (see
//! `folder_session_replace_wiring_invariant_test.rs`), so this checks the wiring;
//! moss-build's `proved_trigger_test` covers what `Unobserved` proves.

use std::fs;
use std::path::PathBuf;

fn build_folder_body() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/build_shell.rs");
    let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let start = src.find("pub async fn build_folder(").expect("build_folder is in build_shell.rs");
    let rest = &src[start..];
    let end = rest[1..].find("\npub ").map_or(rest.len(), |i| i + 1);
    rest[..end].to_string()
}

#[test]
fn opening_a_folder_builds_with_the_unobserved_trigger() {
    let body = build_folder_body();
    assert_eq!(body.matches("run_pipeline(PipelineConfig").count(), 1, "build_folder runs one pipeline");
    assert!(body.contains("trigger: BuildTrigger::Unobserved,"), "the open build proves from the last seal");
    assert!(!body.contains("BuildTrigger::Full"), "the open build never forces a full render");
}
