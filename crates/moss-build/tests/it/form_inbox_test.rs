//! A request form's entries are filed as pages in its inbox folder, which is
//! never published; moving one into the site publishes it.

use crate::site::Site;

const PAGE: &str = "---\norganisation: \"Jugendhaus Nord\"\nquelle: \"example.org/a\"\nentry: 7\n---\n\nBeratung fuer alle.\n";

fn address_of(site: &Site) -> Option<String> {
    site.served().into_iter().find(|a| a.contains("jugendhaus"))
}

#[test]
fn an_inbox_page_is_published_once_it_is_moved_into_the_site() {
    let site = Site::with_config(
        "\n[forms.melden]\ninbox = \"Inbox\"\n",
        &[("index.md", "---\ntitle: Melden\n---\n\nHome.\n"), ("Melder/index.md", "---\ntitle: Melder\n---\n\nAll.\n"), ("Inbox/2023-11-14-jugendhaus-nord.md", PAGE)],
    );
    assert_eq!(address_of(&site), None, "the inbox is never published");
    assert!(!site.served().iter().any(|a| a.to_lowercase().contains("inbox")));

    std::fs::rename(site.root.join("Inbox/2023-11-14-jugendhaus-nord.md"), site.root.join("Melder/jugendhaus-nord.md")).unwrap();
    site.rebuild();
    let address = address_of(&site).expect("the moved page is published");
    assert!(address.starts_with("melder/") || address.starts_with("/melder/"), "{address}");
}

/// Nothing in the built site names a page of an inbox the disk capitalises
/// differently from the config.
#[test]
fn an_inbox_capitalised_differently_on_disk_reaches_no_built_file() {
    let site = Site::with_config(
        "\n[forms.melden]\ninbox = \"Inbox\"\n",
        &[("index.md", "---\ntitle: Melden\n---\n\nHome.\n"), ("inbox/2023-11-14-jugendhaus-nord.md", PAGE)],
    );
    let output = site.output("");
    let files = || walkdir::WalkDir::new(&output).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).map(|e| e.into_path());
    assert!(files().any(|f| f.ends_with("index.html")));
    let named: Vec<_> = files()
        .filter(|f| {
            let address = f.strip_prefix(&output).unwrap().to_string_lossy().to_lowercase();
            address.contains("inbox") || String::from_utf8_lossy(&std::fs::read(f).unwrap()).to_lowercase().contains("jugendhaus")
        })
        .collect();
    assert!(named.is_empty(), "{named:?}");
}
