use std::process::Command;

fn refusal(folder: &str, site: &str, json: bool) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    for dir in ["AppData/Roaming", "AppData/Local"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let notes = tmp.path().join("Notes");
    for dir in ["Public", "Private"] {
        std::fs::create_dir_all(notes.join(dir)).unwrap();
    }
    let moss = notes.join(site).join(".moss");
    std::fs::create_dir_all(&moss).unwrap();
    std::fs::write(moss.join("config.toml"), "").unwrap();
    std::fs::write(notes.join("Public/welcome.md"), "# Welcome\n").unwrap();
    std::fs::write(notes.join("Private/journal.md"), "# Journal\n").unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_moss-cli"));
    cmd.args(["deploy", folder, "--dry-run"]);
    if json {
        cmd.arg("--json");
    }
    let out = cmd
        .current_dir(&notes)
        .env("MOSS_HOME", &home)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("MOSS_ENV")
        .env_remove("MOSS_SETA_URL")
        .output()
        .expect("spawn moss-cli");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    if !json {
        assert!(out.stdout.is_empty(), "{out:?}");
        return stderr.split_once("error: ").unwrap_or_else(|| panic!("{stderr}")).1.trim_end().to_string();
    }

    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|err| panic!("expected a JSON deploy error on stdout: {err}; stderr: {stderr}"));
    let message = report["error"].as_str().unwrap_or_else(|| panic!("{report}"));
    assert_eq!(report, serde_json::json!({ "error": message }));
    assert!(!stderr.contains("error: ") && !stderr.contains("moss publish "), "{stderr}");
    message.to_string()
}

fn assert_safe_refusal(message: &str) {
    let (reason, hint) = message.trim().rsplit_once('\n').expect("a reason and recovery hint");
    assert!(reason.contains("belongs to the site") && reason.contains("Notes"), "{message}");
    assert!(!message.contains("moss publish ") && !message.contains("moss deploy "), "{message}");
    assert!(reason.contains("would publish") && reason.to_lowercase().contains("private"), "{message}");
    assert!(reason.contains("other folders") || reason.contains("siblings"), "{message}");
    assert!(hint.contains("Public") && hint.contains("outside"), "{message}");
    assert!(!hint.contains("Private"), "{message}");
}

#[test]
fn deploy_public_refuses_to_publish_the_containing_site_in_plain_text() {
    assert_safe_refusal(&refusal("Public", "", false));
}

#[test]
fn deploy_public_refuses_to_publish_the_containing_site_in_json() {
    assert_safe_refusal(&refusal("Public", "", true));
}

#[test]
fn deploy_refuses_a_missing_folder_in_plain_text() {
    assert_eq!(refusal("Missing", "", false), "folder does not exist: Missing");
}

#[test]
fn deploy_refuses_a_missing_folder_in_json() {
    assert_eq!(refusal("Missing", "", true), "folder does not exist: Missing");
}

fn assert_nested_site_guidance(message: &str) {
    let (reason, hint) = message.split_once('\n').expect("a reason and recovery hint");
    assert!(reason.contains("contains a moss site at Public"), "{message}");
    let destination = hint.trim().split_once("moss publish \"").expect(message).1;
    assert!(destination.ends_with("/Public\""), "{message}");
}

#[test]
fn deploy_points_to_the_nested_site_in_plain_text() {
    assert_nested_site_guidance(&refusal(".", "Public", false));
}

#[test]
fn deploy_points_to_the_nested_site_in_json() {
    assert_nested_site_guidance(&refusal(".", "Public", true));
}
