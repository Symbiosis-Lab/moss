//! A request form's entries, filed as pages in the form's inbox.
//!
//! Each entry in the log becomes one markdown page, written once with
//! `create_new`. The inbox folder is never published; moving a page out of it
//! publishes it. The first entry of a form with no `inbox` declares one.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use moss_core::ast::{FieldKind, FormField, FormShortcode};
use moss_core::i18n::{t, Language};
use serde_json::Value;

use super::{answer, key_of, picks, read_lines, FORM_ENTRIES};
use crate::build::scan::path_collision::folders_in_any_case;
use crate::config::forms::{declared, FormDecl};

const HELD_REASON: &str = "held by the spam check";

/// The inbox, on-hold and rejected folders of one form, as written in the config.
struct Folders {
    inbox: String,
    held: String,
}

/// How far filing got: every entry up to this `seq` has had its turn. Kept
/// apart from the log's own cursor so a filing that fails is retried on the
/// next pull, and a page a person deleted is not filed again.
const FILED: &str = ".moss/data/forms/filed";

/// File each entry past the `filed` mark as a page. The log is read whole: an
/// entry whose key an earlier one already had gets no page.
pub(super) fn file_entries(root: &Path) -> Result<(), String> {
    let records = read_lines(&root.join(FORM_ENTRIES.file)).map_err(|e| e.to_string())?;
    let mark = root.join(FILED);
    // A mark still in the cloud is not a missing one: reading it as 0 would
    // file every entry again, pages a person deleted included.
    let filed: u64 = match crate::build::cloud_readiness::read_to_string_with_materialize_wait(&mark, crate::build::cloud_readiness::INTERACTIVE_DEADLINE) {
        Ok(text) => text.trim().parse().unwrap_or(0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => return Err(format!("{}: {e}", mark.display())),
    };
    let mut done = filed;
    let result = file_past(root, &records, filed, &mut done);
    if done > filed {
        crate::infra::atomic_write::write_atomic(&mark, done.to_string())?;
    }
    result
}

fn file_past(root: &Path, records: &[Value], filed: u64, done: &mut u64) -> Result<(), String> {
    if !records.iter().any(|r| key_of(r, "seq").is_some_and(|seq| seq > filed)) {
        return Ok(());
    }
    let mut decls = declared(root);
    let forms = declared_request_forms(root);
    let mut keys: BTreeMap<&str, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut folders: BTreeMap<&str, Folders> = BTreeMap::new();
    for record in records {
        let (Some(form), Some(seq)) = (record["form"].as_str(), key_of(record, "seq")) else { continue };
        let decl = decls.iter().find(|d| d.name == form).cloned().unwrap_or_else(|| FormDecl { name: form.to_string(), ..FormDecl::default() });
        let shortcode = forms.iter().find(|(name, _)| name == form).map(|(_, s)| s);
        let column = |w: &'_ str| shortcode.and_then(|s| s.field(w)).map_or(w.to_string(), |f| f.name.clone());
        let key: Vec<String> = decl.key.iter().map(|w| normalized(&picks(answer(&record["answers"], &column(w))).join(" "))).collect();
        let refused = key.iter().any(|k| !k.is_empty()) && !keys.entry(form).or_default().insert(key);
        if seq <= filed {
            continue;
        }
        match shortcode {
            _ if refused => {}
            None => log::warn!(target: "deploy", "form entry {seq}: no `:::form {{#{form}}}` in the site's pages, so it has no page; it stays in the log"),
            Some(shortcode) => {
                if !folders.contains_key(form) {
                    let made = ensure_folders(root, &decl, &mut decls)?;
                    folders.insert(form, made);
                }
                let held = record["held"] == true;
                let at = &folders[form];
                let dir = if held { root.join(&at.inbox).join(&at.held) } else { root.join(&at.inbox) };
                let (name, text) = render(shortcode, &decl, record, seq, held);
                create_page(&dir, &name, &text).map_err(|e| e.to_string())?;
            }
        }
        *done = seq;
    }
    Ok(())
}

/// The request forms the site's pages declare, by name, read from the markdown
/// alone so a form is known before any build.
pub(super) fn declared_request_forms(root: &Path) -> Vec<(String, FormShortcode)> {
    let mut found = Vec::new();
    for path in crate::cli::doctor::markdown_files(root) {
        let Ok(Some(text)) = crate::build::cloud_readiness::read_input_if_present(&path) else { continue };
        if !text.contains(":::form") {
            continue;
        }
        let forms = moss_core::ast::forms_recursive(&moss_core::ast::parse(&text));
        found.extend(forms.into_iter().filter_map(|f| Some((f.entry_name()?.to_string(), f))));
    }
    found
}

/// The form's folders, declared in the config first when it has none, and made on disk.
fn ensure_folders(root: &Path, decl: &FormDecl, decls: &mut Vec<FormDecl>) -> Result<Folders, String> {
    let lang = crate::build::site_config::get_site_lang(&root.to_string_lossy()).ok().flatten().map_or(Language::En, |l| Language::from_bcp47_lenient(&l));
    let mut declared = decl.clone();
    if declared.inbox.is_none() {
        let taken = |name: &str| decls.iter().any(|d| d.name != decl.name && d.inbox.as_deref() == Some(name));
        let base = t(lang, "form_inbox");
        let slug = moss_core::slug::generate_slug(&decl.name);
        let first = if taken(base) && !slug.is_empty() { format!("{base}-{slug}") } else { base.to_string() };
        let mut name = first.clone();
        let mut n = 2;
        // A folder that differs only in capitals would be left out of the site with the inbox.
        while root.join(&name).exists() || !folders_in_any_case(root, &name).is_empty() {
            name = format!("{first}-{n}");
            n += 1;
        }
        declared.inbox = Some(name);
        declared.held = Some(t(lang, "form_held").to_string());
        declared.rejected = Some(t(lang, "form_rejected").to_string());
        let (inbox, held, rejected) = (declared.inbox.clone(), declared.held.clone(), declared.rejected.clone());
        crate::vault::config::edit_config(root, |config| {
            let table = crate::vault::config::subtable(crate::vault::config::subtable(config, "forms")?, &decl.name)?;
            for (key, value) in [("inbox", inbox), ("held", held), ("rejected", rejected)] {
                table.insert(key.to_string(), toml::Value::String(value.unwrap_or_default()));
            }
            Ok(())
        })?;
        decls.retain(|d| d.name != decl.name);
        decls.push(declared.clone());
    }
    let inbox = declared.inbox.unwrap_or_default();
    let held = declared.held.unwrap_or_else(|| t(lang, "form_held").to_string());
    let rejected = declared.rejected.unwrap_or_else(|| t(lang, "form_rejected").to_string());
    for dir in [&held, &rejected] {
        fs::create_dir_all(root.join(&inbox).join(dir)).map_err(|e| e.to_string())?;
    }
    Ok(Folders { inbox, held })
}

/// A key value compared by what a person would call the same: trimmed, lowercase, a link without its scheme, `www.` and trailing slash.
fn normalized(value: &str) -> String {
    let v = value.trim().to_lowercase();
    let v = v.strip_prefix("https://").or_else(|| v.strip_prefix("http://")).unwrap_or(&v);
    v.strip_prefix("www.").unwrap_or(v).trim_end_matches('/').to_string()
}

/// The page's file stem and text.
fn render(form: &FormShortcode, decl: &FormDecl, record: &Value, seq: u64, held: bool) -> (String, String) {
    let value = |f: &str| picks(answer(&record["answers"], f)).join("; ");
    let areas: Vec<&FormField> = form.fields.iter().filter(|f| f.kind == FieldKind::Textarea).collect();
    let body_field = if let [only] = areas[..] { Some(only.name.as_str()) } else { None };
    // Contact details never name or title the page: a published page's address and heading would carry them.
    let named = |written: &str| form.field(written).filter(|f| !matches!(f.kind, FieldKind::Email | FieldKind::Tel)).map(|f| f.name.as_str());
    let mut page = String::from("---\n");
    for field in &form.fields {
        // These keys are the page's own.
        let own = ["entry", "reason"].contains(&field.name.as_str());
        if matches!(field.kind, FieldKind::Email | FieldKind::Tel) || body_field == Some(field.name.as_str()) || own {
            continue;
        }
        let shown = if field.kind == FieldKind::Checkbox {
            let items: Vec<String> = picks(answer(&record["answers"], &field.name)).iter().map(|p| text_safe(p)).collect();
            serde_json::to_string(&items).unwrap_or_default()
        } else {
            serde_json::to_string(&text_safe(&value(&field.name))).unwrap_or_default()
        };
        page.push_str(&format!("{}: {shown}\n", field.name));
    }
    // The field that names the file titles the page too, unless the form has its own `title`.
    let titled = decl.title.as_deref().and_then(named).filter(|_| !form.fields.iter().any(|x| x.name == "title"));
    if let Some(text) = titled.map(value).filter(|v| !v.trim().is_empty()) {
        page.push_str(&format!("title: {}\n", serde_json::to_string(&text_safe(&text)).unwrap_or_default()));
    }
    page.push_str(&format!("entry: {seq}\n"));
    if held {
        page.push_str(&format!("reason: \"{HELD_REASON}\"\n"));
    }
    page.push_str("---\n");
    if let Some(body) = body_field {
        page.push('\n');
        page.push_str(&body_text(&value(body)));
        page.push('\n');
    }
    let wanted: Vec<&str> = match &decl.title {
        Some(title) => vec![title.as_str()],
        None => decl.key.iter().map(String::as_str).collect(),
    }
    .into_iter()
    .filter_map(named)
    .collect();
    let from = wanted.iter().map(|f| value(f)).collect::<Vec<_>>().join(" ");
    let slug = if from.chars().any(char::is_alphanumeric) { moss_core::slug::generate_slug(&from).chars().take(60).collect::<String>().trim_end_matches('-').to_string() } else { format!("entry-{seq}") };
    let day = record.get("receivedAt").and_then(Value::as_i64).and_then(|s| chrono::DateTime::from_timestamp(s, 0)).map_or_else(|| "1970-01-01".to_string(), |d| d.format("%Y-%m-%d").to_string());
    (format!("{day}-{slug}"), page)
}

/// Visitor text is text: no markup survives.
fn text_safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A body line that would open a moss block is written with its colons escaped.
fn body_text(s: &str) -> String {
    text_safe(s)
        .lines()
        .map(|line| {
            let rest = line.trim_start();
            let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            if rest.starts_with(":::") { format!("{indent}\\{rest}") } else { line.to_string() }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Write `<stem>.md`, or the first free `<stem>-2.md`, never over a file.
fn create_page(dir: &Path, stem: &str, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.md") } else { format!("{stem}-{n}.md") };
        // allow:raw_write a new page: create_new refuses to touch a file that is there
        match OpenOptions::new().write(true).create_new(true).open(dir.join(name)) {
            Ok(mut file) => return file.write_all(text.as_bytes()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
