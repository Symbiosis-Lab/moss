use super::*;

fn segs(path: &str) -> Vec<String> {
    path.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect()
}

#[test]
fn a_body_is_rebased_from_its_page_to_the_listing() {
    let html = r##"<img src="../pic.jpg"> <a href="../../beta/#x">b</a> <a href="/abs/">a</a> <a href="https://e.com/">e</a> <a href="#top">t</a>"##;
    let out = rebase_html(html, "board/sub/alpha/index.html", &segs("board"));
    assert!(out.contains(r#"src="sub/pic.jpg""#), "{out}");
    assert!(out.contains(r#"href="beta/#x""#), "{out}");
    assert!(out.contains(r#"href="/abs/""#) && out.contains(r#"href="https://e.com/""#) && out.contains(r##"href="#top""##), "{out}");
}

#[test]
fn urls_are_relative_to_the_listing_page() {
    assert_eq!(relative(&segs("board"), &segs("board/sub")), "sub");
    assert_eq!(relative(&segs("board"), &segs("other/x")), "../other/x");
    assert_eq!(relative(&segs(""), &segs("board")), "board");
}

#[test]
fn every_reference_to_a_scoped_id_follows_it() {
    let html = concat!(
        r##"<h2 id="intro">I</h2><a href="#intro">i</a><a href="#elsewhere">e</a>"##,
        r##"<label for="email">E</label><input id="email" aria-describedby="hint other"><p id="hint">h</p>"##,
        r##"<svg aria-labelledby="t"><title id="t">T</title><defs><linearGradient id="g"/></defs><rect fill="url(#g)" style="fill:url('#g')"/><use xlink:href="#g"/></svg>"##,
    );
    let out = scope_ids(html, "p");
    for expected in [
        r#"id="p-intro""#, r##"href="#p-intro""##, r##"href="#elsewhere""##,
        r#"for="p-email""#, r#"id="p-email""#, r#"aria-describedby="p-hint other""#,
        r#"aria-labelledby="p-t""#, r#"fill="url(#p-g)""#, "url('#p-g')", r##"xlink:href="#p-g""##,
    ] {
        assert!(out.contains(expected), "{expected} missing from {out}");
    }
}

#[test]
fn a_body_without_ids_is_left_byte_identical() {
    let html = r##"<p>Plain <a href="/other/">link</a> and <a href="#top">top</a>.</p>"##;
    assert_eq!(scope_ids(html, "posts-x"), html);
}

#[test]
fn a_scope_never_collides_with_one_handed_out_or_an_id_on_the_page() {
    let body = r#"<h2 id="intro">x</h2>"#;
    let mut scopes = IdScopes::around(r#"<h2 id="posts-a-intro">x</h2>"#);
    assert!(scopes.scope(body, "posts/b/index.html", 0).contains(r#"id="posts-b-intro""#));
    assert!(scopes.scope(body, "posts/b/index.html", 1).contains(r#"id="item-2-intro""#), "the same page drawn twice");
    assert!(scopes.scope(body, "posts/a/index.html", 2).contains(r#"id="item-3-intro""#), "the page already holds posts-a-intro");
    assert!(scopes.scope(body, "index.html", 3).contains(r#"id="item-4-intro""#));
}

#[test]
fn two_bodies_whose_prefixed_ids_meet_are_told_apart_in_either_order() {
    let a = ("posts/a/index.html", r#"<h2 id="b-intro">x</h2>"#);
    let ab = ("posts/a-b/index.html", r#"<h2 id="intro">x</h2>"#);
    for [first, second] in [[a, ab], [ab, a]] {
        let mut scopes = IdScopes::default();
        let one = scopes.scope(first.1, first.0, 0);
        let two = scopes.scope(second.1, second.0, 1);
        assert!(one.contains(r#"id="posts-a-b-intro""#), "{one}");
        assert!(!two.contains(r#"id="posts-a-b-intro""#), "{two}");
    }
}

#[test]
fn a_percent_encoded_fragment_follows_its_id() {
    let out = scope_ids(r##"<h2 id="intro">I</h2><a href="#%69ntro">i</a>"##, "p");
    assert!(out.contains(r##"href="#p-%69ntro""##), "{out}");
}

#[test]
fn headings_go_one_level_down_and_their_end_tags_with_them() {
    assert_eq!(demote_headings(r#"<h1>a</h1><h2 id="b">b</h2><h5>e</h5><h6>f</h6><header>h</header>"#), r#"<h2>a</h2><h3 id="b">b</h3><h6>e</h6><h6>f</h6><header>h</header>"#);
}

#[test]
fn every_picture_loads_lazily_and_none_asks_for_priority() {
    let out = lazy_pictures(r#"<img src="a.jpg" loading="eager" fetchpriority="high" alt="a"><img src="b.jpg"/><picture><source srcset="c.avif"></picture>"#);
    assert_eq!(out, r#"<img src="a.jpg" alt="a" loading="lazy"><img src="b.jpg" loading="lazy"/><picture><source srcset="c.avif"></picture>"#);
}

#[test]
fn each_reference_attribute_is_rebased_and_no_other() {
    let html = r#"<img src="a.jpg" srcset="a.jpg 1x, b.jpg 2x" data-src="a.jpg"><video poster="p.jpg"></video><a href="n/" data-href="n/" title="src=&quot;a.jpg&quot;">n</a><use xlink:href="s.svg#i"/>"#;
    let out = rebase_html(html, "board/sub/index.html", &segs("board"));
    assert_eq!(
        out,
        r#"<img src="sub/a.jpg" srcset="sub/a.jpg 1x, sub/b.jpg 2x" data-src="a.jpg"><video poster="sub/p.jpg"></video><a href="sub/n/" data-href="n/" title="src=&quot;a.jpg&quot;">n</a><use xlink:href="sub/s.svg#i"/>"#
    );
}

#[test]
fn a_quoted_angle_bracket_does_not_end_the_tag_it_sits_in() {
    let out = rebase_html(r#"<a title="1 > 0" href="n/">n</a> src="text.jpg""#, "board/sub/index.html", &segs("board"));
    assert_eq!(out, r#"<a title="1 > 0" href="sub/n/">n</a> src="text.jpg""#);
}

#[test]
fn the_title_heading_and_source_markers_leave_the_body() {
    let html = "<h1 class=\"moss-article-title\" data-source-fm=\"title\">T <em>x</em></h1>\n<p data-source-line=\"3\" data-sourced=\"y\">b</p><h1 class=\"moss-article-title\">kept</h1>";
    assert_eq!(without_title(html), r#"<p data-sourced="y">b</p><h1 class="moss-article-title">kept</h1>"#);
}
