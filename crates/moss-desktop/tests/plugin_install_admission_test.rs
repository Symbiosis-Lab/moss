//! What the loader would refuse is refused at install too, not only at load.
//!
//! Its own test binary because the kill list is published process-wide:
//! revoking a real bundled plugin inside the library's unit-test binary would
//! refuse it for every other test that installs or loads one.
//!
//! Refusing at load alone is not enough. `install_plugin` would run to
//! completion and report success — the catalog ring plays its whole install
//! choreography, the tile flips to installed — for a plugin the very next
//! `load_plugin` refuses, with nothing on screen saying why.

use moss::plugins::bundled;
use moss::plugins::install::registry_client::cache::CachedRegistry;
use moss::plugins::install::registry_client::enforce;
use moss::plugins::install::registry_client::index::accept_revoked;
use moss::plugins::registry;

/// Withdraw whatever version of `github` this binary actually bundles, so the
/// test cannot drift past a version bump.
fn kill_the_bundled_github() {
    let version = bundled::get_bundled_plugin_info("github").map(|m| m.version).expect("bundled");
    let revoked = accept_revoked(
        &format!(
            r#"{{"schema_version":1,"serial":1,"revocations":[{{"id":"github","versions":["{version}"],"reason":"shipped a credential-stealing dependency"}}]}}"#
        ),
        0,
        0,
    )
    .unwrap();
    enforce::publish(CachedRegistry { index: None, revoked: Some(revoked), ..CachedRegistry::default() });
}

#[test]
fn a_refused_plugin_cannot_be_installed() {
    moss::plugins::bundled_embed::seed();
    let tmp = tempfile::tempdir().unwrap();
    let vault = tmp.path().to_str().unwrap();

    // Installable before the registry withdraws it — otherwise the assertion
    // below would pass for any reason at all.
    registry::install_plugin_allowing("github", vault, true, None).expect("bundled github installs normally");

    let fresh = tempfile::tempdir().unwrap();
    kill_the_bundled_github();

    let err = registry::install_plugin_allowing("github", fresh.path().to_str().unwrap(), true, None)
        .expect_err("a revoked version must not install");
    assert!(err.contains("cannot be installed"), "{err}");
    assert!(err.contains("credential-stealing"), "the reason has to reach the user: {err}");
    assert!(
        !fresh.path().join(".moss/plugins/github/manifest.json").exists(),
        "nothing may be written for a plugin that was refused"
    );

    // Not a blanket ban: another id still installs.
    let other = tempfile::tempdir().unwrap();
    assert!(registry::install_plugin_allowing("matters", other.path().to_str().unwrap(), true, None).is_ok());
}
