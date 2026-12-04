//! `[site] children_count` says once what every listing's cards count in: a
//! site that writes it there builds the same files as one that writes it on
//! each kind and each listing page.

use std::collections::BTreeMap;

use crate::site::Site;

const WORDING: &str = "{n} entry|{n} entries";
const KINDS: [(&str, &str); 5] = [("towns", "town"), ("rivers", "river"), ("trades", "trade"), ("eras", "era"), ("patrons", "patron")];

fn entry(path: &str, values: [&str; 5]) -> (String, String) {
    let fields: String = KINDS.iter().zip(values).map(|((_, field), value)| format!("{field}: [{value}]\n")).collect();
    (path.to_string(), format!("---\ntitle: {path}\n{fields}date: 2026-03-01\n---\n\nText.\n"))
}

/// The site with the wording on each kind and listing page (`per_copy`), or
/// once under `[site]`.
fn atlas(per_copy: bool) -> Site {
    let own = |front: &str| if per_copy { format!("{front}children_count: \"{WORDING}\"\n") } else { front.to_string() };
    let mut config = if per_copy { String::new() } else { format!("children_count = \"{WORDING}\"\n") };
    for (kind, field) in KINDS {
        config.push_str(&format!("\n[terms.{kind}]\nfields = [\"{field}\"]\n"));
        if per_copy {
            config.push_str(&format!("count = \"{WORDING}\"\n"));
        }
    }
    let home = format!("---\n{}---\n\n![[entries/|style:grid]]\n", own("title: Home\n"));
    let entries = format!("---\n{}---\n", own("title: Entries\n"));
    let pages = [
        entry("entries/north/mill.md", ["Elmford", "Wend", "Milling", "Early", "Hale"]),
        entry("entries/north/forge.md", ["Elmford", "Wend", "Smithing", "Early", "Hale"]),
        entry("entries/south/quay.md", ["Brack", "Sallow", "Milling", "Late", "Orme"]),
    ];
    let mut files: Vec<(&str, &str)> = vec![
        ("index.md", &home),
        ("entries/index.md", &entries),
        ("entries/north/index.md", "---\ntitle: North\n---\n"),
        ("entries/south/index.md", "---\ntitle: South\n---\n"),
    ];
    files.extend(pages.iter().map(|(p, b)| (p.as_str(), b.as_str())));
    Site::with_config(&config, &files)
}

fn output(site: &Site) -> BTreeMap<String, Vec<u8>> {
    let root = site.output("");
    walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().strip_prefix(&root).unwrap().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect()
}

#[test]
fn one_site_wording_builds_what_seven_copies_build() {
    let per_copy = atlas(true);
    // Each copy is read: every kind's root and both listing pages count in it.
    for page in KINDS.iter().map(|(kind, _)| format!("{kind}/index.html")).chain(["index.html".into(), "entries/index.html".into()]) {
        let html = per_copy.html(&page);
        assert!(html.contains(" entries<") || html.contains(" entry<"), "{page} counts in the wording: {html}");
        assert!(!html.contains(" articles<") && !html.contains(" article<"), "{page} keeps no built-in count: {html}");
    }
    let once = atlas(false);
    let (a, b) = (output(&per_copy), output(&once));
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    let differ: Vec<&String> = a.iter().filter(|(path, bytes)| b.get(*path) != Some(bytes)).map(|(path, _)| path).collect();
    assert!(differ.is_empty(), "files that differ: {differ:?}");
}

#[test]
fn a_kind_s_count_and_a_page_s_children_count_win_over_the_site_s() {
    let config = format!("children_count = \"{WORDING}\"\n\n[terms.towns]\nfields = [\"town\"]\ncount = \"{{n}} place|{{n}} places\"\n");
    let site = Site::with_config(&config, &[
        ("index.md", "---\ntitle: Home\nchildren_count: \"{n} record|{n} records\"\n---\n\n![[entries/|style:grid]]\n"),
        ("entries/index.md", "---\ntitle: Entries\n---\n"),
        ("entries/north/index.md", "---\ntitle: North\n---\n"),
        ("entries/north/mill.md", "---\ntitle: Mill\ntown: [Elmford]\ndate: 2026-03-01\n---\n"),
        ("entries/north/forge.md", "---\ntitle: Forge\ntown: [Elmford]\ndate: 2026-03-01\n---\n"),
    ]);
    let (home, entries, towns) = (site.html("index.html"), site.html("entries/index.html"), site.html("towns/index.html"));
    assert!(home.contains(">2 records<") && !home.contains(" entries<"), "{home}");
    assert!(entries.contains(">2 entries<"), "{entries}");
    assert!(towns.contains(">2 places<") && !towns.contains(" entries<"), "{towns}");
}
