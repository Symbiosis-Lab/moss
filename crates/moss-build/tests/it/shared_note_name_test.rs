//! A page keeps the text and links it shows when other files share a note's name.

use crate::site::Site;

/// What the author wrote, without the list of child notes, which repeats their text.
fn written(html: &str) -> &str {
    html.split_once("<article").unwrap().1.split("moss-cards-container").next().unwrap()
}

#[test]
fn an_embed_and_a_link_show_the_nearest_note_of_a_shared_name() {
    let page = "---\ntitle: Year\n---\n\n![[plan.md]]\n\nSee [[plan]].\n";
    let site = Site::new(&[
        ("index.md", "# Home\n"),
        ("talks/a/2025/index.md", page),
        ("talks/a/2025/plan.md", "FIRSTPLAN\n"),
        ("talks/b/2026/index.md", page),
        ("talks/b/2026/plan.md", "SECONDPLAN\n"),
        ("talks/c/index.md", "---\ntitle: C\n---\n\n![[plan.md]]\n\n![[nowhere/plan.md]]\n"),
    ]);
    for (year, own, other) in [("a/2025", "FIRSTPLAN", "SECONDPLAN"), ("b/2026", "SECONDPLAN", "FIRSTPLAN")] {
        let html = site.html(&format!("talks/{year}/index.html"));
        let body = written(&html);
        assert!(body.contains(own) && !body.contains(other), "{year}: {body}");
        assert!(body.contains("plan/\">plan</a>"), "{year}: the link is kept: {body}");
    }
    let html = site.html("talks/c/index.html");
    let body = written(&html);
    assert_eq!(body.matches("FIRSTPLAN").count(), 1, "a wrong folder shows nothing: {body}");
}

#[test]
fn a_wiki_link_to_an_address_a_folder_page_sets_is_kept() {
    let site = Site::new(&[
        ("index.md", "# Home\n\nSee [[/prizes/launch/|the launch]].\n"),
        ("awards/index.md", "---\ntitle: Awards\nurl: prizes\n---\n\nText.\n"),
        ("awards/night/index.md", "---\ntitle: Launch\nurl: launch\n---\n\nText.\n"),
    ]);
    let html = site.html("index.html");
    assert!(html.contains("prizes/launch/\">the launch</a>"), "{html}");
}
