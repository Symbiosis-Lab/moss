//! `moss-cli`'s `desktop.rs` lifts `PUBKEY_B64` from `tauri.conf.json`'s
//! `plugins.updater.pubkey` rather than reading it at runtime (that binary
//! carries no window system and no config loader) — nothing else pins the
//! two together, so a future rotation of one without the other would
//! silently make `moss desktop install` verify against a stale key.
//!
//! This test lives here, not in
//! `moss-cli/src/desktop_tests.rs`, which would have to climb `../../`
//! out of the crate to reach `tauri.conf.json`, which only exists in the
//! desktop tree, so a crate that builds from `open/` alone could never see
//! it. `crates/moss-desktop/` stays desktop-only after the flip, so the check moved
//! beside it instead.
//!
//! `moss-cli` ships a `[[bin]]` only, no lib target, so there is no public
//! API to call into for `PUBKEY_B64` — this reads the source text instead,
//! the same way `skill_package_paths_test.rs` and its siblings pin paths
//! inside prose that isn't compiled either.

use crate::open_crate;
use open_crate::open_crate_dir;

/// Pulls the string literal out of `const PUBKEY_B64: &str = "...";` in
/// `desktop.rs`'s source text.
fn extract_pubkey_b64(source: &str) -> &str {
    let needle = "const PUBKEY_B64: &str = \"";
    let start = source.find(needle).unwrap_or_else(|| {
        panic!("moss-cli/src/desktop.rs no longer declares `const PUBKEY_B64: &str = \"...\"` — did it move or rename?")
    }) + needle.len();
    let end = source[start..].find('"').expect("PUBKEY_B64 literal has a closing quote") + start;
    &source[start..end]
}

#[test]
fn the_pinned_pubkey_matches_tauri_conf_json() {
    let conf_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let conf_text = std::fs::read_to_string(&conf_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", conf_path.display()));
    let conf: serde_json::Value = serde_json::from_str(&conf_text).expect("tauri.conf.json parses");
    let conf_pubkey = conf["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("plugins.updater.pubkey is a string");

    let desktop_rs_path = open_crate_dir("moss-cli").join("src").join("desktop.rs");
    let desktop_rs = std::fs::read_to_string(&desktop_rs_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", desktop_rs_path.display()));
    let cli_pubkey = extract_pubkey_b64(&desktop_rs);

    assert_eq!(
        cli_pubkey, conf_pubkey,
        "moss-cli/src/desktop.rs's PUBKEY_B64 is stale against tauri.conf.json's \
         plugins.updater.pubkey — rotate both together"
    );
}
