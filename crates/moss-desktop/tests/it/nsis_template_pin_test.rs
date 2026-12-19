//! `crates/moss-desktop/windows/installer.nsi` is a fork of the NSIS template inside
//! @tauri-apps/cli. Its header names the CLI version it was forked from; a CLI
//! upgrade that leaves the header behind fails here, so the fork is re-synced
//! from the new base (and its "moss:" changes re-applied) instead of drifting.

use std::path::Path;

fn repo_file(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap();
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

#[test]
fn the_nsis_template_is_forked_from_the_pinned_tauri_cli() {
    let package = repo_file("package.json");
    let cli = package
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"@tauri-apps/cli\": \""))
        .and_then(|rest| rest.split('"').next())
        .expect("package.json pins @tauri-apps/cli");
    let template = repo_file("crates/moss-desktop/windows/installer.nsi");
    let forked = format!("forked from tauri-cli {cli}\n");
    assert!(
        template.contains(&forked),
        "installer.nsi is not forked from @tauri-apps/cli {cli}: re-sync it from \
         crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi at tag tauri-cli-v{cli}, \
         re-apply every \"moss:\" change, and update its header"
    );
}
