use super::*;

/// What a plugin's recordings and declared answers look like.
fn recorded() -> Value {
    serde_json::from_str(include_str!("recorded/load.json")).unwrap()
}

/// The page script is given the request a channel declares for a press, though only its load is proven.
#[test]
fn the_declared_press_request_reaches_the_page_script_without_proof() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let plugin = root.join(".moss/plugins/news");
    std::fs::create_dir_all(&plugin).unwrap();
    let mut signals = recorded()["signals"].clone();
    signals["answers"].as_array_mut().unwrap().push(json!({ "on": "publish", "method": "POST", "path": "/api/graphql", "request": true, "state": "PUBLISHED" }));
    let syndication = json!({ "forms": ["long"], "editor": ["long"], "host_setting": "host", "signals": signals });
    let manifest = json!({
        "name": "news", "version": "1.0.0", "entry": "main.js", "global_name": "News", "domains": ["news.example"],
        "contributes": { "channel": { "syndication": syndication } },
    });
    std::fs::write(plugin.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("main.js"), "var News = {};").unwrap();
    std::fs::write(plugin.join("config.json"), json!({ "host": "www.news.example" }).to_string()).unwrap();
    std::fs::write(root.join(".moss/config.toml"), "[channels.news]\n").unwrap();
    std::fs::write(plugin.join("recordings.json"), recorded()["recordings"].to_string()).unwrap();
    let channels = landing::channels(root);
    let job = page_job("moss-1", &channels.into_values().collect::<Vec<_>>());
    let press = job["press"].as_array().unwrap();
    assert!(press.iter().any(|p| p["answers"].as_array().unwrap().iter().any(|a| a["request"] == true && a["path"] == "/api/graphql")), "{press:?}");
}
