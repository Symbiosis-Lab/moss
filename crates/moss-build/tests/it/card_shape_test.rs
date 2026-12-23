//! A card says its own shape, and its text part has one name on every shape,
//! so a theme rule written once for a card reaches every route that draws it.

use crate::site::Site;

const NOTE: &str = "---\ntitle: Alpha\ndate: 2026-01-02\ndescription: Alpha has a description.\n---\nAlpha body.\n";

const HOME: &str = "---\ntitle: Home\n---\n\
## Embed\n\n![[Notes/]]\n\n\
## Minimal\n\n![[Notes/|style:minimal]]\n\n\
## Summary grid\n\n:::grid {.summary}\n[[Notes/Alpha]]\n+++\n[[Notes/Beta]]\n:::\n\n\
## Grid\n\n:::grid 2\n[[Notes/Alpha]]\n+++\n[[Notes/Beta]]\n:::\n\n\
## External\n\n:::grid 2\n[Elsewhere](https://example.org/)\n+++\n[[Notes/Beta]]\n:::\n";

/// Each `.moss-card` opening tag on the page, with the markup up to the next one.
fn cards(html: &str) -> Vec<(&str, &str)> {
    let starts: Vec<usize> = html
        .match_indices("class=\"moss-card")
        .filter(|(i, _)| matches!(html.as_bytes().get(i + 16), Some(b'"') | Some(b' ')))
        .map(|(i, _)| html[..i].rfind('<').unwrap())
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let end = starts.get(n + 1).copied().unwrap_or(html.len());
            let tag_end = s + html[s..].find('>').unwrap() + 1;
            (&html[s..tag_end], &html[tag_end..end])
        })
        .collect()
}

#[test]
fn every_route_draws_a_card_with_its_shape_and_one_text_part() {
    let site = Site::new(&[
        ("index.md", HOME),
        ("Notes/Notes.md", "---\ntitle: Notes\n---\nThe notes.\n"),
        ("Notes/Alpha.md", NOTE),
        ("Notes/Beta.md", &NOTE.replace("Alpha", "Beta").replace("01-02", "02-03")),
    ]);
    let mut shapes = std::collections::BTreeSet::new();
    for page in ["index.html", "notes/index.html"] {
        let html = site.html(page);
        for (tag, inner) in cards(&html) {
            let shape = tag
                .split("data-shape=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
                .unwrap_or_else(|| panic!("{page}: a card without data-shape: {tag}"));
            if shape != "minimal" {
                assert!(inner.contains("class=\"moss-card-body"), "{page}: a {shape} card's text part is not .moss-card-body: {tag}");
            }
            shapes.insert(shape.to_string());
        }
    }
    assert_eq!(shapes.into_iter().collect::<Vec<_>>(), ["grid", "list", "minimal"], "every shape is drawn by some route here");
}
