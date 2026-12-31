//! A page for a hand-written list: its rule travels with the publish, its
//! addresses go to the host alone, and nothing of either reaches the output.

use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::{Path, PathBuf};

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



const HOSTED: &str = "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n";
const ELSEWHERE: &str = "[deployment]\ndeploy_method = \"github\"\n";
const SECRET: &str = "quartz-private-sentinel-837461";
const LIST: &str = "email,note\nB@Example.org,x\na@example.org,y\n A@EXAMPLE.org ,dup\n";
const APPLY: &str = "---\ntitle: Apply\naccess: applicants\n---\nPublic words.\n<!--members-only-->\nquartz-private-sentinel-837461\n\n:::form {#apply next=/done/}\n- Your name *\n:::\n";

fn build(files: &[(&str, &str)], state: &str) -> (Cleanup, PathBuf, Result<(), String>) {
    let tmp = std::env::temp_dir().join(format!("moss_list_gating_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\nurl = \"https://journal.example/\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nHello.\n");
    write(&tmp, ".moss/state.toml", state);
    for (rel, body) in files {
        write(&tmp, rel, body);
    }
    let result = crate::site::build_full(&tmp.to_string_lossy());
    let stage = MossPaths::new(&tmp).staging_dir();
    (cleanup, stage, result)
}

fn service(c: &Cleanup) -> moss_build::build::manifest::ServiceFiles {
    let mp = MossPaths::new(&c.0);
    moss_build::build::manifest::service_files(&mp.generations_dir(), &mp.current_generation_id().unwrap())
}

fn gates_of(c: &Cleanup) -> Result<moss_build::build::emit::members::Gates, String> {
    let mp = MossPaths::new(&c.0);
    moss_build::build::manifest::gates(&mp.generations_dir(), &mp.current_generation_id().unwrap())
}

fn manifest_of(stage: &Path) -> std::collections::HashMap<String, String> {
    everything_under(stage).into_iter().map(|(p, _)| (p.strip_prefix(stage).unwrap().to_string_lossy().into_owned(), String::new())).collect()
}

fn gates_record(c: &Cleanup) -> PathBuf {
    let mp = MossPaths::new(&c.0);
    mp.generations_dir().join(format!(".{}.gates.json", mp.current_generation_id().unwrap()))
}

fn everything_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    walkdir::WalkDir::new(dir).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| (e.path().to_path_buf(), fs::read(e.path()).unwrap())).collect()
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn a_page_for_a_list_publishes_its_rule_its_form_and_its_addresses() {
    let (c, stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("apply.md", APPLY)], HOSTED);
    result.unwrap();
    let whole = fs::read_to_string(stage.join("_gated/apply/index.html")).unwrap();
    assert!(whole.contains(SECRET) && whole.contains("data-moss-signout"));
    assert!(whole.contains("action=\"/_moss/forms/apply\""), "the form posts to the site's own host");
    let stub = fs::read_to_string(stage.join("apply/index.html")).unwrap();
    assert!(stub.contains("Public words.") && !stub.contains(SECRET));
    assert!(stub.contains("data-door=\"list\""), "the stub asks a person to sign in");
    let commerce: serde_json::Value = serde_json::from_slice(&fs::read(stage.join("_moss/commerce.json")).unwrap()).unwrap();
    assert_eq!(commerce["forms"]["apply"]["access"], "list:applicants");
    let service = service(&c);
    assert!(!service.contains_key(".moss-gates.json"), "a gate is not a file sent to the host");
    assert_eq!(service[".moss-lists/applicants.json"], serde_json::json!(["a@example.org", "b@example.org"]));
    let entries = serde_json::to_value(moss_build::build::emit::members::gated_entries(&manifest_of(&stage), &gates_of(&c).unwrap()).unwrap()).unwrap();
    assert_eq!(entries["_gated/apply/index.html"]["access"], "list:applicants");
}

#[test]
fn no_address_of_a_list_is_in_the_output() {
    for state in [HOSTED, ELSEWHERE] {
        let (c, stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("apply.md", APPLY)], state);
        result.unwrap();
        for (path, bytes) in everything_under(&stage) {
            assert!(!contains(&bytes, "a@example.org") && !contains(&bytes, "b@example.org"), "{}", path.display());
        }
        assert!(!stage.join(".moss-lists").exists() && !stage.join(".moss").exists());
        assert!(!everything_under(&stage.join("_moss")).iter().any(|(p, _)| p.to_string_lossy().contains("lists")), "the source copy carries no list");
        if state == ELSEWHERE {
            assert!(service(&c).keys().all(|k| !k.starts_with(".moss-lists/")), "a host that cannot check a session is sent no list");
        }
    }
}

#[test]
fn a_page_for_a_list_with_no_file_stops_the_build() {
    let (_c, _stage, result) = build(&[("apply.md", APPLY)], HOSTED);
    let error = result.unwrap_err();
    assert!(error.contains("applicants"), "{error}");
}

#[test]
fn a_synced_copy_an_unused_file_and_a_typo_row_leave_the_build_running() {
    let typo = format!("{LIST}not an address,z\n");
    let (c, _stage, result) = build(&[
        (".moss/lists/applicants.csv", &typo),
        (".moss/lists/applicants 2.csv", LIST),
        (".moss/lists/old.csv", "name\nAda\n"),
        ("apply.md", APPLY),
    ], HOSTED);
    result.unwrap();
    let service = service(&c);
    assert_eq!(service[".moss-lists/applicants.json"], serde_json::json!(["a@example.org", "b@example.org"]));
    assert_eq!(service.keys().filter(|k| k.starts_with(".moss-lists/")).count(), 1, "only the list a page names leaves the folder");
}

#[test]
fn a_page_for_a_list_over_its_caps_stops_the_build() {
    let big = format!("email\n{}", (0..=5_000).map(|i| format!("u{i}@example.org\n")).collect::<String>());
    let (_c, _stage, result) = build(&[(".moss/lists/applicants.csv", &big), ("apply.md", APPLY)], HOSTED);
    let error = result.unwrap_err();
    assert!(error.contains("applicants") && error.contains("5,000"), "{error}");
}

#[test]
fn a_gated_file_whose_gate_is_lost_is_refused_not_sent_to_subscribers() {
    let (c, stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("apply.md", APPLY)], HOSTED);
    result.unwrap();
    let manifest = manifest_of(&stage);
    let lost = moss_build::build::emit::members::gated_entries(&manifest, &Default::default()).unwrap_err();
    assert!(lost.starts_with("apply/index.html is for members"), "{lost}");
    fs::write(gates_record(&c), "not json").unwrap();
    assert!(gates_of(&c).is_err(), "a record that will not parse stops the publish");
}

#[test]
fn a_list_cascade_gates_a_data_file_with_the_list_and_publishes_no_public_copy() {
    let index = "---\npartial: true\ncascade: { access: applicants }\n---\n";
    let (c, stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("data/index.md", index), ("data/rows.csv", &format!("what\n{SECRET}\n"))], HOSTED);
    result.unwrap();
    assert!(fs::read_to_string(stage.join("_gated/data/rows.csv")).unwrap().contains(SECRET));
    assert!(!stage.join("data/rows.csv").exists(), "no public copy");
    assert_eq!(gates_of(&c).unwrap()["_gated/data/rows.csv"], "list:applicants");
    assert!(!everything_under(&stage.join("_moss")).iter().any(|(_, bytes)| contains(bytes, SECRET)), "the source copy carries no row");
}

#[test]
fn a_list_page_under_a_subscribers_cascade_is_denied_everywhere() {
    let index = "---\npartial: true\ncascade: { members: subscribers }\n---\n";
    let page = format!("---\ntitle: Apply\naccess: applicants\n---\nPublic words.\n<!--members-only-->\n{SECRET}\n");
    let (_c, stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("club/index.md", index), ("club/apply.md", &page)], HOSTED);
    result.unwrap();
    assert!(!stage.join("_gated/club/apply").exists(), "no whole version");
    assert!(everything_under(&stage).iter().all(|(_, bytes)| !contains(bytes, SECRET)), "no served file holds the page's private words");
}

/// The folder's own page is for everyone, so only the HTML page names the list.
#[test]
fn a_list_named_only_by_the_folder_of_an_html_page_needs_its_file() {
    let index = "---\npartial: true\ncascade: { access: applicants }\n---\n";
    let page = ("data/old.html", "<!doctype html><title>Old</title>Old");
    let (_c, _stage, result) = build(&[("data/index.md", index), page], HOSTED);
    let error = result.expect_err("a list with no file must stop the build");
    assert!(error.contains("data/old.html names the list applicants"), "{error}");

    let (c, _stage, result) = build(&[(".moss/lists/applicants.csv", LIST), ("data/index.md", index), page], HOSTED);
    result.unwrap();
    assert_eq!(gates_of(&c).unwrap()["_gated/data/old.html"], "list:applicants");
}
