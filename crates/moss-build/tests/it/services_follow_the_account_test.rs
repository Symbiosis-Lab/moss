//! A folder with a site on moss's service keeps its subscribe form, its visit
//! counter and its forms when another host publishes it.

use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::Path;

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn a_site_published_to_another_host_keeps_its_subscribe_form_counter_and_forms() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, ".moss/config.toml", "[site]\ndomain = \"example.com\"\n\n[hooks]\ndeploy = \"server\"\n");
    write(root, ".moss/state.toml", "[deployment]\nsite_id = \"harbor-notes\"\n");
    write(root, "index.md", "---\ntitle: Home\n---\n\nHi.\n\n:::subscribe\n:::\n\n:::form {#ask next=/}\n- Your name *\n:::\n");

    let result = crate::site::build_full(&root.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    let out = MossPaths::new(root).staging_dir();
    let home = fs::read_to_string(out.join("index.html")).unwrap();

    assert!(home.contains("/sites/harbor-notes/subscribe\""), "no wired subscribe form: {home}");
    assert!(!home.contains("data-moss-pending"), "a form is pending: {home}");
    assert!(home.contains("/sites/harbor-notes/forms"), "the form posts nowhere: {home}");
    assert!(home.contains("src=\"/_moss/js/beacon.js\""), "no visit counter: {home}");
    let commerce: serde_json::Value = serde_json::from_str(&fs::read_to_string(out.join("_moss/commerce.json")).unwrap()).unwrap();
    assert_eq!(commerce["site_id"], "harbor-notes");
}
