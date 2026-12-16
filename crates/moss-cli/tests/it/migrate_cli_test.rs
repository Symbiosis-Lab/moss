//! `moss migrate` through the real binary: the automatic rewrite builds a
//! scratch copy twice in one process, and `--apply` saves a version before it
//! writes. All names and text are invented.

use std::path::Path;
use std::process::{Command, Output};

const MOSS: &str = env!("CARGO_BIN_EXE_moss-cli");

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn migrate(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(MOSS).arg("migrate").arg(root).args(args).env("MOSS_HOME", home).env("HOME", home).output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn a_translation_key_the_path_implies_is_offered_once_the_site_builds_the_same_without_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    write(&root, "index.md", "---\ntitle: Home\n---\nHello\n");
    write(&root, "en/about.md", "---\ntitle: About\ntranslationKey: about\n---\nUs\n");
    write(&root, "de/about.md", "---\ntitle: Über uns\ntranslationKey: about\n---\nWir\n");
    let o = migrate(&root, &home, &["--json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    assert_eq!(report["same_output"], true, "{report}");
    assert_eq!(report["changes"].as_array().unwrap().len(), 2, "{report}");
    assert_eq!(report["applied"], false);
    assert!(std::fs::read_to_string(root.join("en/about.md")).unwrap().contains("translationKey"), "a dry run writes nothing");
}

#[test]
fn lift_apply_saves_a_version_holding_the_old_pages_then_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "# the site\n[site]\nlang = \"en\"\n");
    write(&root, "index.md", "---\ntitle: Home\nuid: \"a1b2c3d6\"\n---\nHello\n");
    let before = "---\ntitle: \"Pier 1\"\nuid: \"a1b2c3d4\"\n---\n\n::: {.eyebrow}\nPier 1 of 2\n:::\n\nText.\n";
    write(&root, "Piers/p1.md", before);
    write(&root, "Piers/p2.md", "---\ntitle: \"Pier 2\"\nuid: \"a1b2c3d5\"\n---\n\n::: {.eyebrow}\nPier 2 of 2\n:::\n\nText.\n");
    let o = migrate(&root, &home, &["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow", "--apply", "--json"]);
    assert!(o.status.success(), "{}", stdout(&o));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    assert_eq!(report["applied"], true, "{report}");
    let id = report["saved_version"].as_str().expect("a saved version").to_string();
    assert_eq!(std::fs::read_to_string(root.join("Piers/p1.md")).unwrap(), "---\ntitle: \"Pier 1\"\nuid: \"a1b2c3d4\"\nstage: Pier 1 of 2\n---\n\nText.\n");
    assert!(std::fs::read_to_string(root.join(".moss/config.toml")).unwrap().starts_with("# the site\n"));

    let restored = Command::new(MOSS)
        .current_dir(&root)
        .args(["history", "Piers/p1.md", "--restore", "--at", &id])
        .env("MOSS_HOME", &home)
        .output()
        .unwrap();
    assert!(restored.status.success(), "{}", String::from_utf8_lossy(&restored.stderr));
    assert_eq!(std::fs::read_to_string(root.join("Piers/p1.md")).unwrap(), before);
}

#[test]
fn an_old_grid_spelling_is_listed_by_a_dry_run_and_apply_saves_a_version_first() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    let before = "---\ntitle: Home\nuid: \"a1b2c3d7\"\n---\n\n:::grid {.summary}\n[Pier 1](piers/p1/)\n+++\n[Pier 2](piers/p2/)\n:::\n";
    write(&root, "index.md", before);
    write(&root, "piers/p1.md", "---\ntitle: Pier 1\nuid: \"a1b2c3d8\"\n---\nText.\n");
    write(&root, "piers/p2.md", "---\ntitle: Pier 2\nuid: \"a1b2c3d9\"\n---\nText.\n");

    let o = migrate(&root, &home, &["--json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    assert!(report["changes"].to_string().contains("index.md"), "{report}");
    assert_eq!(std::fs::read_to_string(root.join("index.md")).unwrap(), before, "a dry run writes nothing");

    let o = migrate(&root, &home, &["--apply", "--json"]);
    assert!(o.status.success(), "{}", stdout(&o));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    let id = report["saved_version"].as_str().expect("a saved version").to_string();
    assert_eq!(std::fs::read_to_string(root.join("index.md")).unwrap(), before.replace("{.summary}", "1"));

    let restored = Command::new(MOSS)
        .current_dir(&root)
        .args(["history", "index.md", "--restore", "--at", &id])
        .env("MOSS_HOME", &home)
        .output()
        .unwrap();
    assert!(restored.status.success(), "{}", String::from_utf8_lossy(&restored.stderr));
    assert_eq!(std::fs::read_to_string(root.join("index.md")).unwrap(), before);
}

#[test]
fn a_usage_error_under_json_is_json() {
    let tmp = tempfile::tempdir().unwrap();
    let o = migrate(tmp.path(), tmp.path(), &["--lift", "x", "--json"]);
    assert_eq!(o.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    assert!(report["error"].as_str().unwrap().contains("--as"), "{report}");
}

#[test]
fn lift_apply_on_a_page_without_a_uid_writes_no_uid() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    write(&root, "Piers/p1.md", "---\ntitle: \"Pier 1\"\n---\n\n::: {.eyebrow}\nPier 1\n:::\n\nText.\n");
    let o = migrate(&root, &home, &["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow", "--apply", "--json"]);
    assert!(o.status.success(), "{}", stdout(&o));
    let page = std::fs::read_to_string(root.join("Piers/p1.md")).unwrap();
    assert!(!page.contains("uid:") && page.contains("\nstage: Pier 1\n") && !page.contains(":::"), "{page}");
}

#[test]
fn a_folder_ordered_by_weight_keeps_its_previous_and_next_links() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    write(&root, "Journal/Journal.md", "---\ntitle: Journal\nsort: order\n---\n\nEntries.\n");
    write(&root, "Journal/one.md", "---\ntitle: One\nweight: 1\n---\n\nFirst.\n");
    write(&root, "Journal/two.md", "---\ntitle: Two\nweight: 2\n---\n\nSecond.\n");
    let o = migrate(&root, &home, &["--apply"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let journal = std::fs::read_to_string(root.join("Journal/Journal.md")).unwrap();
    assert_eq!(journal, "---\ntitle: Journal\nsort: order\nseries: true\n---\n\nEntries.\n");
    let again = migrate(&root, &home, &["--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&again)).expect("stdout is one JSON value");
    assert_eq!(report["changes"].as_array().unwrap().len(), 0, "{report}");
}

#[test]
fn a_stray_closer_is_deleted_in_the_same_change_as_the_page_s_other_rewrites() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    write(&root, "Talks/index.md", "---\ntitle: Talks\nsort: [b, a]\n---\n\nPoster.\n10/25 · Hall\n:::\n");
    write(&root, "Talks/a.md", "---\ntitle: A\n---\n\nA.\n");
    write(&root, "Talks/b.md", "---\ntitle: B\n---\n\nB.\n");
    let o = migrate(&root, &home, &["--apply", "--json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let report: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("stdout is one JSON value");
    assert_eq!(report["changes"].as_array().unwrap().len(), 1, "{report}");
    let talks = std::fs::read_to_string(root.join("Talks/index.md")).unwrap();
    assert_eq!(talks, "---\ntitle: Talks\nsort: [b, a]\nseries: true\n---\n\nPoster.\n10/25 · Hall\n");
}

/// Rewrites each seal record under `dir` as a moss without the list wrote it,
/// and returns how many it changed.
fn forget_unlinked_folders(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).map(|path| {
        if path.is_dir() && !path.is_symlink() {
            return forget_unlinked_folders(&path);
        }
        if path.file_name().is_none_or(|name| name != "hashes.json") {
            return 0;
        }
        let mut seal: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let evidence = seal.pointer_mut("/build_inputs/evidence").and_then(|e| e.as_object_mut());
        let forgot = evidence.is_some_and(|e| e.remove("unlinked_folders").is_some());
        std::fs::write(&path, seal.to_string()).unwrap();
        usize::from(forgot)
    }).sum()
}

/// A folder carried to a new computer has no record of an older moss, and the
/// second run finds nothing changed and renders nothing: both still say it.
#[test]
fn every_build_and_publish_names_a_folder_that_lost_its_links_until_its_home_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    let temporary = home.join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
    write(&root, "Walks/a.md", "---\ntitle: A\n---\n\nA.\n");
    write(&root, "Walks/b.md", "---\ntitle: B\n---\n\nB.\n");
    let walks = |series: &str| write(&root, "Walks/Walks.md", &format!("---\ntitle: Walks\norder: [b, a]\n{series}---\n\nWalks.\n"));
    let run = |args: &[&str]| {
        let o = Command::new(MOSS)
            .args(args)
            .env("MOSS_HOME", &home)
            .env("HOME", &home)
            .env("XDG_CACHE_HOME", home.join(".cache"))
            // A folder under the temporary directory has its records in a place
            // every such folder shares, which this test must not rewrite.
            .env("TMPDIR", &temporary)
            .output()
            .unwrap();
        (o.status.success(), format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr)))
    };
    let moss = |args: &[&str]| {
        let (ok, said) = run(args);
        assert!(ok, "{said}");
        said
    };
    let site = root.to_str().unwrap();
    let build = || moss(&["build", site, "--no-plugins"]);
    let note = "Pages in `Walks` don't link to the previous and next page";

    walks("");
    let first = build();
    assert!(first.contains(note), "a first build on this computer names the folder: {first}");
    let again = build();
    assert!(again.contains("Unchanged since the last build") && again.contains(note), "a build with nothing to render names it too: {again}");
    // The folder has no site, so each dry run ends refused, after its build.
    let publish = || run(&["publish", site, "--dry-run"]).1;
    let rendered = publish();
    assert!(rendered.contains(note), "a publish names it: {rendered}");
    let kept = publish();
    assert!(kept.contains("Unchanged since the last build") && kept.matches(note).count() == 1, "a publish with nothing to render names it once: {kept}");
    assert!(forget_unlinked_folders(tmp.path()) > 0, "the seal keeps the list");
    let older = build();
    assert!(older.contains(note), "a seal from a moss that kept no list is not read as no folders: {older}");

    for answer in ["series: true\n", "series: false\n"] {
        walks(answer);
        let said = build();
        assert!(!said.contains("link to the previous and next page"), "{answer} ends the note: {said}");
    }
    walks("");
    moss(&["migrate", site, "--apply"]);
    assert!(std::fs::read_to_string(root.join("Walks/Walks.md")).unwrap().contains("\nseries: true\n"));
}

#[test]
fn archival_is_rewritten_as_publish_source_by_apply() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    write(&root, ".moss/config.toml", "[site]\nlang = \"en\"\narchival = true\n");
    write(&root, "index.md", "---\ntitle: Home\n---\n\nText.\n");

    let o = migrate(&root, &home, &["--apply", "--json"]);
    assert!(o.status.success(), "{}", stdout(&o));
    let config = std::fs::read_to_string(root.join(".moss/config.toml")).unwrap();
    assert!(config.contains("publish_source = true") && !config.contains("archival"), "{config}");
}

/// Every rule the plain run applies, each given its old form, settles in one
/// run: a second `--apply` finds nothing and copies no pack. Borders, which
/// downloads, keeps its own second-run test. The translationKeys stay: the
/// other rewrites change the scratch build, and a key dropped later would show.
#[test]
fn a_second_run_after_every_rule_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, home) = (tmp.path().join("site"), tmp.path().join("home"));
    std::fs::create_dir_all(&home).unwrap();
    let config = "[site]\nlang = \"en\"\nheader_scroll = \"hide\"\nfloating_nav = false\narchival = true\n\n[terms.places]\ntype = \"place\"\nfields = [\"location\"]\n\n[terms.authors]\nnav = true\nweight = 4\n";
    let pages = [
        (".moss/config.toml", config),
        ("index.md", "---\ntitle: Home\n---\nHello\n"),
        ("en/about.md", "---\ntitle: About\ntranslationKey: about\n---\nUs\n"),
        ("de/about.md", "---\ntitle: Über uns\ntranslationKey: about\n---\nWir\n"),
        ("Journal/Journal.md", "---\ntitle: Journal\nsort: order\n---\n\nEntries.\n"),
        ("Journal/one.md", "---\ntitle: One\nweight: 1\n---\n\nFirst.\n"),
        ("Journal/two.md", "---\ntitle: Two\nweight: 2\n---\n\nSecond.\n"),
        ("fences.md", "---\ntitle: t\n---\n\nPoster line.\n:::\n\n:::grid 2\na\n+++\nb\n:::\n"),
        ("forms.md", "---\ntitle: t\ndescription: |\n  :::grid {.summary}\n---\n\n:::grid {.summary}\n[[a]]\n+++\n[[b]]\n:::\n"),
    ];
    for (rel, text) in pages {
        write(&root, rel, text);
    }
    let run = || {
        let o = migrate(&root, &home, &["--apply", "--json"]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_str::<serde_json::Value>(&stdout(&o)).expect("stdout is one JSON value")
    };
    let first = run();
    let mut changed: Vec<&str> = first["changes"].as_array().unwrap().iter().map(|c| c["path"].as_str().unwrap()).collect();
    changed.sort();
    assert_eq!(
        changed,
        [".moss/config.toml", "Journal/Journal.md", "Journal/one.md", "Journal/two.md", "fences.md", "forms.md"],
        "{first}"
    );
    let again = run();
    assert_eq!(again["changes"].as_array().unwrap().len(), 0, "{again}");
    assert_ne!(again["pack"], true, "{again}");
}
