//! A country map without `shapes:` is given the borders moss drew while it
//! carried its own, as files in `.moss/maps/`, so the page keeps its map.
//!
//! The files are not in the program: they are downloaded from moss's public
//! repository, at a fixed commit, only with `--apply`, and only for a site
//! that needs them.

use std::path::Path;

use moss_core::frontmatter::{edit_fields, FieldEdit};
use serde_yaml::Value;

use super::{FileChange, Skipped};
use crate::build::assets::download::{download_with_progress, verify_sha256};
use crate::build::place_map::shapes::fold;

const COMMIT: &str = "1f0b82427a81094ceb836ca2fa577d8f8104c8e4";
const DIR: &str = ".moss/maps";
const NOTICE: &str = "Natural Earth: countries.geojson is derived from the 1:50m cultural vectors (admin-0 countries) and german-states.geojson from the 1:10m cultural vectors (admin-1 states and provinces), both in the public domain. Source and terms: https://www.naturalearthdata.com/about/terms-of-use/\n";

/// One file of borders, as it is named in the site and in moss's repository.
#[derive(Debug, PartialEq, Eq)]
pub struct Borders {
    name: &'static str,
    source: &'static str,
    sha256: &'static str,
    bytes: usize,
}

const COUNTRIES: Borders = Borders {
    name: "countries.geojson",
    source: "world.geojson",
    sha256: "046e369a6a04a7ded8600ea99ae622aceda0134db7fdf58e060470a8964813c6",
    bytes: 241_176,
};
const GERMAN_STATES: Borders = Borders {
    name: "german-states.geojson",
    source: "germany-states.geojson",
    sha256: "3d69fa48865787e5c1d4db0bb926598160a0dedba8855553ced235ff46f0d14d",
    bytes: 85_304,
};

impl Borders {
    /// Its path from the site's root.
    pub fn path(&self) -> String {
        format!("{DIR}/{}", self.name)
    }

    pub fn url(&self) -> String {
        format!("https://raw.githubusercontent.com/Symbiosis-Lab/moss/{COMMIT}/crates/moss-build/tests/fixtures/shapes/{}", self.source)
    }

    pub fn describe(&self) -> String {
        format!("{} ({} KB, from Natural Earth, public domain), downloaded from {}", self.path(), self.bytes.div_ceil(1000), self.url())
    }
}

/// Where the files come from: [`download`], or a test's own copy.
pub type Fetch<'a> = &'a dyn Fn(&Borders) -> Result<Vec<u8>, String>;

pub fn download(file: &Borders) -> Result<Vec<u8>, String> {
    download_with_progress(&file.url(), 60, None)
}

/// The pages that gain `shapes:` and the files the site does not have yet,
/// with their bytes once they are fetched.
#[derive(Debug, Default)]
pub struct Plan {
    pub changes: Vec<FileChange>,
    pub skipped: Vec<Skipped>,
    pub files: Vec<(&'static Borders, Vec<u8>)>,
}

/// The files that draw `country_map` as moss 0.15.30 did; none when it names
/// its own or that release drew no map for it.
fn files_for(country_map: &Value) -> &'static [&'static Borders] {
    if !country_map.is_mapping() || country_map.get("shapes").is_some() {
        return &[];
    }
    match country_map.get("within").map(|within| fold(within.as_str().unwrap_or_default())).as_deref() {
        None => &[&COUNTRIES],
        Some("germany" | "deu") => &[&GERMAN_STATES],
        // The states file names its country only by the two spellings above.
        Some("federal republic of germany") => &[&COUNTRIES, &GERMAN_STATES],
        Some(_) => &[],
    }
}

/// `pages` holds site-relative paths and texts. With `fetch`, every missing
/// file is fetched and checked here, before anything is written: if one
/// cannot be, no page is changed and each is listed as skipped.
pub fn plan(folder: &Path, pages: &[(String, String)], fetch: Option<Fetch>) -> Plan {
    let mut plan = Plan::default();
    let mut wanted: Vec<&'static Borders> = Vec::new();
    for (path, text) in pages {
        let Some(country_map) = moss_core::frontmatter::typed(text).country_map else { continue };
        let files = files_for(&country_map);
        if files.is_empty() {
            continue;
        }
        let value = match files {
            [one] => Value::String(one.path()),
            many => Value::Sequence(many.iter().map(|f| Value::String(f.path())).collect()),
        };
        let edit = FieldEdit::SetChild { parent: "country_map".to_string(), key: "shapes".to_string(), value: Some(value) };
        match edit_fields(text, &[edit]) {
            Ok(after) => {
                plan.changes.push(FileChange { path: path.clone(), before: text.clone(), after });
                wanted.extend(files.iter().filter(|f| !wanted.contains(f)).copied().collect::<Vec<_>>());
            }
            Err(reason) => plan.skipped.push(Skipped { path: path.clone(), line: None, reason: format!("`shapes` not added: {reason}") }),
        }
    }
    match missing(folder, &wanted, fetch) {
        Ok(files) => plan.files = files,
        Err(reason) => {
            let left = plan.changes.drain(..).map(|c| Skipped { path: c.path, line: None, reason: format!("`shapes` not added: {reason}") });
            plan.skipped.extend(left);
        }
    }
    plan
}

/// Those of `wanted` the folder lacks. A file of that name holding something
/// else is the site's own and is never replaced.
fn missing(folder: &Path, wanted: &[&'static Borders], fetch: Option<Fetch>) -> Result<Vec<(&'static Borders, Vec<u8>)>, String> {
    let mut files = Vec::new();
    for &file in wanted {
        match std::fs::read(folder.join(file.path())) {
            Ok(there) if verify_sha256(&there, file.sha256).is_ok() => continue,
            Ok(_) => return Err(format!("{} is already there with other borders; name it, or another file, under `shapes:`", file.path())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{} could not be read: {e}", file.path())),
        }
        let bytes = match fetch {
            Some(fetch) => fetch(file).and_then(|bytes| verify_sha256(&bytes, file.sha256).map(|()| bytes)).map_err(|e| format!("the borders could not be downloaded ({e}); run this again when online"))?,
            None => Vec::new(),
        };
        files.push((file, bytes));
    }
    Ok(files)
}

/// Write the fetched files, and the credit a build publishes with the map.
pub fn install(folder: &Path, files: &[(&'static Borders, Vec<u8>)]) -> std::io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let dir = folder.join(DIR);
    std::fs::create_dir_all(&dir)?;
    let notice = dir.join("NOTICE");
    let before = match std::fs::read_to_string(&notice) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if !before.contains(NOTICE.trim()) {
        let gap = if before.is_empty() { "" } else { "\n" };
        // allow:raw_write a file in the site's own .moss/maps/, not build output
        std::fs::write(&notice, format!("{before}{gap}{NOTICE}"))?;
    }
    for (file, bytes) in files {
        // allow:raw_write a file in the site's own .moss/maps/, not build output
        std::fs::write(folder.join(file.path()), bytes)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "borders_tests.rs"]
mod tests;
