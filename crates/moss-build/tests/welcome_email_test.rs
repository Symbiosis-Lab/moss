//! `welcome-email.md` at a language-tree root is parsed but never a page; the
//! build keeps it as `.moss-email/welcome.<edition>.json` beside the output,
//! for moss's service to send to new subscribers.

use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::{Path, PathBuf};

fn build_sync(folder_path: &str) -> Result<String, String> {
    use moss_build::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use moss_build::cli::host::cli_host_ports;
    use moss_build::vault_root::VaultRoot;

    let source = PathBuf::from(folder_path);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&source),
        progress: moss_build::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: cli_host_ports(&moss_build::system::folder_session::FolderSession::new(std::path::PathBuf::from(folder_path))),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}


static WARNINGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
struct Capture;
impl log::Log for Capture {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            WARNINGS.lock().unwrap().push(r.args().to_string());
        }
    }
    fn flush(&self) {}
}

const HOSTED: &str = "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n";

fn build(files: &[(&str, &str)]) -> (Cleanup, PathBuf) {
    build_with_state(files, Some(HOSTED))
}

fn build_with_state(files: &[(&str, &str)], state: Option<&str>) -> (Cleanup, PathBuf) {
    let _ = log::set_logger(&Capture).map(|()| log::set_max_level(log::LevelFilter::Warn));
    let tmp = std::env::temp_dir().join(format!("moss_welcome_email_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nHello.\n");
    if let Some(state) = state {
        write(&tmp, ".moss/state.toml", state);
    }
    for (rel, body) in files {
        write(&tmp, rel, body);
    }
    let result = build_sync(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    let stage = MossPaths::new(&tmp).staging_dir();
    (cleanup, stage)
}

/// What the current generation sends moss's service.
fn service(c: &Cleanup) -> moss_build::build::manifest::ServiceFiles {
    let mp = MossPaths::new(&c.0);
    moss_build::build::manifest::service_files(&mp.generations_dir(), &mp.current_generation_id().unwrap())
}

fn json(c: &Cleanup, name: &str) -> serde_json::Value {
    service(c).remove(&format!(".moss-email/{name}")).unwrap_or_else(|| panic!("{name} missing"))
}

const ROOT_MAIL: &str = "---\nsubject: Welcome aboard\npreview: Glad you are here\nfrom: hello@example.com\n---\n\nHi {{email}},\n\nThanks for joining *{{site_name}}*.\n";
const ZH_MAIL: &str = "---\nsubject: 歡迎\nreply_to: me@example.com\n---\n\n你好\n";

#[test]
fn welcome_files_become_json_and_never_pages() {
    let (c, stage) = build(&[
        ("welcome-email.md", ROOT_MAIL),
        ("zh-hans/welcome-email.md", ZH_MAIL),
        ("zh-hans/index.md", "---\ntitle: 首页\n---\n\n你好\n"),
        ("docs/welcome-email.md", "---\ntitle: Welcome Docs\n---\n\nAn ordinary page.\n"),
    ]);

    let root = json(&c, "welcome.default.json");
    assert_eq!(root["subject"], "Welcome aboard");
    assert_eq!(root["preview"], "Glad you are here");
    assert_eq!(root["from"], "hello@example.com");
    assert!(root["reply_to"].is_null());
    assert_eq!(
        root["body"],
        "Hi {{email}},\n\nThanks for joining *{{site_name}}*.",
        "the body is the markdown after the frontmatter, unrendered"
    );

    let zh = json(&c, "welcome.zh-hans.json");
    assert_eq!(zh["subject"], "歡迎");
    assert!(zh["preview"].is_null() && zh["from"].is_null());
    assert_eq!(zh["reply_to"], "me@example.com");

    assert!(!stage.join("welcome-email/index.html").exists());
    assert!(!stage.join("zh-hans/welcome-email/index.html").exists());
    assert!(stage.join("docs/welcome-email/index.html").exists(), "a nested file is an ordinary page");
    let home = fs::read_to_string(stage.join("index.html")).unwrap();
    for href in ["href=\"welcome-email", "href=\"/welcome-email", "zh-hans/welcome-email"] {
        assert!(!home.contains(href), "no nav item or link for the slot file ({href})");
    }
    let sitemap = fs::read_to_string(stage.join("sitemap.xml")).unwrap_or_default();
    assert!(!sitemap.contains("mosspub.com/welcome-email/") && !sitemap.contains("zh-hans/welcome-email/"), "{sitemap}");
}

#[test]
fn welcome_file_does_not_fill_the_footer() {
    let (_c, stage) = build(&[("welcome-email.md", ROOT_MAIL)]);
    let home = fs::read_to_string(stage.join("index.html")).unwrap();
    assert!(!home.contains("Thanks for joining"), "{home}");
}

#[test]
fn welcome_file_without_subject_emits_nothing_and_warns() {
    let (c, _stage) = build(&[("welcome-email.md", "---\npreview: x\n---\n\nBody\n")]);
    assert!(service(&c).is_empty());
    let warnings = WARNINGS.lock().unwrap();
    assert!(warnings.iter().any(|w| w.contains("welcome-email.md") && w.contains("subject")), "{warnings:?}");
}

/// moss's service mails for a site it knows, on any host.
#[test]
fn the_letter_and_the_reply_to_are_kept_only_for_a_site_moss_knows() {
    let plugin = format!("{REPLY_TO_CONFIG}\n[hooks]\ndeploy = \"github-pages\"\n");
    for (config, state, kept) in [(plugin.as_str(), Some(HOSTED), true), (REPLY_TO_CONFIG, None, false)] {
        let (c, stage) = build_with_state(&[("welcome-email.md", ROOT_MAIL), (".moss/config.toml", config)], state);
        let names: Vec<_> = service(&c).into_keys().collect();
        let expected: &[&str] = if kept { &[".moss-email/sender.json", ".moss-email/welcome.default.json"] } else { &[] };
        assert_eq!(names, expected);
        assert!(!stage.join("welcome-email/index.html").exists());
    }
}

/// A person or a hook may publish the output folder as it is, so neither the
/// site's Reply-to nor a letter's own is anywhere in it.
#[test]
fn no_reply_address_is_in_the_output() {
    let (c, stage) = build(&[(".moss/config.toml", REPLY_TO_CONFIG), ("zh-hans/welcome-email.md", ZH_MAIL), ("zh-hans/index.md", "---\ntitle: 首页\n---\n\n你好\n")]);
    let mp = MossPaths::new(&c.0);
    let generation = mp.generation_dir(&mp.current_generation_id().unwrap());
    for dir in [&stage, &generation] {
        for entry in walkdir::WalkDir::new(dir).follow_links(true).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
            let bytes = fs::read(entry.path()).unwrap();
            for address in ["desk@harbor-mail.org", "me@example.com"] {
                assert!(!bytes.windows(address.len()).any(|w| w == address.as_bytes()), "{address} in {}", entry.path().display());
            }
        }
    }
    assert_eq!(json(&c, "sender.json")["reply_to"], "desk@harbor-mail.org");
    assert_eq!(json(&c, "welcome.zh-hans.json")["reply_to"], "me@example.com");
}

#[test]
fn comments_in_the_body_do_not_reach_subscribers() {
    let (c, _stage) = build(&[(
        "welcome-email.md",
        "---\nsubject: Hi\n---\n\nHello %%private note%% there.\n",
    )]);
    let body = json(&c, "welcome.default.json")["body"].as_str().unwrap().to_string();
    assert!(!body.contains("private note"), "{body}");
    assert!(body.contains("Hello"), "{body}");
}

#[test]
fn a_subject_that_is_not_text_gets_its_own_warning() {
    let (c, _stage) = build(&[("zh-hans/welcome-email.md", "---\nsubject: 2024\n---\n\nBody\n"), ("zh-hans/index.md", "---\ntitle: x\n---\n\nx\n")]);
    assert!(service(&c).is_empty());
    let warnings = WARNINGS.lock().unwrap();
    assert!(warnings.iter().any(|w| w.contains("zh-hans/welcome-email.md") && w.contains("must be text")), "{warnings:?}");
}

#[test]
fn removing_the_file_removes_the_letter_on_the_next_build() {
    let (c, _stage) = build(&[("welcome-email.md", ROOT_MAIL)]);
    assert!(service(&c).contains_key(".moss-email/welcome.default.json"));
    let root = c.0.clone();
    assert!(root.join("welcome-email.md").exists());
    fs::remove_file(root.join("welcome-email.md")).unwrap();
    let result = build_sync(&root.to_string_lossy());
    assert!(result.is_ok(), "{result:?}");
    assert!(service(&c).is_empty(), "a deleted letter must not linger");
    drop(c);
}

const REPLY_TO_CONFIG: &str = "schema_version = 6\n\n[site]\nlang = \"en\"\n\n[members]\nreply_to = \"desk@harbor-mail.org\"\n";

#[test]
fn the_reply_to_goes_to_the_moss_host_privately() {
    let (c, stage) = build(&[(".moss/config.toml", REPLY_TO_CONFIG)]);
    assert_eq!(json(&c, "sender.json"), serde_json::json!({ "reply_to": "desk@harbor-mail.org" }));
    let policy = fs::read_to_string(stage.join("_moss/members.json")).unwrap();
    assert!(!policy.contains("desk@"), "{policy}");
}

#[test]
fn no_reply_to_keeps_no_sender_file() {
    let (c, _stage) = build(&[]);
    assert!(service(&c).is_empty());
}
