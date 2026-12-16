//! An agent or CI job reads the built site from where `moss build` says it is,
//! never from a path it spells itself: `--json` ends with one object on stdout
//! naming the generation the build wrote.

use std::process::{Command, Stdio};

fn build(site: &std::path::Path, extra: &[&str]) -> std::process::Output {
    let moss_home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .args(["build", site.to_str().unwrap(), "--no-plugins"])
        .args(extra)
        .env("MOSS_HOME", moss_home.path())
        .env("MOSS_SITE_URL", "https://example.com")
        .stdin(Stdio::null())
        .output()
        .expect("run moss-cli")
}

#[test]
fn a_json_build_prints_one_object_naming_its_output() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\nWelcome.\n").unwrap();
    let out = build(&site, &["--json"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let report: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("one JSON object, not {stdout:?}: {e}"));
    let output = std::path::Path::new(report["output"].as_str().expect("an output path"));
    assert!(output.is_absolute(), "{output:?}");
    assert!(std::fs::read_to_string(output.join("index.html")).unwrap().contains("Welcome."));
}

#[test]
fn a_plain_build_names_its_output_on_stderr_and_leaves_stdout_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\nWelcome.\n").unwrap();
    let out = build(&site, &[]);
    assert!(out.status.success());
    assert!(out.stdout.is_empty(), "{:?}", String::from_utf8_lossy(&out.stdout));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stderr.lines().find_map(|l| l.strip_prefix("Output: ")).unwrap_or_else(|| panic!("{stderr}"));
    assert!(std::path::Path::new(line).join("index.html").is_file(), "{line}");
}

#[test]
fn config_build_failure_names_the_line_and_quotes_in_stderr_and_json() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "# Welcome\n").unwrap();
    std::fs::create_dir(site.join(".moss")).unwrap();
    let config_path = site.join(".moss/config.toml");
    for invalid in ["[site]\n[fields.階段]\ntype = \"text\"", "[fields]\n階段 = \"text\""] {
        std::fs::write(&config_path, invalid).unwrap();
        for extra in [&[][..], &["--json"][..]] {
            let out = build(&site, extra);
            assert!(!out.status.success());
            let stderr = String::from_utf8_lossy(&out.stderr);
            let diagnostic = |text: &str| {
                assert!(text.contains("Failed to parse config.toml: TOML parse error at line 2,"), "{text}");
                assert!(text.contains("in quotes, for example [fields.\"階段\"]."), "{text}");
            };
            diagnostic(&stderr);
            if extra == ["--json"] {
                let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON error object");
                diagnostic(json["error"].as_str().expect("an error message"));
            }
        }
    }
    std::fs::write(config_path, "[fields.\"階段\"]\ntype = \"text\"\n").unwrap();
    let out = build(&site, &["--json"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_misspelled_site_key_and_a_wrong_typed_value_are_two_problems_in_stderr_and_json() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "# Welcome\n").unwrap();
    std::fs::create_dir(site.join(".moss")).unwrap();
    std::fs::write(site.join(".moss/config.toml"), "[site]\npublish_sourse = true\nai_answers = \"yes\"\n").unwrap();
    let out = build(&site, &["--json"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let typo = "[site] publish_sourse in .moss/config.toml is not a setting; did you mean publish_source?";
    let wrong_type = "[site] ai_answers in .moss/config.toml is the text \"yes\"; it takes true or false";
    assert!(stderr.contains(typo) && stderr.contains(wrong_type), "{stderr}");
    assert!(stderr.contains("2 problems"), "{stderr}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    let problems: Vec<&str> = json["problems"].as_array().expect("a problems list").iter().filter_map(|p| p.as_str()).collect();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().any(|p| p.contains(typo)) && problems.iter().any(|p| p.contains(wrong_type)), "{problems:?}");
}
