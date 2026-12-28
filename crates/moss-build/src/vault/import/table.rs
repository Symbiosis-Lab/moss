//! A table (CSV or TSV, a file or a spreadsheet's export address) imported as
//! one page per row: the title from one column, every other column as
//! frontmatter under its lowercased name. A row's `origin:` is the table's
//! address with the row's key in its query, so a re-import finds the page it
//! wrote; the table's columns then replace that page's values, and its body
//! stays as the author left it.
use std::{collections::{HashMap, HashSet}, path::Path};
use moss_core::{fields::{FieldDecl, FieldKind, PageFormat}, frontmatter::FieldEdit};
use serde_yaml::{Mapping, Value};
use super::items::{write_items, Progress};
use super::scrape::{run::ScrapeResult, writer::{origin_key, sanitize_filename, PendingPage}};
use super::source::{ImportResult, ImportSession};

/// The columns that name a row, by header: its title (default the first
/// column), and the key a re-import finds its page by (default the title).
#[derive(Debug, Clone, Default)]
pub struct TableColumns {
    pub title: Option<String>,
    pub key: Option<String>,
}

/// The cell separator when `source` names a table: a `.csv` or `.tsv` file or
/// address, or an address whose `format` or `output` asks for one (a Google
/// Sheet's export or publish link).
pub(crate) fn table_delimiter(source: &str) -> Option<char> {
    let by_name = |name: &str| match name.to_ascii_lowercase().as_str() {
        "csv" => Some(','),
        "tsv" => Some('\t'),
        _ => None,
    };
    let Ok(url) = url::Url::parse(source) else {
        return Path::new(source).extension().and_then(|e| by_name(&e.to_string_lossy()));
    };
    let asked = url.query_pairs().find(|(k, _)| k == "format" || k == "output").and_then(|(_, v)| by_name(&v));
    asked.or_else(|| url.path().rsplit_once('.').and_then(|(_, ext)| by_name(ext)))
}

/// A header as a frontmatter key: trimmed, lowercased, spaces as `_`.
fn column_key(header: &str) -> String {
    header.split_whitespace().collect::<Vec<_>>().join("_").to_lowercase()
}

/// What the site says its fields hold, read from its `.moss/config.toml`.
#[derive(Default)]
struct SiteFields {
    decls: Vec<FieldDecl>,
    name_lists: Vec<String>,
    lang: String,
}

impl SiteFields {
    fn read(root: &Path) -> Self {
        let Ok(Some(text)) = crate::build::site_config::read_managed_toml_no_wait(&crate::moss_paths::MossPaths::new(root).config()) else { return Self::default() };
        let Ok(cfg) = crate::config::ConfigFile::parse(&text) else { return Self::default() };
        Self {
            decls: cfg.field_decls().0,
            name_lists: moss_core::terms::config::declared_name_list_fields(&cfg.terms_kinds()).0,
            lang: cfg.site_lang().unwrap_or("en").to_string(),
        }
    }

    fn declares(&self, key: &str) -> bool {
        moss_core::schema_fields::builtin_field(key).is_some()
            || self.name_lists.iter().any(|f| f == key)
            || self.decls.iter().any(|d| d.name == key)
    }

    /// A cell as the value its column holds, `None` when empty. A name list
    /// splits on `;`; a declared or built-in field's value is written as its
    /// type, and kept as written when it fails, with the problem reported.
    fn value(&self, key: &str, cell: &str, row: usize, report: &mut Vec<String>) -> Option<Value> {
        if cell.is_empty() {
            return None;
        }
        if self.name_lists.iter().any(|f| f == key) {
            return Some(Value::Sequence(cell.split(';').map(str::trim).filter(|n| !n.is_empty()).map(|n| Value::String(n.into())).collect()));
        }
        use moss_core::schema::FieldType;
        let decl = self.decls.iter().find(|d| d.name == key);
        let builtin = moss_core::schema_fields::builtin_field(key).map(|f| f.field_type.clone());
        let (number, boolean) = match (decl, builtin) {
            (Some(decl), _) => (matches!(decl.kind, FieldKind::Number | FieldKind::Count), false),
            (None, Some(FieldType::Number | FieldType::Integer)) => (true, false),
            (None, Some(FieldType::Boolean)) => (false, true),
            (None, _) => return Some(Value::String(cell.into())),
        };
        let decimal = crate::i18n::Language::from_code(&self.lang).map_or(moss_core::fields::DecimalMark::Point, moss_core::fields::text::decimal_mark);
        let written = cell.replace(if decimal == moss_core::fields::DecimalMark::Comma { ',' } else { '.' }, ".");
        let typed = if number {
            written.parse::<i64>().map(Value::from).or_else(|_| written.parse::<f64>().map(Value::from)).ok()
        } else if boolean {
            ["true", "false"].iter().find(|b| cell.eq_ignore_ascii_case(b)).map(|b| Value::Bool(*b == "true"))
        } else {
            None
        };
        let problem = match decl {
            Some(decl) => {
                let value = typed.clone().unwrap_or_else(|| Value::String(cell.into()));
                serde_json::to_value(&value).map_err(|e| e.to_string())
                    .and_then(|json| moss_core::fields::parse_value(decl, &json, PageFormat { lang: &self.lang, decimal })).err()
            }
            None => typed.is_none().then(|| format!("expected {}", if boolean { "true or false" } else { "a number" })),
        };
        if let Some(problem) = problem {
            report.push(format!("Row {row}, {key}: {problem}"));
        }
        Some(typed.unwrap_or_else(|| Value::String(cell.into())))
    }
}

/// Write one page per row of `text` into `folder`. `address` is where the
/// table came from: its export address, or `file:///<file name>` for a file.
pub(crate) fn import(
    text: &str, delimiter: char, address: &url::Url, folder: &Path, columns: &TableColumns,
    session: &mut ImportSession, progress: Progress<'_>,
) -> Result<ImportResult, String> {
    let table = moss_core::csv_table::read_table(text, delimiter);
    if let Some(line) = table.unclosed_quote {
        return Err(format!("The table has a quote on line {line} that never closes."));
    }
    let records = table.rows;
    let (header, rows) = records.split_first().ok_or("The table has no header row.")?;
    let keys: Vec<String> = header.iter().map(|h| column_key(h)).collect();
    let column = |name: &str, flag: &str| keys.iter().position(|k| *k == column_key(name)).ok_or(format!("The table has no column \"{name}\" for {flag}."));
    let title_col = columns.title.as_deref().map_or(Ok(0), |name| column(name, "--title"))?;
    let key_col = columns.key.as_deref().map_or(Ok(title_col), |name| column(name, "--key"))?;
    // The import's own files go in the site `folder` is in, never into a subfolder,
    // where a `.moss/` would start a second site.
    let site_root = crate::vault_root::VaultRoot::containing(folder);
    let root = site_root.path();
    let within: String = crate::vault_root::resolve_input(folder).strip_prefix(root).map_or_else(|_| String::new(), |sub| {
        sub.components().map(|part| format!("{}/", urlencoding::encode(&part.as_os_str().to_string_lossy()))).collect()
    });
    let site = SiteFields::read(root);
    let held = session.pages(root);
    let mut report: Vec<String> = keys.iter().zip(header).enumerate()
        .filter(|(i, (key, _))| *i != title_col && !key.is_empty() && !site.declares(key))
        .map(|(_, (key, header))| format!("Column \"{}\" is written as text; to give it a type, add [fields.{key}] with type = \"text\" (or another type) to .moss/config.toml.", header.trim()))
        .collect();
    let (mut pages, mut replaced, mut origins) = (Vec::new(), Vec::new(), HashSet::new());
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        let line = index + 2;
        let cell = |i: usize| row.get(i).map_or("", |c| c.trim());
        let title = cell(title_col);
        if title.is_empty() {
            report.push(format!("Row {line} has no title; skipped."));
            continue;
        }
        let repeat = seen.entry(cell(key_col)).and_modify(|n| *n += 1).or_insert(1);
        let mut origin = address.clone();
        origin.query_pairs_mut().append_pair("row", cell(key_col));
        if *repeat > 1 {
            origin.query_pairs_mut().append_pair("n", &repeat.to_string());
        }
        let mut fields = Mapping::new();
        let mut edits = vec![FieldEdit::Set { key: "title".into(), value: Value::String(title.into()) }];
        fields.insert("title".into(), title.into());
        for (i, key) in keys.iter().enumerate().filter(|(i, key)| *i != title_col && !key.is_empty()) {
            match site.value(key, cell(i), line, &mut report) {
                Some(value) => {
                    fields.insert(key.as_str().into(), value.clone());
                    edits.push(FieldEdit::Set { key: key.clone(), value });
                }
                None => edits.push(FieldEdit::Remove { key: key.clone() }),
            }
        }
        fields.insert("origin".into(), origin.as_str().into());
        if let Some(path) = held.path_of(origin.as_str()) {
            replaced.push((path.to_string(), edits));
        }
        origins.extend(origin_key(origin.as_str()));
        let name = Some(sanitize_filename(title)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("row-{line}"));
        let yaml = serde_yaml::to_string(&fields).map_err(|e| e.to_string())?;
        pages.push(PendingPage::new(&format!("https://import.invalid/{within}{}?row={line}", urlencoding::encode(&name)), &format!("---\n{yaml}---\n"))?);
    }
    if seen.values().any(|n| *n > 1) {
        report.push("Some rows share a key with an earlier row, so a re-import finds them by their order; name a column of unique values with --key.".into());
    }
    let mut prefix = address.clone();
    prefix.query_pairs_mut().append_pair("row", "");
    let prefix = origin_key(prefix.as_str()).unwrap_or_default();
    let mut gone: Vec<&str> = held.under(&prefix).filter(|(key, _)| !origins.contains(*key)).map(|(_, path)| path).collect();
    gone.sort_unstable();
    if !gone.is_empty() {
        report.push(format!("Rows no longer in the table; their pages are kept: {}.", gone.join(", ")));
    }
    for (path, edits) in &replaced {
        crate::build::cloud_readiness::rewrite_input(&root.join(path), |bytes| {
            let page = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            let edited = moss_core::frontmatter::edit_fields(page, edits)?;
            Ok((edited != page).then_some(edited))
        }).map_err(|e| format!("Cannot update {path}: {e}"))?;
    }
    let (result, _) = write_items(root, None, held, &pages, Vec::new(), report, ScrapeResult::default())?;
    super::items::pages_ready(&result.scrape, progress);
    Ok(result)
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
