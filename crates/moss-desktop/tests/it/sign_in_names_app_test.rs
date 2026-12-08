//! A sign-in link the app asks for names the app and the kind of computer on
//! the page the link opens, so the person reading the mail knows what is
//! asking. The Obsidian plugin and `moss edit` hand off to the app, so this is
//! their name too. The hosting service is a stand-in that refuses the
//! unverified key, takes the sign-in request and expires the link.

use mockito::Matcher;
use std::process::Command;

#[test]
fn a_sign_in_from_the_app_names_it_and_the_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, site) = (tmp.path().join("home"), tmp.path().join("site"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.md"), "# Hello\n").unwrap();

    // The kind of computer, never its name.
    let name = match moss_build::system::device_kind() {
        Some(kind) => format!("moss on {kind}"),
        None => "moss".to_string(),
    };
    let mut server = mockito::Server::new();
    server
        .mock("POST", Matcher::Regex("^/api/sites".into()))
        .with_status(403)
        .with_body(r#"{"error":"pubkey not verified for this email"}"#)
        .create();
    let sign_in = server
        .mock("POST", "/auth/request")
        .match_body(Matcher::PartialJson(serde_json::json!({ "client": { "name": name } })))
        .with_status(200)
        .with_body("{}")
        .expect(1)
        .create();
    server
        .mock("GET", Matcher::Regex("^/auth/status/".into()))
        .with_status(200)
        .with_body(r#"{"status":"expired","email":null}"#)
        .create();

    let moss = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_moss"));
        cmd.args(args)
            .env("MOSS_HOME", &home)
            .env("HOME", &home)
            .env("MOSS_SETA_URL", server.url())
            .env_remove("MOSS_ENV");
        for proxy in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
            cmd.env_remove(proxy);
        }
        cmd.output().expect("spawn the app binary")
    };
    let folder = site.to_str().unwrap();
    assert!(moss(&["env", "staging", folder]).status.success());
    let out = moss(&["publish", folder, "--email", "reader@example.com"]);
    assert!(sign_in.matched(), "one sign-in request naming {name:?}; stderr: {}", String::from_utf8_lossy(&out.stderr));
}
