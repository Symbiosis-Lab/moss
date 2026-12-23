use super::*;
use crate::build::scan::sort_inference::UnlinkedFolder;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Three pier pages with an eyebrow div and a site config with a comment.
fn site() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".moss/config.toml", "# the site\n[site]\nlang = \"en\"\n");
    for n in 1..=3 {
        write(dir.path(), &format!("Piers/p{n}.md"), &format!("---\ntitle: \"Pier {n}\"\n---\n\n::: {{.eyebrow}}\nPier {n} of 3\n:::\n\nText {n}.\n"));
    }
    dir
}

fn args(list: &[&str]) -> Args {
    parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
}

#[test]
fn a_place_kind_gets_the_landscape_key_and_moss_s_pack_once() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".moss/config.toml", "# places\n[terms.places]\ntype = \"place\"\nfields = [\"location\"]\n");
    let maps = crate::moss_paths::MossPaths::new(dir.path()).maps_dir();

    let dry = migrate(dir.path(), &args(&[])).unwrap();
    assert!(dry.pack && !dry.applied && !maps.exists(), "{}", dry.to_text());

    let applied = migrate(dir.path(), &args(&["--apply"])).unwrap();
    assert!(applied.applied && applied.pack, "{}", applied.to_text());
    let config = std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
    assert!(config.starts_with("# places\n") && config.contains("landscape = \"detail\""), "{config}");
    let stored = crate::infra::packs::get(crate::infra::packs::Pack::PlaceMap).unwrap();
    assert_eq!(std::fs::read(maps.join(crate::build::place_map::landscape_file_name(stored))).unwrap(), stored);

    let again = migrate(dir.path(), &args(&["--apply"])).unwrap();
    assert!(again.changes.is_empty() && !again.pack, "{}", again.to_text());
}

#[test]
fn a_dry_run_lift_lists_every_change_and_writes_nothing() {
    let dir = site();
    let before = std::fs::read_to_string(dir.path().join("Piers/p1.md")).unwrap();
    let report = migrate(dir.path(), &args(&["--lift", ".eyebrow", "--as", "stage", "--place", "eyebrow"])).unwrap();
    assert_eq!(report.changes.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), vec!["Piers/p1.md", "Piers/p2.md", "Piers/p3.md", ".moss/config.toml"]);
    assert!(!report.applied);
    assert_eq!(std::fs::read_to_string(dir.path().join("Piers/p1.md")).unwrap(), before);
    let text = report.to_text();
    assert!(text.contains("+stage: Pier 1 of 3\n"), "{text}");
    assert!(text.contains("-::: {.eyebrow}\n"), "{text}");
    assert!(text.ends_with("This would write 4 files. Nothing was written; run again with --apply to write it.\n"), "{text}");
}

#[test]
fn applied_changes_skip_a_file_edited_since_it_was_read() {
    let dir = site();
    let report = migrate(dir.path(), &args(&["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow"])).unwrap();
    let mut changes = report.changes;
    write(dir.path(), "Piers/p2.md", "edited meanwhile\n");
    let mut skipped = Vec::new();
    write_all(dir.path(), &mut changes, &mut skipped);
    assert_eq!(skipped.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), vec!["Piers/p2.md"]);
    assert_eq!(std::fs::read_to_string(dir.path().join("Piers/p2.md")).unwrap(), "edited meanwhile\n");
    assert_eq!(std::fs::read_to_string(dir.path().join("Piers/p1.md")).unwrap(), "---\ntitle: \"Pier 1\"\nstage: Pier 1 of 3\n---\n\nText 1.\n");
    assert!(std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap().starts_with("# the site\n"));
}

#[test]
fn the_theme_still_styling_the_class_is_noted() {
    let dir = site();
    write(dir.path(), ".moss/theme/style.css", ".eyebrow { color: red; }\n");
    let report = migrate(dir.path(), &args(&["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow"])).unwrap();
    assert!(report.notes.iter().any(|n| n.contains("[data-field=\"stage\"]")), "{:?}", report.notes);
}

#[test]
fn nothing_to_rewrite_says_so_without_building() {
    let dir = site();
    let report = migrate(dir.path(), &args(&[])).unwrap();
    assert_eq!(report.check, Check::NotNeeded);
    assert_eq!(report.to_text(), "\nNothing to rewrite.\n");
}

#[test]
fn flags_that_go_together_are_checked() {
    let parse = |list: &[&str]| parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(parse(&["--lift", "x"]).is_err());
    assert!(parse(&["--as", "x"]).is_err());
    assert!(parse(&["--place", "eyebrow"]).is_err());
    assert!(parse(&["--bogus"]).is_err());
    assert!(parse(&["--lift", "x", "--as", "y"]).unwrap_err().contains("--place"));
    assert_eq!(parse(&["site", "--lift", ".x", "--as", "y", "--place", "none"]).unwrap().lift.as_deref(), Some("x"));
    assert!(parse(&["--import-sources", "l.json", "--lift", "x", "--as", "y", "--place", "none"]).unwrap_err().contains("a run of its own"));
}

#[test]
fn a_diff_shows_each_change_with_a_line_of_context() {
    let d = diff("a\nb\nc\nd\ne\nf\ng\nh\n", "a\nb\nC\nd\ne\nf\ng\nh\nnew\n");
    assert_eq!(d, "@@ line 2 @@\n b\n-c\n+C\n d\n@@ line 8 @@\n h\n+new\n");
}


#[test]
fn a_value_flag_does_not_take_the_next_flag_as_its_value() {
    let parse = |list: &[&str]| parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(parse(&["--lift", "--apply", "--as", "x", "--place", "none"]).is_err());
}

#[test]
fn a_write_that_fails_is_listed_and_the_config_is_written_first() {
    let dir = site();
    let report = migrate(dir.path(), &args(&["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow"])).unwrap();
    let mut changes = report.changes;
    changes.push(FileChange { path: "Piers/p1.md/not-a-dir.md".into(), before: String::new(), after: "x".into() });
    let mut skipped = Vec::new();
    write_all(dir.path(), &mut changes, &mut skipped);
    assert_eq!(changes[0].path, CONFIG);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(skipped[0].reason.starts_with("could not be written"), "{skipped:?}");
}

#[test]
fn a_diff_of_a_huge_rewrite_shows_it_whole_without_matching() {
    let before: String = (0..3000).map(|i| format!("a{i}\n")).collect();
    let after: String = (0..3000).map(|i| format!("b{i}\n")).collect();
    let d = diff(&before, &after);
    assert_eq!(d.lines().filter(|l| l.starts_with('-')).count(), 3000);
    assert_eq!(diff("a\n", "a"), "@@ line endings or the final newline change @@\n");
}

#[test]
fn list_is_a_run_of_its_own_and_dry_run_says_what_the_plain_run_does() {
    let parse = |list: &[&str]| parse_args(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(parse(&["--list", "--json"]).unwrap().list);
    assert!(parse(&["--list", "--apply"]).is_err());
    assert_eq!(parse(&["--dry-run"]).unwrap_err(), "unknown flag --dry-run: without --apply, moss migrate writes nothing");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_folder_ordered_by_a_cascaded_sort_is_named_by_the_build_and_its_home_gets_series_true() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("Shelf/Shelf.md", "---\ntitle: Shelf\ncascade:\n  sort: order\n---\n\nShelf.\n"),
        ("Shelf/Books/Books.md", "---\ntitle: Books\n---\n\nBooks.\n"),
        ("Shelf/Books/a.md", "---\ntitle: A\nweight: 2\n---\n\nA.\n"),
        ("Shelf/Books/b.md", "---\ntitle: B\nweight: 1\n---\n\nB.\n"),
        // A step in its parent's sequence, which `series: false` would end.
        ("Walks/Walks.md", "---\ntitle: Walks\nseries: true\n---\n\nWalks.\n"),
        ("Walks/North/North.md", "---\ntitle: North\nlayout: article\nsort: order\n---\n\nNorth.\n"),
        ("Walks/North/a.md", "---\ntitle: A\norder: 1\n---\n\nA.\n"),
        ("Walks/North/b.md", "---\ntitle: B\norder: 2\n---\n\nB.\n"),
    ];
    for (rel, text) in files {
        write(dir.path(), rel, text);
    }
    let root = VaultRoot::resolve(dir.path());
    let ports = crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(root.as_str())));
    let built = crate::deploy::one_shot::build_and_seal(&root, ports, crate::build::PluginMode::Skip, false).await.unwrap();
    let sealed = crate::deploy::one_shot::require_sealed(built).unwrap();
    let named = sealed.unlinked_folders();
    let folder = |folder: &str, home: &str, step_in: Option<&str>| UnlinkedFolder { folder: folder.to_string(), home: home.to_string(), step_in: step_in.map(str::to_string) };
    assert_eq!(named, [folder("Shelf/Books", "Shelf/Books/Books.md", None), folder("Walks/North", "Walks/North/North.md", Some("Walks"))]);

    let pages: Vec<(String, String)> = files.iter().map(|(rel, text)| (rel.to_string(), text.to_string())).collect();
    let (changes, skipped) = series::plan(&pages, named);
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(changes.iter().map(|c| c.path.clone()).collect::<Vec<_>>(), named.iter().map(|f| f.home.clone()).collect::<Vec<_>>());
}


#[test]
fn properties_only_changes_config_and_preserves_choices_and_role_order() {
    let dir = site();
    let old = r#"min_moss_version = "0.15.32" # floor
[terms]
tags = false
# People
[terms.people]
fields = ["editor", "writer"] # roles
cards = true
[fields.writer]
label = "Words"
[fields."階段"]
type = "choice"
[fields."階段".of]
"乙" = "Second"
"甲" = "First"
"#;
    write(dir.path(), CONFIG, old);
    write(dir.path(), "extra.md", "---\nweight: 1\n---\n");
    let dry = migrate(dir.path(), &args(&["--properties"])).unwrap();
    assert_eq!(dry.changes.len(), 1);
    let config = dir.path().join(CONFIG);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), old);
    let applied = migrate(dir.path(), &args(&["--properties", "--apply"])).unwrap();
    assert!(applied.saved.is_some());
    assert_eq!(applied.changes, dry.changes);
    let after = std::fs::read_to_string(config).unwrap();
    assert!(after.contains("min_moss_version = \"0.15.35\" # floor"), "{after}");
    assert!(after.contains("# People\n[types.people]\nproperties = [\"editor\", \"writer\"] # roles\ncards = true"), "{after}");
    assert!(after.contains("\"乙\" = \"Second\"\n\"甲\" = \"First\""), "{after}");
    let doc = after.parse::<toml::Table>().unwrap();
    assert_eq!(doc["types"]["tags"].as_bool(), Some(false));
    assert!(doc["properties"].get("editor").is_none());
    assert!(doc["properties"]["writer"].get("type").is_none());
    assert_eq!(doc["properties"]["writer"]["label"].as_str(), Some("Words"));
    assert!(migrate(dir.path(), &args(&["--properties", "--apply"])).unwrap().changes.is_empty());
}

#[test]
fn properties_refuses_ambiguous_files_and_respects_newer_versions() {
    for input in [
        "[terms.page]\nfields = ['writer']",
        "[terms.people]\nfields = ['writer']\n[terms.artists]\nfields = ['writer']",
        "[fields.writer]\n[properties.writer]",
        "[fields.writer]\ntype = 'text'\n[terms.people]\nfields = ['writer']",
    ] {
        assert!(properties::plan(input).is_err(), "{input}");
    }
    let newer = "min_moss_version = '0.16.2'\n[fields.name]\ntype = 'text'\n";
    assert_eq!(properties::plan(newer).unwrap().unwrap(), newer.replace("[fields.", "[properties."));
    assert!(properties::plan("[terms.tags]\nline = true").unwrap().unwrap().contains("min_moss_version = \"0.15.35\""));
    for flag in ["--list", "--lift", "--import-sources"] {
        assert!(parse_args(&["--properties".into(), flag.into(), "foo".into()]).is_err());
    }
}

#[test]
fn later_rewrites_keep_the_new_sections() {
    let types = "[types.places]\ntype = \"place\"\nweight = 4\n";
    assert!(order::plan_config(types).unwrap().unwrap().contains("order = 4"));
    assert!(landscape::plan(types).unwrap().unwrap().contains("landscape = \"detail\""));
    let dir = site();
    write(dir.path(), CONFIG, types);
    let report = migrate(dir.path(), &args(&["--lift", "eyebrow", "--as", "stage", "--place", "eyebrow"])).unwrap();
    assert!(report.changes.iter().any(|c| c.path == CONFIG && c.after.contains("[properties.stage]")));
}

#[test]
fn lift_preserves_roles_and_the_section_that_owns_a_scalar() {
    let dir = site();
    let lift = args(&["--lift", "eyebrow", "--as", "writer", "--place", "facts"]);
    for config in [
        "[types.people]\nproperties=['writer']",
        "[types.people]\n[properties.writer]\ntype='people'",
        "[terms.people]\nfields=['writer']",
        "[properties.writer]\ntype='unknown'",
    ] {
        write(dir.path(), CONFIG, config);
        assert!(migrate(dir.path(), &lift).err().is_some_and(|e| e.contains("writer")), "{config}");
    }
    write(dir.path(), CONFIG, "[types.tags]\nline=true\n[fields.writer]\ntype='text'\n");
    let report = migrate(dir.path(), &lift).unwrap();
    let config = &report.changes.iter().find(|c| c.path == CONFIG).unwrap().after;
    let table: toml::Table = toml::from_str(config).unwrap();
    assert!(!table.contains_key("properties"));
    assert_eq!(table["fields"]["writer"]["place"].as_str(), Some("facts"));
}
