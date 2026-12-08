//! The pin is a `StackContribution` the caller resolves from the plugin's declaration.
//! What it covers is the WIRING:
//! that `staged_install` asks about the pin it was given at all. The receipt
//! round-trip and the stale-pin rule are `stale_against_pin`'s own rules,
//! tested one crate down in `receipt_tests.rs` — restating them here would
//! grow the suite without covering a line this one doesn't already reach.

use super::*;
use crate::system::stack_install::{staged_app_path, InstalledStamp, Origin, StackContribution};
use moss_build::plugins::contributions::stack::StackSource;
use tempfile::TempDir;

fn declared_pin(version: &str) -> StackContribution {
    StackContribution {
        id: "onionpress".to_string(),
        display_name: None,
        version: version.to_string(),
        sources: vec![StackSource::Download {
            platform: None,
            url: "https://example.invalid/onionpress.dmg".to_string(),
            sha256: Some("b".repeat(64)),
            archive_format: "dmg".to_string(),
            executable: None,
        }],
        start: vec![],
        stop: vec![],
        uninstall: vec![],
        recover: vec![],
        self_heal_grace_secs: None,
        preserve_on_uninstall: vec![],
        hooks: Default::default(),
    }
}

#[test]
fn a_staged_install_is_an_update_when_the_declared_pin_moved() {
    let dir = TempDir::new().expect("tempdir");
    let stack_dir = dir.path();
    std::fs::create_dir_all(staged_app_path(stack_dir)).expect("create staged .app");

    // Stamp the install with a version/sha256 that cannot match the pin this
    // build declares — whatever the pin says, this stamp is behind it.
    let stale_stamp = InstalledStamp::at_bringup(
        "0.0.0-stale-for-test".to_string(),
        "0".repeat(64),
        Origin::Pinned,
    );
    write_installed_stamp(stack_dir, &stale_stamp);

    let pin = declared_pin("v9.9.9-newer-than-the-stamp");
    assert_ne!(pin.version, "0.0.0-stale-for-test");

    let staged = staged_install(stack_dir, Some(&pin));
    assert!(staged.installed);
    assert_eq!(staged.installed_version.as_deref(), Some("0.0.0-stale-for-test"));
    assert!(
        staged.update_available,
        "declared pin {} moved past the stamped install",
        pin.version
    );
}
