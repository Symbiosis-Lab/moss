//! `FrameKind::ratio` is the shape moss's own stylesheet draws each frame in. The
//! stylesheet is the source of those shapes, so each one is read out of it here.

use moss_core::media::frame::{HERO_BOX_HEIGHT_RATIO, PHONE_FLOOR_PX, PHONE_WIDTH_PX};
use moss_core::media::FrameKind;

const SITE_CSS: &str = include_str!("../../src/assets/css/site.css");

/// The rule that opens with `head`, up to its closing brace.
fn declarations(head: &str) -> &'static str {
    let at = SITE_CSS.find(head).unwrap_or_else(|| panic!("no rule `{head}`"));
    &SITE_CSS[at..at + SITE_CSS[at..].find('}').expect("a rule closes")]
}

/// What a `property` declaration ends in: `a / b`, a bare value, or a `var()`'s fallback.
fn literal(rule: &str, property: &str) -> String {
    let value = rule.split([';', '{']).find_map(|d| d.trim().strip_prefix(&format!("{property}:"))).unwrap_or_else(|| panic!("no `{property}` in `{rule}`")).trim();
    match value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')) {
        Some(var) => var.split_once(',').expect("a fallback").1.trim().to_string(),
        None => value.to_string(),
    }
}

fn ratio(text: &str) -> f64 {
    match text.split_once('/') {
        Some((w, h)) => w.trim().parse::<f64>().unwrap() / h.trim().parse::<f64>().unwrap(),
        None => text.parse().unwrap(),
    }
}

#[test]
fn every_frame_shape_is_the_one_the_stylesheet_draws() {
    let drawn = [
        (FrameKind::ListingCard, declarations("\n.moss-card-cover {")),
        (FrameKind::ListingCardNarrow, declarations("\n  .moss-cards[data-layout=\"grid\"] .moss-card-cover {\n    aspect-ratio")),
        (FrameKind::ListingCardLead, declarations("\n  .moss-cards[data-lead] > .moss-card:first-child .moss-card-cover {")),
        (FrameKind::GridCell, declarations("\n.moss-grid-card img:where(:not(.moss-cards *)) {")),
    ];
    for (kind, rule) in drawn {
        let css = ratio(&literal(rule, "aspect-ratio"));
        assert!((kind.ratio(1.5) - css).abs() < 1e-9, "{kind:?}: the stylesheet draws {css}, ratio() says {}", kind.ratio(1.5));
    }
}

#[test]
fn the_hero_shapes_are_the_stylesheets_box_and_floor() {
    let head = "aspect-ratio: 1 / var(--item-hero-ratio, ";
    let box_rule = declarations(head);
    let share: f64 = box_rule[head.len()..].split(')').next().unwrap().trim().parse().expect("a number");
    assert_eq!(share, HERO_BOX_HEIGHT_RATIO, "the box's height share");
    assert!((FrameKind::HeroDesktop.ratio(1.0) - 1.0 / HERO_BOX_HEIGHT_RATIO).abs() < 1e-9);

    let phone = declarations("body > footer.container > .moss-hero-closing[data-mobile=\"overlay\"][data-overlay] {");
    let floor_rem: f64 = literal(phone, "min-block-size").trim_end_matches("rem").parse().unwrap();
    assert_eq!(floor_rem * 16.0, PHONE_FLOOR_PX, "the phone's floor");
    assert_eq!(PHONE_WIDTH_PX, 390.0, "a phone is read at 390px");
    assert_eq!(FrameKind::HeroPhone.ratio(5.0), 390.0 / 288.0, "a wide picture is cut to the floor's shape");
    assert_eq!(FrameKind::HeroPhone.ratio(0.8), 0.8, "a tall one is shown whole");
}
