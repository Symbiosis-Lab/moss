//! The hand-written lists of addresses in `.moss/lists/<name>.csv`, and the
//! `.moss-lists/<name>.json` each is sent to moss's service as. A list is
//! never in the published output.

use std::collections::BTreeMap;
use std::path::Path;
use moss_core::frontmatter::members::ListName;
use crate::advisory::{Action, Advisory, Scope, Severity};
use crate::build::manifest::ServiceFiles;

pub mod manage;

pub(crate) const MAX_ROWS: usize = 5_000;
pub(crate) const MAX_BYTES: u64 = 512 * 1024;
const DIR: &str = ".moss/lists";

/// Whether a folder-relative path is a list's own file: directly in the lists
/// folder, under a name a page can use.
pub fn is_list_file(relative: &Path) -> bool {
    relative.parent() == Some(Path::new(DIR))
        && relative.file_name().and_then(|file| file.to_str()?.strip_suffix(".csv")).and_then(ListName::parse).is_some()
}

/// A list file as read: its folded addresses, and what was found in its rows.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct List {
    pub addresses: Vec<String>,
    pub report: Report,
}

impl List {
    /// The rows left out because they are not addresses.
    pub fn skipped(&self) -> impl Iterator<Item = usize> + '_ {
        self.report.rows.iter().filter(|note| note.reason == Reason::NotAddress).map(|note| note.row)
    }
}

/// How a list file starts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Header {
    /// Row 1 has an `email` column.
    #[default]
    Row,
    /// No `email` column, but row 1 starts with an address: a one-column list, row 1 included.
    Absent,
    /// Nothing but blank rows: an empty list.
    Empty,
    /// No `email` column and no address in the first cell: not a list moss can use.
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    NotAddress,
    /// An address already on an earlier row; it changes nothing.
    Repeat,
}

/// A row that is not counted as a person of its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RowNote {
    /// As a spreadsheet numbers it: the first row is 1.
    pub row: usize,
    pub reason: Reason,
    /// The row a [`Reason::Repeat`] repeats.
    pub repeat_of: Option<usize>,
}

/// Why a list file holds no list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Unusable {
    NoEmailColumn,
    TooManyRows,
    TooLarge,
}

/// Why a list file that has a usable name holds no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRefusal {
    Unusable(Unusable),
    /// The reading error, as the system gave it.
    Unreadable(String),
}

impl FileRefusal {
    /// In `lang`: the screen's language, or English in a build error.
    pub fn said(&self, lang: crate::i18n::AppLanguage) -> String {
        use crate::infra::app_advisory::fmt_in;
        match self {
            Self::Unusable(Unusable::NoEmailColumn) => fmt_in(lang, "list_why_no_email", &[]),
            Self::Unusable(Unusable::TooManyRows) => fmt_in(lang, "list_why_too_many", &[]),
            Self::Unusable(Unusable::TooLarge) => fmt_in(lang, "list_why_too_large", &[]),
            Self::Unreadable(error) => fmt_in(lang, "list_why_unreadable", &[("error", error)]),
        }
    }
}

/// What reading a list's text found, row by row.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub header: Header,
    /// The column the addresses are read from.
    pub email_column: Option<usize>,
    /// The distinct addresses.
    pub people: usize,
    pub rows: Vec<RowNote>,
    pub unusable: Option<Unusable>,
}

/// Why a list file is not used.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The file name is not a name a page can give.
    Name,
    /// Another file has the same key: every file of the group, none used.
    Twin(Vec<String>),
    File(FileRefusal),
}

/// One file of `.moss/lists`: the name it is written with, its key and what it holds.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    /// The file's own name, which the screen shows.
    pub file: String,
    pub key: Option<ListName>,
    pub read: Result<List, Refused>,
}

impl Entry {
    pub fn name(&self) -> &str {
        self.file.strip_suffix(".csv").unwrap_or(&self.file)
    }
}

/// Each list file of a site. A file no page names never stops the build; it
/// only earns a notice.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lists(Vec<Entry>);

impl Lists {
    pub fn load(root: &Path) -> Self {
        Self(read_each(root))
    }

    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// The names, as the files are written, of the lists a page can use.
    pub fn usable(&self) -> Vec<String> {
        self.0.iter().filter(|entry| entry.read.is_ok()).map(|entry| entry.name().to_string()).collect()
    }

    /// A notice per file no page can use and per file with rows left out.
    pub fn advisories(&self) -> Vec<Advisory> {
        use crate::infra::app_advisory::fmt;
        self.0.iter().filter_map(|entry| {
            let file = format!("{DIR}/{}", entry.file);
            let what = match &entry.read {
                Err(Refused::Name) => fmt("list_name_unusable", &[("file", &file)]),
                // One notice for the group, on its first file.
                Err(Refused::Twin(files)) if files.first() == Some(&entry.file) => {
                    let others: Vec<_> = files[1..].iter().map(|other| format!("{DIR}/{other}")).collect();
                    fmt("list_name_twin", &[("file", &file), ("other", &others.join(", "))])
                }
                Err(Refused::Twin(_)) => return None,
                Err(Refused::File(why)) => fmt("list_file_unusable", &[("file", &file), ("why", &why.said(crate::i18n::app_language()))]),
                Ok(list) => {
                    let first = list.skipped().next()?.to_string();
                    let count = list.skipped().count().to_string();
                    fmt("list_rows_skipped", &[("file", &file), ("count", &count), ("first", &first)])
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
        let problems: Vec<String> = uses.iter().filter_map(|(page, name)| {
            let key = name.as_str();
            match self.0.iter().find(|entry| entry.key == Some(*name)).map(|entry| &entry.read) {
                Some(Ok(_)) => None,
                Some(Err(Refused::File(why))) => Some(format!("  {page} names the list {key}, but {}", why.said(crate::i18n::AppLanguage::En))),
                Some(Err(Refused::Twin(files))) => Some(format!("  {page} names the list {key}, but {} are the same list name", files.join(" and "))),
                _ => Some(format!("  {page} names the list {key}, but {DIR}/{key}.csv does not exist")),
            }
        }).collect();
        if problems.is_empty() {
            self.0.retain(|entry| entry.key.is_some_and(|key| uses.iter().any(|(_, name)| *name == key)));
            return Ok(self);
        }
        Err(format!("Nothing built: a page is for a list moss cannot use:\n{}\nFix the list file, or change the page's `access:`.", problems.join("\n")))
    }

    /// Each list as `.moss-lists/<key>.json` in the service record, a sorted array of addresses.
    pub fn add_to(&self, service: &mut ServiceFiles) {
        for entry in &self.0 {
            if let (Some(key), Ok(list)) = (entry.key, &entry.read) {
                service.insert(format!("{}{}.json", crate::build::emit::members::LISTS_DIR, key.as_str()), serde_json::json!(list.addresses));
            }
        }
    }
}

/// Each `.moss/lists/*.csv` of the site folder `root`, by file name: what it
/// holds, or why it is not used. A file is opened by its directory entry's own
/// bytes, never by a folded spelling of its name.
fn read_each(root: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(root.join(DIR)) else { return Vec::new() };
    read_files(entries.flatten().map(|entry| (entry.file_name(), entry.path())).collect())
}

/// The `.csv` files among `files` (a directory entry's name and its path),
/// grouped by key so that a name twin refuses every file that shares it.
fn read_files(files: Vec<(std::ffi::OsString, std::path::PathBuf)>) -> Vec<Entry> {
    let mut files: Vec<(String, Option<ListName>, std::path::PathBuf)> = files.into_iter().filter_map(|(name, path)| {
        let file = name.to_string_lossy().into_owned();
        let stem = file.strip_suffix(".csv")?;
        let key = name.to_str().and_then(|_| ListName::parse(stem));
        Some((file, key, path))
    }).collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut by_key: BTreeMap<ListName, Vec<String>> = BTreeMap::new();
    for (file, key, _) in &files {
        if let Some(key) = key { by_key.entry(*key).or_default().push(file.clone()); }
    }
    files.into_iter().map(|(file, key, path)| {
        let read = match key.map(|key| &by_key[&key]) {
            None => Err(Refused::Name),
            Some(group) if group.len() > 1 => Err(Refused::Twin(group.clone())),
            Some(_) => read_one(&path),
        };
        Entry { file, key, read }
    }).collect()
}

fn read_one(path: &Path) -> Result<List, Refused> {
    let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
    if size > MAX_BYTES {
        return Err(Refused::File(FileRefusal::Unusable(Unusable::TooLarge)));
    }
    // allow:raw_read a site source file read by the build, like its config
    let text = std::fs::read_to_string(path).map_err(|e| Refused::File(FileRefusal::Unreadable(e.to_string())))?;
    parse(&text).map_err(|why| Refused::File(FileRefusal::Unusable(why)))
}

fn delimiter_of(text: &str) -> char {
    let first = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("");
    if first.contains(';') && !first.contains(',') { ';' } else { ',' }
}

/// Every list a page or a file under a rule is for, with where it is named.
pub fn named_by<'a>(
    documents: &'a [crate::build::types::ParsedDocument],
    files: impl IntoIterator<Item = &'a crate::types::content::FileInfo>,
    policy: &crate::build::scan::members::FilePolicy,
) -> Vec<(&'a str, ListName)> {
    use crate::build::scan::members::{file_access, FileAccess};
    use moss_core::frontmatter::members::Gate;
    let pages = documents.iter().filter_map(|doc| match doc.members_gate {
        Some(Gate::List(name)) => Some((doc.source_path.as_deref().unwrap_or(&doc.url_path), name)),
        _ => None,
    });
    let files = files.into_iter().filter_map(|file| match file_access(policy, &file.path) {
        FileAccess::Gated(Gate::List(name)) => Some((file.path.as_str(), name)),
        _ => None,
    });
    pages.chain(files).collect()
}

/// What the editor's current text of a list holds, with no file behind it.
pub fn check_list(text: &str) -> Report {
    if text.len() as u64 > MAX_BYTES {
        return Report { unusable: Some(Unusable::TooLarge), ..Report::default() };
    }
    scan(text).0
}

/// The `email` column of a list's text, folded, without duplicates, sorted. A
/// row that is not an address is left out and noted. Without an `email`
/// column, a file whose first cell is an address is one column of addresses,
/// and a blank file is an empty list.
fn parse(text: &str) -> Result<List, Unusable> {
    let (report, addresses) = scan(text);
    match report.unusable {
        Some(why) => Err(why),
        None => Ok(List { addresses, report }),
    }
}

fn scan(text: &str) -> (Report, Vec<String>) {
    let rows = moss_core::csv_table::read_table(text, delimiter_of(text)).rows;
    let blank = |row: &Vec<String>| row.iter().all(|cell| cell.trim().is_empty());
    let mut report = Report::default();
    if rows.iter().all(blank) {
        report.header = Header::Empty;
        return (report, Vec::new());
    }
    let first_cell = rows[0].first().map_or("", |cell| cell.trim());
    let (start, column) = match rows[0].iter().position(|cell| cell.trim().eq_ignore_ascii_case("email")) {
        Some(column) => (1, column),
        None if is_address(first_cell) => (0, 0),
        None => {
            report.header = Header::Missing;
            report.unusable = Some(Unusable::NoEmailColumn);
            return (report, Vec::new());
        }
    };
    report.header = if start == 1 { Header::Row } else { Header::Absent };
    report.email_column = Some(column);
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = 0;
    for (index, row) in rows.iter().enumerate().skip(start) {
        if blank(row) { continue; }
        count += 1;
        if count > MAX_ROWS {
            report.unusable = Some(Unusable::TooManyRows);
            break;
        }
        let number = index + 1;
        let cell = row.get(column).map_or("", |cell| cell.trim());
        let note = if !is_address(cell) {
            Some((Reason::NotAddress, None))
        } else if let Some(&earlier) = seen.get(&cell.to_lowercase()) {
            Some((Reason::Repeat, Some(earlier)))
        } else {
            seen.insert(cell.to_lowercase(), number);
            None
        };
        report.rows.extend(note.map(|(reason, repeat_of)| RowNote { row: number, reason, repeat_of }));
    }
    report.people = seen.len();
    (report, seen.into_keys().collect())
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

    fn put(root: &tempfile::TempDir, file: &str, text: &str) {
        let dir = root.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }

    fn entry<'a>(lists: &'a Lists, file: &str) -> &'a Result<List, Refused> {
        &lists.entries().iter().find(|entry| entry.file == file).unwrap().read
    }

    fn note(row: usize, reason: Reason, repeat_of: Option<usize>) -> RowNote {
        RowNote { row, reason, repeat_of }
    }

    #[test]
    fn each_list_is_read_on_its_own_and_one_no_page_can_use_earns_a_notice() {
        let root = site();
        put(&root, "good.csv", "email\na@example.org\n");
        put(&root, "typo.csv", "email\nnope\nb@example.org\n");
        put(&root, "old.csv", "name\nAda\n");
        put(&root, "con.csv", "email\n");
        let lists = Lists::load(root.path());
        assert_eq!(entry(&lists, "good.csv").as_ref().unwrap().addresses, ["a@example.org"]);
        assert_eq!(entry(&lists, "typo.csv").as_ref().unwrap().skipped().collect::<Vec<_>>(), [2]);
        assert!(matches!(entry(&lists, "old.csv"), Err(Refused::File(_))));
        assert_eq!(entry(&lists, "con.csv"), &Err(Refused::Name));
        assert_eq!(lists.advisories().len(), 3, "{:?}", lists.advisories());
        assert_eq!(lists.usable(), ["good", "typo"]);
    }

    #[test]
    fn a_name_in_any_language_is_a_list_and_its_key_is_what_a_host_is_told() {
        let root = site();
        put(&root, "申请人.csv", "email\nAda@Example.org\n");
        put(&root, "Applicants 2.csv", "email\nb@example.org\n");
        let lists = Lists::load(root.path());
        assert_eq!(lists.usable(), ["Applicants 2", "申请人"]);
        let mut service = ServiceFiles::new();
        lists.add_to(&mut service);
        assert_eq!(service[".moss-lists/申请人.json"], serde_json::json!(["ada@example.org"]));
        assert_eq!(service[".moss-lists/applicants 2.json"], serde_json::json!(["b@example.org"]));
    }

    #[test]
    fn two_files_with_one_key_are_both_refused_and_one_notice_names_both() {
        // A case-insensitive disk cannot hold both, so the entries are given as a Linux sync would list them.
        let root = site();
        put(&root, "one.csv", "email\na@example.org\n");
        put(&root, "two.csv", "email\nb@example.org\n");
        put(&root, "other.csv", "email\n");
        let at = |name: &str| root.path().join(DIR).join(name);
        let lists = Lists(read_files(vec![
            ("Applicants.csv".into(), at("one.csv")),
            ("applicants.csv".into(), at("two.csv")),
            ("other.csv".into(), at("other.csv")),
        ]));
        for file in ["Applicants.csv", "applicants.csv"] {
            assert_eq!(entry(&lists, file), &Err(Refused::Twin(vec!["Applicants.csv".into(), "applicants.csv".into()])));
        }
        assert!(lists.usable() == ["other"]);
        let notices = lists.advisories();
        assert_eq!(notices.len(), 1, "{notices:?}");
        let said = format!("{notices:?}");
        assert!(said.contains("Applicants.csv") && said.contains("applicants.csv"), "{said}");
        let name = ListName::parse("applicants").unwrap();
        assert!(lists.require([("p.md", name)]).unwrap_err().contains("same list name"));
    }

    #[test]
    fn a_list_is_folded_deduplicated_and_sorted() {
        let text = "\u{feff}Name;Email\nAda;Ada@Example.org \nBo;bo@example.org\nAda again; ada@example.org\n;\n";
        assert_eq!(parse(text).unwrap().addresses, ["ada@example.org", "bo@example.org"]);
    }

    #[test]
    fn the_report_numbers_rows_as_a_spreadsheet_and_says_what_each_repeats() {
        let report = parse("email,note\nok@example.org,\nnot an address,x\nbare@host,\nOK@example.org,\n").unwrap().report;
        assert_eq!(report.header, Header::Row);
        assert_eq!((report.email_column, report.people), (Some(0), 1));
        assert_eq!(report.rows, [note(3, Reason::NotAddress, None), note(4, Reason::NotAddress, None), note(5, Reason::Repeat, Some(2))]);
    }

    #[test]
    fn a_file_without_a_header_is_a_one_column_list_and_a_blank_file_is_empty() {
        let list = parse("a@example.org\nbad\nb@example.org\na@example.org\n").unwrap();
        assert_eq!(list.addresses, ["a@example.org", "b@example.org"]);
        assert_eq!((list.report.header, list.report.email_column), (Header::Absent, Some(0)));
        assert_eq!(list.report.rows, [note(2, Reason::NotAddress, None), note(4, Reason::Repeat, Some(1))]);
        for blank in ["", "\n\n", " ,\n"] {
            let list = parse(blank).unwrap();
            assert_eq!((list.report.header, list.addresses.len()), (Header::Empty, 0), "{blank:?}");
        }
        assert_eq!(parse("name,mail\nAda,ada@example.org\n"), Err(Unusable::NoEmailColumn));
        assert_eq!(check_list("name\nAda\n").header, Header::Missing);
    }

    #[test]
    fn check_list_reports_the_text_it_is_given_including_over_the_caps() {
        assert_eq!(check_list("email\na@example.org\n").people, 1);
        let big = format!("email\n{}", (0..=MAX_ROWS).map(|i| format!("u{i}@example.org\n")).collect::<String>());
        assert_eq!(check_list(&big).unusable, Some(Unusable::TooManyRows));
        assert_eq!(parse(&big), Err(Unusable::TooManyRows));
        assert_eq!(check_list(&"x".repeat(MAX_BYTES as usize + 1)).unusable, Some(Unusable::TooLarge));
    }

    #[test]
    fn only_named_lists_leave_and_a_page_for_a_missing_or_unusable_list_stops_the_build() {
        let dir = site();
        put(&dir, "applicants.csv", "email\nA@Example.org\n");
        put(&dir, "unused.csv", "email\nb@example.org\n");
        put(&dir, "Staff.csv", "email\n");
        put(&dir, "old.csv", "name\nAda\n");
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
