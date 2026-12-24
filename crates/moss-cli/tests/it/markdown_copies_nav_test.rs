//! A markdown copy is a way around the site: the nav bar's entries and the
//! language links stand above its title, a shortened list ends with the link to
//! the rest, and an embedded web page has a readable name.

use super::markdown_copies_private_test::{copies, page, site, Built};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use std::collections::BTreeSet;

const CONFIG: &str = "schema_version = 6\n[site]\nlang = 'zh-Hans'\nurl = 'https://example.com/'\n";

fn files(header: &str) -> Vec<(&'static str, String)> {
    let dated = |title: &str, day: u32| page(&format!("title: {title}\ndate: 2026-01-{day:02}"), &format!("{title}的正文。"));
    let mut files = vec![
        (".moss/config.toml", format!("{CONFIG}{header}")),
        ("林舟.md", page("home: true\ntranslationKey: home\nchildren_limit: 4\nchildren_more: \"[[全部文章]]\"\nchildren_group: none\nchildren_depth: all", "看星星。")),
        ("全部文章.md", page("url: archive\nchildren: \"[[林舟]]\"\nchildren_depth: all\nchildren_style: list\nnav: false", "")),
        ("关于.md", page("title: 关于", "一点介绍。")),
        ("文字/文字.md", page("title: 文字\nnav: true", "写过的东西。")),
        ("文字/专题.md", page("title: 专题\nnav: true\ndate: 2026-01-01", "子菜单。")),
        ("文字/一.md", dated("随笔一", 2)),
        ("文字/二.md", dated("随笔二", 3)),
        ("文字/三.md", dated("随笔三", 4)),
        ("文字/四.md", dated("随笔四", 5)),
        ("交互/交互.md", page("title: 交互\nnav: true", "![[particle-universe.html|会动的星空]]")),
        ("交互/活的空间.md", page("title: 活的空间\ndate: 2026-01-09\ntranslationKey: living-space\ncover: \"[[particle-universe.html]]\"", "![[particle-universe.html]]")),
        ("交互/particle-universe.html", "<!doctype html><html><head><title>粒子宇宙 &amp; 光</title></head><body>x</body></html>".to_string()),
    ];
    files.extend([
        ("en/index.md", page("title: Lin Zhou\nhome: true\ntranslationKey: home", "Stars.")),
        ("en/interactive/index.md", page("title: Interactive\nnav: true", "Things that move.")),
        ("en/interactive/living-space.md", page("title: Space that is alive\ndate: 2026-01-09\ntranslationKey: living-space", "A room.")),
        ("de/index.md", page("title: Lin Zhou\nhome: true", "Sterne.")),
    ]);
    files
}

/// The line above the title: whatever stands between the front matter and it.
fn line(copy: &str) -> Option<&str> {
    let body = copy.strip_prefix("---\n").unwrap().split_once("\n---\n").unwrap().1;
    body.lines().find(|l| !l.is_empty()).filter(|l| !l.starts_with("# "))
}

/// The output path a link written in the file at `from` names.
fn resolved(from: &str, href: &str) -> String {
    let base = url::Url::parse("http://site.invalid/").unwrap().join(from).unwrap();
    let url = base.join(href).unwrap();
    if url.host_str() != base.host_str() {
        return url.to_string();
    }
    decoded(url.path()).trim_start_matches('/').to_string()
}

fn decoded(path: &str) -> String {
    let mut pieces = path.split('%');
    let mut out = pieces.next().unwrap_or_default().as_bytes().to_vec();
    for piece in pieces {
        out.push(u8::from_str_radix(&piece[..2], 16).unwrap());
        out.extend_from_slice(piece[2..].as_bytes());
    }
    String::from_utf8(out).unwrap()
}

/// Every link of `text`, as a CommonMark reader finds it: its words and address.
fn links(text: &str) -> Vec<(String, String)> {
    let (mut found, mut open): (Vec<(String, String)>, Option<(String, String)>) = (Vec::new(), None);
    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => open = Some((String::new(), dest_url.to_string())),
            Event::End(TagEnd::Link) => found.extend(open.take()),
            Event::Text(words) | Event::Code(words) => {
                if let Some((name, _)) = open.as_mut() {
                    name.push_str(&words);
                }
            }
            _ => {}
        }
    }
    found
}

/// The line's parts: each name, with the file its link names.
fn parts(built: &Built, rel: &str) -> Vec<(String, Option<String>)> {
    let copy = built.read(rel);
    let line = line(&copy).unwrap_or_else(|| panic!("{rel} has no menu line:\n{copy}"));
    line.split(" · ").map(|part| match links(part).pop() {
        Some((name, href)) => (name, Some(resolved(rel, &href))),
        None => (part.to_string(), None),
    }).collect()
}

fn names(built: &Built, rel: &str) -> Vec<String> {
    parts(built, rel).into_iter().map(|(name, _)| name).collect()
}

fn target(built: &Built, rel: &str, name: &str) -> Option<String> {
    let parts = parts(built, rel);
    parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("{rel}: no {name} in {parts:?}")).1.clone()
}

/// The top-level names of a page's nav bar, in order.
fn html_menu(html: &str) -> Vec<String> {
    let after = html.split_once(r#"id="nav-links">"#).expect("a nav bar").1;
    let mut bar = after.split_once("</div>").unwrap().0.to_string();
    while let Some((before, list)) = bar.split_once("<ul ") {
        bar = format!("{before}{}", list.split_once("</ul>").unwrap().1);
    }
    bar.split("<a ").skip(1).map(|a| a.split_once('>').unwrap().1.split_once("</a>").unwrap().0.to_string()).collect()
}

/// The languages a page's nav bar links, in its order, under the names a copy gives them.
fn html_languages(html: &str) -> Vec<String> {
    html.split(r#"class="nav-lang-link" hreflang=""#).skip(1).map(|at| {
        match at.split_once('"').unwrap().0.split('-').next().unwrap() {
            "en" => "English",
            "de" => "Deutsch",
            "zh" => "简体中文",
            other => panic!("{other}"),
        }
        .to_string()
    }).collect()
}

#[test]
fn every_copy_opens_with_the_menu_of_its_page_and_the_language_links() {
    let built = site(&files(""));
    let article = "交互/活的空间/index.md";
    let menu = html_menu(&built.read("交互/活的空间/index.html"));
    assert_eq!(menu.len(), 3, "{menu:?}");
    let mut expected = vec!["林舟".to_string()];
    expected.extend(menu);
    let languages = html_languages(&built.read("交互/活的空间/index.html"));
    assert_eq!(languages.len(), 2, "{languages:?}");
    expected.extend(languages.into_iter().map(|name| if name == "Deutsch" { "Deutsch (Startseite)".to_string() } else { name }));
    assert_eq!(names(&built, article), expected);
    assert_eq!(target(&built, article, "林舟").unwrap(), "index.md");
    assert_eq!(target(&built, article, "交互").unwrap(), "交互/index.md", "the section the page is in is linked");
    assert_eq!(target(&built, article, "English").unwrap(), "en/interactive/living-space/index.md");
    assert_eq!(target(&built, article, "Deutsch (Startseite)").unwrap(), "de/index.md");

    assert_eq!(target(&built, "关于/index.md", "关于"), None, "the page you are on");
    assert_eq!(target(&built, "en/interactive/living-space/index.md", "简体中文").unwrap(), article);

    let copy = built.read(article);
    assert!(copy.find(line(&copy).unwrap()).unwrap() < copy.find("# 活的空间").unwrap(), "{copy}");
    let feed = built.feed();
    assert!(!feed.contains("Startseite") && !feed.contains("index.md"), "{feed}");
}

#[test]
fn a_home_copy_names_no_site_and_its_languages_are_the_other_homes() {
    let built = site(&files(""));
    let html = built.read("index.html");
    let mut expected = html_menu(&html);
    expected.extend(html_languages(&html));
    assert_eq!(expected.len(), 5, "{expected:?}");
    assert_eq!(names(&built, "index.md"), expected);
}

#[test]
fn a_menu_name_or_address_holding_markdown_characters_stays_one_link() {
    let mut files = files("");
    files.push(("draft notes.md", page("title: N\nnav_label: \"[Draft] *notes*\"", "x")));
    files.push(("away.md", page("title: Away\nnav: true\nexternal_url: \"https://example.org/a (b)\"", "")));
    let built = site(&files);
    let copy = built.read("关于/index.md");
    let line = line(&copy).unwrap();
    assert!(line.contains(r"[\[Draft\] \*notes\*](../draft-notes/index.md)"), "{line}");
    assert!(line.contains("[Away](https://example.org/a%20%28b%29)"), "{line}");
}

#[test]
fn the_line_links_what_the_bar_shows_and_a_page_without_a_copy_as_html() {
    let mut files = files("");
    files.push(("hidden.md", page("title: Hidden\nnav: true\nlisted: false", "x")));
    files.push(("plan.md", page("title: Plan\nnav: true\ndraft: true", "x")));
    files.push(("club.md", page("title: Club\nnav: true\nmembers: subscribers", "x")));
    let built = site(&files);
    assert!(html_menu(&built.read("关于/index.html")).contains(&"Club".to_string()), "the bar lists a members page");
    assert_eq!(target(&built, "关于/index.md", "Club").unwrap(), "club/index.md", "the copy of its public part");
    let names = names(&built, "关于/index.md");
    assert!(!names.iter().any(|n| n == "Plan"), "{names:?}");
    assert_eq!(target(&built, "关于/index.md", "Hidden").unwrap(), "hidden/");
}

#[test]
fn a_site_without_a_menu_keeps_its_languages_and_the_nav_header_has_its_home_entry() {
    let mut none = files("header = 'none'\n");
    none.push(("bare.md", page("title: Bare\nchrome: none\nnav: false", "x")));
    let built = site(&none);
    // The header still has its language toggle.
    let html = built.read("关于/index.html");
    let mut expected = vec!["林舟".to_string()];
    expected.extend(html_languages(&html).into_iter().map(|name| match name.as_str() {
        "English" => "English (Home)".to_string(),
        _ => format!("{name} (Startseite)"),
    }));
    assert_eq!(expected.len(), 3, "{expected:?}");
    assert_eq!(names(&built, "关于/index.md"), expected);
    assert_eq!(names(&built, "index.md"), html_languages(&built.read("index.html")));
    // So does a page with no chrome: its toggle stands alone at the top.
    let html = built.read("bare/index.html");
    let mut chunks: Vec<&str> = html.split(r#"" class="nav-lang-link""#).collect();
    chunks.pop();
    let toggle: Vec<String> = chunks.iter().map(|at| format!("{}index.md", at.rsplit_once(r#"href="/"#).unwrap().1)).collect();
    assert_eq!(toggle, ["de/index.md", "en/index.md"]);
    let linked: Vec<String> = parts(&built, "bare/index.md").into_iter().skip(1).filter_map(|(_, to)| to).collect();
    assert_eq!(linked, toggle);
    let alone = site(&[("index.md", page("title: Alone", "Only page."))]);
    assert_eq!(line(&alone.read("index.md")), None, "nothing to link to");

    let built = site(&files("header = 'nav'\n"));
    let html = built.read("关于/index.html");
    let mut expected = html_menu(&html);
    assert_eq!(expected[0], "首页");
    expected.extend(html_languages(&html).into_iter().map(|name| match name.as_str() {
        "English" => "English (Home)".to_string(),
        _ => format!("{name} (Startseite)"),
    }));
    assert_eq!(names(&built, "关于/index.md"), expected);
    assert_eq!(target(&built, "关于/index.md", "首页").unwrap(), "index.md");
    assert_eq!(target(&built, "index.md", "首页"), None);
}

#[test]
fn links_to_copies_alone_reach_every_listed_page_from_any_copy() {
    let built = site(&files(""));
    let all: BTreeSet<String> = copies(&built.output).into_iter().collect();
    assert!(all.len() > 12, "{all:?}");
    for start in &all {
        let mut seen = BTreeSet::from([start.clone()]);
        let mut next = vec![start.clone()];
        while let Some(at) = next.pop() {
            for (_, href) in links(&built.read(&at)) {
                let to = resolved(&at, &href);
                if all.contains(&to) && seen.insert(to.clone()) {
                    next.push(to);
                }
            }
        }
        assert_eq!(seen, all, "from {start}");
    }
}

#[test]
fn a_shortened_list_ends_with_the_link_its_page_ends_with() {
    let mut files = files("");
    files.push(("精选.md", page("title: 精选\nnav: false", "![[/文字/|limit:2]]\n\n之后。")));
    files.push(("全部.md", page("title: 全部\nnav: false", "![[/文字/]]")));
    let built = site(&files);
    let more = |rel: &str| -> Option<String> {
        let html = built.read(rel);
        let link = html.split_once(r#"<p class="moss-embed-more"><a href=""#)?.1;
        Some(link.split_once('>').unwrap().1.split_once("</a>").unwrap().0.to_string())
    };
    let listed = |rel: &str| -> Vec<(String, String)> {
        let copy = built.read(rel);
        copy.lines().filter(|l| l.starts_with("- ")).filter_map(|l| links(l).pop()).map(|(name, href)| (name, resolved(rel, &href))).collect()
    };

    assert_eq!(more("index.html").expect("the home list is cut"), "全部文章 →");
    let home = listed("index.md");
    assert_eq!(home.len(), 5, "{home:?}");
    assert_eq!(home.last().unwrap(), &("全部文章 →".to_string(), "archive/index.md".to_string()));

    // The default link, to the folder.
    assert!(more("精选/index.html").is_some());
    let picked = listed("精选/index.md");
    assert_eq!(picked.len(), 3, "{picked:?}");
    assert_eq!(picked.last().unwrap(), &("更多 →".to_string(), "文字/index.md".to_string()));

    assert!(more("全部/index.html").is_none());
    assert!(!built.read("全部/index.md").contains('→'));
}

#[test]
fn an_embedded_web_page_is_named_by_its_caption_or_title_and_is_no_image() {
    let mut files = files("");
    files.push(("cover.md", page("title: Cover\nnav: false\ncover: \"[[p.jpg]]\"", "x")));
    files.push(("p.jpg", "not really a picture".to_string()));
    let built = site(&files);
    let article = built.read("交互/活的空间/index.md");
    assert!(article.contains("[粒子宇宙 & 光](../particle-universe.html)"), "{article}");
    assert!(!article.contains("\nimage:"), "{article}");
    let section = built.read("交互/index.md");
    assert!(section.contains("[会动的星空](particle-universe.html)"), "{section}");
    assert!(built.read("cover/index.md").contains("\nimage:"));
}

/// What a copy's line has between the site name and the languages, so an entry
/// the page's bar does not show is caught as well as a missing one.
fn line_menu(built: &Built, rel: &str, html: &str) -> Vec<String> {
    let mut names = names(built, rel);
    names.truncate(names.len() - html_languages(html).len());
    names.split_off(1)
}

#[test]
fn a_term_kinds_menu_entry_stands_in_the_line_of_its_own_edition() {
    let mut files = files("\n[terms.authors]\nnav = true\n");
    files.push(("署名.md", page("title: 署名\nnav: false\nauthor: 张三", "x")));
    files.push(("en/signed.md", page("title: Signed\nnav: false\nauthor: Ann", "x")));
    let built = site(&files);
    for (rel, kind_root) in [("关于/index", "authors/"), ("en/signed/index", "en/authors/")] {
        let html = built.read(&format!("{rel}.html"));
        let menu = html_menu(&html);
        let copy = format!("{rel}.md");
        assert_eq!(line_menu(&built, &copy, &html), menu, "{copy}");
        let entry = menu.last().unwrap();
        assert!(target(&built, &copy, entry).unwrap().starts_with(kind_root), "{copy}: {entry}");
    }
}

#[test]
fn a_generated_folder_page_draws_its_line_in_its_own_language_as_its_bar() {
    let mut files = files("\n[terms.authors]\nnav = true\n");
    for (rel, title) in [("essays/one.md", "One"), ("essays/two.md", "Two")] {
        files.push((rel, page(&format!("title: {title}\nlang: en\nauthor: Ann"), "Written in English.")));
    }
    let built = site(&files);
    let html = built.read("essays/index.html");
    let tag = html.split_once("<html ").unwrap().1.split_once('>').unwrap().0;
    assert!(tag.contains(r#"lang="en""#), "the folder page is not in the site's language: {tag}");
    let menu = html_menu(&html);
    assert_eq!(line_menu(&built, "essays/index.md", &html), menu);
    // The bar's own language also decides which home the site name links.
    assert!(html.contains(r#"<a href="/" class="site-name">Lin Zhou"#), "{html}");
    assert_eq!(target(&built, "essays/index.md", "Lin Zhou").unwrap(), "index.md");
    assert!(html.contains(r#"<a href="/authors/">作者"#), "{html}");
    assert_eq!(target(&built, "essays/index.md", "作者").unwrap(), "authors/");
}
