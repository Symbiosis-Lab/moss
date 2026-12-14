//! The hand-written lists of addresses in `.moss/lists/<name>.csv`, and the
//! `.moss-lists/<name>.json` each is sent to moss's service as. A list is
//! never in the published output.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use moss_core::frontmatter::members::ListName;
use crate::build::manifest::ServiceFiles;

const MAX_ROWS: usize = 5_000;
const MAX_BYTES: u64 = 512 * 1024;
const DIR: &str = ".moss/lists";

/// The folded addresses of each list, by list name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lists(BTreeMap<String, Vec<String>>);

impl Lists {
    /// Every `.moss/lists/*.csv` of the site folder `root`. A name outside the
    /// list grammar, a file over the caps or one with no `email` column stops the build.
    pub fn load(root: &Path) -> Result<Self, String> {
        read_each(root).into_iter().map(|(name, read)| read.map(|addresses| (name, addresses))).collect::<Result<_, _>>().map(Self)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// The lists a page names, the only ones sent to a host: a host that does
    /// not know lists may serve their addresses as plain files. Stops the build
    /// when a page names a list that has no file.
    pub fn require<'a>(mut self, uses: impl IntoIterator<Item = (&'a str, ListName)>) -> Result<Self, String> {
        let uses: Vec<_> = uses.into_iter().collect();
        let missing: Vec<String> = uses.iter()
            .filter(|(_, name)| !self.contains(name.as_str()))
            .map(|(page, name)| format!("  {page} names the list {0}, but {DIR}/{0}.csv does not exist", name.as_str()))
            .collect();
        if missing.is_empty() {
            self.0.retain(|list, _| uses.iter().any(|(_, name)| name.as_str() == list));
            return Ok(self);
        }
        Err(format!("Nothing built: a page is for a list that has no file:\n{}\nAdd the file with an `email` column, or change the page's `access:`.", missing.join("\n")))
    }

    /// Each list as `.moss-lists/<name>.json` in the service record, a sorted array of addresses.
    pub fn add_to(&self, service: &mut ServiceFiles) {
        for (name, addresses) in &self.0 {
            service.insert(format!("{}{name}.json", crate::build::emit::members::LISTS_DIR), serde_json::json!(addresses));
        }
    }
}

/// Each `.moss/lists/*.csv` of the site folder `root` by file name: its folded
/// addresses, or why the build refuses it.
pub fn read_each(root: &Path) -> BTreeMap<String, Result<Vec<String>, String>> {
    let Ok(entries) = std::fs::read_dir(root.join(DIR)) else { return BTreeMap::new() };
    entries.flatten().filter_map(|entry| {
        let file = entry.file_name().to_string_lossy().into_owned();
        let name = file.strip_suffix(".csv")?.to_string();
        Some((name.clone(), read_one(&entry.path(), &name, &file)))
    }).collect()
}

fn read_one(path: &Path, name: &str, file: &str) -> Result<Vec<String>, String> {
    if ListName::parse(name).is_none() {
        return Err(format!("{DIR}/{file} is not a usable list name: use 1 to 40 lowercase letters, digits and hyphens, and not a name moss keeps (everyone, public, subscribers, paid, members, staff, team, admin, owner, all, null, true, false)."));
    }
    let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
    if size > MAX_BYTES {
        return Err(format!("{DIR}/{file} is larger than {} KB, the most a list may hold.", MAX_BYTES / 1024));
    }
    // allow:raw_read a site source file read by the build, like its config
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {DIR}/{file}: {e}"))?;
    parse(file, &text)
}

fn delimiter_of(text: &str) -> char {
    let first = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("");
    if first.contains(';') && !first.contains(',') { ';' } else { ',' }
}

/// Every list a page or a data file under a rule is for, with where it is named.
pub fn named_by<'a>(
    documents: &'a [crate::build::types::ParsedDocument],
    files: &'a [crate::types::content::FileInfo],
    policy: &moss_core::frontmatter::source_policy::SourcePolicy,
) -> Vec<(&'a str, ListName)> {
    use crate::build::scan::members::{file_access, FileAccess};
    use moss_core::frontmatter::members::Gate;
    let pages = documents.iter().filter_map(|doc| match doc.members_gate {
        Some(Gate::List(name)) => Some((doc.source_path.as_deref().unwrap_or(&doc.url_path), name)),
        _ => None,
    });
    let data = files.iter().filter_map(|file| match file_access(policy, &file.path) {
        FileAccess::Gated(Gate::List(name)) => Some((file.path.as_str(), name)),
        _ => None,
    });
    pages.chain(data).collect()
}

/// The `email` column of a list file, folded, without duplicates, sorted. A
/// row that is not an address stops the build.
fn parse(file: &str, text: &str) -> Result<Vec<String>, String> {
    let mut rows = moss_core::csv_table::read_table(text, delimiter_of(text)).rows.into_iter();
    let header = rows.next().unwrap_or_default();
    let Some(column) = header.iter().position(|cell| cell.trim().eq_ignore_ascii_case("email")) else {
        return Err(format!("{DIR}/{file} needs a first row with an `email` column."));
    };
    let mut addresses = BTreeSet::new();
    let mut count = 0;
    for row in rows {
        let cell = row.get(column).map_or("", |cell| cell.trim());
        if row.iter().all(|cell| cell.trim().is_empty()) { continue; }
        count += 1;
        if count > MAX_ROWS {
            return Err(format!("{DIR}/{file} has more than {MAX_ROWS} rows, the most a list may hold."));
        }
        if is_address(cell) {
            addresses.insert(cell.to_lowercase());
        } else {
            return Err(format!("{DIR}/{file}: row {} is not an email address.", count + 1));
        }
    }
    Ok(addresses.into_iter().collect())
}

fn is_address(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else { return false };
    !local.is_empty()
        && !text.chars().any(|c| c.is_whitespace() || c.is_control())
        && !domain.contains('@')
        && domain.split('.').count() >= 2
        && domain.split('.').all(|part| !part.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn each_list_is_read_on_its_own() {
        let root = site();
        std::fs::create_dir_all(root.path().join(DIR)).unwrap();
        std::fs::write(root.path().join(DIR).join("good.csv"), "email\na@example.org\n").unwrap();
        std::fs::write(root.path().join(DIR).join("bad.csv"), "email\nnope\n").unwrap();
        let each = read_each(root.path());
        assert_eq!(each["good"], Ok(vec!["a@example.org".to_string()]));
        assert!(each["bad"].is_err());
        assert!(Lists::load(root.path()).is_err());
    }

    #[test]
    fn a_list_is_folded_deduplicated_and_sorted() {
        let text = "\u{feff}Name;Email\nAda;Ada@Example.org \nBo;bo@example.org\nAda again; ada@example.org\n;\n";
        assert_eq!(parse("a.csv", text).unwrap(), ["ada@example.org", "bo@example.org"]);
    }

    #[test]
    fn a_row_that_is_no_address_stops_the_build() {
        let text = "email,note\nok@example.org,\nnot an address,x\n";
        let error = parse("a.csv", text).unwrap_err();
        assert!(error.contains("row 3") && error.contains("a.csv"), "{error}");
        assert!(parse("a.csv", "email\nbare@host\n").is_err());
    }

    #[test]
    fn a_list_needs_an_email_column_and_stays_within_its_caps() {
        assert!(parse("a.csv", "name\nAda\n").is_err());
        assert_eq!(parse("a.csv", "email\n").unwrap(), Vec::<String>::new());
        let big = format!("email\n{}", (0..=MAX_ROWS).map(|i| format!("u{i}@example.org\n")).collect::<String>());
        assert!(parse("a.csv", &big).is_err());
    }

    #[test]
    fn files_load_by_name_and_a_page_for_a_missing_list_stops_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".moss/lists");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("applicants.csv"), "email\nA@Example.org\n").unwrap();
        std::fs::write(folder.join("unused.csv"), "email\nb@example.org\n").unwrap();
        let name = |n| ListName::parse(n).unwrap();
        let lists = Lists::load(dir.path()).unwrap().require([("p.md", name("applicants"))]).unwrap();
        let mut service = ServiceFiles::new();
        lists.add_to(&mut service);
        assert_eq!(service[".moss-lists/applicants.json"], serde_json::json!(["a@example.org"]));
        assert!(!service.contains_key(".moss-lists/unused.json"), "a list no page names left the folder");
        assert!(Lists::load(dir.path()).unwrap().require([("p.md", name("ghosts"))]).unwrap_err().contains("ghosts"));
        std::fs::write(folder.join("Staff.csv"), "email\n").unwrap();
        assert!(Lists::load(dir.path()).is_err());
    }
}
