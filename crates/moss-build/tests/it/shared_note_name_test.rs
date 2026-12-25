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
