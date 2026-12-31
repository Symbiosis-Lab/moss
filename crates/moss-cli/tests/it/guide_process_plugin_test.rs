//! The plugin guide's `process` example, taken out of the guide's own text,
//! installed as the guide says and run by a real build.

use std::path::Path;
use std::process::Command;

const GUIDE: &str = include_str!("../../../moss-build/src/assets/skills/moss/references/plugins.md");

/// The first fenced block of `lang` in the guide's process section.
fn example(lang: &str) -> &'static str {
    let (_, section) = GUIDE.split_once("\n## A process plugin").expect("the guide has a process section");
    let section = section.split("\n## ").next().unwrap();
    let (_, block) = section.split_once(&format!("```{lang}\n")).unwrap_or_else(|| panic!("no {lang} block in the process section"));
    block.split_once("\n```").expect("the block is closed").0
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn the_guides_process_plugin_collects_the_todo_lines_of_every_page() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let site = tmp.path().join("site");
    write(&site.join(".moss/config.toml"), "# mine\n");
    write(&site.join("index.md"), "---\ntitle: Home\n---\nWelcome\n");
    write(&site.join("notes/lantern.md"), "A lantern.\n\nTODO who lit it?\n");
    let plugin = site.join(".moss/plugins/todo");
    write(&plugin.join("manifest.json"), example("json"));
    write(&plugin.join("main.js"), example("js"));

    let built = Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .arg("build")
        .arg(&site)
        .args(["--allow-plugins", "--strict"])
        .env("HOME", &home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("MOSS_HOME", home.join("moss"))
        .env_remove("MOSS_ENV")
        .output()
        .expect("spawn moss-cli");
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(stderr.contains("[plugin todo] process done"), "{stderr}");

    let todos = std::fs::read_to_string(plugin.join("todos.json")).unwrap_or_else(|e| panic!("no todos.json ({e}): {stderr}"));
    let todos: serde_json::Value = serde_json::from_str(&todos).unwrap();
    assert_eq!(todos, serde_json::json!({ "notes/lantern.md": ["TODO who lit it?"] }));
}
