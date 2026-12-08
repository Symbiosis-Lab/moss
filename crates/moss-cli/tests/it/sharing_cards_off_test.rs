//! With `sharing_cards = false` a build reads no theme file for a card. The
//! note about a card picture it could not read is what shows that it looked.

use std::path::Path;
use std::process::{Command, Stdio};

fn build_output(settings: &str) -> String {
    let moss_home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    let write = |rel: &str, body: &str| {
        let path = site.join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write(".moss/config.toml", &format!("schema_version = 6\n\n[site]\nlang = \"en\"\n{settings}"));
    write(".moss/theme/style.css", ":root { --moss-share-card-picture: url(\"nowhere.png\"); }\n");
    write("index.md", "---\ntitle: Home\n---\n\nWelcome.\n");
    let out = Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .args(["build", site.to_str().unwrap()])
        .env("MOSS_HOME", moss_home.path())
        .stdin(Stdio::null())
        .output()
        .expect("run moss-cli");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn a_build_with_sharing_cards_off_reads_no_theme_file_for_a_card() {
    let note = "Link previews leave out --moss-share-card-picture";
    let on = build_output("");
    assert!(on.contains(note), "a build that draws cards looks for the picture:\n{on}");
    let off = build_output("sharing_cards = false\n");
    assert!(!off.contains(note), "a build that draws none must not:\n{off}");
}
