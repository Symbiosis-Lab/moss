//! A crawled home page whose body is a feed of post cards: moss's own list of
//! the posts takes the feed's place, unless that would lose a card.
use moss_build::moss_paths::MossPaths;
use moss_build::vault::import::{import_source, ImportOptions};
use std::{fs, path::{Path, PathBuf}};
#[path = "it/site.rs"]
mod site;

/// Three dated posts with a tag and an author, in the markup Ghost themes
/// print. `card` draws one from its address and title.
struct Site { server: mockito::ServerGuard, rt: tokio::runtime::Runtime, temp: tempfile::TempDir, mocks: Vec<mockito::Mock> }

const POSTS: [(&str, &str, &str); 3] = [("oldest", "The oldest letter", "2024-01-05"), ("middle", "The middle letter", "2024-03-05"), ("newest", "The newest letter", "2024-06-05")];

fn site(card: impl Fn(&str, &str) -> String, missing: Option<&str>) -> Site {
    site_with(card, missing, "", "")
}

/// `before_main` and `top` stand before the home page's `<main>` and at its start.
fn site_with(card: impl Fn(&str, &str) -> String, missing: Option<&str>, before_main: &str, top: &str) -> Site {
    moss_build::vault::import::scrape::fetch::allow_loopback();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut server = rt.block_on(mockito::Server::new_async());
    let mut mocks = Vec::new();
    let base = server.url();
    let mut serve = |path: &str, status: usize, html: String| {
        mocks.push(rt.block_on(server.mock("GET", path).with_status(status).with_header("content-type", "text/html").with_body(html).create_async()));
    };
    let cards: String = ["newest", "middle", "oldest"].iter().map(|slug| card(slug, POSTS.iter().find(|p| p.0 == *slug).unwrap().1)).collect();
    serve("/", 200, format!("<html><head><title>Tin Letters</title><meta property=\"og:image\" content=\"{base}/share.png\"></head><body class=\"home-template\">{before_main}<main>{top}<div class=\"feed\">{cards}</div></main></body></html>"));
    for (slug, title, date) in POSTS {
        let status = if missing == Some(slug) { 404 } else { 200 };
        serve(&format!("/{slug}/"), status, format!("<html><head><title>{title}</title><meta property=\"article:published_time\" content=\"{date}T08:00:00Z\"></head><body class=\"post-template\"><article class=\"post\"><h1>{title}</h1><p>The body of {slug}, with enough words for the importer to keep it as the page.</p><p><a href=\"/tag/tin/\">Tin</a> <a href=\"/author/ada/\">Ada</a></p></article></body></html>"));
    }
    for (path, class, title) in [("/tag/tin/", "tag-template", "Tin"), ("/author/ada/", "author-template", "Ada")] {
        serve(path, 200, format!("<html><head><title>{title}</title></head><body class=\"{class}\"><main><p>Everything filed under {title}, which is a page of its own here.</p></main></body></html>"));
    }
    for picture in ["share", "harbour", "oldest", "middle", "newest"] {
        mocks.push(rt.block_on(server.mock("GET", format!("/{picture}.png").as_str()).with_header("content-type", "image/png").with_body(picture).create_async()));
    }
    Site { server, rt, temp: tempfile::tempdir().unwrap(), mocks }
}

impl Site {
    fn folder(&self) -> PathBuf {
        let out = self.temp.path().join("site");
        fs::create_dir_all(&out).unwrap();
        out
    }
    /// The site stops serving a post it had.
    fn lose(&mut self, slug: &str) {
        self.mocks.remove(1 + POSTS.iter().position(|p| p.0 == slug).unwrap()).remove();
        self.mocks.push(self.rt.block_on(self.server.mock("GET", format!("/{slug}/").as_str()).with_status(404).create_async()));
    }
    fn import(&self) -> Vec<String> {
        let options = ImportOptions { recursive: true, ..Default::default() };
        self.rt.block_on(import_source(&format!("{}/", self.server.url()), &self.folder(), options, |_| {})).unwrap().report
    }
}

fn ghost_card(slug: &str, title: &str) -> String {
    format!("<article class=\"card post tag-tin\"><a href=\"/{slug}/\"><span>Public</span><h2>{title}</h2><p>An excerpt of {slug}.</p></a></article>")
}

fn wordpress_card(slug: &str, title: &str) -> String {
    format!("<article class=\"post-7 post type-post hentry\"><h2 class=\"entry-title\"><a href=\"/{slug}/\" rel=\"bookmark\">{title}</a></h2><p>An excerpt of {slug}.</p></article>")
}

fn read(out: &Path, page: &str) -> String { fs::read_to_string(out.join(page)).unwrap() }

#[test]
fn the_home_page_lists_its_posts_in_place_of_the_feed() {
    for card in [ghost_card as fn(&str, &str) -> String, wordpress_card] {
        let site = site(card, None);
        let report = site.import();
        let out = site.folder();
        let home = read(&out, "index.md");
        assert!(!home.contains("excerpt of") && !home.contains("children: false"), "{home}");
        for archive in ["tag/tin.md", "author/ada.md"] {
            assert!(read(&out, archive).contains("listed: false"), "{archive}");
        }
        assert!(report.iter().any(|line| line.contains("tag and author pages") && line.ends_with("2.")), "{report:?}");
        site::build_sync(out.to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
        let page = fs::read_to_string(MossPaths::new(&out).staging_dir().join("index.html")).unwrap();
        let main = &page[page.find("<main").unwrap()..];
        let at = |title: &str| main.find(title).unwrap_or_else(|| panic!("{title} is not listed: {main}"));
        assert!(at("The newest letter") < at("The middle letter") && at("The middle letter") < at("The oldest letter"));
        assert!(!main.contains("/author/ada") && !main.contains("author/ada/"), "{main}");
    }
}

#[test]
fn a_feed_with_a_card_whose_page_was_not_imported_stays_and_reads() {
    let site = site(ghost_card, Some("middle"));
    site.import();
    let out = site.folder();
    let home = read(&out, "index.md");
    assert!(home.contains("children: false"), "{home}");
    assert_eq!(home.matches("An excerpt of").count(), 3, "{home}");
    assert!(home.contains("## [The middle letter]("), "a card's heading carries its link: {home}");
    assert!(!home.contains("\n]("), "no link is left open across blocks: {home}");
    assert!(!read(&out, "tag/tin.md").contains("listed:"));
}

#[test]
fn a_second_import_keeps_what_the_author_set_on_the_home_page() {
    let site = site(ghost_card, None);
    site.import();
    let out = site.folder();
    let edited = read(&out, "index.md").replacen("---\n", "---\nsort: \"title\"\nchildren_style: \"grid\"\nchildren: false\n", 1);
    fs::write(out.join("index.md"), &edited).unwrap();
    site.import();
    assert_eq!(read(&out, "index.md"), edited);
}

#[test]
fn a_second_import_that_misses_a_post_leaves_the_home_page_alone() {
    let mut site = site(ghost_card, None);
    site.import();
    let home = read(&site.folder(), "index.md");
    site.lose("middle");
    site.import();
    assert!(site.mocks.last().unwrap().matched(), "the second import never asked for the lost post");
    assert_eq!(read(&site.folder(), "index.md"), home);
}

/// A theme's featured post: a card with no excerpt, so the feed still reads as the page's content.
fn featured_card(slug: &str, title: &str) -> String {
    format!("<article class=\"card post\"><figure><a href=\"/{slug}/\"><img src=\"/{slug}.png\" alt=\"{title}\"></a></figure><h2><a href=\"/{slug}/\">{title}</a></h2></article>")
}

fn picture_card(slug: &str, title: &str) -> String {
    featured_card(slug, title).replace("</article>", &format!("<p>An excerpt of {slug}, as long as a theme prints.</p></article>"))
}

/// A featured post before `<main>` is a card too, though the feed lacks it.
#[test]
fn no_card_leaves_its_picture_on_the_home_page() {
    for featured in [String::new(), featured_card("newest", "The newest letter")] {
        let site = site_with(picture_card, None, &featured, "");
        site.import();
        let home = read(&site.folder(), "index.md");
        assert!(!home.contains("children: false") && !home.contains("!["), "{home}");
    }
}

/// Only the page without its feed shows this picture as its own: with the feed,
/// the featured post before it is taken for the page's article.
#[test]
fn the_home_pages_own_picture_stays_and_is_fetched() {
    let top = "<header><figure><img src=\"/harbour.png\" alt=\"The harbour\"></figure></header>";
    let site = site_with(picture_card, None, &featured_card("newest", "The newest letter"), top);
    site.import();
    let home = read(&site.folder(), "index.md");
    assert!(home.contains("![The harbour|](./assets/imported/") && home.matches("![").count() == 1, "{home}");
}

/// A masonry grid's card: a figure alone in a wrapper, its title unlinked,
/// with a second link that opens the picture.
fn grid_card(slug: &str, title: &str) -> String {
    format!("<div class=\"grid-item\"><figure class=\"post tag-tin\"><a class=\"post-link\" href=\"/{slug}/\"><img src=\"/{slug}.png\" width=\"400\" alt=\"{title}\"></a><a aria-label=\"Expand image\" href=\"/{slug}.png\"></a><figcaption><h2>{title}</h2><a href=\"/{slug}/\">View</a></figcaption></figure></div>")
}

#[test]
fn cards_each_in_a_wrapper_are_a_feed() {
    let site = site(grid_card, None);
    let report = site.import();
    let home = read(&site.folder(), "index.md");
    assert!(!home.contains("children: false") && !home.contains("letter"), "{home}");
    assert!(!report.iter().any(|line| line.contains("missing posts")), "{report:?}");
}

/// Plain links grouped by topic under one featured card: no feed to replace,
/// so the page keeps its own lists and every post in them.
#[test]
fn a_home_page_of_post_links_keeps_them_beside_its_featured_post() {
    let link = |slug: &str, title: &str| if slug == "newest" {
        format!("<article class=\"post featured\"><figure><a href=\"/{slug}/\"><img src=\"/{slug}.png\" width=\"400\" alt=\"{title}\"></a></figure><header><h2><a href=\"/{slug}/\">{title}</a></h2></header><a href=\"/tag/tin/\">Tin</a></article>")
    } else {
        format!("<ul><li><h3><a href=\"/{slug}/\">{title}</a></h3></li></ul>")
    };
    let site = site(link, None);
    let report = site.import();
    let home = read(&site.folder(), "index.md");
    assert!(home.contains("children: false"), "{home}");
    for (_, title, _) in POSTS { assert!(home.contains(title), "{title}: {home}"); }
    assert!(!report.iter().any(|line| line.contains("missing posts")), "{report:?}");
}

/// Each list under its topic's name in a `<header>`, the featured post's title
/// in one too, and a masthead inside the page's own wrapper.
#[test]
fn a_home_page_keeps_the_headings_over_its_lists() {
    let topic = |slug: &str, title: &str| if slug == "newest" {
        format!("<section><header class=\"topic-header\"><h2>Featured</h2><div><button>Next</button></div></header><article class=\"post featured\"><figure><a href=\"/{slug}/\"><img src=\"/{slug}.png\" width=\"400\" alt=\"\"></a></figure><header><span>5 min read</span><h2><a href=\"/{slug}/\">{title}</a></h2></header></article></section>")
    } else {
        format!("<section><header class=\"topic-header\"><h2><a href=\"/tag/{slug}/\">Notes on {slug}</a></h2></header><ul><li><h3><a href=\"/{slug}/\">{title}</a></h3></li></ul></section>")
    };
    let masthead = "<header><h2><a href=\"/\">Tin Letters</a></h2><p>Printed by hand</p></header>";
    let site = site_with(topic, None, "", masthead);
    site.import();
    let home = read(&site.folder(), "index.md");
    let at = |text: &str| home.find(text).unwrap_or_else(|| panic!("{text}: {home}"));
    let order = ["## Featured", "## [The newest letter](", "## [Notes on middle](", "### [The middle letter](", "## [Notes on oldest](", "### [The oldest letter]("].map(at);
    assert!(order.is_sorted(), "{home}");
    for gone in ["Printed by hand", "5 min read", "Next", "[Tin Letters]"] { assert!(!home.contains(gone), "{gone}: {home}"); }
}

#[test]
fn the_report_says_when_the_home_page_lost_posts_it_showed() {
    let link = |slug: &str, title: &str| if slug == "newest" {
        format!("<div class=\"post-content\"><p>Welcome to the letters, an occasional note from the tin press.</p><a href=\"/{slug}/\">{title}</a></div>")
    } else {
        format!("<p><a href=\"/{slug}/\">{title}</a></p>")
    };
    let site = site(link, None);
    let report = site.import();
    assert!(report.iter().any(|line| line == "The home page may be missing posts it showed: 2."), "{report:?}");
}

/// A titled part of a home page, as themes with sections print one: the heading
/// and its link in a `<header>`, then the cards, their link an empty overlay.
fn section(title: &str, all: &str, slugs: &[&str]) -> String {
    let all = if all.is_empty() { String::new() } else { format!("<a href=\"{all}\"><span>View all</span></a>") };
    let cards: String = slugs.iter().map(|slug| {
        let title = SECTIONED.iter().find(|p| p.0 == *slug).unwrap().1;
        format!("<article class=\"feed post tag-tin\"><div><h2>{title}</h2><div>Nr. 7</div></div><time datetime=\"2024-01-01\">01 Jan</time><a href=\"/{slug}/\" aria-label=\"{title}\"></a></article>")
    }).collect();
    format!("<section class=\"post tag-hash-part\"><header><div><h2>{title}</h2></div>{all}</header><div>{cards}</div></section>")
}

/// Address, title, date and body class. The last is a standing page, as new as any post.
const SECTIONED: [(&str, &str, &str, &str); 6] = [
    ("kites", "Kites over the harbour", "2024-06-05", "post-template"),
    ("lamps", "Lamps in the window", "2024-05-05", "post-template"),
    ("boats", "Boats at low water", "2024-04-05", "post-template"),
    ("ropes", "Ropes and knots", "2024-03-05", "post-template"),
    ("tides", "Tides by heart", "2024-02-05", "post-template"),
    ("farewell", "The end of the season", "2024-06-06", "page-template page-farewell"),
];

fn sectioned(main: &str) -> Site { sectioned_under("", main) }

fn sectioned_under(top: &str, main: &str) -> Site {
    sectioned_as(top, "<h1>Letters about harbours</h1><p>One letter every week, about boats and the people who keep them afloat.</p>", main)
}

/// `intro` is what the home page says before its groups.
fn sectioned_as(top: &str, intro: &str, main: &str) -> Site {
    moss_build::vault::import::scrape::fetch::allow_loopback();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut server = rt.block_on(mockito::Server::new_async());
    let mut mocks = Vec::new();
    let mut serve = |path: &str, html: String| {
        mocks.push(rt.block_on(server.mock("GET", path).with_header("content-type", "text/html").with_body(html).create_async()));
    };
    let links: String = SECTIONED.iter().map(|p| format!("<a href=\"/{}/\">{}</a> ", p.0, p.1)).collect();
    serve("/", format!("<html><head><title>Tin Letters</title></head><body class=\"home-template\">{top}<main>{intro}{main}</main><footer>{links}</footer></body></html>"));
    for (slug, title, date, class) in SECTIONED {
        serve(&format!("/{slug}/"), format!("<html><head><title>{title}</title><meta property=\"article:published_time\" content=\"{date}T08:00:00Z\"></head><body class=\"{class}\"><article class=\"post\"><h1>{title}</h1><p>The body of {slug}, with enough words for the importer to keep it as the page.</p><p><a href=\"/tag/tin/\">Tin</a></p></article></body></html>"));
    }
    serve("/tag/tin/", "<html><head><title>Tin</title></head><body class=\"tag-template\"><main><p>Everything filed under Tin, which is a page of its own here.</p></main></body></html>".into());
    Site { server, rt, temp: tempfile::tempdir().unwrap(), mocks }
}

const BANNER: &str = "<section class=\"post\"><header><h2>Come sailing</h2></header><div><p>A day on the water for readers, every summer.</p></div></section>";

fn in_order(text: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        from += text[from..].find(part).unwrap_or_else(|| panic!("{part:?} is missing or out of order: {text}")) + part.len();
    }
}

#[test]
fn picked_groups_stay_where_they_stood_and_the_feed_is_listed_in_its_place() {
    let main = [section("Latest", "/farewell/", &["kites", "lamps"]), section("Most read", "", &["boats", "tides", "ropes"]),
        section("For beginners", "/ropes/", &["ropes", "kites"]), BANNER.into()].concat();
    let site = sectioned(&main);
    let report = site.import();
    let out = site.folder();
    let home = read(&out, "index.md");
    in_order(&home, &["## Latest", "![[/|depth:all,limit:2,sort:date,style:grid]]", "[View all](", "## Most read", ":::grid 3", "[Boats at low water](", "+++",
        "[Tides by heart](", "+++", "[Ropes and knots](", ":::", "## For beginners", ":::grid 2", "[Ropes and knots](", "[Kites over the harbour](", ":::", "[View all](", "## Come sailing"]);
    assert!(home.contains("children: false"), "{home}");
    assert!(read(&out, "farewell.md").contains("listed: false"), "a standing page in no menu is not a post");
    assert!(report.iter().any(|line| line.contains("farewell")), "{report:?}");
    site::build_sync(out.to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
    let page = fs::read_to_string(MossPaths::new(&out).staging_dir().join("index.html")).unwrap();
    let main = &page[page.find("<main").unwrap()..];
    in_order(main, &["Latest", "Kites over the harbour", "Lamps in the window", "Most read", "Boats at low water", "Tides by heart", "Ropes and knots", "For beginners", "Come sailing"]);
    let latest = &main[..main.find("Most read").unwrap()];
    assert!(!latest.contains("The end of the season") && !latest.contains("Boats at low water"), "{latest}");
    assert_eq!(main.matches("class=\"moss-card\"").count(), 7, "every picked post is a card: {main}");
}

#[test]
fn a_feed_a_newer_page_in_the_menu_would_stand_in_keeps_its_posts() {
    let main = [section("Latest", "", &["kites", "lamps"]), BANNER.into()].concat();
    let site = sectioned_under("<header><nav><a href=\"/farewell/\">Goodbye</a><a href=\"/tag/tin/\">Tin</a></nav></header>", &main);
    let report = site.import();
    let home = read(&site.folder(), "index.md");
    in_order(&home, &["## Latest", ":::grid 2", "[Kites over the harbour](", "[Lamps in the window](", ":::", "## Come sailing"]);
    assert!(home.contains("children: false") && !home.contains("![["), "{home}");
    assert!(report.iter().any(|line| line.contains("keeps the posts it showed") && line.contains("/farewell")), "{report:?}");
    site::build_sync(site.folder().to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
    let page = fs::read_to_string(MossPaths::new(&site.folder()).staging_dir().join("index.html")).unwrap();
    let main = &page[page.find("<main").unwrap()..];
    assert!(!main[..main.find("Come sailing").unwrap()].contains("The end of the season"), "{main}");
}

#[test]
fn a_menu_with_one_imported_page_is_no_nav_bar_and_leaves_the_feed_a_list() {
    let site = sectioned_under("<header><nav><a href=\"/farewell/\">Goodbye</a><a href=\"/gone/\">Gone</a></nav></header>", &[section("Latest", "", &["kites", "lamps"]), BANNER.into()].concat());
    site.import();
    assert!(read(&site.folder(), "index.md").contains("![[/|depth:all,limit:2,"));
}

/// A titled row of cards as a magazine front page prints one: the whole card is
/// a link, its title and text inside.
fn topic_row(title: &str, all: &str, slugs: &[&str]) -> String {
    let cards: String = slugs.iter().map(|slug| {
        let title = SECTIONED.iter().find(|p| p.0 == *slug).unwrap().1;
        format!("<article class=\"card post\"><a class=\"card-link\" href=\"/{slug}/\"><div><header><h3>{title}</h3></header><div>A short opening of {slug}, as the card prints it.</div><footer><span>Ada Finch</span> <time datetime=\"2024-01-01\">01 Jan 2024</time></footer></div></a></article>")
    }).collect();
    format!("<section class=\"topic\"><h2><a href=\"{all}\">{title}</a></h2><div class=\"topic-content\">{cards}</div><footer><a href=\"{all}\">Show more</a></footer></section>")
}

#[test]
fn a_front_page_of_titled_rows_keeps_every_row() {
    let main = [topic_row("Latest", "/farewell/", &["kites", "lamps", "boats"]), topic_row("Essays", "/tag/tin/", &["ropes", "kites", "tides"]),
        topic_row("Field Guide", "/tag/tin/", &["tides", "boats"])].concat();
    let site = sectioned_as("", "", &format!("<div>{main}</div>"));
    site.import();
    let home = read(&site.folder(), "index.md");
    in_order(&home, &["Latest", "Show more", "Essays", "[Ropes and knots](", "[Kites over the harbour](", "[Tides by heart](", "Show more",
        "Field Guide", "[Tides by heart](", "[Boats at low water](", "Show more"]);
    site::build_sync(site.folder().to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
    let page = fs::read_to_string(MossPaths::new(&site.folder()).staging_dir().join("index.html")).unwrap();
    in_order(&page[page.find("<main").unwrap()..], &["Latest", "Kites over the harbour", "Lamps in the window", "Boats at low water",
        "Essays", "Ropes and knots", "Kites over the harbour", "Tides by heart", "Field Guide", "Tides by heart", "Boats at low water"]);
}

/// A front page whose titled rows end in a list of topics, each a linked heading
/// with a link beside it, over its posts by title alone.
fn front_page_of_topics(css: &str) -> Site {
    let topic = |name: &str, slugs: &[&str]| {
        let titles: String = slugs.iter().map(|slug| {
            let title = SECTIONED.iter().find(|p| p.0 == *slug).unwrap().1;
            format!("<article class=\"card post\"><a class=\"card-link\" href=\"/{slug}/\"><h3>{title}</h3></a></article>")
        }).collect();
        format!("<section class=\"topic\"><header><h2><a href=\"/tag/tin/\">{name}</a></h2><a href=\"/tag/tin/\">More</a></header><div class=\"topic-content\">{titles}</div></section>")
    };
    let topics = [topic("Harbours", &["ropes", "kites", "tides"]), topic("Field Guide", &["tides"]), topic("Diary", &["boats", "lamps"])].concat();
    let rows = [topic_row("Latest", "/farewell/", &["kites", "lamps", "boats"]), topic_row("Essays", "/tag/tin/", &["ropes", "boats"])].concat();
    sectioned_as(&format!("<style>body {{ color: #111 }} {css}</style>"), "", &format!("<div>{rows}<div class=\"topics\">{topics}</div></div>"))
}

#[test]
fn topics_a_theme_shows_side_by_side_are_columns_on_the_built_page() {
    let site = front_page_of_topics(".topics { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)) }");
    site.import();
    let home = read(&site.folder(), "index.md");
    in_order(&home, &["Latest", "Essays", ":::grid 2", "[Ropes and knots](", ":::grid 3\n## [Harbours](", "- [Ropes and knots](", "- [Kites over the harbour](", "- [Tides by heart](",
        "+++\n## [Field Guide](", "- [Tides by heart](", "+++\n## [Diary](", "- [Boats at low water](", "- [Lamps in the window](", "\n:::"]);
    let topics = &home[home.find("## [Harbours]").unwrap()..];
    assert!(!topics.contains(":::grid") && topics.matches("[More](").count() == 3, "{home}");
    site::build_sync(site.folder().to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
    let page = fs::read_to_string(MossPaths::new(&site.folder()).staging_dir().join("index.html")).unwrap();
    let main = &page[page.find("<main").unwrap()..page.find("</main>").unwrap()];
    let row = &main[main.find("Harbours").unwrap()..];
    in_order(row, &["Ropes and knots", "Field Guide", "Tides by heart", "Diary", "Boats at low water"]);
    assert!(row.matches("<li").count() == 6 && !row.contains("moss-card"), "a topic is a heading and a list, no card: {row}");
}

#[test]
fn topics_a_theme_stacks_stay_rows_of_cards() {
    let site = front_page_of_topics(".topics { display: block }");
    site.import();
    let home = read(&site.folder(), "index.md");
    in_order(&home, &["## [Harbours](", ":::grid 3", "## [Field Guide](", ":::grid 1", "## [Diary](", ":::grid 2"]);
}

#[test]
fn a_numbered_page_of_the_feed_is_no_post_and_no_topic() {
    let mut site = sectioned(&[section("Latest", "/page/2/", &["kites", "lamps"]), "<p><a href=\"/notes/page/3/\">Page three of the notebook</a></p>".into()].concat());
    for (path, class, title) in [("/page/2/", "home-template paged", "Tin Letters (Page 2)"), ("/notes/page/3/", "post-template", "Page three")] {
        let html = format!("<html><head><title>{title}</title><meta property=\"article:published_time\" content=\"2023-01-05T08:00:00Z\"></head><body class=\"{class}\"><main><p>The words of {title}, enough of them for the importer to keep the page.</p></main></body></html>");
        site.mocks.push(site.rt.block_on(site.server.mock("GET", path).with_header("content-type", "text/html").with_body(html).create_async()));
    }
    site.import();
    let out = site.folder();
    assert!(read(&out, "index.md").contains("![[/|depth:all,limit:2,"), "a link to the next page leaves the feed a feed");
    assert!(read(&out, "page/2.md").contains("listed: false"));
    assert!(!read(&out, "notes/page/3.md").contains("listed: false"), "a post may have such an address");
}

#[test]
fn a_group_that_leads_to_a_topic_is_a_choice_even_when_its_posts_are_the_newest() {
    let site = sectioned(&section("On tin", "/tag/tin/", &["kites", "lamps", "boats"]));
    site.import();
    let home = read(&site.folder(), "index.md");
    in_order(&home, &["## On tin", ":::grid 3", "[Kites over the harbour](", "[Lamps in the window](", "[Boats at low water](", "[View all]("]);
    assert!(home.contains("children: false") && !home.contains("![["), "{home}");
}

#[test]
fn a_group_out_of_date_order_is_not_the_feed() {
    let site = sectioned(&section("Letters", "", &["lamps", "kites", "boats"]));
    site.import();
    in_order(&read(&site.folder(), "index.md"), &["## Letters", "[Lamps in the window](", "[Kites over the harbour](", "[Boats at low water]("]);
}

#[test]
fn a_lead_post_and_the_posts_after_it_are_one_feed() {
    let lead = section("", "", &["kites"]).replace("<header><div><h2></h2></div></header>", "");
    let site = sectioned(&format!("{lead}{}", section("More letters", "", &["lamps", "boats"])));
    site.import();
    let home = read(&site.folder(), "index.md");
    assert!(!home.contains("More letters") && !home.contains(":::") && !home.contains("children: false"), "{home}");
}
