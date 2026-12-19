//! `moss doctor` simplify: a setting that changes nothing, one value written
//! on many pages, and a setting equal to the default it overrides.
//!
//! A setting that changes nothing is read from the last build's inventory
//! (`unread`), which the build writes where it uses the setting; nothing is
//! predicted here. Equality and defaults are read from the files, so a finding
//! of the second and third kind names a file the author can edit without
//! changing what the site builds.

use std::collections::BTreeMap;
use std::path::Path;

use moss_core::terms::kinds::TermKind;

use crate::build::emit::inventory::{read_rows, InventoryEntry};
use crate::config::site_settings::SITE_SETTINGS;
use crate::config::ConfigFile;

/// The fewest pages under a folder whose shared value is worth writing once.
const MIN_PAGES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    NoEffect,
    Repeated,
    Default,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::NoEffect => "no_effect",
            Kind::Repeated => "repeated",
            Kind::Default => "default",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: Kind,
    pub path: String,
    pub message: String,
}

type Wording = Vec<(String, String)>;

/// A page the last build parsed, with the frontmatter its file holds now.
struct Page<'a> {
    row: &'a InventoryEntry,
    path: &'a str,
    front: std::collections::HashMap<String, serde_yaml::Value>,
}

/// Every finding for the site at `folder`, from its last build.
pub fn audit(folder: &Path) -> Vec<Finding> {
    let rows = read_rows(&folder.join(".moss")).unwrap_or_default();
    let pages: Vec<Page> = rows
        .iter()
        .filter(|r| !r.slot_only)
        .filter_map(|row| {
            let path = row.source_path.as_deref()?;
            let text = std::fs::read_to_string(folder.join(path)).ok()?;
            Some(Page { row, path, front: moss_core::frontmatter::parse(&text).frontmatter })
        })
        .collect();
    let config = std::fs::read_to_string(folder.join(".moss/config.toml")).ok().and_then(|t| ConfigFile::parse(&t).ok());

    let mut out = no_effect(&pages);
    if let Some(config) = &config {
        out.extend(repeated_wording(config, &rows, &pages));
        out.extend(restated_defaults(config));
    }
    let declared = config.as_ref().map(|c| c.field_decls().0).unwrap_or_default();
    out.extend(repeated_values(&pages, &declared));
    out
}

pub fn to_json(findings: &[Finding]) -> serde_json::Value {
    let rows: Vec<_> = findings.iter().map(|f| serde_json::json!({ "kind": f.kind.name(), "path": f.path, "message": f.message })).collect();
    serde_json::json!({ "findings": rows })
}

pub fn render_text(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "Nothing to simplify.\n".to_string();
    }
    findings.iter().map(|f| format!("{}: {}\n", f.path, f.message)).collect()
}

/// A setting a page writes that the last build did not read.
fn no_effect(pages: &[Page]) -> Vec<Finding> {
    use moss_core::schema::PagePosition;
    let mut out = Vec::new();
    for page in pages {
        for key in page.row.unread.iter().filter(|k| page.front.contains_key(*k)) {
            let message = if key == "children_count" {
                "delete children_count; no listing on this page shows a count now.".to_string()
            } else {
                let place = match page.row.position {
                    Some(PagePosition::Home) => "home page",
                    Some(PagePosition::Folder) => "folder",
                    _ => "page",
                };
                format!("delete {key}; it changes nothing on a {place}.")
            };
            out.push(Finding { kind: Kind::NoEffect, path: page.path.to_string(), message });
        }
    }
    out
}

/// A count wording as the config reads it: text is the `en` entry, `false`
/// is empty text, a table is one entry per language.
fn wording_of(value: &serde_yaml::Value) -> Option<Wording> {
    match value {
        serde_yaml::Value::String(text) => Some(vec![("en".into(), text.clone())]),
        serde_yaml::Value::Bool(false) => Some(vec![("en".into(), String::new())]),
        serde_yaml::Value::Mapping(table) => {
            let pairs: BTreeMap<String, String> = table.iter().filter_map(|(k, v)| Some((k.as_str()?.to_string(), v.as_str()?.to_string()))).collect();
            Some(pairs.into_iter().collect())
        }
        _ => None,
    }
}

/// The count wording most places write, or a place that restates the site's
/// own. `[site]` reaches each place that writes none, so one such place is
/// reason to say nothing; a place with other words keeps them. While a place
/// restates the site's own, moving another wording to `[site]` would change it.
fn repeated_wording(config: &ConfigFile, rows: &[InventoryEntry], pages: &[Page]) -> Vec<Finding> {
    let mut writes: Vec<(Wording, String, &str)> = Vec::new();
    for kind in config.terms_kinds().into_iter().filter(|k| !k.counts.is_empty()) {
        writes.push((kind.counts, format!(".moss/config.toml [terms.{}]", kind.key), "count"));
    }
    let counts = |row: &InventoryEntry| !row.slot_only && !row.unread.iter().any(|k| k == "children_count");
    for page in pages.iter().filter(|p| counts(p.row)) {
        if let Some(wording) = page.front.get("children_count").and_then(wording_of) {
            writes.push((wording, page.path.to_string(), "children_count"));
        }
    }
    let site = config.children_count();
    let kinds = writes.iter().filter(|w| w.2 == "count").count();
    let everywhere = writes.len() == kinds + rows.iter().filter(|r| counts(r)).count();
    let mut groups: BTreeMap<Wording, Vec<(String, &str)>> = BTreeMap::new();
    for (wording, place, key) in writes {
        groups.entry(wording).or_default().push((place, key));
    }
    let most = groups.iter().filter(|(_, p)| everywhere && !groups.contains_key(site) && p.len() > 1).max_by_key(|(_, p)| p.len()).map(|(w, _)| w.clone());
    let mut out = Vec::new();
    for (wording, places) in groups {
        if wording == site {
            out.extend(places.into_iter().map(|(place, key)| Finding {
                kind: Kind::Default,
                message: format!("delete {key}; children_count under [site] says the same."),
                path: place,
            }));
        } else if most.as_ref() == Some(&wording) {
            let text = wording.iter().map(|(_, t)| t.as_str()).next().unwrap_or_default();
            let list: Vec<&str> = places.iter().map(|(p, _)| p.as_str()).collect();
            out.push(Finding {
                kind: Kind::Repeated,
                message: format!("{} write the count wording \"{text}\"; write it once as children_count under [site].", list.join(", ")),
                path: places[0].0.clone(),
            });
        }
    }
    out
}

/// `[site]` keys and term flags set to what they would be left out.
fn restated_defaults(config: &ConfigFile) -> Vec<Finding> {
    const PATH: &str = ".moss/config.toml";
    let mut out = Vec::new();
    for setting in SITE_SETTINGS.iter() {
        let Some(default) = setting.default else { continue };
        let set = config.site_value(setting.name).and_then(|v| match v {
            toml::Value::String(s) => Some(s.clone()),
            toml::Value::Boolean(b) => Some(b.to_string()),
            toml::Value::Integer(n) => Some(n.to_string()),
            _ => None,
        });
        if set.as_deref() == Some(default) {
            out.push(Finding { kind: Kind::Default, path: PATH.into(), message: format!("delete {} = {default} under [site]; it is the default.", setting.name) });
        }
    }
    for kind in config.terms_kinds() {
        let defaults = TermKind::default_flags(kind.kind_type.as_deref() == Some("place"));
        for (name, set, default) in [("explorer", kind.explorer, defaults.explorer), ("line", kind.line, defaults.line), ("cards", kind.cards, defaults.cards)] {
            if set == Some(default) {
                out.push(Finding { kind: Kind::Default, path: PATH.into(), message: format!("delete {name} = {default} under [terms.{}]; it is the default for this kind.", kind.key) });
            }
        }
    }
    out
}

/// A key cascade carries that every page a folder home's `cascade:` reaches
/// sets to one value: the home can say it once.
fn repeated_values(pages: &[Page], declared: &[moss_core::fields::FieldDecl]) -> Vec<Finding> {
    use moss_core::schema::PagePosition;
    let cascades = |key: &str| {
        moss_core::fields::cascade::CASCADE_KEYS.contains(&key) || declared.iter().any(|d| d.name == key && d.kind != moss_core::fields::FieldKind::Group)
    };
    let mut keys: Vec<&String> = pages.iter().flat_map(|p| p.front.keys()).filter(|k| cascades(k)).collect();
    keys.sort();
    keys.dedup();
    let says = |page: &Page, key: &str| page.front.get("cascade").and_then(|c| c.as_mapping()).is_some_and(|c| c.contains_key(key));
    let is_home = |p: &Page| matches!(p.row.position, Some(PagePosition::Home | PagePosition::Folder));
    let mut steps = moss_core::page::inherit::cascade_plan(pages.iter().map(|p| (p.row.url_path.as_str(), is_home(p))));
    steps.retain(|step| step.targets.len() >= MIN_PAGES);
    steps.sort_by(|a, b| a.from.cmp(&b.from));

    let mut found: Vec<(&str, &String, &serde_yaml::Value, usize, &str)> = Vec::new();
    for step in &steps {
        let home = &pages[step.source];
        let below = || step.targets.iter().map(|&i| &pages[i]);
        for key in &keys {
            let Some(first) = pages[step.targets[0]].front.get(key.as_str()) else { continue };
            // A nearer home's own `cascade:` would win over this one's.
            let free = !says(home, key) && below().all(|p| !says(p, key));
            // The topmost folder says it for every folder beneath it.
            let covered = found.iter().any(|(from, k, v, ..)| k == key && *v == first && step.from.starts_with(from));
            if free && !covered && below().all(|p| p.front.get(key.as_str()) == Some(first)) {
                found.push((step.from.as_str(), key, first, step.targets.len(), home.path));
            }
        }
    }
    found
        .into_iter()
        .map(|(_, key, value, count, home)| Finding {
            kind: Kind::Repeated,
            path: home.to_string(),
            message: format!("all {count} pages under it set {key}: {}; write it once under its cascade:.", serde_json::to_string(value).unwrap_or_default()),
        })
        .collect()
}
