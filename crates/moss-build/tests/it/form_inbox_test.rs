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
