//! A `floating_nav` site gives every page with a path the floating nav island,
//! and the island lists the page's sections only when they hold enough text: a
//! page of two headings over a card grid and a few links has no sections
//! button, nor does a listing moss generates.

use crate::site;

use site::Site;

fn words(n: usize) -> String {
    vec!["word"; n].join(" ")
}

fn pages() -> Vec<(&'static str, String)> {
    vec![
        ("index.md", "---\ntitle: Harbour\n---\n\nHome text.\n".into()),
        ("works/index.md", format!("---\ntitle: Works\n---\n\n{}\n\n## All\n\n![[./]]\n\n## Elsewhere\n\n- [One](https://example.com/one)\n- [Two](https://example.com/two)\n", words(200))),
        ("works/a.md", format!("---\ntitle: A long piece\n---\n\n## First\n\n{}\n\n## Second\n\n{}\n", words(120), words(120))),
        ("works/b.md", "---\ntitle: B\n---\n\nShort.\n".into()),
        ("works/bare.md", "---\ntitle: Bare\nchrome: none\n---\n\nShort.\n".into()),
        ("works/notes/c.md", "---\ntitle: C\n---\n\nShort.\n".into()),
    ]
}

fn site(config: &str) -> Site {
    let pages = pages();
    let refs: Vec<(&str, &str)> = pages.iter().map(|(p, b)| (*p, b.as_str())).collect();
    Site::with_config(config, &refs)
}

#[test]
fn every_page_with_a_path_has_the_island_and_a_long_article_the_sections_button() {
    let site = site("floating_nav = true\n");
    // Headings over cards, a short page, a listing moss generates.
    for page in ["works/index.html", "works/b/index.html", "works/notes/index.html"] {
        let html = site.html(page);
        assert!(html.contains(r#"class="moss-nav-island""#), "{page}: {html}");
        assert!(html.contains(r#"class="moss-nav-island-trail""#), "{page}: {html}");
        assert!(!html.contains("moss-nav-island-sections") && !html.contains("data-island-menu"), "{page}: {html}");
    }
    let article = site.html("works/a/index.html");
    assert!(article.contains(r#"class="moss-nav-island""#), "{article}");
    assert!(article.contains(r#"class="moss-nav-island-sections""#), "{article}");
    for page in ["index.html", "works/bare/index.html"] {
        assert!(!site.html(page).contains(r#"class="moss-nav-island""#), "{page} has no path");
    }
}

#[test]
fn a_site_with_no_header_keeps_the_controls_without_the_sections_button() {
    let site = site("header = \"none\"\n");
    let hub = site.html("works/index.html");
    assert!(hub.contains(r#"data-header="none""#), "{hub}");
    assert!(hub.contains(r#"class="nav-icons""#), "{hub}");
    assert!(!hub.contains(r#"class="moss-nav-island-sections""#), "{hub}");
    let article = site.html("works/a/index.html");
    assert!(article.contains(r#"class="moss-nav-island-sections""#), "{article}");
}

/// On the home page the bar's site name would link to the page it is on,
/// over a title that already names the site: with no sections to list the bar
/// holds nothing, so there is none, and the controls stay loose.
#[test]
fn a_site_with_no_header_draws_no_bar_on_a_home_page_with_nothing_for_it() {
    let home = "---\ntitle: Harbour\nsubtitle: A guide.\n---\n\n# Harbour\n\nIntro.\n\n## Local\n\n![[works/]]\n\n## Books\n\n- [One](https://example.com/one)\n";
    let site = Site::with_config("header = \"none\"\n", &[("index.md", home), ("works/a.md", "---\ntitle: A\n---\n\nShort.\n")]);
    let html = site.html("index.html");
    assert!(!html.contains(r#"class="moss-nav-island""#), "{html}");
    assert!(html.contains(r#"class="nav-icons""#), "{html}");
    assert!(site.html("works/a/index.html").contains(r#"data-header="none""#), "an inner page keeps its way home");

    // A logo shows nowhere else, and a long home lists its sections.
    let long_home = format!("---\ntitle: Harbour\n---\n\n## First\n\n{}\n\n## Second\n\n{}\n", words(120), words(120));
    for home in [long_home.as_str(), "---\ntitle: Harbour\nlogo: mark.svg\n---\n\nIntro.\n"] {
        let site = Site::with_config("header = \"none\"\n", &[("index.md", home), ("mark.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>")]);
        let html = site.html("index.html");
        assert!(html.contains(r#"data-header="none""#), "{html}");
    }
}

#[test]
fn the_members_version_of_a_page_lists_the_sections_its_whole_body_earns() {
    let body = format!("---\ntitle: Members piece\nmembers: subscribers\n---\n\nShort preview.\n<!--members-only-->\n\n## First\n\n{}\n\n## Second\n\n{}\n", words(120), words(120));
    let site = Site::with_config("floating_nav = true\n", &[("index.md", "---\ntitle: Harbour\n---\n\nHome.\n"), ("piece.md", body.as_str())]);
    let public = site.html("piece/index.html");
    assert!(!public.contains(r#"class="moss-nav-island-sections""#), "{public}");
    let whole = site.html("_gated/piece/index.html");
    assert!(whole.contains(r#"class="moss-nav-island-sections""#), "{whole}");
}

/// `breadcrumb: label` on the home page swaps the header trail for a parent
/// link above the title; the island that returns on scroll keeps its path.
#[test]
fn a_breadcrumb_label_keeps_the_island_and_its_sections_on_a_long_page() {
    let mut pages = pages();
    pages[0].1 = "---\ntitle: Harbour\nbreadcrumb: label\n---\n\nHome text.\n".into();
    let refs: Vec<(&str, &str)> = pages.iter().map(|(p, b)| (*p, b.as_str())).collect();
    let site = Site::with_config("floating_nav = true\n", &refs);
    let article = site.html("works/a/index.html");
    assert!(article.contains(" data-path-menu"), "{article}");
    assert!(article.contains(r#"class="moss-nav-island""#), "{article}");
    assert!(article.contains(r#"class="moss-nav-island-trail""#), "{article}");
    assert!(article.contains(r#"class="moss-nav-island-sections""#), "{article}");
    assert!(article.contains("moss-parent-label"), "{article}");
    let header = &article[article.find("<header").unwrap()..article.find("</header>").unwrap()];
    assert!(!header.contains("breadcrumb-separator"), "label mode draws no header trail: {header}");
}
