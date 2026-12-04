//! A country-map page: its table, kept from the parse, then joined against
//! the site's `shapes:` files once every page is read, giving the rows to
//! draw and the problems an author must see.

use super::spec::{self, Spec};
use crate::build::place_map::shapes::{self, same, slug, Feature, Found, Shapes};
use moss_core::ast::{self, plain_text::inlines_to_plain_text, Block};
use moss_core::resolve::embed_renderer::folder_list::{classify_folder_segments, emit_marker, marker_encode};
use serde::{Deserialize, Serialize};
use serde_yaml::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Row {
    /// Index into the model's shapes.
    pub feature: usize,
    /// The place as the author wrote it.
    pub label: String,
    /// Index into the spec's levels; `None` for a blank cell.
    pub level: Option<usize>,
    /// The other columns that have a value, as (header, value).
    pub columns: Vec<(String, String)>,
}

type Cells = Vec<String>;

/// A country-map page as parsed. [`join`] reads its `shapes:` files on every
/// build, so a changed shapes file never needs the page parsed again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Model {
    pub page: String,
    pub spec: Spec,
    /// The page's first table as plain-text cells: the header, then each row.
    pub table: Option<(Cells, Vec<Cells>)>,
    /// What the parse found wrong; such a page has no table to join.
    pub setup: Vec<String>,
    /// `None` until the build has joined the page.
    #[serde(skip)]
    pub joined: Option<Joined>,
}

/// A page's table joined against its shapes. With no rows nothing is drawn;
/// `problems` says why.
#[derive(Debug, Clone, Default)]
pub(crate) struct Joined {
    pub shapes: Arc<Shapes>,
    /// The features the map draws: the top-level ones, or those `within` is the parent of.
    pub drawn: Vec<usize>,
    pub rows: Vec<Row>,
    /// Build problems, each naming the page, row and value.
    pub problems: Vec<String>,
}

impl Model {
    /// Whether the map draws the features under one parent rather than the world.
    pub(crate) fn is_within(&self) -> bool {
        self.spec.within.is_some()
    }
}

impl Joined {
    /// The feature's URL fragment, from its display name.
    pub(crate) fn slug_of(&self, feature: usize) -> String {
        slug(self.shapes.features[feature].name())
    }
}

/// A page's settings and body: the model (`None` for a page that is not a
/// country map) and the body with the map's embed above its own table.
pub(crate) fn prepare(page: &str, body: String, settings: Option<&Value>) -> (Option<Model>, String) {
    let Some(settings) = settings else { return (None, body) };
    let model = from_page(page, &body, settings);
    let at = marker_encode(page);
    let marker = emit_marker(&at, &at, &classify_folder_segments("style:map"));
    (Some(model), format!("{marker}\n\n{body}"))
}

fn from_page(page: &str, markdown: &str, settings: &Value) -> Model {
    let mut model = Model { page: page.to_string(), ..Model::default() };
    match spec::parse(settings) {
        Ok(spec) => model.spec = spec,
        Err(problem) => model.setup.push(format!("[{page}] {problem}")),
    }
    if model.setup.is_empty() {
        model.table = first_table(markdown);
        if model.table.is_none() {
            model.setup.push(format!("[{page}] country_map: the page has no table of places"));
        }
    }
    model
}

/// The first table of the body, as plain-text cells.
fn first_table(markdown: &str) -> Option<(Cells, Vec<Cells>)> {
    let text = |cell: &Vec<ast::Inline>| inlines_to_plain_text(cell).trim().to_string();
    ast::parse(markdown).blocks.iter().find_map(|block| match block {
        Block::Table { header, rows, .. } => Some((header.iter().map(text).collect(), rows.iter().map(|r| r.iter().map(text).collect()).collect())),
        _ => None,
    })
}

/// Join every country map's rows against its `shapes:` files, read from
/// `site` once per list, and report each map's problems as build problems
/// (a failure under `--strict`).
pub(crate) fn join(documents: &mut [crate::build::types::ParsedDocument], site: &Path) {
    let mut read: HashMap<Vec<String>, (Arc<Shapes>, Vec<String>)> = HashMap::new();
    for model in documents.iter_mut().filter_map(|d| d.country_map.as_mut()) {
        let (shapes, file_problems) = read.entry(model.spec.shapes.clone()).or_insert_with_key(|files| shapes::load(site, files));
        let joined = model.join(Arc::clone(shapes), file_problems);
        for problem in &joined.problems {
            crate::build::cli_output::log_warn_problem!("{problem}");
        }
        model.joined = Some(joined);
    }
}

impl Model {
    fn join(&self, shapes: Arc<Shapes>, file_problems: &[String]) -> Joined {
        let page = &self.page;
        let mut joined = Joined { shapes, problems: self.setup.clone(), ..Joined::default() };
        joined.problems.extend(file_problems.iter().map(|p| format!("[{page}] country_map: shapes: {p}")));
        if let Some((header, table_rows)) = &self.table {
            self.join_rows(&mut joined, header, table_rows);
        }
        joined
    }

    fn join_rows(&self, out: &mut Joined, header: &[String], table_rows: &[Cells]) {
        let (page, spec) = (&self.page, &self.spec);
        let Joined { shapes, drawn, rows, problems } = out;
        let place_of = |cells: &Cells| cells.first().map(String::as_str).unwrap_or("").to_string();
        if spec.shapes.is_empty() {
            problems.push(format!("[{page}] the map is not drawn: `country_map:` names no `shapes:`, the file of the borders it colours. Run `moss migrate --apply` to add the borders moss used to draw, or name your own GeoJSON or TopoJSON file"));
            return;
        }
        // `within` names a parent by code or name, or a top-level feature that is one.
        let parents: Option<Vec<String>> = spec.within.as_ref().map(|within| {
            let mut keys = vec![within.clone()];
            if let Found::One(i) = shapes.find(within, Feature::is_top_level) {
                let top = &shapes.features[i];
                keys.extend(top.code.iter().chain(&top.names).cloned());
            }
            keys
        });
        let admits = |f: &Feature| match &parents {
            None => f.is_top_level(),
            Some(keys) => keys.iter().any(|k| f.has_parent(k)),
        };
        *drawn = (0..shapes.features.len()).filter(|&i| admits(&shapes.features[i])).collect();
        if let (Some(within), true) = (&spec.within, drawn.is_empty()) {
            problems.push(format!("[{page}] country_map: `within: {within}` is the parent of no feature in the `shapes:` files"));
            return;
        }
        let by_col = header.iter().position(|h| same(h, &spec.by));
        if by_col.is_none() {
            problems.push(format!("[{page}] country_map: no column named '{}' (the columns are {})", spec.by, header.join(", ")));
        }
        let mut seen = HashSet::new();
        for (i, cells) in table_rows.iter().enumerate() {
            let number = i + 1;
            let cell = place_of(cells);
            let feature = match shapes.find(&cell, admits) {
                Found::One(f) => f,
                Found::Many(found) => {
                    let names: Vec<String> = found.iter().map(|&f| shapes.features[f].code.clone().unwrap_or_else(|| shapes.features[f].name().to_string())).collect();
                    problems.push(format!("[{page}] row {number}: '{cell}' names more than one place in the `shapes:` files ({}); use its code", names.join(", ")));
                    continue;
                }
                Found::None => {
                    problems.push(match &spec.within {
                        None => format!("[{page}] row {number}: '{cell}' is not a country in the `shapes:` files; use a name or code the file gives it"),
                        Some(within) => format!("[{page}] row {number}: '{cell}' is not a place within {within} in the `shapes:` files; use a name or code the file gives it"),
                    });
                    continue;
                }
            };
            if !seen.insert(feature) {
                problems.push(format!("[{page}] row {number}: '{cell}' is listed twice; the first row is used"));
                continue;
            }
            let value = by_col.and_then(|c| cells.get(c)).map(String::as_str).unwrap_or("");
            let level = if value.is_empty() {
                None
            } else if spec.binned.is_some() {
                let count = value.parse::<u64>().ok();
                if count.is_none() {
                    problems.push(format!("[{page}] row {number}: '{value}' for {cell} is not a whole number, which `binned` counts"));
                }
                count.and_then(|n| spec.bin_of(n))
            } else {
                let found = spec.levels.iter().position(|l| same(&l.name, value));
                if found.is_none() {
                    let names: Vec<&str> = spec.levels.iter().map(|l| l.name.as_str()).collect();
                    problems.push(format!("[{page}] row {number}: '{value}' for {cell} is not one of the levels ({})", names.join(", ")));
                }
                found
            };
            let columns = header
                .iter()
                .enumerate()
                .filter(|(c, _)| *c != 0 && Some(*c) != by_col)
                .filter_map(|(c, h)| cells.get(c).filter(|v| !v.is_empty()).map(|v| (h.clone(), v.clone())))
                .collect();
            rows.push(Row { feature, label: cell, level, columns });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The site holding the test shapes: `world.geojson` and `germany-states.geojson`.
    pub(crate) fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shapes")
    }

    /// A page's model, joined as the build joins it, against the fixture site.
    pub(crate) fn joined(page: &str, markdown: &str, settings: &str) -> (Model, Joined) {
        let model = from_page(page, markdown, &serde_yaml::from_str(settings).unwrap());
        let (shapes, problems) = shapes::load(&fixtures(), &model.spec.shapes);
        let joined = model.join(shapes, &problems);
        (model, joined)
    }

    /// A page file of `site`, joined as the build joins it, against the files it names there.
    pub(crate) fn joined_in(site: &Path, page: &str) -> Joined {
        let (fields, body) = moss_core::frontmatter::read_page(&std::fs::read_to_string(site.join(page)).unwrap());
        let model = from_page(page, &body, &fields.country_map.unwrap());
        let (shapes, problems) = shapes::load(site, &model.spec.shapes);
        model.join(shapes, &problems)
    }

    fn model(rows: &str) -> Joined {
        joined("risk.md", &format!("| Country | Level | Note |\n|---|---|---|\n{rows}"), "by: Level\nlevels: [Low, High]\nshapes: world.geojson").1
    }

    fn code(m: &Joined, r: &Row) -> String {
        m.shapes.features[r.feature].code.clone().unwrap_or_default()
    }

    #[test]
    fn matched_rows_carry_their_level_and_extra_columns() {
        let m = model("| Mexico | **High** | Take `care`. |\n| JPN | low | |\n| Côte d’Ivoire | | |\n");
        assert!(m.problems.is_empty(), "{:?}", m.problems);
        assert_eq!(m.rows.iter().map(|r| code(&m, r)).collect::<Vec<_>>(), ["MEX", "JPN", "CIV"]);
        assert_eq!(m.rows[0].level, Some(1));
        assert_eq!(m.rows[0].columns, [("Note".to_string(), "Take care.".to_string())]);
        assert_eq!(m.rows[1].level, Some(0));
        assert_eq!(m.rows[2].level, None, "a blank cell is listed, not coloured");
        assert_eq!(m.slug_of(m.rows[2].feature), "cote-d-ivoire");
        assert!(m.drawn.iter().all(|&i| m.shapes.features[i].is_top_level()) && m.drawn.len() == m.shapes.features.len());
    }

    #[test]
    fn each_problem_names_page_row_and_value() {
        let m = model("| Mexco | High | |\n| Japan | Severe | |\n| Chile | Low | |\n| chile | High | |\n");
        let all = m.problems.join("\n");
        for part in [
            "[risk.md] row 1: 'Mexco' is not a country in the `shapes:` files",
            "row 2: 'Severe' for Japan is not one of the levels (Low, High)",
            "row 4: 'chile' is listed twice",
        ] {
            assert!(all.contains(part), "{part} missing from:\n{all}");
        }
        assert_eq!(m.problems.len(), 3);
    }

    #[test]
    fn a_page_without_shapes_draws_nothing_and_says_so_once() {
        let (_, m) = joined("risk.md", "| Country | Level |\n|---|---|\n| Chile | Low |\n|  | Low |\n| Peru | |\n", "by: Level\nlevels: [Low]");
        assert!(m.rows.is_empty() && m.drawn.is_empty());
        assert_eq!(m.problems.len(), 1, "{:?}", m.problems);
        assert!(m.problems[0].starts_with("[risk.md] the map is not drawn: `country_map:` names no `shapes:`") && m.problems[0].contains("moss migrate --apply"), "{:?}", m.problems);
    }

    #[test]
    fn a_shapes_file_that_is_missing_outside_the_site_or_not_shapes_is_a_problem() {
        let (_, m) = joined("p.md", "| C | L |\n|---|---|\n| Chile | a |\n", "by: L\nlevels: [a]\nshapes: [nope.geojson, ../shapes/world.geojson, README.md]");
        let all = m.problems.join("\n");
        assert!(all.contains("[p.md] country_map: shapes: nope.geojson could not be read"), "{all}");
        assert!(all.contains("../shapes/world.geojson is not a path inside the site"), "{all}");
        assert!(all.contains("README.md is not GeoJSON or TopoJSON"), "{all}");
        assert!(all.contains("row 1: 'Chile' is not a country"), "{all}");
    }

    #[test]
    fn a_bad_block_or_no_table_leaves_a_model_with_no_rows_and_the_problem() {
        let (_, m) = joined("p.md", "| a |\n|---|\n| b |", "by: Level");
        assert!(m.rows.is_empty() && m.problems.len() == 1 && m.problems[0].contains("[p.md]"));
        let (_, m) = joined("p.md", "no table", "by: Level\nlevels: [Low]\nshapes: world.geojson");
        assert!(m.rows.is_empty() && m.problems.len() == 1 && m.problems[0].contains("no table"));
    }

    #[test]
    fn a_page_that_is_not_a_country_map_is_left_alone() {
        let (model, body) = prepare("p.md", "body".into(), None);
        assert!(model.is_none());
        assert_eq!(body, "body");
    }

    #[test]
    fn a_country_map_gets_its_embed_above_its_own_table() {
        let settings: Value = serde_yaml::from_str("by: Level\nlevels: [Low]").unwrap();
        let (model, body) = prepare("p.md", "| Country | Level |\n|---|---|\n| Chile | Low |".into(), Some(&settings));
        assert_eq!(model.unwrap().table.unwrap().1.len(), 1);
        assert!(body.starts_with("MOSS_MARKER") || body.contains("style=map"), "{body}");
        assert!(body.trim_end().ends_with("| Chile | Low |"));
    }

    pub(crate) fn laender(settings: &str, rows: &str) -> (Model, Joined) {
        joined("laender.md", &format!("| Land | Count |\n|---|---|\n{rows}"), settings)
    }

    #[test]
    fn within_a_parent_rows_name_its_features_by_code_short_code_or_any_name() {
        let (_, m) = laender("by: Count\nbinned: [1, 5, 10, 20]\nwithin: Germany\nshapes: germany-states.geojson", "| DE-BY | 12 |\n| Hesse | 3 |\n| baden wurttemberg | 25 |\n| hb | 0 |\n| Mexico | 4 |\n| Saarland | 2.5 |\n| Thüringen | |\n");
        let got: Vec<(String, Option<usize>)> = m.rows.iter().map(|r| (code(&m, r), r.level)).collect();
        let want = [("DE-BY", Some(2)), ("DE-HE", Some(0)), ("DE-BW", Some(3)), ("DE-HB", None), ("DE-SL", None), ("DE-TH", None)];
        assert_eq!(got, want.map(|(c, l)| (c.to_string(), l)));
        assert_eq!(m.drawn.len(), 16, "a file of one country's states works with no feature for the country");
        let all = m.problems.join("\n");
        assert!(all.contains("row 5: 'Mexico' is not a place within Germany in the `shapes:` files"), "{all}");
        assert!(all.contains("row 6: '2.5' for Saarland is not a whole number"), "{all}");
        assert_eq!(m.problems.len(), 2, "{all}");
    }

    #[test]
    fn within_matches_the_parent_by_its_code_or_by_a_top_level_feature_of_another_file() {
        let (_, by_code) = laender("by: Count\nbinned: [1]\nwithin: deu\nshapes: germany-states.geojson", "| Bayern | 3 |\n");
        assert_eq!((by_code.drawn.len(), by_code.rows.len()), (16, 1), "{:?}", by_code.problems);
        let (_, both) = laender("by: Count\nbinned: [1]\nwithin: Federal Republic of Germany\nshapes: [world.geojson, germany-states.geojson]", "| Bayern | 3 |\n| France | 2 |\n");
        assert_eq!(both.drawn.len(), 16, "the world's top-level Germany names the states' parent");
        assert_eq!(both.rows.len(), 1);
        assert!(both.problems[0].contains("'France' is not a place within"), "{:?}", both.problems);
    }

    #[test]
    fn within_a_name_that_parents_nothing_is_a_problem_and_draws_nothing() {
        let (_, m) = laender("by: Count\nbinned: [1]\nwithin: France\nshapes: [world.geojson, germany-states.geojson]", "| Bretagne | 3 |\n");
        assert!(m.rows.is_empty() && m.drawn.is_empty());
        assert_eq!(m.problems, ["[laender.md] country_map: `within: France` is the parent of no feature in the `shapes:` files"]);
    }
}
