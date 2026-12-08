use super::super::{migrate_with, parse_args, Report};
use super::*;
use crate::build::place_map::country_map::resolve::tests::{fixtures, joined_in};
use crate::build::place_map::shapes::Found;

fn from_fixtures(file: &Borders) -> Result<Vec<u8>, String> {
    Ok(std::fs::read(fixtures().join(file.source)).unwrap())
}

fn offline(_: &Borders) -> Result<Vec<u8>, String> {
    Err("no route to host".to_string())
}

fn site(pages: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    for (path, text) in pages {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    dir
}

fn run(dir: &tempfile::TempDir, apply: bool, fetch: Fetch) -> Report {
    let flags: Vec<String> = if apply { vec!["--apply".to_string()] } else { Vec::new() };
    migrate_with(dir.path(), &parse_args(&flags).unwrap(), fetch).unwrap()
}

fn read(dir: &tempfile::TempDir, path: &str) -> String {
    std::fs::read_to_string(dir.path().join(path)).unwrap()
}

/// Written for moss 0.15.30, which coloured every row.
const RISK: &str = "---\ntitle: Risk levels\ncountry_map:\n  by: Level # the desk's word\n  levels: [Low, High]\n---\n| Country | Level |\n|---|---|\n| UK | High |\n| Burma | Low |\n| Palestine | Low |\n| SSD | High |\n| ivory coast | Low |\n";
const STATES: &str = "---\ntitle: States\ncountry_map:\n  by: Count\n  binned: [1, 5]\n  within: Germany\n---\n| State | Count |\n|---|---|\n| DE-BY | 12 |\n| Hessen | 3 |\n";

#[test]
fn the_pinned_files_are_the_ones_in_the_repository() {
    for file in [&COUNTRIES, &GERMAN_STATES] {
        let bytes = from_fixtures(file).unwrap();
        verify_sha256(&bytes, file.sha256).unwrap();
        assert_eq!(bytes.len(), file.bytes, "{}", file.name);
    }
}

#[test]
fn a_map_without_shapes_is_drawn_again_once_migrated_and_a_second_run_changes_nothing() {
    let dir = site(&[("risk.md", RISK), ("states.md", STATES)]);
    for page in ["risk.md", "states.md"] {
        let before = joined_in(dir.path(), page);
        assert!(before.drawn.is_empty(), "{page}");
        assert_eq!(before.problems.len(), 1, "{:?}", before.problems);
    }

    let report = run(&dir, true, &from_fixtures);
    assert!(report.saved.is_some() && report.skipped.is_empty(), "{}", report.to_text());
    assert_eq!(read(&dir, "risk.md"), RISK.replace("  levels: [Low, High]\n", "  levels: [Low, High]\n  shapes: .moss/maps/countries.geojson\n"));
    assert!(read(&dir, "states.md").contains("  shapes: .moss/maps/german-states.geojson\n"));

    for (page, drawn, rows) in [("risk.md", 237, 5), ("states.md", 16, 2)] {
        let after = joined_in(dir.path(), page);
        assert_eq!(after.problems, Vec::<String>::new(), "{page}");
        assert_eq!((after.drawn.len(), after.rows.len()), (drawn, rows), "{page}");
        assert!(after.rows.iter().all(|r| r.level.is_some()), "{page}: every row is coloured");
        assert!(after.shapes.notice.contains("Natural Earth"), "the build publishes the credit");
    }
    let again = run(&dir, true, &offline);
    assert!(again.changes.is_empty() && again.borders.is_empty() && again.skipped.is_empty(), "{}", again.to_text());
}

#[test]
fn a_dry_run_names_the_file_its_size_and_source_and_fetches_nothing() {
    let dir = site(&[("risk.md", RISK)]);
    let report = run(&dir, false, &|_| panic!("a dry run goes nowhere"));
    let text = report.to_text();
    assert!(text.contains("+  shapes: .moss/maps/countries.geojson\n"), "{text}");
    assert!(text.contains(&format!("Adds .moss/maps/countries.geojson (242 KB, from Natural Earth, public domain), downloaded from {}.", COUNTRIES.url())), "{text}");
    assert!(text.contains("This would write 2 files."), "{text}");
    assert!(!text.contains("FeatureCollection"));
    assert_eq!(read(&dir, "risk.md"), RISK);
    assert!(!dir.path().join(DIR).exists());
}

#[test]
fn offline_or_with_wrong_bytes_the_map_page_stays_as_written_and_the_other_rules_still_run() {
    let wrong = |_: &Borders| Ok(b"a sign-in page".to_vec());
    for fetch in [&offline as Fetch, &wrong] {
        let dir = site(&[("risk.md", RISK), (".moss/config.toml", "[terms.series]\nweight = 2\n")]);
        let report = run(&dir, true, fetch);
        assert_eq!(read(&dir, "risk.md"), RISK, "{}", report.to_text());
        assert_eq!(read(&dir, ".moss/config.toml"), "[terms.series]\norder = 2\n");
        assert!(!dir.path().join(DIR).exists());
        assert_eq!(report.skipped.len(), 1);
        assert!(report.skipped[0].reason.contains("could not be downloaded") && report.skipped[0].reason.contains("run this again when online"), "{:?}", report.skipped);
    }
}

#[test]
fn a_map_with_its_own_shapes_or_one_moss_never_drew_is_left_alone() {
    let own = RISK.replace("  levels", "  shapes: mine.geojson\n  levels");
    let france = STATES.replace("Germany", "France");
    let dir = site(&[("own.md", &own), ("france.md", &france), ("plain.md", "---\ntitle: Plain\n---\nText.\n")]);
    let report = run(&dir, true, &|_| panic!("nothing to fetch"));
    assert!(report.changes.is_empty() && report.skipped.is_empty(), "{}", report.to_text());
}

#[test]
fn a_file_of_that_name_with_other_borders_is_never_replaced() {
    let dir = site(&[("risk.md", RISK)]);
    std::fs::create_dir_all(dir.path().join(DIR)).unwrap();
    std::fs::write(dir.path().join(COUNTRIES.path()), "mine").unwrap();
    let report = run(&dir, true, &from_fixtures);
    assert_eq!(read(&dir, ".moss/maps/countries.geojson"), "mine");
    assert_eq!(read(&dir, "risk.md"), RISK);
    assert!(report.skipped[0].reason.contains("already there with other borders"), "{:?}", report.skipped);
}

#[test]
fn a_notice_already_in_the_folder_keeps_its_text() {
    let dir = site(&[("risk.md", RISK)]);
    std::fs::create_dir_all(dir.path().join(DIR)).unwrap();
    std::fs::write(dir.path().join(".moss/maps/NOTICE"), "Harbor survey, 1921.\n").unwrap();
    run(&dir, true, &from_fixtures);
    assert_eq!(read(&dir, ".moss/maps/NOTICE"), format!("Harbor survey, 1921.\n\n{NOTICE}"));
}

#[test]
fn the_country_s_formal_name_finds_its_states() {
    let dir = site(&[("states.md", &STATES.replace("Germany", "Federal Republic of Germany"))]);
    run(&dir, true, &from_fixtures);
    let after = joined_in(dir.path(), "states.md");
    assert_eq!((after.drawn.len(), after.rows.len()), (16, 2), "{:?}", after.problems);
    assert!(matches!(after.shapes.find("DEU", |f| f.is_top_level()), Found::One(_)));
}
