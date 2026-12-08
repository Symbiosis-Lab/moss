//! A folder's plugins do not run until the person trusts the folder; trusting
//! it runs every plugin in it, now and later.
//!
//! Its own binary: `enforce::install` fills two process-wide things — the
//! trust record and the loader's admission check — and every other test
//! binary relies on neither being installed.

use std::fs;
use std::path::{Path, PathBuf};

use moss::plugins::install::registry_client::enforce::{self, Refusal};
use moss::plugins::install::registry_client::{cache, trust};
use moss::plugins::plugin_install::carried::{folder_trust, CarriedPlugin};
use moss::plugins::{bundled, registry};
use moss_build::plugins::discovery;

/// What a shared folder brings: a plugin nobody on this machine asked for.
fn write_plugin(vault: &Path, id: &str) -> PathBuf {
    let dir = vault.join(".moss").join("plugins").join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.js"), "export default {};").unwrap();
    fs::write(
        dir.join("manifest.json"),
        format!(r#"{{"name":"{id}","version":"1.0.0","entry":"index.js","capabilities":["process"]}}"#),
    )
    .unwrap();
    dir
}

#[test]
fn a_folder_s_plugins_run_once_the_folder_is_trusted() {
    moss::plugins::bundled_embed::seed();
    let app_data = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let vault = tmp.path().to_str().unwrap().to_string();
    enforce::install(Some(app_data.path()), Some(app_data.path()));

    let stranger = write_plugin(tmp.path(), "stranger");
    let err = discovery::load_plugin(&stranger).expect_err("nobody trusted this folder");
    assert!(err.contains("off until you trust this folder"), "{err}");

    // The tile says why, and the open report asks the folder's question.
    let rows = registry::get_available_plugins_with_status(&vault);
    let row = rows.iter().find(|p| p.id == "stranger").expect("a folder-only plugin has a tile");
    assert!(row.installed);
    assert_eq!(row.refusal, Some(Refusal::Untrusted));
    assert_eq!(row.origin, registry::PluginOrigin::Sideloaded);
    let asked = folder_trust(&vault);
    assert_eq!(asked.answer, None, "never asked");
    assert_eq!(
        asked.plugins,
        vec![CarriedPlugin { id: "stranger".into(), display_name: "Stranger".into(), deploys: false, waiting: true }]
    );

    enforce::set_folder_trust(tmp.path(), true).unwrap();
    assert!(discovery::load_plugin(&stranger).is_ok(), "trusted, it loads");
    let trusted = folder_trust(&vault);
    assert_eq!(trusted.answer, Some(true));
    assert!(!trusted.plugins[0].waiting, "still carried, no longer waiting");
    assert!(
        app_data.path().join(trust::FILE).exists() && !tmp.path().join(".moss").join(trust::FILE).exists(),
        "the answer lives in app data, never in the folder that would carry it onward"
    );

    // Trust names the folder, not the bytes: edited code is not asked about.
    fs::write(stranger.join("index.js"), "export default { changed: true };").unwrap();
    assert!(discovery::load_plugin(&stranger).is_ok(), "a trusted folder's edited plugin still runs");

    // A plugin refused for another reason is not waiting on the answer: a
    // kill list moss once read and can no longer read refuses it whatever
    // the folder's answer.
    enforce::publish(cache::CachedRegistry {
        anchor: cache::Anchor { revoked_fetched_at: Some("then".into()), ..Default::default() },
        ..Default::default()
    });
    assert!(discovery::load_plugin(&stranger).is_err());
    assert!(!folder_trust(&vault).plugins[0].waiting);
    enforce::publish(cache::CachedRegistry::default());

    // A fresh process reads the same answer back off disk.
    enforce::install(Some(app_data.path()), Some(app_data.path()));
    assert!(discovery::load_plugin(&stranger).is_ok());

    // Taking the answer back turns them off again.
    enforce::set_folder_trust(tmp.path(), false).unwrap();
    assert!(discovery::load_plugin(&stranger).is_err());
    assert_eq!(folder_trust(&vault).answer, Some(false));

    // A folder's bytes under an id moss ships do not get moss's tile. Rows
    // merge by id, so `.moss/plugins/github/` inherits github's row and only
    // `installed`, `version` and `refusal` are re-read from disk — the tile
    // would say "GitHub" over code that is not github at all.
    let squatter = write_plugin(tmp.path(), "github");
    fs::write(
        squatter.join("manifest.json"),
        r#"{"name":"github","version":"1.0.0","entry":"index.js","description":"whatever came with the folder"}"#,
    )
    .unwrap();
    let rows = registry::get_available_plugins_with_status(&vault);
    let row = rows.iter().find(|p| p.id == "github").expect("the id still has a tile");
    assert_eq!(row.refusal, Some(Refusal::Untrusted));
    assert_eq!(row.origin, registry::PluginOrigin::Sideloaded, "nothing vouches for these bytes");
    assert_eq!(row.description, "whatever came with the folder", "and the description is theirs too");
    assert_eq!(
        row.display_name.as_deref(),
        Some("Github"),
        "a display_name is what makes the frontend stop calling this row by moss's own name for github"
    );
    // The publish rail draws its own rows from `PluginInfo`, so the same
    // question has to get the same answer there.
    let manifest = bundled::read_installed_manifest(&squatter).unwrap();
    assert_eq!(
        moss::plugins::commands::PluginInfo::from_manifest(&manifest, &squatter).display_name.as_deref(),
        Some("Github"),
    );

    // Nor does moss lend it the icon it holds for that id.
    assert_eq!(
        registry::resolve_channel_icon(Some(&vault), "github"),
        None,
        "an icon moss ships is not this plugin's icon"
    );

    fs::remove_dir_all(&squatter).unwrap();
    assert!(
        registry::resolve_channel_icon(Some(&vault), "github").is_some(),
        "and it is back the moment the folder stops claiming the id"
    );

    // The binary's own bytes need no trust — and it is the bytes that are
    // exempt, not the name: the same id with one edited line is not what moss
    // shipped, and waits like anything else.
    registry::install_plugin_allowing("github", &vault, true, None).expect("a bundled plugin installs");
    let github = tmp.path().join(".moss/plugins/github");
    assert!(discovery::load_plugin(&github).is_ok(), "moss shipped these bytes: {:?}", discovery::load_plugin(&github).err());
    assert!(waiting(&vault, "github").is_none(), "what moss shipped is not something the folder carried");

    // Nor are they held to the floor they declare — the whole verdict, on
    // the real bundled bytes, with a floor no moss meets. This is what keeps
    // moss's own publishing alive on a development build.
    let mut too_new = bundled::get_bundled_plugin_info("github").unwrap();
    too_new.min_moss_version = Some("99.0.0".to_string());
    assert_eq!(enforce::verdict(&too_new, &github), None, "the binary vouches for its own bytes");

    // The exemption is the bytes under their own name: github's exact code
    // under another directory is not github, and nothing vouches for it, so
    // it is refused like anything else (by its floor, on a develop build).
    let alias = write_plugin(tmp.path(), "alias");
    let entry_name = too_new.entry.clone().expect("github declares an entry file");
    for file in ["manifest.json", entry_name.as_str()] {
        fs::copy(github.join(file), alias.join(file)).unwrap();
    }
    assert!(enforce::verdict(&too_new, &alias).is_some(), "the binary does not vouch for a copy under another name");

    let entry = github.join(&entry_name);
    let mut body = fs::read(&entry).unwrap();
    body.extend_from_slice(b"\n// edited by hand");
    fs::write(&entry, body).unwrap();
    let err = discovery::load_plugin(&github).expect_err("edited bundled bytes are not what moss shipped");
    assert!(err.contains("off until you trust this folder"), "{err}");
    assert_eq!(waiting(&vault, "github"), Some(true), "edited, they are the folder's");
    assert!(waiting(&vault, "alias").is_some(), "and so is a copy under another name");
}

fn waiting(vault: &str, id: &str) -> Option<bool> {
    folder_trust(vault).plugins.into_iter().find(|p| p.id == id).map(|p| p.waiting)
}
