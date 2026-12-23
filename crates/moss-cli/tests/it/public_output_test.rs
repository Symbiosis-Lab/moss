//! The folder `moss build` names can be put on any web host: no word that is
//! not for every visitor is in any file of it. Read through the real command,
//! as a person who uploads it by hand does.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MEMBERS: &str = "quartz-members-sentinel";
const MEMBERS_WHOLE: &str = "basalt-members-sentinel";
const DRAFT: &str = "granite-draft-sentinel";
const LETTER: &str = "marble-letter-sentinel";

pub(crate) fn build(site: &Path, home: &Path, json: bool) -> (PathBuf, String) {
    let mut moss = Command::new(env!("CARGO_BIN_EXE_moss-cli"));
    moss.args(["build", site.to_str().unwrap(), "--no-plugins"]);
    if json {
        moss.arg("--json");
    }
    let out = moss.env("MOSS_HOME", home).env("MOSS_SITE_URL", "https://example.com").stdin(Stdio::null()).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stderr}");
    let output = if json {
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["output"].as_str().unwrap().to_string()
    } else {
        stderr.lines().find_map(|l| l.strip_prefix("Output: ")).expect(&stderr).to_string()
    };
    (PathBuf::from(output), stderr)
}

/// The files of `dir` holding `word`, the search index's compressed ones read too.
pub(crate) fn holding(dir: &Path, word: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for path in std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
        if path.is_dir() {
            found.extend(holding(&path, word));
            continue;
        }
        let mut bytes = std::fs::read(&path).unwrap();
        let mut unzipped = Vec::new();
        if flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut unzipped).is_ok() {
            bytes = unzipped;
        }
        if bytes.windows(word.len()).any(|w| w == word.as_bytes()) {
            found.push(path);
        }
    }
    found
}

#[test]
fn the_folder_a_build_names_holds_nothing_that_is_not_for_every_visitor() {
    let (tmp, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    let write = |rel: &str, text: String| {
        std::fs::create_dir_all(site.join(rel).parent().unwrap()).unwrap();
        std::fs::write(site.join(rel), text).unwrap();
    };
    write(".moss/config.toml", "schema_version = 6\n[site]\nlang = 'en'\nsearch = true\npublish_source = true\n[ai]\nllms_txt = true\n".into());
    write(".moss/state.toml", "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n".into());
    write("index.md", "---\ntitle: Harbor\n---\n\nWelcome, public-sentinel.\n\n![[log]]\n".into());
    write("log.md", format!("---\ntitle: Log\ndate: 2026-01-01\nmembers: subscribers\n---\n\nOpen part.\n\n<!--members-only-->\n\n{MEMBERS}\n"));
    write("closed.md", format!("---\ntitle: Closed\ndate: 2026-01-02\nmembers: subscribers\n---\n\n{MEMBERS_WHOLE}\n"));
    write("plan.md", format!("---\ntitle: Plan\ndate: 2026-01-03\ndraft: true\n---\n\n{DRAFT}\n"));
    write("welcome-email.md", format!("---\nsubject: Hello\n---\n\n{LETTER}\n"));

    for json in [true, false] {
        let (output, stderr) = build(&site, home.path(), json);
        assert!(holding(&output, "public-sentinel").contains(&output.join("index.html")), "the search reads the pages");
        for word in [MEMBERS, MEMBERS_WHOLE, DRAFT, LETTER] {
            assert_eq!(holding(&output, word), Vec::<PathBuf>::new(), "{word}");
        }
        assert!(!output.join("_gated").exists() && !output.join(".moss-email").exists());
        assert!(output.join("log/index.html").is_file() && output.join("closed/index.html").is_file());
        // No other line offers a folder that holds the rest.
        let build_root = output.ancestors().nth(2).unwrap().to_str().unwrap().to_string();
        let named = stderr.lines().filter(|l| l.contains(&build_root) && !l.starts_with("Output: ")).collect::<Vec<_>>();
        assert!(named.is_empty(), "{named:?}");
    }
}
