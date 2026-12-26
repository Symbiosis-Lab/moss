//! A request form's entries, filed as pages in the form's inbox.
//!
//! Only selected answers enter a Markdown page, written once and never over
//! another file. The inbox folder is never published; moving a page out of it
//! publishes it. The first eligible entry declares an inbox if needed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use moss_core::ast::{FieldKind, FormField, FormShortcode};
use moss_core::i18n::{t, Language};
use serde_json::Value;

use super::{answer, key_of, picks, read_lines, FORM_ENTRIES};
use crate::build::cloud_readiness::read_input_if_present;
use crate::build::scan::path_collision::{folders_in_any_case, on_disk};
use crate::infra::atomic_write::{create_complete, write_atomic};
use crate::config::forms::{declared, FormDecl};

const HELD_REASON: &str = "held by the spam check";

/// The inbox, on-hold and rejected folders of one form, as written in the config.
struct Folders {
    inbox: PathBuf,
    held: PathBuf,
}

/// How far filing got: every entry up to this `seq` has had its turn. Kept
/// apart from the log's own cursor so a filing that fails is retried on the
/// next pull, and a page a person deleted is not filed again.
const FILED: &str = ".moss/data/forms/filed";

/// A missing mark means nothing was filed yet. One that cannot be read is an
/// error: taking it for 0 would file again every page a person deleted.
fn filed_to(mark: &Path) -> Result<u64, String> {
    match read_input_if_present(mark).map_err(|e| e.to_string())? {
        Some(text) => text.trim().parse().map_err(|_| format!("{} holds no number", mark.display())),
        None => Ok(0),
    }
}

pub(super) fn file_entries(root: &Path) -> Result<(), String> {
    let records = read_lines(&root.join(FORM_ENTRIES.file)).map_err(|e| e.to_string())?;
    let mark = root.join(FILED);
    let mut filed = filed_to(&mark)?;
    if !records.iter().any(|r| key_of(r, "seq").is_some_and(|seq| seq > filed)) {
        return Ok(());
    }
    let mut decls = declared(root)?;
    let forms = if decls.iter().any(|d| !d.publish_fields.is_empty()) {
        declared_request_forms(root)?
    } else {
        BTreeMap::new()
    };
    let mut keys: BTreeMap<&str, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut folders: BTreeMap<&str, Folders> = BTreeMap::new();
    for record in &records {
        let (Some(form), Some(seq)) = (record["form"].as_str(), key_of(record, "seq")) else { continue };
        let Some(decl) = decls.iter().find(|d| d.name == form) else {
            if seq > filed {
                write_atomic(&mark, seq.to_string())?;
                filed = seq;
            }
            continue;
        };
        let shortcode = forms.get(form).and_then(Option::as_ref);
        let column = |w: &'_ str| shortcode.and_then(|s| s.field(w)).map_or(w.to_string(), |f| f.name.clone());
        let key: Vec<String> = decl.key.iter().map(|w| normalized(&picks(answer(&record["answers"], &column(w))).join(" "))).collect();
        let refused = key.iter().any(|k| !k.is_empty()) && !keys.entry(form).or_default().insert(key);
        if seq <= filed {
            continue;
        }
        if !refused {
            let selected = shortcode.and_then(|s| decl.selected_fields(s)).and_then(|fields| project(fields, record));
            if let Some(answers) = selected {
                let held = record["held"] == true;
                let (name, text) = render(&answers, decl, record["receivedAt"].as_i64(), seq, held);
                if !folders.contains_key(form) {
                    let made = ensure_folders(root, decl.clone(), &mut decls)?;
                    folders.insert(form, made);
                }
                let at = &folders[form];
                create_page(if held { &at.held } else { &at.inbox }, &name, &text)?;
            } else if !decl.publish_fields.is_empty() {
                log::warn!(target: "deploy", "Form entry {seq} stays in the archive. Check the form name, publish_fields and recorded field types.");
            }
        }
        write_atomic(&mark, seq.to_string())?;
        filed = seq;
    }
    Ok(())
}

/// The request forms the site's pages declare, by name, read from the markdown
/// alone so a form is known before any build.
fn declared_request_forms(root: &Path) -> Result<BTreeMap<String, Option<FormShortcode>>, String> {
    let mut found = BTreeMap::new();
    for path in crate::cli::doctor::markdown_paths(root) {
        let path = path.map_err(|e| e.to_string())?;
        let text = read_input_if_present(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?.ok_or_else(|| format!("Cannot read {}", path.display()))?;
        if !text.contains(":::form") {
            continue;
        }
        let doc = moss_core::ast::parse(&text);
        for form in moss_core::ast::forms_recursive(&doc) {
            let Some(name) = form.entry_name() else { continue };
            // A duplicate form name is ambiguous even if the first declaration looks safe.
            found.entry(name.to_owned()).and_modify(|previous| *previous = None).or_insert(Some(form));
        }
    }
    Ok(found)
}

struct Answer<'a> {
    field: &'a FormField,
    values: Vec<String>,
}

/// Neither historical spelling aliases nor a later change of field type
/// authorizes a stored answer. Older entries without types stay private.
fn project<'a>(fields: Vec<&'a FormField>, record: &Value) -> Option<Vec<Answer<'a>>> {
    let stored = record["fields"].as_array()?;
    let answers = record["answers"].as_object()?;
    fields.into_iter().map(|field| {
        let mut same = stored.iter().filter(|v| super::stored_field(v).is_some_and(|(id, _)| id == field.name));
        let original = same.next()?;
        if same.next().is_some() || original.get("other_of").is_some()
            || original["type"] != serde_json::to_value(field.kind).ok()? {
            return None;
        }
        let values = match answers.get(&field.name) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(items)) if field.kind == FieldKind::Checkbox =>
                items.iter().map(|v| v.as_str().map(String::from)).collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        Some(Answer { field, values })
    }).collect()
}

/// The form's folders, declared in the config first when it has none, and made on disk.
fn ensure_folders(root: &Path, mut declared: FormDecl, decls: &mut Vec<FormDecl>) -> Result<Folders, String> {
    let lang = crate::build::site_config::get_site_lang(&root.to_string_lossy()).ok().flatten().map_or(Language::En, |l| Language::from_bcp47_lenient(&l));
    if declared.inbox.is_none() {
        let taken = |name: &str| decls.iter().any(|d| d.name != declared.name && d.inbox.as_deref() == Some(name));
        let base = t(lang, "form_inbox");
        let slug = moss_core::slug::generate_slug(&declared.name);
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
            let table = crate::vault::config::subtable(crate::vault::config::subtable(config, "forms")?, &declared.name)?;
            for (key, value) in [("inbox", inbox), ("held", held), ("rejected", rejected)] {
                table.insert(key.to_string(), toml::Value::String(value.unwrap_or_default()));
            }
            Ok(())
        })?;
        decls.retain(|d| d.name != declared.name);
        decls.push(declared.clone());
    }
    let inbox = declared.inbox.unwrap_or_default();
    let held = declared.held.unwrap_or_else(|| t(lang, "form_held").to_string());
    let rejected = declared.rejected.unwrap_or_else(|| t(lang, "form_rejected").to_string());
    // The scan's reading of the setting, or entries would be filed outside the folder it leaves out.
    let folder = |parent: &Path, written: &str| match crate::config::logical_folder(written) {
        Some(logical) if !written.contains('\\') && !Path::new(written).components().any(|c| c == Component::ParentDir) => Ok(on_disk(parent, &logical)),
        _ => Err(format!("Invalid form folder {written}")),
    };
    let inbox = folder(root, &inbox)?;
    let held = folder(&inbox, &held)?;
    let rejected = folder(&inbox, &rejected)?;
    for dir in [&held, &rejected] {
        if let Some(link) = dir.ancestors().take_while(|p| *p != root).find(|p| p.is_symlink()) {
            return Err(format!("Cannot file entries through {}", link.display()));
        }
    }
    for dir in [&held, &rejected] {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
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
fn render(answers: &[Answer<'_>], decl: &FormDecl, received: Option<i64>, seq: u64, held: bool) -> (String, String) {
    let value = |id: &str| answers.iter().find(|a| a.field.name == id).map(|a| a.values.join("; "));
    let mut areas = answers.iter().filter(|a| a.field.kind == FieldKind::Textarea);
    let body = areas.next().filter(|_| areas.next().is_none());
    let mut page = String::from("---\n");
    for a in answers {
        if body.is_some_and(|b| b.field.name == a.field.name) {
            continue;
        }
        let shown = if a.field.kind == FieldKind::Checkbox {
            serde_json::json!(a.values.iter().map(|p| text_safe(p)).collect::<Vec<_>>())
        } else {
            serde_json::json!(text_safe(&a.values.join("; ")))
        };
        page.push_str(&format!("{}: {shown}\n", a.field.name));
    }
    let title = decl.title.as_deref().and_then(value).filter(|s| !s.trim().is_empty());
    if let Some(text) = title.as_ref().filter(|_| value("title").is_none()) {
        page.push_str(&format!("title: {}\n", serde_json::json!(text_safe(text))));
    }
    page.push_str(&format!("entry: {seq}\n"));
    if held {
        page.push_str(&format!("reason: \"{HELD_REASON}\"\n"));
    }
    page.push_str("---\n");
    if let Some(a) = body {
        page.push('\n');
        page.push_str(&body_text(&a.values.join("; ")));
        page.push('\n');
    }
    let from = if decl.title.is_some() {
        title.unwrap_or_default()
    } else {
        decl.key.iter().filter_map(|id| value(id)).collect::<Vec<_>>().join(" ")
    };
    let slug = moss_core::slug::generate_slug(&from).chars().take(60).collect::<String>();
    let slug = if from.chars().any(char::is_alphanumeric) && !slug.is_empty() {
        slug.trim_end_matches('-').to_string()
    } else {
        format!("entry-{seq}")
    };
    let day = received.and_then(|s| chrono::DateTime::from_timestamp(s, 0)).map_or_else(|| "1970-01-01".to_string(), |d| d.format("%Y-%m-%d").to_string());
    (format!("{day}-{slug}"), page)
}

/// Visitor text is text: no markup survives.
fn text_safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Character references survive the source-level embed and shortcode passes
/// and render as literal punctuation in Markdown.
fn body_text(s: &str) -> String {
    let mut out = String::new();
    let mut opening = true;
    for ch in text_safe(s).chars() {
        // These open a list, a rule or a block only at the start of a line.
        let opens = opening && matches!(ch, '-' | '+' | '=' | ':');
        if opens || matches!(ch, '[' | ']' | '{' | '}' | '`' | '#' | '*' | '_' | '~' | '|' | '$' | '\\') {
            out.push_str(&format!("&#{};", ch as u32));
        } else {
            out.push(ch);
        }
        opening = ch == '\n' || opening && (opens || ch.is_whitespace());
    }
    out
}

/// Write `<stem>.md`, or the first free `<stem>-2.md`, never over a file. A page
/// with these very bytes, `entry:` included, is this entry's own from a pull
/// that stopped before the mark was written.
fn create_page(dir: &Path, stem: &str, text: &str) -> Result<(), String> {
    for n in 1.. {
        let path = dir.join(if n == 1 { format!("{stem}.md") } else { format!("{stem}-{n}.md") });
        match create_complete(&path, |file| file.write_all(text.as_bytes())) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map_err(|e| format!("{}: {e}", path.display())),
        }
        match read_input_if_present(&path) {
            Ok(Some(there)) if there == text => return Ok(()),
            Err(e) if e.kind() != ErrorKind::InvalidData => return Err(format!("{}: {e}", path.display())),
            _ => {}
        }
    }
    unreachable!()
}
