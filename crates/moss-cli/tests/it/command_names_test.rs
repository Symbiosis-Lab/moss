//! A renamed command's old name does what the new one does, plus one stderr
//! line, so a script that reads the exit code or stdout sees no change.

use std::process::{Command, Output};

#[test]
fn moss_deploy_answers_as_moss_publish_and_says_the_new_name_once() {
    let home = tempfile::tempdir().unwrap();
    let site = tempfile::tempdir().unwrap();
    std::fs::write(site.path().join("index.md"), "---\ntitle: Home\n---\n\nWords.\n").unwrap();
    let folder = site.path().to_str().unwrap();
    let moss = |name: &str, args: &[&str]| -> Output {
        Command::new(env!("CARGO_BIN_EXE_moss-cli"))
            .arg(name)
            .args(args)
            .env("MOSS_HOME", home.path())
            .env("HOME", home.path())
            .env_remove("MOSS_ENV")
            .env_remove("MOSS_SETA_URL")
            .output()
            .expect("run moss-cli")
    };
    // A dry run builds. Built once up front, so the two compared runs find the same folder.
    let dry = moss("publish", &[folder, "--dry-run", "--json"]);
    serde_json::from_slice::<serde_json::Value>(&dry.stdout).expect("a dry run prints JSON");
    let cases: [&[&str]; 5] = [&[folder, "--dry-run", "--json"], &[folder], &[folder, "--no-such-flag"], &["--help"], &[]];
    for args in cases {
        let (new, old) = (moss("publish", args), moss("deploy", args));
        assert_eq!(old.status.code(), new.status.code(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&old.stdout), String::from_utf8_lossy(&new.stdout), "{args:?}");
        let (new, old) = (String::from_utf8_lossy(&new.stderr), String::from_utf8_lossy(&old.stderr));
        assert_eq!(old, format!("`moss deploy` is now `moss publish`.\n{new}"), "{args:?}");
    }
    assert!(String::from_utf8_lossy(&moss("publish", &["--help"]).stdout).starts_with("Usage: moss publish "));
}
