//! Installing a plugin from bytes that came over the network.
//!
//! Against a local mock origin, never the real registry: a test that depends on GitHub being up is
//! a test that fails for reasons unrelated to moss.
//!
//! Its own test binary because it publishes a kill list, which is
//! process-wide.

use std::fs;
use std::io::Write;
use std::path::Path;

use moss::plugins::install::registry_client::cache::CachedRegistry;
use moss::plugins::install::registry_client::index::{accept_revoked, IndexEntry};
use moss::plugins::install::registry_client::{artifact, enforce, receipt};
use moss::plugins::plugin_install::carried;
use moss_build::plugins::types::PluginManifest;

fn plugin_zip(name: &str, version: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut buffer = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buffer));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("manifest.json", options).unwrap();
        write!(
            zip,
            r#"{{"name":"{name}","version":"{version}","entry":"index.js","capabilities":["syndicate"]}}"#
        )
        .unwrap();
        zip.start_file("index.js", options).unwrap();
        write!(zip, "export default {{ version: '{version}' }};").unwrap();
        for (path, body) in extra {
            zip.start_file(*path, options).unwrap();
            write!(zip, "{body}").unwrap();
        }
        zip.finish().unwrap();
    }
    buffer
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn entry_for(id: &str, version: &str, url: String, sha256: String) -> IndexEntry {
    serde_json::from_value(serde_json::json!({
        "type": "plugin",
        "id": id,
        "display_name": id,
        "version": version,
        "download_url": url,
        "sha256": sha256,
    }))
    .unwrap()
}

fn installed_manifest(vault: &Path, id: &str) -> PluginManifest {
    let raw = fs::read_to_string(vault.join(".moss/plugins").join(id).join("manifest.json"))
        .expect("the plugin is installed");
    PluginManifest::parse(&raw).unwrap()
}

/// One test, not five. The kill list published below is process-wide, so the
/// refusal case has to run after the success cases in the same test rather
/// than beside them in another.
#[test]
fn a_published_plugin_installs_from_verified_bytes_and_keeps_what_it_wrote() {
    let mut server = mockito::Server::new();
    let vault = tempfile::tempdir().unwrap();
    let archives = tempfile::tempdir().unwrap();
    let app_data = tempfile::tempdir().unwrap();
    let project = vault.path().to_str().unwrap();
    // With a trust record, so the install below has to trust the folder —
    // without one nothing is ever refused as untrusted and the assertion
    // would pass for want of a gate.
    enforce::install(Some(app_data.path()), Some(app_data.path()));

    // `lib/old-helper.js` is here so 1.1.0 can drop it: an update that carried
    // every unmatched file forward would restore code the new version deleted,
    // and without this the assertion below would pass for want of a file.
    let v1 = plugin_zip("stranger", "1.0.0", &[("lib/old-helper.js", "export const gone = 1;")]);
    let mock_v1 = server
        .mock("GET", "/stranger-1.0.0.zip")
        .with_body(v1.clone())
        .create();
    let entry_v1 = entry_for(
        "stranger",
        "1.0.0",
        format!("{}/stranger-1.0.0.zip", server.url()),
        sha256_hex(&v1),
    );

    let installed = artifact::install_into(&entry_v1, project, archives.path())
        .expect("a plugin nobody has withdrawn installs");
    assert_eq!(installed, "1.0.0");
    mock_v1.assert();
    assert_eq!(installed_manifest(vault.path(), "stranger").version, "1.0.0");

    // The download records nothing. The install is the folder's answer only
    // when the folder was never asked and carries nothing else moss did not
    // ship, and then the plugin runs without a question.
    let stranger = || (installed_manifest(vault.path(), "stranger"), vault.path().join(".moss/plugins/stranger"));
    let (manifest, dir) = stranger();
    assert_eq!(enforce::verdict(&manifest, &dir), Some(enforce::Refusal::Untrusted), "the download trusts nothing");
    carried::trust_on_first_install(project, "stranger");
    let (manifest, dir) = stranger();
    assert_eq!(enforce::verdict(&manifest, &dir), None, "an install into a folder carrying nothing else trusts it");

    let shared = tempfile::tempdir().unwrap();
    for id in ["stranger", "helper"] {
        let dir = shared.path().join(".moss/plugins").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.js"), "export default {};").unwrap();
        fs::write(dir.join("manifest.json"), format!(r#"{{"name":"{id}","version":"1.0.0","entry":"index.js"}}"#)).unwrap();
    }
    carried::trust_on_first_install(shared.path().to_str().unwrap(), "stranger");
    assert_eq!(enforce::folder_answer(shared.path()), None, "a folder carrying another plugin is asked, not trusted by the install");

    // The receipt names the exact bytes, and it is what tells a later moss
    // that these did not come from the binary.
    let receipt = receipt::read(&vault.path().join(".moss/plugins/stranger"))
        .expect("a completed remote install leaves a receipt");
    assert_eq!(receipt.sha256, sha256_hex(&v1));
    assert_eq!(receipt.version, "1.0.0");

    // What the plugin wrote for itself: its settings, and the record of work
    // it has already published. Nothing in any archive puts these there, and
    // an update that lost them would re-syndicate everything.
    let plugin_dir = vault.path().join(".moss/plugins/stranger");
    fs::write(plugin_dir.join("config.toml"), "token = \"kept\"\n").unwrap();
    fs::create_dir_all(plugin_dir.join("data")).unwrap();
    let its_own = plugin_dir.join("data/syndicated.json");
    fs::write(&its_own, r#"{"posted":["a"]}"#).unwrap();
    // Not a name moss knows. The host API lets a plugin write any path under
    // its own directory, and the shipped matters plugin keeps its login state
    // in exactly this one — an update that decided what to keep from a list of
    // names moss had thought of would log the user out.
    fs::write(plugin_dir.join("auth-state.json"), r#"{"token":"real"}"#).unwrap();

    // --- the hash is the identity, and a body that does not match it is not
    // installed however well-formed it is ---
    let impostor = plugin_zip("stranger", "2.0.0", &[]);
    // `expect_at_least`, because the downloader retries a body that fails its
    // hash — the point being that no number of retries turns it into an
    // install.
    server
        .mock("GET", "/stranger-2.0.0.zip")
        .with_body(impostor)
        .expect_at_least(1)
        .create();
    let lying_entry = entry_for(
        "stranger",
        "2.0.0",
        format!("{}/stranger-2.0.0.zip", server.url()),
        sha256_hex(b"not what is served"),
    );
    let err = artifact::install_into(&lying_entry, project, archives.path())
        .expect_err("bytes that do not match the pinned hash must not install");
    assert!(err.to_lowercase().contains("sha256") || err.to_lowercase().contains("hash"), "{err}");
    assert_eq!(
        installed_manifest(vault.path(), "stranger").version,
        "1.0.0",
        "a refused install leaves the working copy alone"
    );

    // --- an id the archive does not agree with is a registry that has come
    // apart, and installing it would install one plugin under another's name ---
    let mislabelled = plugin_zip("someone-else", "3.0.0", &[]);
    server
        .mock("GET", "/mislabelled.zip")
        .with_body(mislabelled.clone())
        .create();
    let mismatch = entry_for(
        "stranger",
        "3.0.0",
        format!("{}/mislabelled.zip", server.url()),
        sha256_hex(&mislabelled),
    );
    let err = artifact::install_into(&mismatch, project, archives.path())
        .expect_err("the entry and the archive must describe the same plugin");
    assert!(err.contains("someone-else"), "{err}");
    // The refused archive was unpacked somewhere before it was judged. Wherever
    // that is, it must not be a place a scanner loads from: they load any
    // directory holding a manifest.json and do not care what it is called, so
    // an archive staged under `.moss/plugins/` is a plugin nobody admitted for
    // as long as the verdict takes — and forever if the process dies first.
    assert_eq!(
        loadable_plugin_dirs(vault.path()),
        vec!["stranger".to_string()],
        "a refused archive is not loadable anywhere under .moss/plugins"
    );
    assert_eq!(
        installed_manifest(vault.path(), "stranger").version,
        "1.0.0",
        "and it did not land on top of the install that was already there"
    );
    assert!(
        !staging_holds_anything(vault.path()),
        "a refused install leaves no staging behind"
    );

    // --- an update replaces the code and keeps the plugin's own files ---
    let v2 = plugin_zip("stranger", "1.1.0", &[("lib/helper.js", "export const x = 1;")]);
    server.mock("GET", "/stranger-1.1.0.zip").with_body(v2.clone()).create();
    let entry_v2 = entry_for(
        "stranger",
        "1.1.0",
        format!("{}/stranger-1.1.0.zip", server.url()),
        sha256_hex(&v2),
    );
    artifact::install_into(&entry_v2, project, archives.path()).expect("an update installs");

    assert_eq!(installed_manifest(vault.path(), "stranger").version, "1.1.0");
    assert!(
        vault.path().join(".moss/plugins/stranger/lib/helper.js").exists(),
        "a nested path in the archive lands"
    );
    assert_eq!(
        fs::read_to_string(&its_own).unwrap(),
        r#"{"posted":["a"]}"#,
        "an update must not throw away what the plugin wrote"
    );
    assert_eq!(
        fs::read_to_string(plugin_dir.join("config.toml")).unwrap(),
        "token = \"kept\"\n",
        "an update keeps the settings the user gave the old version"
    );
    assert!(
        !plugin_dir.join("lib/old-helper.js").exists(),
        "and does not resurrect code the new version removed"
    );
    assert_eq!(
        fs::read_to_string(plugin_dir.join("auth-state.json")).unwrap(),
        r#"{"token":"real"}"#,
        "a file only the plugin knew the name of survives too"
    );
    // The two halves are one rule, and the receipt is what makes it decidable:
    // `lib/old-helper.js` is in 1.0.0's list, `auth-state.json` is in nobody's.
    let receipt = receipt::read(&plugin_dir).expect("the update leaves its own receipt");
    let delivered = receipt.files.expect("and records what it laid down");
    assert!(
        delivered.contains(&"lib/helper.js".to_string())
            && !delivered.contains(&"auth-state.json".to_string()),
        "the receipt records what the archive brought, not what it found: {delivered:?}"
    );
    assert!(!staging_holds_anything(vault.path()), "staging is not left behind");
    assert_eq!(
        loadable_plugin_dirs(vault.path()),
        vec!["stranger".to_string()],
        "one directory with a manifest, not a displaced copy beside it"
    );

    // --- and the kill list refuses a version whose bytes are otherwise
    // perfect, before anything is swapped in ---
    let revoked = accept_revoked(
        r#"{"schema_version":1,"serial":1,"revocations":[
             {"id":"stranger","versions":["2.1.0"],"reason":"leaked reader email addresses"}]}"#,
        0,
        0,
    )
    .unwrap();
    enforce::publish(CachedRegistry { index: None, revoked: Some(revoked), ..CachedRegistry::default() });

    let doomed = plugin_zip("stranger", "2.1.0", &[]);
    server.mock("GET", "/stranger-2.1.0.zip").with_body(doomed.clone()).create();
    let doomed_entry = entry_for(
        "stranger",
        "2.1.0",
        format!("{}/stranger-2.1.0.zip", server.url()),
        sha256_hex(&doomed),
    );
    let err = artifact::install_into(&doomed_entry, project, archives.path())
        .expect_err("a withdrawn version must not install however well it downloads");
    assert!(err.contains("leaked reader email addresses"), "{err}");
    assert_eq!(
        installed_manifest(vault.path(), "stranger").version,
        "1.1.0",
        "the working copy survives a refused update"
    );
    assert_eq!(
        fs::read_to_string(&its_own).unwrap(),
        r#"{"posted":["a"]}"#,
        "and the record it keeps of what it published, untouched — a refusal \
         happens before anything is moved out of the installed copy"
    );
    assert!(!staging_holds_anything(vault.path()), "and staging is cleared");
}

/// Anything at all under the staging root, which every path is meant to clear.
fn staging_holds_anything(vault: &Path) -> bool {
    fs::read_dir(vault.join(".moss/.plugin-staging"))
        .map(|mut d| d.next().is_some())
        .unwrap_or(false)
}

/// Every directory under `.moss/plugins` a scanner would load — it loads on
/// `manifest.json` being present, and does not care what the directory is
/// called.
fn loadable_plugin_dirs(vault: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(vault.join(".moss/plugins"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("manifest.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}
