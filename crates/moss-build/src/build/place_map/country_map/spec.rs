//! The `country_map:` frontmatter block.

use serde::{Deserialize, Serialize};
use serde_yaml::Value;

/// More ordered steps than this cannot be told apart by colour on a map.
pub(crate) const MAX_LEVELS: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Level {
    pub name: String,
    /// The advice shown for a country at this level whose row has no extra columns.
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Action {
    pub label: String,
    /// May hold `{country}`, replaced by the URL-encoded country name.
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spec {
    pub by: String,
    /// The ramp and legend, lowest first; under `binned`, one per bin, named by its range.
    pub levels: Vec<Level>,
    /// `binned: [1, 5, 10, 20]`: the lower bounds that cut a column of counts
    /// into half-open bins, the last open at the top.
    #[serde(default)]
    pub binned: Option<Vec<u64>>,
    /// `within: Germany`: draw only the features whose parent this names.
    #[serde(default)]
    pub within: Option<String>,
    /// The site's GeoJSON or TopoJSON files of the borders to draw, site-root relative.
    #[serde(default)]
    pub shapes: Vec<String>,
    pub unrated: Option<String>,
    pub action: Option<Action>,
    /// The search field above the map; on unless the author sets `search: false`.
    pub search: bool,
    /// `as_of: today`: the site script rewrites the stamp to the visitor's date;
    /// the built stamp stays for a reader without script.
    #[serde(default)]
    pub as_of_today: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Spec { by: String::new(), levels: Vec::new(), binned: None, within: None, shapes: Vec::new(), unrated: None, action: None, search: true, as_of_today: false }
    }
}

const SHAPES_IS: &str = "country_map's `shapes` is the path of a GeoJSON or TopoJSON file in the site, or a list of them";

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub(crate) fn parse(value: &Value) -> Result<Spec, String> {
    let map = value.as_mapping().ok_or("country_map must be a block with `by` and `levels`")?;
    let get = |key: &str| map.get(Value::String(key.to_string()));
    let by = get("by").and_then(text_of).filter(|s| !s.is_empty()).ok_or("country_map needs `by`, the name of the column that colours the countries")?;
    let (levels, binned) = match (get("levels"), get("binned")) {
        (Some(_), Some(_)) => return Err("country_map takes `levels` or `binned`, not both".into()),
        (None, Some(bounds)) => {
            let bounds = parse_bins(bounds)?;
            (bin_levels(&bounds), Some(bounds))
        }
        (levels, None) => (parse_levels(levels)?, None),
    };
    if levels.len() > MAX_LEVELS {
        return Err(format!("country_map has {} levels; the most it can colour is {MAX_LEVELS}", levels.len()));
    }
    let action = match get("action") {
        None | Some(Value::Null) => None,
        Some(Value::Mapping(m)) => {
            let field = |k: &str| m.get(Value::String(k.into())).and_then(text_of).filter(|s| !s.is_empty());
            Some(Action {
                label: field("label").ok_or("country_map's `action` needs a `label`")?,
                link: field("link").ok_or("country_map's `action` needs a `link`")?,
            })
        }
        Some(_) => return Err("country_map's `action` is {label, link}".into()),
    };
    let search = match get("search") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(on)) => *on,
        Some(_) => return Err("country_map's `search` is true or false".into()),
    };
    let as_of_today = match get("as_of") {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) if s.trim() == "today" => true,
        Some(_) => return Err("country_map's `as_of` is `today`; leave it out to stamp the page's `date:`".into()),
    };
    let within = match get("within") {
        None | Some(Value::Null) => None,
        Some(v) => Some(text_of(v).filter(|s| !s.is_empty()).ok_or("country_map's `within` is the name or code of a feature in the `shapes:` files")?),
    };
    if get("regions").is_some() {
        return Err("country_map's `regions:` is now `shapes:`, which names every file of borders the map draws".into());
    }
    let shapes = match get("shapes") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Sequence(list)) => list.iter().map(|v| text_of(v).filter(|s| !s.is_empty())).collect::<Option<_>>().ok_or(SHAPES_IS)?,
        Some(v) => vec![text_of(v).filter(|s| !s.is_empty()).ok_or(SHAPES_IS)?],
    };
    Ok(Spec { by, levels, binned, within, shapes, unrated: get("unrated").and_then(text_of).filter(|s| !s.is_empty()), action, search, as_of_today })
}

fn parse_levels(list: Option<&Value>) -> Result<Vec<Level>, String> {
    let list = list.and_then(Value::as_sequence).filter(|l| !l.is_empty()).ok_or("country_map needs `levels`, the column's values lowest first, or `binned`, the bounds that cut a column of counts")?;
    let mut levels = Vec::new();
    for item in list {
        let level = match item {
            Value::Mapping(m) => {
                let name = m.get(Value::String("name".into())).and_then(text_of).filter(|s| !s.is_empty());
                let text = m.get(Value::String("text".into())).and_then(text_of).filter(|s| !s.is_empty());
                name.map(|name| Level { name, text })
            }
            other => text_of(other).filter(|s| !s.is_empty()).map(|name| Level { name, text: None }),
        };
        levels.push(level.ok_or("each of country_map's `levels` is a name or a {name, text} pair")?);
    }
    Ok(levels)
}

fn parse_bins(value: &Value) -> Result<Vec<u64>, String> {
    let refused = || "country_map's `binned` is a list of whole numbers, smallest first, such as [1, 5, 10, 20]".to_string();
    let bounds: Vec<u64> = value.as_sequence().filter(|l| !l.is_empty()).ok_or_else(refused)?.iter().map(Value::as_u64).collect::<Option<_>>().ok_or_else(refused)?;
    if bounds.windows(2).any(|w| w[0] >= w[1]) {
        return Err(refused());
    }
    Ok(bounds)
}

/// "1–4", "5–9", "10–19", "20+" for `[1, 5, 10, 20]`; a bin of one number is that number.
fn bin_levels(bounds: &[u64]) -> Vec<Level> {
    let name = |i: usize| match bounds.get(i + 1) {
        None => format!("{}+", bounds[i]),
        Some(next) if next - 1 == bounds[i] => bounds[i].to_string(),
        Some(next) => format!("{}–{}", bounds[i], next - 1),
    };
    (0..bounds.len()).map(|i| Level { name: name(i), text: None }).collect()
}

impl Spec {
    /// The bin a count falls in: `None` below the first bound.
    pub(crate) fn bin_of(&self, count: u64) -> Option<usize> {
        self.binned.as_ref()?.iter().rposition(|&bound| count >= bound)
    }

    /// The day the built stamp shows: the page's `date:`, or under `as_of: today`
    /// with no `date:`, the build day, so a reader without script still sees one.
    pub(crate) fn stamp_date<'a>(&self, page_date: Option<&'a str>, build_day: &'a str) -> Option<&'a str> {
        page_date.or(self.as_of_today.then_some(build_day))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_yaml(yaml: &str) -> Result<Spec, String> {
        parse(&serde_yaml::from_str(yaml).unwrap())
    }

    #[test]
    fn reads_plain_and_described_levels_unrated_and_action() {
        let spec = parse_yaml(
            "by: Level\nlevels:\n  - Low\n  - {name: High, text: Avoid travel.}\nunrated: Not assessed.\naction: {label: Ask, link: '/ask/?to={country}'}",
        )
        .unwrap();
        assert_eq!(spec.by, "Level");
        assert_eq!(spec.levels[0], Level { name: "Low".into(), text: None });
        assert_eq!(spec.levels[1].text.as_deref(), Some("Avoid travel."));
        assert_eq!(spec.unrated.as_deref(), Some("Not assessed."));
        assert_eq!(spec.action.unwrap().link, "/ask/?to={country}");
    }

    #[test]
    fn search_is_on_unless_turned_off() {
        assert!(parse_yaml("by: x\nlevels: [a]").unwrap().search);
        assert!(parse_yaml("by: x\nlevels: [a]\nsearch: true").unwrap().search);
        assert!(!parse_yaml("by: x\nlevels: [a]\nsearch: false").unwrap().search);
        assert!(parse_yaml("by: x\nlevels: [a]\nsearch: maybe").unwrap_err().contains("`search`"));
    }

    #[test]
    fn as_of_today_is_the_only_value_besides_leaving_it_out() {
        assert!(!parse_yaml("by: x\nlevels: [a]").unwrap().as_of_today);
        assert!(parse_yaml("by: x\nlevels: [a]\nas_of: today").unwrap().as_of_today);
        assert!(parse_yaml("by: x\nlevels: [a]\nas_of: 2026-11-03").unwrap_err().contains("`as_of`"));
    }

    #[test]
    fn the_built_stamp_falls_back_to_the_build_day_only_under_as_of_today() {
        let plain = parse_yaml("by: x\nlevels: [a]").unwrap();
        let today = parse_yaml("by: x\nlevels: [a]\nas_of: today").unwrap();
        assert_eq!(plain.stamp_date(Some("2026-11-03"), "2026-12-01"), Some("2026-11-03"));
        assert_eq!(plain.stamp_date(None, "2026-12-01"), None);
        assert_eq!(today.stamp_date(Some("2026-11-03"), "2026-12-01"), Some("2026-11-03"));
        assert_eq!(today.stamp_date(None, "2026-12-01"), Some("2026-12-01"));
    }

    #[test]
    fn more_than_seven_levels_are_refused() {
        assert!(parse_yaml("by: x\nlevels: [a, b, c, d, e, f, g, h]").unwrap_err().contains("8 levels; the most it can colour is 7"));
        assert!(parse_yaml("by: x\nlevels: [a, b, c, d, e, f, g]").is_ok());
    }

    #[test]
    fn a_block_without_by_or_levels_is_refused_with_the_missing_key() {
        assert!(parse_yaml("levels: [a]").unwrap_err().contains("`by`"));
        assert!(parse_yaml("by: x").unwrap_err().contains("`levels`"));
        assert!(parse_yaml("by: x\nlevels: [a]\nwithin: ''").unwrap_err().contains("`within`"));
        assert!(parse_yaml("by: x\nlevels: [a]\naction: {label: Go}").unwrap_err().contains("`link`"));
    }

    #[test]
    fn shapes_is_one_path_or_a_list_and_regions_is_refused_by_name() {
        assert_eq!(parse_yaml("by: x\nlevels: [a]\nshapes: maps/world.geojson").unwrap().shapes, ["maps/world.geojson"]);
        assert_eq!(parse_yaml("by: x\nlevels: [a]\nshapes: [a.topojson, b.geojson]").unwrap().shapes, ["a.topojson", "b.geojson"]);
        assert!(parse_yaml("by: x\nlevels: [a]").unwrap().shapes.is_empty());
        for bad in ["''", "[a.geojson, '']", "{a: b}"] {
            assert!(parse_yaml(&format!("by: x\nlevels: [a]\nshapes: {bad}")).unwrap_err().contains("`shapes`"), "{bad}");
        }
        assert!(parse_yaml("by: x\nlevels: [a]\nregions: p.geojson").unwrap_err().contains("`regions:` is now `shapes:`"));
    }

    #[test]
    fn binned_cuts_counts_into_half_open_bins_the_last_open_at_the_top() {
        let spec = parse_yaml("by: Count\nbinned: [1, 5, 10, 20]\nwithin: Germany").unwrap();
        let names: Vec<&str> = spec.levels.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["1–4", "5–9", "10–19", "20+"]);
        assert_eq!(spec.within.as_deref(), Some("Germany"));
        let bins: Vec<Option<usize>> = [0, 1, 4, 5, 9, 10, 19, 20, 500].map(|n| spec.bin_of(n)).to_vec();
        assert_eq!(bins, [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(3), Some(3)]);
        let ones: Vec<String> = parse_yaml("by: x\nbinned: [1, 2, 3]").unwrap().levels.into_iter().map(|l| l.name).collect();
        assert_eq!(ones, ["1", "2", "3+"]);
    }

    #[test]
    fn binned_with_levels_or_out_of_order_or_too_many_is_refused() {
        assert!(parse_yaml("by: x\nlevels: [a]\nbinned: [1, 5]").unwrap_err().contains("not both"));
        for bad in ["[5, 1]", "[1, 1]", "[1.5, 3]", "[-1, 3]", "[]", "five"] {
            assert!(parse_yaml(&format!("by: x\nbinned: {bad}")).unwrap_err().contains("`binned`"), "{bad}");
        }
        assert!(parse_yaml("by: x\nbinned: [1, 2, 3, 4, 5, 6, 7, 8]").unwrap_err().contains("8 levels; the most it can colour is 7"));
    }
}
