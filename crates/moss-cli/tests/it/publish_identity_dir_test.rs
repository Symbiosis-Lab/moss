//! `MOSS_IDENTITY_DIR` gives a folder its identity from outside it: a folder
//! other people write in publishes without holding its key. moss only reads
//! that identity, so an empty one refuses the publish and leaves nothing behind.

use std::path::Path;
use std::process::Command;

const MOSS: &str = env!("CARGO_BIN_EXE_moss-cli");

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn an_empty_identity_dir_refuses_the_publish_by_name_and_no_key_is_made() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let given = tmp.path().join("given identity");
    let root = tmp.path().join("site");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&given).unwrap();
    write(&root, "index.md", "---\ntitle: Home\n---\nWelcome.\n");
    write(&root, ".moss/config.toml", "environment = \"staging\"\n");

    let mut cmd = Command::new(MOSS);
    cmd.args(["publish", root.to_str().unwrap()])
        .env("MOSS_HOME", &home)
        .env("HOME", &home)
        .env("MOSS_IDENTITY_DIR", &given)
        .env("MOSS_SETA_URL", "http://127.0.0.1:9")
        .env_remove("MOSS_ENV");
    for proxy in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
        cmd.env_remove(proxy);
    }
    let out = cmd.output().expect("run moss-cli");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));

    assert!(!out.status.success(), "{said}");
    assert!(said.contains("MOSS_IDENTITY_DIR") && said.contains("given identity"), "the refusal names the given path: {said}");
    assert!(!root.join(".moss").join("identity").exists(), "no key appears in the folder");
    assert_eq!(std::fs::read_dir(&given).unwrap().count(), 0, "and none in the given dir");
}
