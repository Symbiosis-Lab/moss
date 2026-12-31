use super::*;

const POSTS: [(&str, &str); 5] = [("kites", "2024-06-05"), ("lamps", "2024-05-05"), ("boats", "2024-04-05"), ("ropes", "2024-04-05"), ("tides", "2024-02-05")];

fn cards(slugs: &[&str]) -> String {
    slugs.iter().map(|s| format!(r#"<article class="post"><h3><a href="/{s}/">On {s}</a></h3><p>An excerpt.</p></article>"#)).collect()
}

fn groups(html: &str) -> Vec<PostGroup> {
    read(&Html::parse_fragment(html), &Url::parse("https://notes.example.test/").unwrap())
}

fn feed_of(html: &str) -> Option<Range<usize>> {
    let key = |path: &str| norm_url(&format!("https://notes.example.test/{path}/")).unwrap();
    let posts = POSTS.iter().map(|(slug, day)| (key(slug), day.to_string())).collect();
    feed(&groups(html), &posts, &HashSet::from([key("tag/tin")]))
}

#[test]
fn a_group_keeps_its_heading_its_posts_and_its_own_link() {
    let html = format!(
        r#"<h1>Tin Letters</h1>{}<p>A word.</p><h2>Most read</h2><div>{}</div><a href="/blog/"><span>View all</span></a><h2><a href="/tag/tin/">On tin</a></h2>{}"#,
        cards(&["kites"]), cards(&["tides", "boats"]), cards(&["ropes"]));
    let found = groups(&html);
    let seen: Vec<_> = found.iter().map(|g| (g.headings.len(), g.cards.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), g.leads_to.join(" "), g.followed)).collect();
    assert_eq!(seen, [
        (0, vec!["On kites"], String::new(), true),
        (1, vec!["On tides", "On boats"], "https://notes.example.test/blog/".into(), true),
        (1, vec!["On ropes"], "https://notes.example.test/tag/tin/".into(), false),
    ]);
}

#[test]
fn a_card_with_a_linked_heading_needs_only_the_post_link() {
    let html = r#"<article class="post"><a href="/tag/tin/">Tin</a><h3><a href="/kites/">On kites</a></h3></article>"#;
    assert_eq!(groups(html)[0].cards[0].links, ["https://notes.example.test/kites/"]);
}

#[test]
fn a_missing_group_mark_prevents_a_partial_rewrite() {
    let found = groups(&format!("{}<h2>More</h2>{}", cards(&["kites"]), cards(&["boats"])));
    let note = mark(PLACE, 0).to_string();
    assert!(put_back(&note, &found, &HashMap::new(), &HashSet::new(), None, &[]).is_none());
}

#[test]
fn only_the_newest_posts_in_date_order_are_the_feed() {
    let all = ["kites", "lamps", "boats", "ropes", "tides"];
    for (html, run) in [
        (format!("<h2>Latest</h2>{}", cards(&all[..3])), Some(0..1)),
        (format!("<h2>Latest</h2>{}", cards(&["kites", "lamps", "ropes", "boats"])), Some(0..1)),
        (format!("<h2>Picked</h2>{}<h2>Latest</h2>{}", cards(&["tides", "kites"]), cards(&all[..2])), Some(1..2)),
        (format!("{}<h2>More</h2>{}", cards(&all[..1]), cards(&all[1..])), Some(0..2)),
        (format!("<h2>Lead</h2>{}<h2>More</h2>{}", cards(&all[..1]), cards(&all[1..])), None),
        (format!("<h2>Letters</h2>{}", cards(&["lamps", "kites", "boats"])), None),
        (format!("<h2>Letters</h2>{}", cards(&["kites", "boats"])), None),
        (format!("<h2>Letters</h2>{}", cards(&["kites"])), None),
        (format!("<h2>Letters</h2>{}", cards(&["kites", "unknown"])), None),
        (format!(r#"<h2><a href="/tag/tin/">Tin</a></h2>{}"#, cards(&all[..3])), None),
        (format!(r#"<h2>Tin</h2>{}<a href="/tag/tin/">View all</a>"#, cards(&all[..3])), None),
    ] {
        assert_eq!(feed_of(&html), run, "{html}");
    }
}

/// `html` without its cards, a place written `<n>` and a heading's mark `n:`.
fn marked(html: &str) -> String {
    let (rest, _) = without_feed(html, &Url::parse("https://notes.example.test/").unwrap()).unwrap();
    rest.chars().map(|c| match u32::from(c) {
        n if n >= OVER && is_mark(c) => format!("{}:", n - OVER),
        n if is_mark(c) => format!("<{}>", n - PLACE),
        _ => c.to_string(),
    }).collect::<String>().replace("<html>", "").replace("</html>", "")
}

#[test]
fn a_mark_stands_where_each_group_and_its_headings_did() {
    let (one, two) = (cards(&["kites"]), cards(&["boats", "tides"]));
    let listed = format!("<ul><li>{}</li><li>{}</li></ul>", cards(&["boats"]), cards(&["tides"]));
    for (html, seen) in [
        (format!("<p>Hello.</p><h2>Latest</h2>{one}{two}<p>Bye.</p>"), "<p>Hello.</p><h2>0:Latest</h2><p><0></p><p>Bye.</p>"),
        (format!("{one}<h2><a href=\"/blog/\">More</a></h2>{two}"), "<p><0></p><h2>1:<a href=\"/blog/\">More</a></h2><p><1></p>"),
        (format!("<h2>Old</h2>{listed}"), "<h2>0:Old</h2><p><0></p><ul><li></li><li></li></ul>"),
        (format!("<ul><li><h2>Old</h2>{listed}</li></ul>"), "<ul><li><h2>0:Old</h2><p><0></p><ul><li></li><li></li></ul></li></ul>"),
    ] {
        assert_eq!(marked(&html), seen);
    }
}

#[test]
fn a_page_whose_cards_cannot_be_put_back_keeps_them() {
    let base = Url::parse("https://notes.example.test/").unwrap();
    let nowhere = r#"<article class="post"><h3>Unlinked</h3></article>"#;
    for html in [cards(&["kites"]), format!("{}{nowhere}", cards(&["kites", "boats"])), format!("{}{}", mark(PLACE, 3), cards(&["kites", "boats"]))] {
        assert!(without_feed(&html, &base).is_none(), "{html}");
    }
}

#[test]
fn a_card_without_a_heading_is_named_by_its_link_or_its_picture() {
    for (inside, title) in [
        (r#"<a href="/kites/" aria-label="On  kites"><img src="/k.png" alt="Red"></a>"#, "On kites"),
        (r#"<a href="/kites/"><img src="/k.png" alt="Red kites"></a>"#, "Red kites"),
    ] {
        assert_eq!(groups(&format!(r#"<article class="post">{inside}</article>"#))[0].cards[0].title, title);
    }
}

#[test]
fn a_link_beside_a_sections_heading_goes_after_its_posts() {
    let html = format!(r##"<html><body><main><section><header><h2>Most read</h2><a href="#next">Next</a><a href="/blog/"><span>View all</span></a></header><div>{}</div></section></main></body></html>"##, cards(&["tides", "boats"]));
    let page = Url::parse("https://notes.example.test/").unwrap();
    let mut doc = Html::parse_document(&html);
    super::super::unwrap_headers(&mut doc, &page);
    let out = doc.html();
    let at = |text: &str| out.find(text).unwrap_or_else(|| panic!("{text}: {out}"));
    assert!(at("Most read") < at("On tides") && at("On boats") < at("View all") && !out.contains("Next"), "{out}");
    assert_eq!(groups(&out)[0].leads_to, ["https://notes.example.test/blog/"]);
}

/// A topic as a theme's row of them prints one, its posts by title alone.
fn topic(name: &str, slugs: &[&str]) -> String {
    let titles: String = slugs.iter().map(|s| format!(r#"<article class="post"><a href="/{s}/"><h3>On {s}</h3></a></article>"#)).collect();
    format!(r#"<div><h2>{name}</h2>{titles}<a href="/more/">More</a></div>"#)
}

/// The home page of `topics`, whose source shows them all beside each other.
/// `edit` changes the note between its reading and its writing.
fn beside(topics: &[String], posts: &HashMap<String, String>, edit: impl Fn(String) -> String) -> String {
    let found = groups(&topics.concat());
    let note = found.iter().enumerate().map(|(at, group)| format!("## {}{}\n\n{}\n\n[{}More](/more/)\n\n", mark(OVER, at), group.heading, mark(PLACE, at), mark(BESIDE, at))).collect();
    let rows = [GroupRow { groups: found.iter().map(PostGroup::key).collect(), columns: found.len() }];
    put_back(&edit(note), &found, posts, &HashSet::new(), None, &rows).unwrap().0
}

#[test]
fn topics_beside_each_other_are_the_columns_of_one_grid() {
    let same_first_post = [topic("Tin", &["kites", "boats"]), topic("Brass", &["kites"])];
    assert_eq!(beside(&same_first_post, &HashMap::new(), |note| note).trim_end(), "\
:::grid 2
## Tin

- [On kites](https://notes.example.test/kites/)
- [On boats](https://notes.example.test/boats/)

[More](/more/)
+++
## Brass

- [On kites](https://notes.example.test/kites/)

[More](/more/)
:::");
}

#[test]
fn a_heading_broken_over_lines_names_the_same_topic() {
    let key = |name| groups(&topic(name, &["kites", "boats"]))[0].key();
    assert_eq!(key("\n    Field\n    Guide\n  "), key("Field Guide"));
}

#[test]
fn topics_that_would_lose_something_as_columns_stay_stacked() {
    let (tin, brass) = (topic("Tin", &["tides", "boats"]), topic("Brass", &["lamps"]));
    let picture = brass.replace("<h3>", r#"<img src="/lamp.jpg"><h3>"#);
    let excerpt = brass.replace("</article>", "<p>An excerpt.</p></article>");
    let newest = topic("Latest", &["kites", "lamps"]);
    let days = POSTS.iter().map(|(slug, day)| (norm_url(&format!("https://notes.example.test/{slug}/")).unwrap(), day.to_string())).collect();
    let stray = |note: String| note.replacen("## ", "A line of the page's own.\n\n## ", 2).replacen("A line of the page's own.\n\n", "", 1);
    for (why, note) in [
        ("a picture", beside(&[tin.clone(), picture], &HashMap::new(), |note| note)),
        ("an excerpt", beside(&[tin.clone(), excerpt], &HashMap::new(), |note| note)),
        ("two equal topics", beside(&[tin.clone(), tin.clone()], &HashMap::new(), |note| note)),
        ("a line that is no topic's", beside(&[tin.clone(), brass], &HashMap::new(), stray)),
        ("the feed", beside(&[newest, tin], &days, |note| note)),
    ] {
        assert!(!note.contains("- [") && note.contains("+++"), "{why}: {note}");
        assert!(note.lines().filter(|line| line.starts_with("## ")).count() == 2 && !note.contains(is_mark), "{why}: {note}");
    }
}
