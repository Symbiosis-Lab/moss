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
    assert_eq!(body.matches("FIRSTPLAN").count(), 2, "a folder that fits neither shows the nearest: {body}");
}

/// Each spelling is asked for bare and with a folder that is out of date.
/// `false` means the lookup finds nothing; every lookup must end.
#[test]
fn a_lookup_by_name_ends_in_every_spelling() {
    use moss_core::content_graph::ContentGraph;
    use moss_core::resolve::fuzzy_path::{resolve_wikilink_warned, ResolvedRef};
    for (file, written, bare, moved) in [
        ("caf\u{e9}", "cafe\u{301}", true, true),
        ("cafe\u{301}", "caf\u{e9}", true, true),
        // This capital and its mark join into one character only in lower case.
        ("\u{1e96}okmah", "H\u{331}okmah", true, true),
        ("H\u{331}okmah", "H\u{331}okmah", false, false),
        ("H\u{331}okmah", "\u{1e96}okmah", false, false),
        ("straße", "STRAẞE", true, true),
        ("straße", "STRASSE", false, false),
        ("İzmir", "I\u{307}zmir", true, true),
        ("Οδός", "Οδός", true, true),
        // A capital sigma before the file's ending is not final, and in the link it is:
        // only the bare name is left to the index.
        ("ΟΔΟΣ", "ΟΔΟΣ", true, false),
        ("Ａ４", "ａ４", true, true),
        ("Ａ４", "A4", false, false),
        ("\u{301}", "\u{301}", true, true),
    ] {
        let path = format!("{file}.md");
        let site = ContentGraph::from_paths(&["index.md", &path]);
        let expect = |found: bool| if found { ResolvedRef::Found(path.clone()) } else { ResolvedRef::Unresolved };
        assert_eq!(resolve_wikilink_warned(written, &site, "index.md"), (expect(bare), None), "{written}");
        let (found, warning) = resolve_wikilink_warned(&format!("Old/{written}"), &site, "index.md");
        assert_eq!((found, warning.is_some()), (expect(moved), moved), "Old/{written}");
    }
    let site = ContentGraph::from_paths(&["index.md", "Moved.md"]);
    for (empty, expected) in [
        ("", ResolvedRef::Unresolved),
        // Only spaces name the root folder, as an address does.
        (" ", ResolvedRef::Found("/".into())),
        ("Old/", ResolvedRef::Unresolved),
        ("Old/ ", ResolvedRef::Unresolved),
    ] {
        assert_eq!(resolve_wikilink_warned(empty, &site, "index.md").0, expected, "{empty:?}");
    }
}

#[test]
fn a_spelling_only_the_index_knows_still_picks_the_nearest_of_several() {
    use moss_core::content_graph::ContentGraph;
    use moss_core::resolve::fuzzy_path::{resolve_wikilink_warned, wiki_note, ResolvedRef};
    let (near, far) = ("b/\u{1e96}okmah.md", "a/\u{1e96}okmah.md");
    let site = ContentGraph::from_paths(&["index.md", far, near, "b/c/p.md"]);
    for written in ["H\u{331}okmah", "Old/H\u{331}okmah"] {
        let (found, warning) = resolve_wikilink_warned(written, &site, "b/c/p.md");
        assert_eq!(found, ResolvedRef::Found(near.into()), "{written}");
        assert!(warning.is_some_and(|w| w.contains(near) && w.contains(far)), "{written}");
        assert_eq!(wiki_note(written, &site, "b/c/p.md").unwrap().choices(), [near, far], "{written}");
    }
}

#[test]
fn a_link_and_an_embed_find_a_note_that_left_the_written_folder() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHello\n"),
        ("Old/Stay.md", "stay\n"),
        ("New/Moved.md", "MOVEDBODY\n"),
        ("About.md", "ABOUTBODY\n"),
        ("a.md", "---\ntitle: A\n---\n\n[[Old/Moved]]\n\n[[Vault/About]]\n\n[[Vault/Moved]]\n\n[[Old/Nobody]]\n"),
        ("b.md", "---\ntitle: B\n---\n\n![[Old/Moved]]\n\n![[Vault/About]]\n"),
        ("c.md", "---\ntitle: C\n---\n\n![[Vault/Moved.md]]\n"),
    ]);
    let html = site.html("a/index.html");
    let body = written(&html);
    assert_eq!(body.matches("new/moved/\"").count(), 2, "{body}");
    assert_eq!(body.matches("about/\"").count(), 1, "{body}");
    assert!(!body.contains("nobody/\""), "a name no page has stays without a link: {body}");
    for (page, texts) in [("b", &["MOVEDBODY", "ABOUTBODY"][..]), ("c", &["MOVEDBODY"][..])] {
        let html = site.html(&format!("{page}/index.html"));
        let body = written(&html);
        assert!(texts.iter().all(|text| body.contains(text)), "{page}: {body}");
    }
}

#[test]
fn a_link_in_each_language_leads_to_the_page_of_that_language() {
    let hub = |label: &str| format!("---\ntitle: {label}\nurl: visit\n---\n\n- [[申请|{label}]]\n");
    let form = "---\ntitle: Form\nurl: stay\nlisted: false\n---\n\nText.\n";
    let (hans, en, hant) = (hub("申请入住"), hub("Ask to stay"), hub("申請入住"));
    let site = Site::in_language("zh-hans", "", &[
        ("index.md", "# 首页\n"),
        ("来访/index.md", &hans),
        ("来访/申请.md", form),
        ("en/index.md", "# Home\n"),
        ("en/来访/index.md", &en),
        ("en/来访/申请.md", form),
        ("zh-hant/index.md", "# 首頁\n"),
        ("zh-hant/来访/index.md", &hant),
        ("zh-hant/来访/申请.md", form),
    ]);
    for (tree, label) in [("", "申请入住"), ("en/", "Ask to stay"), ("zh-hant/", "申請入住")] {
        let html = site.html(&format!("{tree}visit/index.html"));
        let body = written(&html);
        assert!(body.contains(&format!("href=\"stay/\">{label}</a>")), "{tree}: {body}");
    }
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
