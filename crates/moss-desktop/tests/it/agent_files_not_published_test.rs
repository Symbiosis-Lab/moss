//! A coding agent's instruction files must never become pages.
//!
//! Verified against a real build: a root `AGENTS.md` published to
//! `/agents/index.html` with an OG image and an `llms.txt` entry, and
//! `CLAUDE.md` to `/claude/`. The content scanner excluded only dot-prefixed
//! entries and `node_modules`, and in moss the filename IS the title — so any
//! user running a coding agent in their site folder was publishing its
//! instructions to the web.
//!
//! The gate is `markdown_files`: what is not in it never becomes a page, an OG
//! image, or an `llms.txt` entry.

use std::fs;
use std::path::Path;

/// TempDir under the repo's gitignored `target/test-tmp/`, per project
/// convention (mirrors `moss_paths::tests::make_tmp`).
///
/// Returns the *site* directory, one level in: `tempfile` names its dirs
/// `.tmpXXXXXX`, and `scan_folder`'s `filter_entry` prunes dot-prefixed
/// entries at every depth including the walk root — scanning the tempdir
/// itself yields nothing at all.
fn make_site() -> (tempfile::TempDir, std::path::PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    fs::create_dir_all(&base).expect("create target/test-tmp");
    let tmp = tempfile::TempDir::new_in(&base).expect("create test tempdir");
    let site = tmp.path().join("site");
    fs::create_dir_all(&site).expect("create site dir");
    (tmp, site)
}

fn scan_paths(dir: &Path) -> Vec<String> {
    moss::scan_folder(&dir.to_string_lossy())
        .expect("scan")
        .markdown_files
        .into_iter()
        .map(|f| f.path)
        .collect()
}

#[test]
fn root_agent_instruction_files_are_not_pages() {
    let (_tmp, site) = make_site();
    fs::write(site.join("index.md"), "# Home\n").unwrap();
    for name in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
        fs::write(site.join(name), "tooling, not content\n").unwrap();
    }

    let paths = scan_paths(&site);

    assert!(paths.contains(&"index.md".to_string()), "the author's page must still build");
    for name in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
        assert!(
            !paths.contains(&name.to_string()),
            "{name} is agent tooling and must not publish; scanned: {paths:?}"
        );
    }
}

/// The narrowing that protects the author. `posts/agents.md` is an ordinary
/// article about agents — only the *root* is a location tooling claims.
#[test]
fn a_nested_agents_md_is_an_ordinary_article() {
    let (_tmp, site) = make_site();
    fs::create_dir_all(site.join("posts")).unwrap();
    fs::write(site.join("posts/AGENTS.md"), "# On agents\n").unwrap();
    fs::write(site.join("posts/CLAUDE.md"), "# On Claude\n").unwrap();

    let paths = scan_paths(&site);

    assert!(
        paths.contains(&"posts/AGENTS.md".to_string()),
        "a nested AGENTS.md is prose and must publish; scanned: {paths:?}"
    );
    assert!(paths.contains(&"posts/CLAUDE.md".to_string()));
}

/// The other narrowing. Every agent convention spells these in caps; matching
/// case-insensitively would silently unpublish an author's `Agents.md` essay,
/// which is the worse failure of the two.
#[test]
fn a_differently_cased_root_file_still_publishes() {
    let (_tmp, site) = make_site();
    fs::write(site.join("Agents.md"), "# My essay on agents\n").unwrap();

    let paths = scan_paths(&site);

    assert!(
        paths.contains(&"Agents.md".to_string()),
        "only the exact conventional spellings are tooling; scanned: {paths:?}"
    );
}

/// README/index/main stay home-page stems — that behaviour is contractual and
/// this change must not graze it.
#[test]
fn home_page_stems_are_untouched() {
    let (_tmp, site) = make_site();
    for name in ["README.md", "index.md", "main.md"] {
        fs::write(site.join(name), "# stem\n").unwrap();
    }

    let paths = scan_paths(&site);

    for name in ["README.md", "index.md", "main.md"] {
        assert!(paths.contains(&name.to_string()), "{name} must still publish");
    }
}
