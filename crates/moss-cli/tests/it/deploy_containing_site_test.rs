use std::process::{Command, Output};

fn deploy_public(extra: &[&str]) -> Output {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    for dir in ["AppData/Roaming", "AppData/Local"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let notes = tmp.path().join("Notes");
    for dir in [".moss", "Public", "Private"] {
        std::fs::create_dir_all(notes.join(dir)).unwrap();
    }
    std::fs::write(notes.join(".moss/config.toml"), "").unwrap();
    std::fs::write(notes.join("Public/welcome.md"), "# Welcome\n").unwrap();
    std::fs::write(notes.join("Private/journal.md"), "# Journal\n").unwrap();

    Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .args(["deploy", "Public", "--dry-run"])
        .args(extra)
        .current_dir(&notes)
        .env("MOSS_HOME", &home)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("MOSS_ENV")
        .env_remove("MOSS_SETA_URL")
        .output()
        .expect("spawn moss-cli")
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
    let out = deploy_public(&[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_safe_refusal(&stderr);
}

#[test]
fn deploy_public_refuses_to_publish_the_containing_site_in_json() {
    let out = deploy_public(&["--json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|err| panic!("expected a JSON deploy error on stdout: {err}; stderr: {stderr}"));
    let message = report["error"].as_str().unwrap_or_else(|| panic!("{report}"));
    assert_eq!(report, serde_json::json!({ "error": message }));
    assert!(!stderr.contains("belongs to the site") && !stderr.contains("moss publish "), "{stderr}");
    assert_safe_refusal(message);
}
