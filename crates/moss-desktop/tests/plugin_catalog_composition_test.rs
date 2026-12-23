//! One catalog call, four kinds of row.
//!
//! The unit tests beside `registry.rs` each drive one step of the composition
//! with a hand-built `Vec<AvailablePlugin>`. What they cannot see is the
//! ORDER: every defect this file guards against was a step reading state a
//! later step writes. So this asks the real entry point, once, with a
//! published index and a vault on disk, and looks at what came out.
//!
//! Its own test binary because [`enforce::publish`] replaces a process-wide
//! snapshot — see the header of `plugin_catalog_update_test.rs`.

use std::fs;
use std::path::Path;

use moss::plugins::install::registry_client::cache::CachedRegistry;
use moss::plugins::install::registry_client::enforce::{self, Refusal};
use moss::plugins::install::registry_client::index::{accept_index, accept_revoked};
use moss::plugins::registry::{self, PluginOrigin};

/// A plugin folder written by hand — `install_plugin` would refuse the very
/// manifest this test needs on disk.
fn install_by_hand(root: &Path, id: &str, version: &str, floor: Option<&str>) {
    let dir = root.join(".moss").join("plugins").join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.js"), "export default {};").unwrap();
    let floor = floor.map(|f| format!(r#","min_moss_version":"{f}""#)).unwrap_or_default();
    fs::write(
        dir.join("manifest.json"),
        format!(
            r#"{{"name":"{id}","version":"{version}","entry":"index.js","capabilities":["syndicate"]{floor}}}"#
        ),
    )
    .unwrap();
}

#[test]
fn the_catalog_offers_what_it_can_install_and_explains_what_it_cannot_run() {
    moss::plugins::bundled_embed::seed();
    let tmp = tempfile::tempdir().unwrap();
    let vault = tmp.path().to_str().unwrap().to_string();

    // Installed, published, and unrunnable here — which is what a moss
    // DOWNGRADE looks like from the catalog's side: install refused this floor
    // when it was asked, and then the host got older underneath it. (A plugin
    // that is neither bundled nor published gets a row from the folder read —
    // `plugin_consent_test` covers that one.)
    install_by_hand(tmp.path(), "downgraded", "1.0.0", Some("99.0.0"));

    let index = accept_index(
        r#"{"schema_version":1,"serial":1,"entries":[
             {"type":"plugin","id":"stranger","display_name":"Stranger","version":"1.0.0",
              "download_url":"https://example.invalid/stranger.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
             {"type":"plugin","id":"toonew","display_name":"Too New","version":"2.0.0",
              "min_moss_version":"99.0.0",
              "download_url":"https://example.invalid/toonew.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
             {"type":"plugin","id":"withdrawn","display_name":"Withdrawn","version":"3.0.0",
              "download_url":"https://example.invalid/withdrawn.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
             {"type":"plugin","id":"github","display_name":"GitHub","version":"99.0.1",
              "download_url":"https://example.invalid/github.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
             {"type":"plugin","id":"downgraded","display_name":"Downgraded","version":"1.0.0",
              "min_moss_version":"99.0.0",
              "download_url":"https://example.invalid/downgraded.zip",
              "sha256":"0000000000000000000000000000000000000000000000000000000000000000"}]}"#,
        0,
    )
    .unwrap();
    let revoked = accept_revoked(
        r#"{"schema_version":1,"serial":1,"revocations":[
             {"id":"withdrawn","versions":["3.0.0"],"reason":"leaked reader email addresses"}]}"#,
        0,
        0,
    )
    .unwrap();
    enforce::publish(CachedRegistry {
        index: Some(index),
        revoked: Some(revoked),
        ..CachedRegistry::default()
    });

    let rows = registry::get_available_plugins_with_status(&vault);
    let find = |id: &str| rows.iter().find(|p| p.id == id);

    let stranger = find("stranger").expect("a published id moss does not ship is an offer");
    assert_eq!(stranger.origin, PluginOrigin::Registry);
    assert_eq!(stranger.version, "1.0.0", "the version the user would get");
    assert!(!stranger.installed);
    assert_eq!(stranger.refusal, None);

    assert!(
        find("toonew").is_none(),
        "a tile whose only affordance is an install this moss would refuse is not drawn"
    );

    // The row the floor check cannot drop, because dropping it would leave a
    // plugin that does not load with nowhere to uninstall it from.
    let sideload = find("downgraded").expect("an installed plugin always has a row");
    assert!(sideload.installed);
    let refusal = sideload.refusal.clone().expect("and it says why it stopped");
    assert!(
        matches!(&refusal, Refusal::Incompatible { needs, .. } if needs == "99.0.0"),
        "the loader's own sentence, not a paraphrase, and not a withdrawal: {refusal:?}"
    );
    assert!(
        registry::channel_is_listed(sideload, false),
        "silence here is a plugin that stopped working with nothing on screen"
    );

    // A withdrawal the user does not have is not an offer either: that tile
    // says a plugin you never installed stopped working, and does nothing on
    // click. This leg lives here rather than in a unit test because it needs
    // a published `revoked.json` — the drop asks the kill list itself.
    assert!(find("withdrawn").is_none(), "no tile for a withdrawal nobody has");

    // A plugin moss ships is drawn from the bytes in the binary, and the floor
    // it declares is the binary's to vouch for. Its published entry does not
    // become a second row — and with nothing in the folder it is not an update
    // offer either, however far ahead the registry has moved. Nothing is
    // installed here to update; this tile's click installs.
    let github = find("github").expect("github is bundled");
    assert_eq!(github.origin, PluginOrigin::Bundled);
    assert_eq!(github.refusal, None);
    assert!(!github.installed);
    assert_eq!(
        github.update_available, None,
        "an offer needs a manifest in the folder to measure the published version against"
    );
}
