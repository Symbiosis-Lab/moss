use super::*;
use std::collections::BTreeMap;

#[test]
fn a_table_is_known_by_its_extension_or_its_export_format() {
    assert_eq!(table_delimiter("/data/Projekte.CSV"), Some(','));
    assert_eq!(table_delimiter("liste.tsv"), Some('\t'));
    assert_eq!(table_delimiter("https://docs.google.com/spreadsheets/d/x/export?format=csv&gid=0"), Some(','));
    assert_eq!(table_delimiter("https://docs.google.com/spreadsheets/d/e/x/pub?output=tsv"), Some('\t'));
    assert_eq!(table_delimiter("https://example.org/table.csv"), Some(','));
    assert_eq!(table_delimiter("https://example.org/posts/"), None);
    assert_eq!(table_delimiter("export.xml"), None);
}

const CONFIG: &str = "[terms.gefoerdert]\nfields = [\"foerderer\"]\n\n[fields.beginn]\ntype = \"date\"\n\n[fields.summe]\ntype = \"number\"\n";

fn run(folder: &Path, table: &str) -> Vec<String> {
    let address = url::Url::parse("file:///foerderung.csv").unwrap();
    import(table, ',', &address, folder, &TableColumns::default(), &mut ImportSession::default(), &|_| {}).expect("the import").report
}

/// Every page of the folder: its file name, frontmatter and body.
fn pages(folder: &Path) -> BTreeMap<String, (HashMap<String, Value>, String)> {
    std::fs::read_dir(folder).unwrap().filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .map(|e| {
            let text = std::fs::read_to_string(e.path()).unwrap();
            let body = moss_core::frontmatter::frontmatter_span(&text).and_then(|s| text.get(s.body..)).unwrap_or(&text).trim().to_string();
            (e.file_name().to_string_lossy().into_owned(), (moss_core::frontmatter::frontmatter_map(&text), body))
        })
        .collect()
}

fn titled<'a>(pages: &'a BTreeMap<String, (HashMap<String, Value>, String)>, title: &str) -> Vec<(&'a String, &'a HashMap<String, Value>, &'a String)> {
    pages.iter().filter(|(_, (f, _))| f.get("title").and_then(Value::as_str) == Some(title)).map(|(n, (f, b))| (n, f, b)).collect()
}

fn text(value: &str) -> Value {
    Value::String(value.into())
}

#[test]
fn a_declared_number_is_written_as_a_number_in_the_sites_decimal_mark() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    std::fs::write(dir.path().join(".moss/config.toml"), format!("[site]\nlang = \"de\"\n\n{CONFIG}")).unwrap();
    let report = run(dir.path(), "Vorhaben,Summe\nA,3\nB,\"2,5\"\n");
    let all = pages(dir.path());
    let summe = |t| titled(&all, t)[0].1["summe"].clone();
    assert_eq!((summe("A"), summe("B")), (Value::from(3), Value::from(2.5)), "{report:?}");
}

#[test]
fn a_table_imported_into_a_subfolder_keeps_the_sites_files_at_its_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    std::fs::write(dir.path().join(".moss/config.toml"), CONFIG).unwrap();
    let projects = dir.path().join("projekte");
    std::fs::create_dir_all(&projects).unwrap();
    let report = run(&projects, "Vorhaben,Foerderer\nA,Bund; Land\n");
    assert!(!projects.join(".moss").exists(), "a .moss/ in the subfolder would start a second site");
    let page = &pages(&projects)["A.md"].0;
    assert_eq!(page["foerderer"], Value::Sequence(vec![text("Bund"), text("Land")]), "the site's own declarations apply: {report:?}");
    run(&projects, "Vorhaben,Foerderer\nA,Stadt\n");
    assert_eq!(pages(&projects).len(), 1, "a re-import into the subfolder finds its page");
}

#[test]
fn a_table_imports_one_page_per_row_and_a_reimport_updates_them_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join(".moss")).unwrap();
    std::fs::write(folder.join(".moss/config.toml"), CONFIG).unwrap();
    let first = "Vorhaben,Foerderer,Beginn,Verfahrensstand\n\
        \"Park, Nord\",Bund; Land,2024-03-01,offen\n\
        Park Süd,Land,,laufend\n\
        \"Park, Nord\",Stadt,2025-01-01,\"zu \"\"prüfen\"\"\"\n\
        Altstadt,Bund,bald,fertig\n";
    let report = run(folder, first);

    let after = pages(folder);
    assert_eq!(after.len(), 4, "one page per row: {:?}", after.keys());
    let nord = titled(&after, "Park, Nord");
    assert_eq!(nord.len(), 2, "a repeated title is two pages");
    assert_ne!(nord[0].0, nord[1].0);
    let foerderer: Vec<_> = nord.iter().map(|(_, f, _)| f["foerderer"].clone()).collect();
    assert!(foerderer.contains(&Value::Sequence(vec![text("Bund"), text("Land")])), "a name list splits on ;: {foerderer:?}");
    assert!(nord.iter().any(|(_, f, _)| f["verfahrensstand"] == text("zu \"prüfen\"")));
    let sued = &titled(&after, "Park Süd")[0];
    assert!(!sued.1.contains_key("beginn"), "an empty cell writes nothing");
    assert_eq!(sued.1["origin"], text("file:///foerderung.csv?row=Park+S%C3%BCd"));
    assert!(report.iter().any(|l| l.contains("[fields.verfahrensstand]")), "an undeclared column names its declaration: {report:?}");
    assert!(!report.iter().any(|l| l.contains("[fields.beginn]") || l.contains("[fields.foerderer]")), "{report:?}");
    assert!(report.iter().any(|l| l.starts_with("Row 5, beginn:")), "a declared date is checked: {report:?}");

    let sued_path = folder.join(sued.0);
    let own = format!("{}\nEigener Text.\n", std::fs::read_to_string(&sued_path).unwrap().trim_end());
    std::fs::write(&sued_path, own).unwrap();

    let second = "Vorhaben,Foerderer,Beginn,Verfahrensstand\n\
        \"Park, Nord\",Bund; Land,2024-03-01,offen\n\
        Park Süd,Land,2024-06-01,fertig\n\
        \"Park, Nord\",Stadt,2025-01-01,\"zu \"\"prüfen\"\"\"\n";
    let report = run(folder, second);

    let again = pages(folder);
    assert_eq!(again.len(), 4, "a re-import makes no second copy, and a removed row's page stays: {:?}", again.keys());
    let sued = &titled(&again, "Park Süd")[0];
    assert_eq!((&sued.1["verfahrensstand"], &sued.1["beginn"]), (&text("fertig"), &text("2024-06-01")), "the table's columns replace the page's");
    assert_eq!(sued.2, "Eigener Text.", "the body stays the author's");
    let nord = titled(&again, "Park, Nord");
    assert_eq!(nord.len(), 2);
    let altstadt = titled(&again, "Altstadt");
    assert!(report.iter().any(|l| l.contains("no longer in the table") && l.contains(altstadt[0].0.as_str())), "{report:?}");
}

#[test]
fn a_built_in_yes_or_no_column_is_written_as_a_boolean_so_the_row_stays_listed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    std::fs::write(dir.path().join(".moss/config.toml"), CONFIG).unwrap();
    let report = run(dir.path(), "title,date,external_url,partial,listed,kind\nAnother,2021-03-04,https://example.org/b,true,true,Opinion\n");
    let all = pages(dir.path());
    let row = titled(&all, "Another")[0].1;
    assert_eq!((row["partial"].clone(), row["listed"].clone()), (Value::Bool(true), Value::Bool(true)), "{report:?}");
    let text = std::fs::read_to_string(dir.path().join(titled(&all, "Another")[0].0)).unwrap();
    assert!(!text.contains("'true'"), "a quoted 'true' is text, and a page whose `listed` is text drops from listings:\n{text}");
}
