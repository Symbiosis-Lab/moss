use super::*;

fn plugin(site: &Path, id: &str, manifest: &str) {
    let dir = site.join(".moss/plugins").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.json"), manifest).unwrap();
    std::fs::write(dir.join("index.js"), "var A = 1;").unwrap();
}

/// This binary installs no trust record, so nothing waits; the verdict's
/// side is proven in moss-build. What is proven here is what the question
/// is handed: each plugin moss did not ship, by name, in a stable order.
#[test]
fn the_question_is_handed_each_plugin_moss_did_not_ship_and_which_deploy() {
    let site = tempfile::tempdir().unwrap();
    plugin(site.path(), "zine", r#"{"name":"zine","display_name":"Zine","version":"1.0.0","entry":"index.js","capabilities":["syndicate"]}"#);
    plugin(site.path(), "host", r#"{"name":"host","display_name":"Host","version":"1.0.0","entry":"index.js","capabilities":["deploy"]}"#);

    let trust = folder_trust(site.path().to_str().unwrap());
    assert_eq!(trust.answer, Some(true), "nothing enforces trust in a test binary");
    let rows: Vec<_> = trust.plugins.iter().map(|p| (p.id.as_str(), p.display_name.as_str(), p.deploys, p.waiting)).collect();
    assert_eq!(rows, [("host", "Host", true, false), ("zine", "Zine", false, false)]);
}
