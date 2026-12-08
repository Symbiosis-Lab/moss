//! The one reader for borders a site supplies: GeoJSON or TopoJSON files
//! decoded into features (a code, names, an optional parent, rings in
//! degrees). moss ships no political shape of its own, so every country or
//! province a map draws comes through here, for the country map and for the
//! place map's region frames alike.
//!
//! Which property is a code, a parent or a name is a fixed list, so an
//! unrelated property can never become a match key.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Component, Path};
use std::sync::Arc;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// A feature carrying either key is a province of its `adm0_a3`, whatever
/// value they hold.
const PROVINCE_KEYS: &[&str] = &["iso_3166_2", "adm1_code"];
/// Natural Earth's `featurecla` for land a file marks as disputed.
const DISPUTED: &[&str] = &["Admin-0 claim area", "Admin-0 breakaway and disputed", "Admin-0 indeterminant"];
/// First present wins. A province's `adm0_a3` and `iso_a3` are its country's
/// codes, never its own.
const CODE_KEYS: &[&str] = &["iso_3166_2", "adm1_code", "adm0_a3", "iso_a3", "code", "id"];
const PROVINCE_CODE_KEYS: &[&str] = &["iso_3166_2", "adm1_code", "code", "id"];
/// Disputed land's `adm0_a3` is its claimant's, never its own.
const DISPUTED_CODE_KEYS: &[&str] = &["brk_a3", "code", "id"];
const PARENT_NAME_KEYS: &[&str] = &["admin", "country"];
/// The first present is the feature's display name.
const NAME_KEYS: &[&str] = &["name_long", "name", "name_en", "name_local", "formal_en", "gn_name", "woe_name", "name_alt", "names"];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Feature {
    pub code: Option<String>,
    /// Display name first; never empty (falls back to the code).
    pub names: Vec<String>,
    pub parent_code: Option<String>,
    pub parent_name: Option<String>,
    /// The site's file marks this land as disputed.
    pub disputed: bool,
    pub rings: Vec<Vec<(f64, f64)>>,
}

impl Feature {
    pub(crate) fn name(&self) -> &str {
        &self.names[0]
    }

    pub(crate) fn is_top_level(&self) -> bool {
        self.parent_code.is_none() && self.parent_name.is_none()
    }

    /// Whether `cell` names this feature's parent, by code or name.
    pub(crate) fn has_parent(&self, cell: &str) -> bool {
        let key = fold(cell);
        [&self.parent_code, &self.parent_name].into_iter().flatten().any(|p| fold(p) == key)
    }

    fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.code.iter().chain(&self.names).map(|k| fold(k))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Shapes {
    pub features: Vec<Feature>,
    /// The first 16 hex digits of the files' SHA-256, naming their asset directory.
    pub digest: String,
    /// The files' credits, from a `NOTICE` beside each; the caller that reads files fills it.
    pub notice: String,
}

/// What a name finds among some features.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    One(usize),
    Many(Vec<usize>),
    None,
}

impl Shapes {
    /// Among the features `within` admits: a code first, then a name, the
    /// first of the two that finds any.
    pub(crate) fn find(&self, cell: &str, within: impl Fn(&Feature) -> bool) -> Found {
        let key = fold(cell);
        let candidates: Vec<usize> = (0..self.features.len()).filter(|&i| within(&self.features[i])).collect();
        let by_code: Vec<usize> = candidates.iter().copied().filter(|&i| self.features[i].code.as_deref().is_some_and(|c| fold(c) == key || fold(c).rsplit(' ').next() == Some(key.as_str()))).collect();
        let hits = if by_code.is_empty() { candidates.into_iter().filter(|&i| self.features[i].keys().any(|k| k == key)).collect() } else { by_code };
        match hits.as_slice() {
            [] => Found::None,
            [one] => Found::One(*one),
            _ => Found::Many(hits),
        }
    }

    /// The parents the file names, by code or name, as a writer may type them.
    pub(crate) fn names_parent(&self, cell: &str) -> bool {
        self.features.iter().any(|f| f.has_parent(cell))
    }
}

/// The files, site-root relative, read in order into one set of features,
/// with what was wrong with them.
pub(crate) fn load(site: &Path, files: &[String]) -> (Arc<Shapes>, Vec<String>) {
    let mut problems = Vec::new();
    let mut loaded = Vec::new();
    let mut notices: Vec<String> = Vec::new();
    for file in files {
        let relative = Path::new(file.trim_start_matches('/'));
        if !relative.components().all(|c| matches!(c, Component::Normal(_))) {
            problems.push(format!("{file} is not a path inside the site"));
            continue;
        }
        match std::fs::read(site.join(relative)) {
            Ok(bytes) => {
                loaded.push((file.as_str(), bytes));
                let notice = relative.parent().and_then(|dir| std::fs::read_to_string(site.join(dir).join("NOTICE")).ok());
                if let Some(notice) = notice.filter(|n| !notices.contains(n)) {
                    notices.push(notice);
                }
            }
            Err(e) => problems.push(format!("{file} could not be read: {e}")),
        }
    }
    let files: Vec<(&str, &[u8])> = loaded.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
    let (mut shapes, more) = read(&files);
    shapes.notice = notices.join("\n");
    problems.extend(more);
    (Arc::new(shapes), problems)
}

/// Read every file in order into one list. Each problem names its file.
pub(crate) fn read(files: &[(&str, &[u8])]) -> (Shapes, Vec<String>) {
    let mut shapes = Shapes::default();
    let mut problems = Vec::new();
    let mut hasher = Sha256::new();
    let mut owner: HashMap<String, (usize, String)> = HashMap::new();
    for (label, bytes) in files {
        hasher.update(bytes);
        let value: Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("{label} is not GeoJSON or TopoJSON: {e}"));
                continue;
            }
        };
        let raw = match decode(&value) {
            Ok(raw) => raw,
            Err(e) => {
                problems.push(format!("{label}: {e}"));
                continue;
            }
        };
        for (index, (props, rings)) in raw.into_iter().enumerate() {
            let Some(feature) = feature(&props, rings) else {
                problems.push(format!("{label}: feature {} has no code and no name", index + 1));
                continue;
            };
            if let Some(code) = &feature.code {
                if let Some((_, first)) = owner.get(code) {
                    problems.push(format!("{label}: '{code}' is the code of two features, {first} and {}", feature.name()));
                    continue;
                }
                owner.insert(code.clone(), (shapes.features.len(), feature.name().to_string()));
            }
            shapes.features.push(feature);
        }
    }
    shapes.digest = hasher.finalize()[..8].iter().map(|b| format!("{b:02x}")).collect();
    (shapes, problems)
}

fn text(props: &Map<String, Value>, key: &str) -> Option<String> {
    let value = match props.get(key)? {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!value.is_empty() && value != "-99").then_some(value)
}

fn feature(props: &Map<String, Value>, rings: Vec<Vec<(f64, f64)>>) -> Option<Feature> {
    let province = PROVINCE_KEYS.iter().any(|k| props.contains_key(*k));
    let disputed = text(props, "featurecla").is_some_and(|c| DISPUTED.contains(&c.as_str()));
    let code_keys = match (province, disputed) {
        (true, _) => PROVINCE_CODE_KEYS,
        (_, true) => DISPUTED_CODE_KEYS,
        _ => CODE_KEYS,
    };
    let code = code_keys.iter().find_map(|k| text(props, k));
    let parent_code = if province { text(props, "adm0_a3") } else { text(props, "parent") };
    let parent_name = PARENT_NAME_KEYS.iter().find_map(|k| text(props, k)).filter(|_| province || props.contains_key("parent") || props.contains_key("country"));
    let mut names: Vec<String> = Vec::new();
    for key in NAME_KEYS {
        let found: Vec<String> = match props.get(*key) {
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            Some(Value::String(s)) if *key == "name_alt" => s.split('|').map(str::to_string).collect(),
            _ => text(props, key).into_iter().collect(),
        };
        for name in found.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if names.is_empty() {
        names.push(code.clone()?);
    }
    Some(Feature { code, names, parent_code, parent_name, disputed, rings })
}

type Raw = Vec<(Map<String, Value>, Vec<Vec<(f64, f64)>>)>;

fn decode(value: &Value) -> Result<Raw, String> {
    match value.get("type").and_then(Value::as_str) {
        Some("FeatureCollection") => Ok(value.get("features").and_then(Value::as_array).into_iter().flatten().map(|f| geo_feature(f, f.get("geometry"), &geojson_rings)).collect()),
        Some("Feature") => Ok(vec![geo_feature(value, value.get("geometry"), &geojson_rings)]),
        Some("Topology") => topology(value),
        _ => Err("neither a GeoJSON FeatureCollection nor a TopoJSON Topology".into()),
    }
}

/// A feature's properties, their keys in lower case (a key already so wins),
/// and its rings; `geometry` is the GeoJSON feature's
/// `geometry`, or a TopoJSON geometry itself.
fn geo_feature(f: &Value, geometry: Option<&Value>, rings: &dyn Fn(&Value) -> Vec<Vec<(f64, f64)>>) -> (Map<String, Value>, Vec<Vec<(f64, f64)>>) {
    let mut props: Map<String, Value> = Map::new();
    for (key, value) in f.get("properties").and_then(Value::as_object).into_iter().flatten() {
        let lower = key.to_lowercase();
        if *key == lower || !props.contains_key(&lower) {
            props.insert(lower, value.clone());
        }
    }
    if let Some(id) = f.get("id").filter(|_| !props.contains_key("id")) {
        props.insert("id".into(), id.clone());
    }
    let mut rings = geometry.map(rings).unwrap_or_default();
    for ring in &mut rings {
        // Both formats end a ring where it began; a drawn path closes itself.
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
    }
    rings.retain(|r| r.len() >= 3);
    (props, rings)
}

fn position(p: &Value) -> Option<(f64, f64)> {
    Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))
}

fn geojson_rings(g: &Value) -> Vec<Vec<(f64, f64)>> {
    let coords = g.get("coordinates");
    let ring = |r: &Value| r.as_array().map(|ps| ps.iter().filter_map(position).collect::<Vec<_>>()).unwrap_or_default();
    let polygon = |p: &Value| p.as_array().map(|rs| rs.iter().map(ring).collect::<Vec<_>>()).unwrap_or_default();
    match g.get("type").and_then(Value::as_str) {
        Some("Polygon") => coords.map(polygon).unwrap_or_default(),
        Some("MultiPolygon") => coords.and_then(Value::as_array).into_iter().flatten().flat_map(polygon).collect(),
        Some("GeometryCollection") => g.get("geometries").and_then(Value::as_array).into_iter().flatten().flat_map(geojson_rings).collect(),
        _ => Vec::new(),
    }
}

/// Every object of the topology, its arcs decoded (and de-quantized when it
/// has a transform) into the same rings a GeoJSON file gives.
fn topology(value: &Value) -> Result<Raw, String> {
    let transform = value.get("transform").map(|t| {
        let pair = |k: &str| t.get(k).and_then(position).unwrap_or((1.0, 0.0));
        (pair("scale"), pair("translate"))
    });
    let arcs: Vec<Vec<(f64, f64)>> = value
        .get("arcs")
        .and_then(Value::as_array)
        .ok_or("a TopoJSON Topology needs `arcs`")?
        .iter()
        .map(|arc| {
            let (mut x, mut y) = (0.0, 0.0);
            arc.as_array().into_iter().flatten().filter_map(position).map(|(a, b)| match transform {
                Some(((sx, sy), (tx, ty))) => {
                    x += a;
                    y += b;
                    (x * sx + tx, y * sy + ty)
                }
                None => (a, b),
            }).collect()
        })
        .collect();
    let arc = |i: i64| -> Vec<(f64, f64)> {
        let (index, reversed) = if i < 0 { (!i, true) } else { (i, false) };
        let mut points = arcs.get(index as usize).cloned().unwrap_or_default();
        if reversed {
            points.reverse();
        }
        points
    };
    let ring = |r: &Value| -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for i in r.as_array().into_iter().flatten().filter_map(Value::as_i64) {
            let points = arc(i);
            let skip = usize::from(!out.is_empty());
            out.extend(points.into_iter().skip(skip));
        }
        out
    };
    let polygon = |p: &Value| p.as_array().map(|rs| rs.iter().map(ring).collect::<Vec<_>>()).unwrap_or_default();
    let mut raw = Vec::new();
    for object in value.get("objects").and_then(Value::as_object).ok_or("a TopoJSON Topology needs `objects`")?.values() {
        let geometries: Vec<&Value> = match object.get("type").and_then(Value::as_str) {
            Some("GeometryCollection") => object.get("geometries").and_then(Value::as_array).into_iter().flatten().collect(),
            _ => vec![object],
        };
        raw.extend(geometries.into_iter().map(|g| geo_feature(g, Some(g), &|g| rings_of(g, &polygon))));
    }
    Ok(raw)
}

/// A TopoJSON geometry's rings, through `polygon`, which resolves its arcs.
fn rings_of(g: &Value, polygon: &dyn Fn(&Value) -> Vec<Vec<(f64, f64)>>) -> Vec<Vec<(f64, f64)>> {
    let arcs = g.get("arcs");
    match g.get("type").and_then(Value::as_str) {
        Some("Polygon") => arcs.map(polygon).unwrap_or_default(),
        Some("MultiPolygon") => arcs.and_then(Value::as_array).into_iter().flatten().flat_map(polygon).collect(),
        Some("GeometryCollection") => g.get("geometries").and_then(Value::as_array).into_iter().flatten().flat_map(|g| rings_of(g, polygon)).collect(),
        _ => Vec::new(),
    }
}

/// A name or code compared without case, accents or punctuation.
pub(crate) fn fold(text: &str) -> String {
    let plain: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase();
    plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A level or column header compared the way a place name is.
pub(crate) fn same(a: &str, b: &str) -> bool {
    fold(a) == fold(b)
}

/// The URL-fragment form of a name.
pub(crate) fn slug(name: &str) -> String {
    fold(name).replace(' ', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(json: &str) -> (Shapes, Vec<String>) {
        read(&[("maps/shapes.geojson", json.as_bytes())])
    }

    fn square(props: &str) -> String {
        format!(r#"{{"type":"Feature","properties":{props},"geometry":{{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1],[0,0]]]}}}}"#)
    }

    fn collection(features: &[String]) -> String {
        format!(r#"{{"type":"FeatureCollection","features":[{}]}}"#, features.join(","))
    }

    #[test]
    fn a_country_file_and_a_province_file_read_as_one_list() {
        let world = collection(&[square(r#"{"adm0_a3":"DEU","iso_a3":"DEU","admin":"Germany","name":"Germany","name_long":"Germany","formal_en":"Federal Republic of Germany"}"#)]);
        let states = collection(&[square(r#"{"iso_3166_2":"DE-BY","adm1_code":"DEU-1591","adm0_a3":"DEU","admin":"Germany","name":"Bayern","name_en":"Bavaria","name_alt":"Bavière|Baviera"}"#)]);
        let (shapes, problems) = read(&[("world.geojson", world.as_bytes()), ("states.geojson", states.as_bytes())]);
        assert!(problems.is_empty(), "{problems:?}");
        let [country, state] = shapes.features.as_slice() else { panic!("{:?}", shapes.features) };
        assert!(country.is_top_level(), "an admin-0 feature's own `admin` is not a parent");
        assert_eq!((country.code.as_deref(), country.name()), (Some("DEU"), "Germany"));
        assert_eq!((state.code.as_deref(), state.parent_code.as_deref(), state.parent_name.as_deref()), (Some("DE-BY"), Some("DEU"), Some("Germany")));
        assert_eq!(state.names, ["Bayern", "Bavaria", "Bavière", "Baviera"]);
        assert_eq!(shapes.digest.len(), 16);
    }

    #[test]
    fn minus_99_and_blank_codes_are_absent_and_a_province_without_one_stays_a_province() {
        let (shapes, problems) = one(&collection(&[
            square(r#"{"iso_a3":"-99","adm0_a3":"FRA","name":"France"}"#),
            square(r#"{"iso_3166_2":"-99","adm1_code":"","adm0_a3":"FRA","name":"Île-de-France"}"#),
        ]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(shapes.features[0].code.as_deref(), Some("FRA"));
        let province = &shapes.features[1];
        assert_eq!((province.code.as_deref(), province.parent_code.as_deref()), (None, Some("FRA")), "a province never becomes a second France");
    }

    #[test]
    fn a_province_carrying_its_countrys_iso_a3_takes_no_code_from_it() {
        let (shapes, problems) = one(&collection(&[square(r#"{"iso_a3":"FRA","name":"France"}"#), square(r#"{"adm1_code":"","iso_a3":"FRA","name":"Corse"}"#)]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(shapes.features[1].code, None);
    }

    fn natural_earth() -> (Arc<Shapes>, Vec<String>) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shapes");
        load(&dir, &["ne-countries.geojson".into(), "ne-disputed.geojson".into()])
    }

    #[test]
    fn natural_earths_capital_keys_and_its_disputed_layer_read_whole() {
        let (shapes, problems) = natural_earth();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(shapes.features.len(), 3 + 28);
        let marked: Vec<&Feature> = shapes.features.iter().filter(|f| f.disputed).collect();
        assert_eq!(marked.len(), 28);
        assert!(marked.iter().all(|f| f.is_top_level() && f.code.as_deref().is_some_and(|c| c.starts_with(['B', 'C']))), "a marked feature's code is its own, never its claimant's: {marked:?}");
        let any = |_: &Feature| true;
        assert!(matches!(shapes.find("IND", any), Found::One(i) if !shapes.features[i].disputed && shapes.features[i].name() == "India"));
        assert!(matches!(shapes.find("B45", any), Found::One(i) if shapes.features[i].disputed));
        assert!(matches!(shapes.find("Pakistan", any), Found::Many(hits) if hits.len() == 2), "the claimant and the land it claims share a name");
    }

    #[test]
    fn a_marked_feature_takes_no_code_from_its_claimant() {
        let (shapes, problems) = one(&collection(&[square(r#"{"adm0_a3":"IND","name":"India"}"#), square(r#"{"featurecla":"Admin-0 claim area","adm0_a3":"IND","iso_a3":"IND","name":"Claimed"}"#)]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((shapes.features[1].code.as_deref(), shapes.features[1].disputed), (None, true));
        assert!(!shapes.features[0].disputed);
    }

    #[test]
    fn of_two_keys_differing_in_case_the_lower_case_one_wins() {
        for props in [r#"{"NAME":"Loud","name":"Quiet","CODE":"A"}"#, r#"{"name":"Quiet","NAME":"Loud","CODE":"A"}"#] {
            let (shapes, _) = one(&collection(&[square(props)]));
            assert_eq!((shapes.features[0].names.as_slice(), shapes.features[0].code.as_deref()), (["Quiet".to_string()].as_slice(), Some("A")));
        }
    }

    #[test]
    fn a_feature_with_neither_code_nor_name_and_a_shared_code_are_problems() {
        let (shapes, problems) = one(&collection(&[square(r#"{"note":"x"}"#), square(r#"{"code":"A","name":"One"}"#), square(r#"{"code":"A","name":"Two"}"#)]));
        assert_eq!(problems, ["maps/shapes.geojson: feature 1 has no code and no name", "maps/shapes.geojson: 'A' is the code of two features, One and Two"]);
        assert_eq!(shapes.features.len(), 1);
    }

    #[test]
    fn a_file_that_is_neither_kind_is_a_problem() {
        assert_eq!(one("[1, 2]").1, ["maps/shapes.geojson: neither a GeoJSON FeatureCollection nor a TopoJSON Topology"]);
        assert!(one("{").1[0].starts_with("maps/shapes.geojson is not GeoJSON or TopoJSON"));
    }

    #[test]
    fn a_site_file_names_its_own_parent_by_name() {
        let (shapes, _) = one(&collection(&[square(r#"{"code":"BY","name":"Bayern","country":"Deutschland"}"#)]));
        let state = &shapes.features[0];
        assert!(!state.is_top_level() && state.has_parent("deutschland"));
    }

    #[test]
    fn topojson_quantized_arcs_decode_to_the_same_ring_as_geojson() {
        // Two arcs: the square's bottom-right half, then its top-left half reversed.
        let topo = r#"{"type":"Topology","transform":{"scale":[0.5,0.5],"translate":[10,20]},
            "objects":{"states":{"type":"GeometryCollection","geometries":[{"type":"Polygon","arcs":[[0,-2]],"properties":{"code":"X","name":"Ex"}}]}},
            "arcs":[[[0,0],[2,0],[0,2]],[[0,0],[0,2],[2,0]]]}"#;
        let (shapes, problems) = one(topo);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(shapes.features[0].rings, [vec![(10.0, 20.0), (11.0, 20.0), (11.0, 21.0), (10.0, 21.0)]], "without the closing point");
    }

    #[test]
    fn find_prefers_a_code_then_a_name_and_reports_more_than_one() {
        let (shapes, _) = one(&collection(&[
            square(r#"{"iso_3166_2":"IN-PB","adm0_a3":"IND","name":"Punjab"}"#),
            square(r#"{"iso_3166_2":"PK-PB","adm0_a3":"PAK","name":"Punjab"}"#),
        ]));
        let any = |_: &Feature| true;
        assert_eq!(shapes.find("Punjab", any), Found::Many(vec![0, 1]));
        assert_eq!(shapes.find("PK-PB", any), Found::One(1));
        assert_eq!(shapes.find("punjab", |f| f.has_parent("IND")), Found::One(0));
        assert_eq!(shapes.find("Sindh", any), Found::None);
        assert!(shapes.names_parent("pak") && !shapes.names_parent("Germany"));
    }

    #[test]
    fn the_test_tree_s_files_read_whole() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shapes");
        let world = std::fs::read(dir.join("world.geojson")).unwrap();
        let states = std::fs::read(dir.join("germany-states.geojson")).unwrap();
        let (shapes, problems) = read(&[("world.geojson", &world), ("germany-states.geojson", &states)]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(shapes.features.iter().filter(|f| f.is_top_level()).count(), 237);
        assert_eq!(shapes.features.iter().filter(|f| f.has_parent("Germany") || f.has_parent("DEU")).count(), 16);
        for file in [&world, &states] {
            let mut outlines = HashMap::new();
            for (props, rings) in decode(&serde_json::from_slice(file).unwrap()).unwrap() {
                let name = props["name"].to_string();
                assert_eq!(outlines.insert(format!("{rings:?}"), name.clone()), None, "{name} has another's outline");
            }
        }
        let closed = |ring: &Value| ring.as_array().is_some_and(|r| r.len() >= 4 && r.first() == r.last());
        for file in [&world, &states] {
            let value: Value = serde_json::from_slice(file).unwrap();
            for f in value["features"].as_array().unwrap() {
                let polygons = f["geometry"]["coordinates"].as_array().unwrap();
                assert!(polygons.iter().flat_map(|p| p.as_array().unwrap()).all(closed), "{}", f["properties"]["name"]);
            }
        }
        assert_eq!(shapes.find("Bavaria", |f| f.has_parent("DEU")), Found::One(237 + shapes.features[237..].iter().position(|f| f.code.as_deref() == Some("DE-BY")).unwrap()));
    }
}
