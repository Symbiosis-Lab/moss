//! The country search index: one JSON file a page fetches the first time its
//! search field gets focus. It is the same for every map drawn from one set
//! of shapes files, so it holds no level and lists every feature; the page
//! keeps the entries it draws.

use crate::build::place_map::shapes::{slug, Shapes};
use serde_json::json;

/// The file's name inside its shapes' asset directory.
pub(crate) const FILE: &str = "country-search.json";

/// `{"c": [[slug, name, [other names and code], []], ...]}`, one entry for
/// each feature with a shape. The empty last list is where cities were, kept
/// so the page script reads one shape of entry.
pub(crate) fn index(shapes: &Shapes) -> String {
    let rows: Vec<_> = shapes
        .features
        .iter()
        .filter(|f| !f.rings.is_empty())
        .map(|f| {
            let others: Vec<&str> = f.names[1..].iter().chain(&f.code).map(String::as_str).collect();
            json!([slug(f.name()), f.name(), others, []])
        })
        .collect();
    json!({ "c": rows }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::place_map::country_map::resolve::tests::joined;
    use serde_json::Value;

    #[test]
    fn every_feature_is_listed_with_its_other_names_and_code() {
        let (_, joined) = joined("p.md", "| C | L |\n|---|---|\n| Bayern | a |\n", "by: L\nlevels: [a]\nshapes: [world.geojson, germany-states.geojson]");
        let rows = serde_json::from_str::<Value>(&index(&joined.shapes)).unwrap()["c"].as_array().unwrap().clone();
        assert_eq!(rows.len(), joined.shapes.features.len());
        let entry = |s: &str| rows.iter().find(|r| r[0] == s).unwrap_or_else(|| panic!("{s} is searchable")).clone();
        let names = |e: &Value| e[2].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect::<Vec<_>>();
        let nigeria = entry("nigeria");
        assert_eq!(nigeria[1], "Nigeria");
        assert!(names(&nigeria).contains(&"Federal Republic of Nigeria".into()) && names(&nigeria).contains(&"NGA".into()));
        let bayern = entry("bayern");
        assert!(names(&bayern).contains(&"Bavaria".into()) && names(&bayern).contains(&"DE-BY".into()));
        assert!(bayern[3].as_array().unwrap().is_empty());
    }
}
