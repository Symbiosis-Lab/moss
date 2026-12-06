use super::shape_summary;
use crate::syndication::shape::Shaped;

/// A long copy with five embedded pictures and a cover, as a vault article
/// gives one: the log said "0 pictures" for it, and that read as none sent.
#[test]
fn a_long_copy_counts_the_pictures_in_its_article() {
    let picture = |n: u32| serde_json::json!({ "picture": { "url": format!("https://example.org/assets/slide-{n}.jpg"), "alt": "" } });
    let mut blocks = vec![serde_json::json!({ "html": "<p>First words.</p>" })];
    blocks.extend((1..=5).map(picture));
    let copy: Shaped = serde_json::from_value(serde_json::json!({
        "form": "long",
        "parts": [],
        "article": { "title": "The strange case", "html": "", "cover": "https://example.org/assets/timeline.jpg", "blocks": blocks },
    }))
    .unwrap();
    assert_eq!(shape_summary(&copy), "long · 0 parts · 5 pictures · cover yes");
}
