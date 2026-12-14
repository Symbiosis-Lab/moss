//! The hand-written lists of addresses in `.moss/lists/<name>.csv`, and the
//! `.moss-lists/<name>.json` each is sent to moss's service as. A list is
//! never in the published output.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use moss_core::frontmatter::members::ListName;
use crate::advisory::{Action, Advisory, Scope, Severity};
use crate::build::manifest::ServiceFiles;

const MAX_ROWS: usize = 5_000;
const MAX_BYTES: u64 = 512 * 1024;
const DIR: &str = ".moss/lists";

/// A list file as read: its folded addresses, and the rows left out because
/// they are not addresses (numbered as a spreadsheet shows them).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct List {
    pub addresses: Vec<String>,
    pub skipped: Vec<usize>,
}

/// Why a list file is not used.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The file name is outside the list grammar, so no page can name it.
    Name,
    /// Over a cap, no `email` column, or unreadable: said to a page that names it.
    File(String),
}

/// Each list file of a site by list name. A file no page names never stops
/// the build; it only earns a notice.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lists(BTreeMap<String, Result<List, Refused>>);

impl Lists {
    pub fn load(root: &Path) -> Self {
        Self(read_each(root))
    }

    /// A notice per file no page can use and per file with rows left out.
    pub fn advisories(&self) -> Vec<Advisory> {
        self.0.iter().filter_map(|(name, read)| {
            let file = format!("{DIR}/{name}.csv");
            let what = match read {
                Err(Refused::Name) => crate::infra::app_advisory::fmt("list_name_unusable", &[("file", &file)]),
                Err(Refused::File(_)) => crate::infra::app_advisory::fmt("list_file_unusable", &[("file", &file)]),
                Ok(List { skipped, .. }) => {
                    let first = skipped.first()?.to_string();
                    let count = skipped.len().to_string();
                    crate::infra::app_advisory::fmt("list_rows_skipped", &[("file", &file), ("count", &count), ("first", &first)])
                }
            };
            Some(Advisory::for_source(Scope::File, Severity::ShippedDegraded, &file, what, Action::None))
        }).collect()
    }

    /// The lists a page names, the only ones sent to a host: a host that does
    /// not know lists may serve their addresses as plain files. Stops the build
    /// when a page names a list that has no file or one moss cannot use.
    pub fn require<'a>(mut self, uses: impl IntoIterator<Item = (&'a str, ListName)>) -> Result<Self, String> {
        let uses: Vec<_> = uses.into_iter().collect();
        let problems: Vec<String> = uses.iter().filter_map(|(page, name)| match self.0.get(name.as_str()) {
            Some(Ok(_)) => None,
            Some(Err(Refused::File(why))) => Some(format!("  {page} names the list {}, but {why}", name.as_str())),
            _ => Some(format!("  {page} names the list {0}, but {DIR}/{0}.csv does not exist", name.as_str())),
        }).collect();
        if problems.is_empty() {
            self.0.retain(|list, _| uses.iter().any(|(_, name)| name.as_str() == list));
            return Ok(self);
        }
        Err(format!("Nothing built: a page is for a list moss cannot use:\n{}\nFix the list file, or change the page's `access:`.", problems.join("\n")))
    }

    /// Each list as `.moss-lists/<name>.json` in the service record, a sorted array of addresses.
    pub fn add_to(&self, service: &mut ServiceFiles) {
        for (name, list) in &self.0 {
            if let Ok(list) = list {
                service.insert(format!("{}{name}.json", crate::build::emit::members::LISTS_DIR), serde_json::json!(list.addresses));
            }
        }
    }
}

/// Each `.moss/lists/*.csv` of the site folder `root` by file name: what it
/// holds, or why it is not used.
pub fn read_each(root: &Path) -> BTreeMap<String, Result<List, Refused>> {
    let Ok(entries) = std::fs::read_dir(root.join(DIR)) else { return BTreeMap::new() };
    entries.flatten().filter_map(|entry| {
        let file = entry.file_name().to_string_lossy().into_owned();
        let name = file.strip_suffix(".csv")?.to_string();
        Some((name.clone(), read_one(&entry.path(), &name, &file)))
    }).collect()
}

fn read_one(path: &Path, name: &str, file: &str) -> Result<List, Refused> {
    if ListName::parse(name).is_none() {
        return Err(Refused::Name);
    }
    let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
    if size > MAX_BYTES {
        return Err(Refused::File(format!("{DIR}/{file} is larger than {} KB, the most a list may hold.", MAX_BYTES / 1024)));
    }
    // allow:raw_read a site source file read by the build, like its config
    let text = std::fs::read_to_string(path).map_err(|e| Refused::File(format!("cannot read {DIR}/{file}: {e}")))?;
    parse(file, &text).map_err(Refused::File)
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
/// row that is not an address is left out and noted.
fn parse(file: &str, text: &str) -> Result<List, String> {
    let mut rows = moss_core::csv_table::read_table(text, delimiter_of(text)).rows.into_iter();
    let header = rows.next().unwrap_or_default();
    let Some(column) = header.iter().position(|cell| cell.trim().eq_ignore_ascii_case("email")) else {
        return Err(format!("{DIR}/{file} needs a first row with an `email` column."));
    };
    let mut addresses = BTreeSet::new();
    let mut skipped = Vec::new();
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
            skipped.push(count + 1);
        }
    }
    Ok(List { addresses: addresses.into_iter().collect(), skipped })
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
    fn each_list_is_read_on_its_own_and_one_no_page_can_use_earns_a_notice() {
        let root = site();
        let dir = root.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("good.csv"), "email\na@example.org\n").unwrap();
        std::fs::write(dir.join("typo.csv"), "email\nnope\nb@example.org\n").unwrap();
        std::fs::write(dir.join("old.csv"), "name\nAda\n").unwrap();
        std::fs::write(dir.join("good 2.csv"), "email\n").unwrap();
        let each = read_each(root.path());
        assert_eq!(each["good"], Ok(List { addresses: vec!["a@example.org".into()], skipped: vec![] }));
        assert_eq!(each["typo"], Ok(List { addresses: vec!["b@example.org".into()], skipped: vec![2] }));
        assert!(matches!(each["old"], Err(Refused::File(_))));
        assert_eq!(each["good 2"], Err(Refused::Name));
        let notices = Lists::load(root.path()).advisories();
        assert_eq!(notices.len(), 3, "{notices:?}");
    }

    #[test]
    fn a_list_is_folded_deduplicated_and_sorted() {
        let text = "\u{feff}Name;Email\nAda;Ada@Example.org \nBo;bo@example.org\nAda again; ada@example.org\n;\n";
        assert_eq!(parse("a.csv", text).unwrap().addresses, ["ada@example.org", "bo@example.org"]);
    }

    #[test]
    fn a_row_that_is_no_address_is_left_out_by_its_row_number() {
        let list = parse("a.csv", "email,note\nok@example.org,\nnot an address,x\nbare@host,\n").unwrap();
        assert_eq!(list, List { addresses: vec!["ok@example.org".into()], skipped: vec![3, 4] });
    }

    #[test]
    fn a_list_needs_an_email_column_and_stays_within_its_caps() {
        assert!(parse("a.csv", "name\nAda\n").is_err());
        assert_eq!(parse("a.csv", "email\n").unwrap(), List::default());
        let big = format!("email\n{}", (0..=MAX_ROWS).map(|i| format!("u{i}@example.org\n")).collect::<String>());
        assert!(parse("a.csv", &big).is_err());
    }

    #[test]
    fn only_named_lists_leave_and_a_page_for_a_missing_or_unusable_list_stops_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(DIR);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("applicants.csv"), "email\nA@Example.org\n").unwrap();
        std::fs::write(folder.join("unused.csv"), "email\nb@example.org\n").unwrap();
        std::fs::write(folder.join("Staff.csv"), "email\n").unwrap();
        std::fs::write(folder.join("old.csv"), "name\nAda\n").unwrap();
        let name = |n| ListName::parse(n).unwrap();
        let lists = Lists::load(dir.path()).require([("p.md", name("applicants"))]).unwrap();
        let mut service = ServiceFiles::new();
        lists.add_to(&mut service);
        assert_eq!(service[".moss-lists/applicants.json"], serde_json::json!(["a@example.org"]));
        assert!(!service.contains_key(".moss-lists/unused.json"), "a list no page names left the folder");
        assert!(Lists::load(dir.path()).require([("p.md", name("ghosts"))]).unwrap_err().contains("ghosts"));
        assert!(Lists::load(dir.path()).require([("p.md", name("old"))]).unwrap_err().contains("email"));
    }
}
