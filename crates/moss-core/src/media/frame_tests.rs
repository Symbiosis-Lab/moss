use super::*;
use crate::media::{parse_media_attrs, Fit, Position};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/position.vectors.json")).unwrap()
}

fn area_of(v: &Value) -> Option<Area> {
    let n: Vec<u8> = v["area"].as_array()?.iter().map(|n| n.as_u64().unwrap() as u8).collect();
    Area::new(n[0], n[1], n[2], n[3])
}

/// A row is about areas when it expects one or is a rejected four-part or longer `focus:` word.
fn about_areas(input: &str, expected: &Value) -> bool {
    expected.get("area").is_some() || input.matches(',').count() >= 2
}

#[test]
fn an_area_word_reads_as_its_vector_and_a_malformed_one_as_none() {
    let rows: Vec<Value> = vectors()["position_words"].as_array().unwrap().iter().filter(|r| about_areas(r["input"].as_str().unwrap(), &r["position"])).cloned().collect();
    assert!(rows.len() >= 10, "an empty or truncated fixture would pass vacuously");
    for r in rows {
        let input = r["input"].as_str().unwrap();
        let want = area_of(&r["position"]).map(Position::Area);
        assert_eq!(Position::from_keyword(input), want, "{}: `{input}`", r["note"]);
    }
}

#[test]
fn a_point_with_two_numbers_is_still_a_point() {
    assert_eq!(Position::from_keyword("focus:20%,62%"), Some(Position::Focus(20, 62)));
    assert_eq!(parse_media_attrs("cover focus:10%,20%,30%,40%").position, Some(Position::Area(Area { x: 10, y: 20, w: 30, h: 40 })));
}

#[test]
fn whole_is_contain() {
    assert_eq!(parse_media_attrs("whole").fit, Some(Fit::Contain));
    assert_eq!(parse_media_attrs("whole").to_inline_style().as_deref(), Some("object-fit:contain"));
}

#[test]
fn an_area_without_a_frame_is_positioned_on_its_centre() {
    let area = Position::Area(Area { x: 10, y: 20, w: 30, h: 41 });
    assert_eq!(area.to_css_value(), "25% 41%");
    assert_eq!(area.percentages(), (25, 41));
}

/// The frame table and the placement maths, as every host reads them.
#[test]
fn every_frame_view_vector_is_what_the_position_answers() {
    let v = vectors();
    let rows = v["frame_views"].as_array().unwrap();
    assert!(rows.len() >= 10, "an empty or truncated fixture would pass vacuously");
    for r in rows {
        let kind: FrameKind = serde_json::from_value(r["frame"].clone()).unwrap();
        let image = r["image"].as_array().unwrap();
        let image_ratio = image[0].as_f64().unwrap() / image[1].as_f64().unwrap();
        let area = Position::Area(area_of(r).unwrap());
        let framed = area.in_frame(image_ratio, kind.ratio(image_ratio));
        let want = r["object_position"].as_array().unwrap();
        let note = &r["note"];
        assert!((framed.x - want[0].as_f64().unwrap()).abs() < 1e-9, "{note}: x was {}", framed.x);
        assert!((framed.y - want[1].as_f64().unwrap()).abs() < 1e-9, "{note}: y was {}", framed.y);
        assert_eq!(framed.cut, r["cut"].as_bool().unwrap(), "{note}: cut");
    }
}

#[test]
fn a_named_position_or_a_point_is_kept_as_written() {
    let framed = Position::Focus(20, 62).in_frame(0.7, 2.4);
    assert_eq!((framed.x, framed.y), (20.0, 62.0));
    assert_eq!(Position::TopRight.in_frame(1.5, 1.0).css(), "100% 0%");
}

#[test]
fn each_shape_the_stylesheet_draws_has_its_ratio_and_property() {
    let rows = [
        (FrameKind::ListingCardNarrow, 3.0 / 4.0, "--moss-at-card-narrow"),
        (FrameKind::ListingCardLead, 3.0 / 2.0, "--moss-at-card-lead"),
        (FrameKind::ListingCard, 4.0 / 3.0, "--moss-at-card"),
        (FrameKind::GridCell, 1.0, "--moss-at-cell"),
    ];
    for (kind, ratio, property) in rows {
        assert_eq!(kind.ratio(1.5), ratio, "{kind:?}");
        assert_eq!(kind.property(), property, "{kind:?}");
    }
}

#[test]
fn a_framing_writes_one_property_per_frame_with_the_shape_the_build_gave() {
    let area = Area { x: 10, y: 5, w: 30, h: 20 };
    let d = declarations(&[(FrameKind::ListingCard, None), (FrameKind::ListingCardNarrow, None)], area, 1000.0 / 1500.0);
    assert_eq!(d.len(), 2, "{d:?}");
    assert!(d[0].starts_with("--moss-at-card:") && d[1].starts_with("--moss-at-card-narrow:"), "{d:?}");
    assert_ne!(declarations(&[(FrameKind::HeroDesktop, Some(1.0))], area, 1.5), declarations(&[(FrameKind::HeroDesktop, None)], area, 1.5));
}

#[test]
fn an_area_is_written_as_its_centre_and_only_under_cover() {
    assert_eq!(parse_media_attrs("focus:10%,20%,30%,40%").to_inline_style().as_deref(), Some("--moss-at:25% 40%"));
    assert_eq!(parse_media_attrs("cover focus:10%,20%,30%,40%").to_inline_style().as_deref(), Some("object-fit:cover;--moss-at:25% 40%"));
    assert_eq!(parse_media_attrs("whole focus:10%,20%,30%,40%").to_inline_style().as_deref(), Some("object-fit:contain"));
    assert_eq!(parse_media_attrs("focus:20%,62%").to_inline_style().as_deref(), Some("object-position:20% 62%"));
}

#[test]
fn frame_area_answers_each_ratio_in_order() {
    let area = Area::new(35, 30, 30, 40).unwrap();
    let portrait = 658.0 / 900.0;
    let framed = frame_area(area, portrait, &[FrameKind::HeroDesktop.ratio(portrait), 1.0, portrait]);
    assert_eq!(framed.len(), 3);
    assert!(framed[0].cut, "a portrait's area is cut by the wide hero");
    assert!(!framed[1].cut, "the square keeps 73% of the width and all of the height");
    assert_eq!((framed[2].x, framed[2].y, framed[2].cut), (50.0, 50.0, false), "its own shape shows it whole");
}
