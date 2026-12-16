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
