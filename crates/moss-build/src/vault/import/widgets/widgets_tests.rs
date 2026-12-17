use super::*;
use crate::vault::import::scrape::converter::extract_article;

const PAGE: &str = "https://site.example/about/";

fn page(footer: &str, main: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><title>About us</title></head><body>
<header><a href="/">Home</a></header>
<main><article><h1>About us</h1>
<p>We run a small studio that makes books and prints, and this paragraph is long enough to be read as the body of the page rather than as a caption.</p>
{main}
<p>Closing paragraph with enough words to keep the article the best scoring container on the page for the scorer.</p>
</article></main>
<footer>{footer}</footer></body></html>"#
    )
}

const CONTACT_FORM: &str = r#"<form action="/send" method="post"><input type="text" name="name"><input type="email" name="email"><textarea name="message"></textarea><button>Send</button></form>"#;

fn run(html: &str) -> (String, WidgetCount) {
    let art = extract_article(html, PAGE);
    (art.markdown, art.widgets)
}

#[test]
fn video_iframe_becomes_the_remote_embed_form() {
    let html = page("", r#"<iframe src="https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ" title="Talk"></iframe>"#);
    let (md, count) = run(&html);
    assert!(md.contains("![[https://www.youtube.com/watch?v=dQw4w9WgXcQ]]"), "{md}");
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn vimeo_player_becomes_the_vimeo_page_url() {
    let html = page("", r#"<iframe src="https://player.vimeo.com/video/123456789"></iframe>"#);
    assert!(run(&html).0.contains("![[https://vimeo.com/123456789]]"));
}

#[test]
fn other_video_hosts_keep_their_player_url() {
    let html = page("", r#"<iframe src="https://player.bilibili.com/player.html?bvid=BV1xx"></iframe>"#);
    assert!(run(&html).0.contains("![[https://player.bilibili.com/player.html?bvid=BV1xx]]"));
}

#[test]
fn hosted_page_iframe_becomes_a_titled_link() {
    let html = page("", r#"<iframe src="https://pay.example/donate/123" title="Give to the studio"></iframe>"#);
    let (md, count) = run(&html);
    assert!(md.contains("![[https://pay.example/donate/123|Give to the studio]]"), "{md}");
    assert!(md.contains("[Give to the studio](https://pay.example/donate/123)"), "{md}");
    assert_eq!((count.carried(), count.dropped()), (1, 0));
}

#[test]
fn an_iframe_that_fades_in_is_carried() {
    let html = page("", r#"<iframe src="https://letters.example/archive" title="Letter archive" style="border:none;opacity:0;transition:opacity 0.3s"></iframe>"#);
    let (md, count) = run(&html);
    assert!(md.contains("[Letter archive](https://letters.example/archive)"), "{md}");
    assert_eq!(count.carried(), 1);
}

#[test]
fn hosted_page_iframe_with_pixel_size_becomes_a_sized_frame_above_its_link() {
    let html = page("", r#"<iframe src="https://forms.example/f/2" title="Sign-up form" width="420" height="620"></iframe>"#);
    let md = run(&html).0;
    let frame = md.find("![[https://forms.example/f/2|Sign-up form|420x620]]").unwrap_or_else(|| panic!("{md}"));
    let link = md.find("[Sign-up form](https://forms.example/f/2)").unwrap_or_else(|| panic!("{md}"));
    assert!(frame < link, "{md}");
}

#[test]
fn hosted_page_iframe_with_percentage_width_is_a_frame_without_size() {
    let html = page("", r#"<iframe src="https://pay.example/donate/9" title="Give" width="100%" height="700"></iframe>"#);
    let md = run(&html).0;
    assert!(md.contains("![[https://pay.example/donate/9|Give]]"), "{md}");
    assert!(!md.contains("100%"), "{md}");
}

#[test]
fn a_pipe_or_bracket_in_a_frame_label_cannot_break_the_embed() {
    let html = page("", r#"<iframe src="https://tix.example/e/1" title="Tix | ] now" width="300" height="400"></iframe>"#);
    let md = run(&html).0;
    assert!(md.contains("![[https://tix.example/e/1|Tix     now|300x400]]"), "{md}");
}

#[test]
fn google_forms_iframe_without_a_row_is_a_frame_labelled_by_its_host() {
    let html = page(
        "",
        r#"<iframe src="https://docs.google.com/forms/d/e/1FAIpQLSc/viewform?embedded=true" width="640" height="800px"></iframe>"#,
    );
    let (md, count) = run(&html);
    assert!(
        md.contains("![[https://docs.google.com/forms/d/e/1FAIpQLSc/viewform?embedded=true|docs.google.com|640x800]]"),
        "{md}"
    );
    assert!(md.contains("[docs.google.com](https://docs.google.com/forms/d/e/1FAIpQLSc/viewform?embedded=true)"), "{md}");
    assert_eq!(count.carried(), 1);
}

#[test]
fn untitled_iframe_is_labelled_by_its_row_then_its_host() {
    let html = page("", r#"<iframe src="https://donorbox.org/embed/x"></iframe><iframe src="https://forms.example/f/1"></iframe>"#);
    let (md, count) = run(&html);
    assert!(md.contains("![[https://donorbox.org/embed/x|Donate]]"), "{md}");
    assert!(md.contains("[Donate](https://donorbox.org/embed/x)"), "{md}");
    assert!(md.contains("![[https://forms.example/f/1|forms.example]]"), "{md}");
    assert!(md.contains("[forms.example](https://forms.example/f/1)"), "{md}");
    assert_eq!(count.carried(), 2);
}

#[test]
fn contact_form_becomes_the_footer_mailto() {
    let html = page(r#"<a href="mailto:hello@studio.example">Write to us</a>"#, CONTACT_FORM);
    let (md, count) = run(&html);
    assert!(md.contains("[hello@studio.example](mailto:hello@studio.example)"), "{md}");
    assert!(!md.contains("<form"));
    assert_eq!((count.carried(), count.dropped()), (1, 0));
}

#[test]
fn contact_form_beside_a_body_mailto_adds_no_second_link() {
    let main = format!(r#"<p>Mail <a href="mailto:hi@studio.example">hi@studio.example</a> any time.</p>{CONTACT_FORM}"#);
    let (md, count) = run(&page("", &main));
    assert_eq!(md.matches("mailto:").count(), 1, "{md}");
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn contact_form_falls_back_to_the_json_ld_email() {
    let html = page("", CONTACT_FORM).replace(
        "</head>",
        r#"<script type="application/ld+json">{"@type":"Organization","email":"desk@studio.example"}</script></head>"#,
    );
    assert!(run(&html).0.contains("(mailto:desk@studio.example)"));
}

#[test]
fn contact_form_with_no_route_is_dropped_and_counted() {
    let (md, count) = run(&page("", CONTACT_FORM));
    assert!(!md.contains("<form") && !md.contains("Send") && !md.contains("mailto"), "{md}");
    assert_eq!(count, WidgetCount { dropped_kinds: vec!["contact form".into()], ..Default::default() });
}

#[test]
fn hosted_form_action_becomes_a_link() {
    let main = r#"<form action="https://forms.tally.so/r/abc" title="Apply"><input name="a"><textarea></textarea></form>"#;
    let (md, count) = run(&page("", main));
    assert!(md.contains("[Apply](https://forms.tally.so/r/abc)"), "{md}");
    assert_eq!(count.carried(), 1);
}

#[test]
fn widgets_in_chrome_regions_count_nothing() {
    let footer = r#"<iframe src="https://pay.example/donate/123"></iframe>"#;
    let (md, count) = run(&page(footer, ""));
    assert!(!md.contains("pay.example"));
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn chat_iframes_and_newsletter_popups_vanish_uncounted() {
    let main = r#"<iframe src="https://widget.intercom.io/chat"></iframe>
<div class="newsletter-popup"><form action="https://x.list-manage.com/subscribe/post"><input type="email" name="EMAIL"></form></div>
<form action="https://x.list-manage.com/subscribe/post"><input type="email" name="EMAIL"><input name="a"><textarea></textarea></form>
<form><input type="email" name="email"><button>Join</button></form>"#;
    let (md, count) = run(&page("", main));
    assert!(!md.contains("intercom") && !md.contains("list-manage") && !md.contains("Join"), "{md}");
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn page_without_widgets_is_returned_untouched() {
    let html = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/scrape/paywalled-news-article.html"
    ))
    .unwrap();
    // Its one widget is a video; the page without it has none.
    const VIDEO: &str = r#"<video autoplay muted controls src="https://news.example.com/wp-content/uploads/2024/03/ferry-first-sailing.mp4"></video>"#;
    assert!(html.contains(VIDEO));
    let html = html.replace(VIDEO, "");
    let base = Url::parse(PAGE).unwrap();
    let (out, count) = carry_widgets(&html, &base);
    assert_eq!(out, html);
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn table_rows_use_only_reachable_marker_role_href_combinations() {
    for r in ROWS {
        assert!(!r.pattern.is_empty() && !r.pattern.contains(char::is_whitespace), "{}", r.pattern);
        let ok = match (r.marker, r.role, r.href) {
            (EmbedHost, Embed, Src) => true,
            (IframeSrcHost, Carry | Chrome, Src) => true,
            (FormActionHost, Carry | Chrome, Action) => true,
            (AttrToken, Carry, Attr(_)) => true,
            (ScriptSrc, Carry, AttrThen(..)) => true,
            _ => false,
        };
        assert!(ok, "row {} uses a combination no code path reads", r.pattern);
        if !matches!(r.marker, AttrToken | ScriptSrc) {
            assert_eq!(r.pattern, r.pattern.to_ascii_lowercase());
            assert!(!r.pattern.contains(['/', ':']), "host rows are bare hosts: {}", r.pattern);
        }
        if r.role == Carry {
            assert!(!r.label.is_empty(), "a carried widget needs a fallback label: {}", r.pattern);
        }
    }
}

#[test]
fn iframes_with_nothing_to_carry_count_nothing() {
    let main = r#"<iframe src="about:blank"></iframe><iframe src="javascript:void(0)"></iframe><iframe src="data:text/html,x"></iframe><iframe hidden src="https://pay.example/x"></iframe><iframe width="0" height="0" src="https://track.example/p"></iframe>"#;
    let (md, count) = run(&page("", main));
    assert!(!md.contains("pay.example") && !md.contains("track.example"), "{md}");
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn a_relative_iframe_on_a_page_without_a_url_is_not_counted() {
    let html = page("", r#"<iframe src="/embed/form"></iframe>"#);
    let art = crate::vault::import::scrape::converter::extract_article(&html, "");
    assert_eq!(art.widgets, WidgetCount::default());
}

#[test]
fn uppercase_tags_still_reach_the_pre_pass() {
    let html = page("", r#"<IFRAME SRC="https://pay.example/donate/123" TITLE="Give"></IFRAME>"#);
    assert!(run(&html).0.contains("[Give](https://pay.example/donate/123)"));
}

#[test]
fn host_markers_match_by_suffix_only_on_a_label_boundary() {
    assert!(host_matches("player.vimeo.com", "vimeo.com"));
    assert!(host_matches("vimeo.com", "vimeo.com"));
    assert!(!host_matches("notvimeo.com", "vimeo.com"));
}

#[test]
fn an_image_whose_alt_is_a_file_name_is_written_without_alt() {
    let html = page(
        "",
        r#"<p><img src="/img/harbour.jpg" alt="My+Photo+2015.JPG"></p><p><img src="/img/quay.jpg" alt="A quay at dusk"></p>"#,
    );
    let md = run(&html).0;
    assert!(md.contains("![](https://site.example/img/harbour.jpg)"), "{md}");
    assert!(md.contains("![A quay at dusk|](https://site.example/img/quay.jpg)"), "{md}");
}

/// A page never shows an image's alt text, so the import keeps it as alt
/// text only (the trailing `|`), not as a caption under the picture.
#[test]
fn an_images_alt_text_stays_alt_text_not_a_caption() {
    let html = page(
        "",
        r#"<p>Intro text.</p><div class="smp-content"><img src="/img/mural.jpg" alt="mural painting city wall commission"></div><p>More text.</p>"#,
    );
    let md = run(&html).0;
    assert!(md.contains("![mural painting city wall commission|](https://site.example/img/mural.jpg)"), "{md}");
}

/// A video whose file is named only on its `<source>`, inside a page
/// builder's module, is carried as moss's embed of that file.
#[test]
fn a_video_named_on_its_source_is_carried() {
    let html = page(
        "",
        r#"<p>Intro text.</p><smp-content data-module="video"><div class="smp-video"><video controls playsinline loop autoplay><source src="/media/walkthrough.mp4" type="video/mp4"></video></div></smp-content><p>More text.</p>"#,
    );
    let md = run(&html).0;
    assert!(md.contains("walkthrough.mp4]]"), "{md}");
}

#[test]
fn a_gallery_container_is_one_gallery_block_with_each_image_once() {
    let html = page(
        "",
        r#"<div class="gallery"><div class="gallery-strips"><div class="gallery-strips-wrapper">
<figure><a href="/full/one.jpg" class="lightbox-link"><img data-src="/img/one.jpg" alt="one.jpg"><span>View fullsize</span></a></figure>
<figure><a href="/full/two.jpg" class="lightbox-link"><img data-src="/img/two.jpg" alt="Two boats"></a></figure>
<figure><img src="/img/one.jpg" alt="one.jpg"></figure>
</div></div></div>"#,
    );
    let md = run(&html).0;
    let block = ":::gallery\n![](https://site.example/img/one.jpg)\n![Two boats|](https://site.example/img/two.jpg)\n:::";
    assert!(md.contains(block), "{md}");
    assert_eq!(md.matches("one.jpg").count(), 1, "{md}");
}


#[test]
fn a_card_listing_under_a_gallery_class_keeps_each_cards_text() {
    for class in ["sqs-gallery", "sqs-gallery-block-grid"] {
        let html = page(
            "",
            &format!(
                r#"<div class="summary-block {class}">
<div class="summary-item"><img src="/img/concert-a.jpg" alt="Stage at the spring concert">
<p>March 14, 2026</p><p>Harbour Hall</p>
<a href="/events/a">Spring Concert</a>
<p>A chamber ensemble opens the season with works by three local composers.</p>
<a href="/events/a">Read more</a></div>
<div class="summary-item"><img src="/img/concert-b.jpg" alt="Piano on a dark stage">
<p>October 2, 2026</p><p>Quay Theatre</p>
<a href="/events/b">Autumn Recital</a>
<p>A pianist closes the year with a programme of Chopin nocturnes.</p>
<a href="/events/b">Read more</a></div>
</div>"#
            ),
        );
        let md = run(&html).0;
        assert!(!md.contains(":::gallery"), "{class}: {md}");
        for kept in [
            "Spring Concert",
            "Autumn Recital",
            "March 14, 2026",
            "October 2, 2026",
            "A chamber ensemble opens the season with works by three local composers.",
            "A pianist closes the year with a programme of Chopin nocturnes.",
        ] {
            assert!(md.contains(kept), "{class}: missing {kept:?} in {md}");
        }
    }
}

#[test]
fn a_gallery_whose_lightbox_links_name_only_a_query_is_one_gallery() {
    let html = page(
        "",
        r#"<div class="gallery-strips">
<figure><a href="?itemId=a1"><img src="/i/a.jpg"></a><a href="?itemId=a1">View fullsize</a></figure>
<figure><a href="?itemId=a2"><img src="/i/b.jpg"></a><a href="?itemId=a2">View fullsize</a></figure>
</div>"#,
    );
    let md = run(&html).0;
    let block = ":::gallery\n![](https://site.example/i/a.jpg)\n![](https://site.example/i/b.jpg)\n:::";
    assert!(md.contains(block), "{md}");
}

#[test]
fn a_paren_or_pipe_in_a_hosted_url_cannot_end_the_link_or_the_embed() {
    let html = page("", r#"<iframe src="https://pay.example/give/a)b|c" title="Give" width="420" height="620"></iframe>"#);
    let md = run(&html).0;
    assert!(md.contains("![[https://pay.example/give/a%29b%7Cc|Give|420x620]]"), "{md}");
    assert!(md.contains("[Give](https://pay.example/give/a%29b%7Cc)"), "{md}");
}

#[test]
fn a_newline_in_a_frame_title_is_one_space() {
    let html = page("", "<iframe src=\"https://forms.example/n\" title=\"Sign-up\n   form\" width=\"420\" height=\"620\"></iframe>");
    let md = run(&html).0;
    assert!(md.contains("![[https://forms.example/n|Sign-up form|420x620]]"), "{md}");
}

#[test]
fn a_size_shaped_title_is_replaced_by_the_row_label_or_the_host() {
    let html = page(
        "",
        r#"<iframe src="https://forms.example/s/1" title="800x600" width="420" height="620"></iframe><iframe src="https://donorbox.org/embed/y" title="2024"></iframe>"#,
    );
    let md = run(&html).0;
    assert!(md.contains("![[https://forms.example/s/1|forms.example|420x620]]"), "{md}");
    assert!(md.contains("![[https://donorbox.org/embed/y|Donate]]"), "{md}");
}

fn map_block(json_escaped: &str) -> String {
    format!(r#"<div class="sqs-block map-block sqs-block-map" data-block-json="{json_escaped}"></div>"#)
}

#[test]
fn map_block_with_an_address_title_becomes_a_map_frame_with_directions() {
    let json = r#"{&quot;location&quot;:{&quot;addressTitle&quot;:&quot;Example Hall&quot;,&quot;addressLine1&quot;:&quot;1 Example Street&quot;,&quot;mapLat&quot;:51.5,&quot;mapLng&quot;:-0.12,&quot;mapZoom&quot;:14,&quot;markerLat&quot;:51.501,&quot;markerLng&quot;:-0.121}}"#;
    let (md, count) = run(&page("", &map_block(json)));
    assert!(md.contains("![[https://www.google.com/maps?q=51.501,-0.121&z=14&output=embed|Map of Example Hall]]"), "{md}");
    assert!(md.contains("[Directions](https://www.google.com/maps/dir/?api=1&destination=51.501,-0.121)"), "{md}");
    assert_eq!(count.carried(), 1);
}

#[test]
fn map_block_with_only_coordinates_uses_the_centre_and_default_zoom() {
    let json = r#"{&quot;location&quot;:{&quot;mapLat&quot;:51.5,&quot;mapLng&quot;:-0.12}}"#;
    let md = run(&page("", &map_block(json))).0;
    assert!(md.contains("![[https://www.google.com/maps?q=51.5,-0.12&z=15&output=embed|Map]]"), "{md}");
    assert!(md.contains("[Directions](https://www.google.com/maps/dir/?api=1&destination=51.5,-0.12)"), "{md}");
}

#[test]
fn map_block_with_broken_json_is_dropped_without_an_empty_element() {
    let (md, count) = run(&page("", &map_block(r#"{&quot;location&quot;:"#)));
    assert!(!md.contains("google.com") && !md.contains("Directions"), "{md}");
    assert_eq!(count.dropped(), 1);
}

#[test]
fn map_block_in_the_current_markup_reads_its_location_from_data_context() {
    let html = page(
        "",
        r#"<div class="sqs-block website-component-block sqs-block-website-component sqs-block-map map-block" data-block-type="1337" data-definition-name="website.components.map"><div class="sqs-block-content"> <div data-context="{&quot;blockId&quot;:&quot;b1&quot;,&quot;location&quot;:{&quot;mapLat&quot;:40.0,&quot;mapLng&quot;:-73.0,&quot;mapZoom&quot;:12,&quot;markerLat&quot;:40.0,&quot;markerLng&quot;:-73.0,&quot;addressLine1&quot;:&quot;1 Example Street&quot;,&quot;addressLine2&quot;:&quot;&quot;,&quot;addressCountry&quot;:&quot;&quot;,&quot;addressTitle&quot;:&quot;Example Hall&quot;}}"> &nbsp; </div></div></div>"#,
    );
    let (md, count) = run(&html);
    assert!(md.contains("![[https://www.google.com/maps?q=40,-73&z=12&output=embed|Map of Example Hall]]"), "{md}");
    assert!(md.contains("[Directions](https://www.google.com/maps/dir/?api=1&destination=40,-73)"), "{md}");
    assert_eq!(count.carried(), 1);
}

#[test]
fn map_block_zoom_outside_0_to_21_uses_the_default_15() {
    let md = run(&page("", &map_block(r#"{&quot;location&quot;:{&quot;mapLat&quot;:51.5,&quot;mapLng&quot;:-0.12,&quot;mapZoom&quot;:-3}}"#))).0;
    assert!(md.contains("&z=15&output=embed"), "{md}");
}

#[test]
fn map_block_reads_the_first_data_context_that_has_a_location() {
    let html = page(
        "",
        r#"<div class="sqs-block-map map-block"><div data-context="{&quot;blockId&quot;:&quot;b0&quot;}"></div><div data-context="{&quot;location&quot;:{&quot;mapLat&quot;:40.0,&quot;mapLng&quot;:-73.0,&quot;mapZoom&quot;:12}}"></div></div>"#,
    );
    let md = run(&html).0;
    assert!(md.contains("https://www.google.com/maps?q=40,-73&z=12&output=embed|Map]]"), "{md}");
}

#[test]
fn a_script_widget_and_an_external_script_are_listed_as_not_carried() {
    let main = r#"<donate-widget id="x"></donate-widget>
<div class="sqs-block-code"><div class="sqs-block-content"><script src="https://cdn.example/embed.js"></script></div></div>"#;
    let (md, count) = run(&page("", main));
    assert_eq!(count.dropped(), 2);
    assert_eq!(count.dropped_kinds, ["script widget donate-widget", "embedded script from cdn.example"]);
    assert!(!md.contains("cdn.example"), "{md}");
}

#[test]
fn chat_and_tracking_widgets_are_not_listed() {
    let main = r#"<chat-widget></chat-widget><intercom-messenger></intercom-messenger>
<div class="sqs-block-code"><script src="https://widget.intercom.io/widget/abc"></script><script src="https://www.googletagmanager.com/gtag/js?id=G-1"></script></div>"#;
    let (md, count) = run(&page("", main));
    assert_eq!(count, WidgetCount::default());
    assert!(!md.contains("intercom") && !md.contains("googletagmanager"), "{md}");
}

#[test]
fn a_hyphenated_tag_with_a_carry_token_row_is_carried_not_listed() {
    let html = page("", r#"<calendly-inline-widget data-url="https://calendly.com/example/intro"></calendly-inline-widget>"#);
    let (md, count) = run(&html);
    assert!(md.contains("[Book a time](https://calendly.com/example/intro)"), "{md}");
    assert_eq!((count.carried(), count.dropped()), (1, 0));
}

#[test]
fn an_iframe_inside_a_custom_element_is_carried_and_the_element_is_not_listed() {
    let html = page("", r#"<my-embed><iframe src="https://pay.example/donate/9" title="Give"></iframe></my-embed>"#);
    let (md, count) = run(&html);
    assert!(md.contains("[Give](https://pay.example/donate/9)"), "{md}");
    assert_eq!((count.carried(), count.dropped()), (1, 0));
}

#[test]
fn a_clutter_named_custom_element_is_not_listed() {
    let base = Url::parse("https://example.test/page/").unwrap();
    let (_, count) = carry_widgets("<p>Text.</p><cookie-banner></cookie-banner>", &base);
    assert!(count.dropped_kinds.is_empty(), "got: {:?}", count.dropped_kinds);
}

#[test]
fn a_repeated_dropped_widget_is_logged_once_with_its_count() {
    let main = r#"<demo-row></demo-row><demo-row></demo-row><demo-row></demo-row><donate-widget></donate-widget>"#;
    let (_, count) = run(&page("", main));
    assert_eq!(count.dropped(), 4);
    assert_eq!(grouped_kinds(&count.dropped_kinds), ["script widget demo-row (×3)", "script widget donate-widget"]);
}

#[test]
fn empty_elements_of_a_page_builders_layout_family_are_not_lost_widgets() {
    let main = r#"<demo-section><demo-row><demo-column><demo-content><p>Real text.</p></demo-content></demo-column><demo-column></demo-column></demo-row><demo-content></demo-content></demo-section><donate-widget></donate-widget>"#;
    let (md, count) = run(&page("", main));
    assert_eq!(count.dropped_kinds, ["script widget donate-widget"]);
    assert!(md.contains("Real text."), "{md}");
}

#[test]
fn an_outermost_layout_section_holding_only_empty_modules_is_not_a_lost_widget() {
    let main = r#"<p>Real text.</p><demo-section><demo-container><demo-row><demo-column><demo-content><div><p>&nbsp;</p></div></demo-content></demo-column></demo-row></demo-container></demo-section>"#;
    let (md, count) = run(&page("", main));
    assert!(count.dropped_kinds.is_empty(), "got: {:?}", count.dropped_kinds);
    assert!(md.contains("Real text."), "{md}");
}

#[test]
fn a_lone_empty_custom_element_beside_another_family_stays_listed() {
    let main = r#"<demo-section><p>Text.</p></demo-section><donate-widget></donate-widget><donate-widget></donate-widget>"#;
    let (_, count) = run(&page("", main));
    assert_eq!(count.dropped_kinds, ["script widget donate-widget", "script widget donate-widget"]);
}

#[test]
fn a_ghost_signup_card_is_dropped_whole_and_content_cards_stay() {
    let card = r#"<div class="kg-card kg-signup-card kg-width-wide"><div class="kg-signup-card-content"><h2 class="kg-signup-card-heading">Learn something every week.</h2><form data-members-form="signup" class="kg-signup-card-form"><input type="email" name="email" placeholder="you@example.test"><button type="submit">Subscribe</button></form><p class="kg-signup-card-disclaimer">No spam.</p></div></div>"#;
    let callout = r#"<div class="kg-card kg-callout-card kg-callout-card-grey"><div class="kg-callout-text">Keep this callout.</div></div>"#;
    let html = page("", &format!("{card}{callout}"));
    let (md, _) = run(&html);
    assert!(md.contains("Keep this callout."), "{md}");
    assert!(md.contains("Closing paragraph"), "{md}");
    assert!(!md.contains("Learn something"), "{md}");
    assert!(!md.contains("No spam"), "{md}");
}

const THEME_SIGNUP: &str = r#"<div class="single-cta"><div class="h3 single-cta-title">Learn something every week.</div><form class="inline-form" data-members-form><input type="email" data-members-email placeholder="Enter your email"><button type="submit"><span>Subscribe</span><span class="loader"><svg viewBox="0 0 40 40"><path d="M20 5a15 15 0 1 0 0 30"/></svg></span></button></form><p class="sub-heading single-cta-desc">No spam.</p></div>"#;

#[test]
fn a_theme_signup_block_around_a_members_form_is_dropped_whole() {
    let html = page("", &format!(r#"<div class="gh-content"><p>The post's own paragraph, long enough to be prose and clearly more than a title or a line of small print could be, which is what sets it apart.</p>{THEME_SIGNUP}</div>"#));
    let (md, count) = run(&html);
    assert!(md.contains("The post's own paragraph"), "{md}");
    assert!(!md.contains("Learn something"), "{md}");
    assert!(!md.contains("No spam"), "{md}");
    assert_eq!(count, WidgetCount::default());
}

#[test]
fn a_members_form_in_a_long_container_does_not_take_the_article_with_it() {
    let prose = "A paragraph of the post's own prose that runs on for a good while so the container holding it is far past a signup block. ".repeat(4);
    let html = page("", &format!(r#"<div class="gh-content"><p>{prose}</p>{THEME_SIGNUP}<p>Text after the block.</p></div>"#));
    let (md, _) = run(&html);
    assert!(md.contains("A paragraph of the post's own prose"), "{md}");
    assert!(md.contains("Text after the block."), "{md}");
    assert!(!md.contains("No spam"), "{md}");
}

const LONG_H4_A: &str = "Our workshop opens every Thursday evening and anyone is welcome to join, \
    whether they have printed before or never held a brayer in their life. We keep the tables \
    low and the lamps warm, and we <em>always</em> start with tea. Bring something small to \
    work on, and read the <a href=\"/guide\">studio guide</a> before your first visit if you can.";
const LONG_H4_B: &str = "The press itself is a hundred years old and still prints a clean line. \
    Two of us look after it, and we have replaced almost every part at least once. If you hear \
    a rattle during an evening session, please tell us before you lean on the bed, because we \
    would rather stop for a minute than lose a week to a repair that was easy to prevent.";

#[test]
fn a_heading_that_is_plainly_a_paragraph_is_written_as_one_with_its_markup() {
    let html = page(
        "",
        &format!(
            "<h2>Visiting the studio</h2><h4>{LONG_H4_A}</h4><h4>{LONG_H4_B}</h4>\
             <h3>A short title that still has fifteen words in it for sure, honestly, you know</h3>"
        ),
    );
    let (md, _) = run(&html);
    assert!(!md.contains("#### "), "long h4 paragraphs must not stay headings:\n{md}");
    assert!(md.contains("\n\nOur workshop opens every Thursday evening"), "{md}");
    assert!(md.contains("*always*") && md.contains("[studio guide](/guide)"), "inline markup kept:\n{md}");
    assert!(md.contains("\n\nThe press itself is a hundred years old"), "{md}");
    assert!(md.contains("## Visiting the studio"), "a real short h2 stays:\n{md}");
    assert!(md.contains("### A short title that still has"), "a one-sentence h3 stays:\n{md}");
}

#[test]
fn a_long_heading_stays_a_heading_unless_it_is_a_sentence_below_h1() {
    let words = "word ".repeat(44);
    let md = run(&page("", &format!("<h1>{words}end.</h1><h3>{words}end</h3><h4>{words}end.</h4>"))).0;
    assert!(md.contains("# word word") && md.contains("### word word"), "{md}");
    assert!(!md.contains("#### word"), "a one-sentence h4 ending in a full stop is a paragraph:\n{md}");
    assert!(md.contains("\n\nword word"), "{md}");
}

#[test]
fn a_paragraph_heading_keeps_its_line_breaks() {
    let words = "word ".repeat(44);
    let md = run(&page("", &format!("<h4>first line<br>{words}end.</h4>"))).0;
    assert!(md.contains("first line") && !md.contains("#### first"), "{md}");
    assert!(!md.contains("first line word"), "the break is not collapsed to a space:\n{md}");
}

#[test]
fn a_heading_with_line_breaks_stays_one_heading_at_every_level() {
    let md = run(&page("", "<h1>One<br>Two</h1><h2>Step 1.<br>Find the room</h2><p>Body.</p><h4>A<br>B<br>C</h4>")).0;
    assert!(md.contains("\n# One<br>Two\n"), "{md}");
    assert!(md.contains("\n## Step 1.<br>Find the room\n\nBody."), "{md}");
    assert!(md.contains("#### A<br>B<br>C"), "{md}");
}

/// A page builder's residue, through the crawl's own extraction: spacer
/// paragraphs, a looping strip that repeats its pictures, and pictures whose
/// alt is their file name.
#[test]
fn a_page_builders_spacers_marquee_copies_and_file_name_alts_are_tidied() {
    let main = r#"<p>&nbsp;</p><p>&nbsp;</p><p>&#8203;</p>
<div class="marquee"><img src="/u/kiln-1024x683.jpg" alt="kiln-1024x683"><img src="/u/glaze_02.jpg" alt="glaze_02"><img src="/u/kiln-1024x683.jpg" alt="kiln-1024x683"><img src="/u/glaze_02.jpg" alt="glaze_02"><img src="/u/kiln-1024x683.jpg" alt="kiln-1024x683"><img src="/u/glaze_02.jpg" alt="glaze_02"></div>
<p>&nbsp;</p><p><br></p>"#;
    let md = extract_article(&page("", main), PAGE).markdown;
    assert!(!md.contains("\n\n\n") && !md.contains('\u{a0}') && !md.contains('\u{200b}'), "{md:?}");
    assert!(!md.contains(":::gallery"), "{md}");
    assert_eq!(md.matches("kiln").count(), 1, "{md}");
    assert_eq!(md.matches("glaze_02").count(), 1, "{md}");
    assert!(md.contains("![](https://site.example/u/kiln-1024x683.jpg)"), "{md}");
}

/// htmd escapes a leading `01.` in every text node so it cannot start a list;
/// in a heading line the escape is noise (`## 01. Title` is not a list item).
#[test]
fn a_numbered_heading_keeps_its_number_unescaped() {
    let md = run(&page("", "<h2>01. Gather</h2><h3>7. Plant</h3><h2>Step 2. Water</h2><p>01. not a heading</p>")).0;
    assert!(md.contains("\n## 01. Gather\n"), "{md}");
    assert!(md.contains("\n### 7. Plant\n"), "{md}");
    assert!(md.contains("\n## Step 2. Water\n"), "{md}");
    assert!(md.contains("01\\. not a heading"), "{md}");
}

/// A server-rendered label splits its number from the dot with empty comments
/// (`01<!-- -->.`), so no single text node starts with `01.`; the line must
/// still be escaped, or it reads as a list numbered from 1.
#[test]
fn a_number_split_by_comments_still_reads_as_written() {
    let label = r#"<div class="faq-section__header"><span class="faq-section__number">01<!-- -->.<!-- --> </span>Meetups</div>"#;
    let md = run(&page("", label)).0;
    assert!(md.contains("01\\. Meetups"), "{md}");
}

/// A heading read back as a paragraph keeps the escape a paragraph needs.
#[test]
fn a_numbered_heading_read_as_a_paragraph_keeps_its_escape() {
    let long = "01. This heading runs on as a full paragraph of running text, long enough and ending in a full stop, so the reader takes it for a paragraph that a theme only styled large, which happens on pages built in a page builder where every block is a heading tag of some level.";
    let md = run(&page("", &format!("<h2>{long}</h2>"))).0;
    assert!(md.contains("01\\. This heading runs on"), "{md}");
}

const GHOST_SIGNUP_MODULE: &str = r#"<smp-row id="row-3"><smp-column id="column-4" data-xl-width="8"><smp-content-wrapper><smp-content id="content-6" data-module="text"><div class="is-content"><h2>Letters</h2></div></smp-content><smp-content id="content-7" data-module="code"><div class="is-content smp-code"><div style="min-height:58px"><script src="https://cdn.jsdelivr.net/ghost/signup-form@~0.2/umd/signup-form.min.js" data-site="DATA_SITE" async></script></div></div></smp-content></smp-content-wrapper></smp-column></smp-row>"#;

#[test]
fn a_hosted_signup_in_the_page_body_is_carried_as_a_buttons_link() {
    let module = GHOST_SIGNUP_MODULE.replace("DATA_SITE", "https://letters.example.test/");
    let (md, count) = run(&page("", &format!("<p>Letters arrive once a month.</p>{module}")));
    assert!(md.contains(":::buttons\n[Subscribe](https://letters.example.test/#/portal/signup)\n:::"), "{md}");
    assert_eq!(count.carried_kinds, [SIGNUP_CARRY]);
    assert_eq!(count.dropped(), 0);
    assert!(!md.contains("jsdelivr"), "{md}");
}

#[test]
fn a_hosted_signup_without_an_http_site_is_counted_as_dropped() {
    let module = GHOST_SIGNUP_MODULE.replace("DATA_SITE", "javascript:alert(1)");
    let (md, count) = run(&page("", &module));
    assert_eq!(count.dropped_kinds, ["embedded script from cdn.jsdelivr.net"]);
    assert!(!md.contains(":::buttons"), "{md}");
}

#[test]
fn a_hosted_signup_in_the_footer_stays_dropped() {
    let module = GHOST_SIGNUP_MODULE.replace("DATA_SITE", "https://letters.example.test/");
    let (md, count) = run(&page(&module, ""));
    assert_eq!(count, WidgetCount::default());
    assert!(!md.contains("portal/signup") && !md.contains(":::buttons"), "{md}");
}

#[test]
fn a_link_around_blocks_that_cannot_hold_it_keeps_its_address() {
    let markdown = html_to_markdown("<a href=\"/tin/\"><ul><li>Solder</li><li>Plate</li></ul><blockquote><p>Cold to the touch.</p></blockquote></a>").unwrap();
    assert!(markdown.contains("Solder") && markdown.contains("> Cold to the touch."), "{markdown}");
    assert!(markdown.trim_end().ends_with("\n\n[/tin/](/tin/)"), "{markdown}");
}

#[test]
fn an_emoji_drawn_as_a_picture_comes_back_as_its_character() {
    let emoji = |alt: &str, size: &str| {
        format!(r#"<img class="emoji" role="img" draggable="false" {size} src="https://cdn.example.test/svg/25aa.svg" alt="{alt}">"#)
    };
    let body = format!(
        "<p>North Press {}/ River Archive {}/ Fern Camp</p><p>Made by {} hand {}</p>",
        emoji("▪", ""),
        emoji("▪", r#"width="16" height="16""#),
        emoji("team badge", ""),
        emoji("ℹ\u{fe0f}", ""),
    );
    let (md, _) = run(&page("", &body));
    assert!(md.contains("North Press ▪/ River Archive ▪/ Fern Camp"), "{md}");
    assert!(md.contains("![team badge|](https://cdn.example.test/svg/25aa.svg) hand ℹ\u{fe0f}"), "a picture with a worded alt stays a picture: {md}");
}

#[test]
fn only_an_image_marquee_moves() {
    let pictures = r#"<img src="/one.jpg" alt="One" caption=""/><img src="/two.jpg" alt="Two" caption=""/>"#;
    let strip = format!(r#"<smp-content data-module="marquee"><div class="is-content semplice-marquee"><div class="semplice-marquee-inner" data-direction="ltr" data-options='{{"direction":"ltr","speed":{{"xl":"60"}},"mode":"image"}}'><span class="semplice-marquee-content semplice-marquee-image">{pictures}</span></div></div></smp-content>"#);
    let md = run(&page("", &strip)).0;
    assert!(md.contains(":::gallery marquee"), "{md}");
    for class in ["kg-gallery-container", "gallery-grid"] {
        let gallery = format!(r#"<div class="{class}">{pictures}{pictures}</div>"#);
        let md = run(&page("", &gallery)).0;
        assert_eq!(md.matches(":::gallery").count(), 1, "{md}");
        assert!(!md.contains("marquee"), "{md}");
    }
}

#[test]
fn a_complete_row_keeps_column_proportions_and_links() {
    let row = |width: &str, right: &str| format!(r#"<smp-row id="row_a">
        <smp-column data-xl-width="7"><p>Introduction</p></smp-column>
        <smp-column data-xl-width="{width}">{right}</smp-column></smp-row>"#);
    let link = r#"<p>Visit <a href="/studio">The studio</a></p>"#;
    let md = run(&page("", &row("5", link))).0;
    assert!(md.contains(":::grid 2 7:5\nIntroduction\n+++\nVisit [The studio](/studio)\n:::"), "{md}");
    let sentence = row("5", r#"<p><a href="https://project.example/">Read</a> the study.</p>"#);
    assert!(run(&page("", &sentence)).0.contains(":::grid 2 7:5"));
    for partial in [row("2", link), row("5", ""), row("bad", link), row("5", r#"<a href="https://other.example/">Elsewhere</a>"#)] {
        let md = run(&page("", &partial)).0;
        assert!(md.contains("Introduction") && !md.contains(":::grid"), "{md}");
    }
}

#[test]
fn unrecognised_split_introductions_stay_separate_paragraphs() {
    let md = super::html_to_markdown(r#"Before<div class="hero-grid is-hero-image-right">In between</div>After"#).unwrap();
    assert_eq!(md.trim(), "Before\n\nIn between\n\nAfter");
}
