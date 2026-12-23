//! A request form's entries, filed as pages in the form's inbox.
//!
//! Only selected answers enter a Markdown page, written once with
//! a no-clobber link. The inbox folder is never published; moving a page out of it
//! publishes it. The first eligible entry declares an inbox if needed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use moss_core::ast::{FieldKind, FormField, FormShortcode};
use moss_core::i18n::{t, Language};
use serde_json::Value;

use super::{answer, key_of, picks, FORM_ENTRIES};
use crate::build::cloud_readiness::read_input_if_present;
use crate::build::scan::path_collision::folders_in_any_case;
use crate::infra::atomic_write::{write_atomic, write_private_atomic};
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

const PENDING: &str = ".moss/data/forms/pending";

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    previous: u64,
    seq: u64,
    archive: String,
    stage: String,
}

impl Intent {
    fn stage_path(&self, root: &Path) -> std::path::PathBuf {
        root.join(".moss/data/forms").join(format!(".filing-{}", self.stage))
    }

    fn clear_stage(&self, root: &Path) -> Result<(), String> {
        let path = self.stage_path(root);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if crate::build::icloud::is_definitely_absent(&path, &e) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn fingerprint(site: &str, record: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(site.as_bytes());
    digest.update(b"\n");
    digest.update(record.to_string().as_bytes());
    format!("{digest:x}", digest = digest.finalize())
}

/// A second fetch may fail after the first page is durable. Establish
/// the starting cursor before that append, never from the next pull's count.
pub(super) fn begin_archive(log: &Path) -> std::io::Result<()> {
    if let Some(file) = super::open_stream(log)? {
        if file.metadata()?.len() != 0 {
            return Err(std::io::Error::other("No complete entry found in .moss/data/forms/entries.jsonl. Back up the archive and restore the damaged record before pulling again."));
        }
    }
    let mark = log.with_file_name("filed");
    let pending = log.with_file_name("pending");
    if read_input_if_present(&pending)?.is_some() {
        return Err(std::io::Error::other("Check the pending form entry before starting an archive."));
    }
    match read_input_if_present(&mark)? {
        None => write_atomic(&mark, "0").map_err(std::io::Error::other),
        Some(value) if value.trim() == "0" => Ok(()),
        Some(_) => Err(std::io::Error::other("The filing cursor has no matching form archive.")),
    }
}

fn checkpoint(root: &Path, site: &str, records: &[Value]) -> Result<u64, String> {
    let mark = root.join(FILED);
    let pending = root.join(PENDING);
    let read = |p: &Path| read_input_if_present(p).map_err(|e| e.to_string());
    let intent = read(&pending)?;
    let invalid = || "Check the form archive and filing cursor before retrying.".to_string();
    let filed: u64 = match read(&mark)? {
        Some(text) => text.trim().parse().map_err(|_| invalid())?,
        None if intent.is_none() && records.is_empty() => 0,
        None => return Err(invalid()),
    };
    if filed > 0 && !records.iter().any(|r| key_of(r, "seq") == Some(filed)) {
        return Err(invalid());
    }
    if let Some(text) = intent {
        let intent: Intent = serde_json::from_str(&text).map_err(|_| invalid())?;
        let at = records.iter().position(|r| key_of(r, "seq") == Some(intent.seq)).ok_or_else(invalid)?;
        let previous = at.checked_sub(1).and_then(|i| key_of(&records[i], "seq")).unwrap_or(0);
        if uuid::Uuid::parse_str(&intent.stage).is_err() || previous != intent.previous || intent.archive != fingerprint(site, &records[at]) {
            return Err(invalid());
        }
        if filed != intent.previous && filed != intent.seq {
            return Err(invalid());
        }
        intent.clear_stage(root)?;
        // A file's absence cannot tell us whether a person moved or deleted it.
        if filed != intent.seq {
            return Err(format!("Filing interrupted at entry {}. Check the archive and page history before recovering .moss/data/forms/pending.", intent.seq));
        }
        fs::remove_file(&pending).map_err(|e| e.to_string())?;
    }
    Ok(filed)
}

/// Validate the whole log before advancing past a missing or damaged row.
fn entries(root: &Path) -> Result<Vec<Value>, String> {
    let text = read_input_if_present(&root.join(FORM_ENTRIES.file)).map_err(|e| e.to_string())?.unwrap_or_default();
    let mut last = 0;
    text.lines().enumerate().map(|(i, line)| {
        let invalid = || format!("Invalid form entry at line {}", i + 1);
        let record: Value = serde_json::from_str(line).map_err(|_| invalid())?;
        last = key_of(&record, "seq").filter(|&seq| seq > last).ok_or_else(invalid)?;
        record["form"].as_str().filter(|name| !name.is_empty()).ok_or_else(invalid)?;
        Ok(record)
    }).collect()
}

pub(super) fn file_entries(root: &Path, site: &str) -> Result<(), String> {
    let records = entries(root)?;
    let mark = root.join(FILED);
    let mut filed = checkpoint(root, site, &records)?;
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
                let dir = if held { root.join(&at.inbox).join(&at.held) } else { root.join(&at.inbox) };
                let intent = Intent { previous: filed, seq, archive: fingerprint(site, record), stage: uuid::Uuid::new_v4().to_string() };
                create_page(root, &intent, &dir, &name, &text)?;
                write_atomic(&mark, seq.to_string())?;
                filed = seq;
                fs::remove_file(root.join(PENDING)).map_err(|e| e.to_string())?;
                continue;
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
        let text = crate::build::cloud_readiness::read_input_if_present(&path)
            .map_err(|e| e.to_string())?.ok_or_else(|| format!("Cannot read {}", path.display()))?;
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
    for relative in [&inbox, &held, &rejected] {
        if relative.contains('\\') || crate::config::logical_folder(relative).as_ref() != Some(relative) {
            return Err(format!("Invalid form folder {relative}"));
        }
    }
    for dir in [&held, &rejected] {
        let mut path = root.to_path_buf();
        for part in Path::new(&inbox).iter().chain(Path::new(dir).iter()) {
            path.push(part);
            if path.is_symlink() {
                return Err(format!("Cannot file entries through {}", path.display()));
            }
        }
    }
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
    for ch in text_safe(s).chars() {
        match ch {
            '[' | ']' | '{' | '}' | ':' | '`' | '#' | '*' | '_' | '~' | '|' | '$' | '!' | '\\' | '-' | '+' | '=' =>
                out.push_str(&format!("&#{};", ch as u32)),
            _ => out.push(ch),
        }
    }
    out
}

/// Link a complete private file into place. A filesystem without hard links
/// must fail rather than replace a page created by another writer.
fn create_page(root: &Path, intent: &Intent, dir: &Path, stem: &str, text: &str) -> Result<(), String> {
    let pending = root.join(PENDING);
    let stage = intent.stage_path(root);
    write_private_atomic(&pending, serde_json::to_vec(intent).map_err(|e| e.to_string())?)?;
    write_private_atomic(&stage, text).inspect_err(|_| {
        let _ = fs::remove_file(&pending);
    })?;
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.md") } else { format!("{stem}-{n}.md") };
        match fs::hard_link(&stage, dir.join(name)) {
            Ok(()) => return intent.clear_stage(root),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                intent.clear_stage(root)?;
                if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::Unsupported | std::io::ErrorKind::CrossesDevices) {
                    fs::remove_file(&pending).map_err(|err| err.to_string())?;
                }
                return Err(e.to_string());
            }
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_filing_never_infers_delivery_from_the_page_or_stage() {
        for state in ["before", "missing", "edited", "moved", "deleted", "committed"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let entry = serde_json::json!({"form":"test","seq":7,"fields":[{"name":"topic","type":"text"}],"answers":{"topic":"Art"}});
            let intent = Intent { previous: 0, seq: 7, archive: fingerprint("site", &entry), stage: uuid::Uuid::new_v4().to_string() };
            super::super::append_lines(&root.join(FORM_ENTRIES.file), &[entry]).unwrap();
            write_atomic(&root.join(FILED), "0").unwrap();
            let dir = root.join("Inbox");
            fs::create_dir(&dir).unwrap();
            let page = dir.join("art.md");
            if state == "before" || state == "missing" {
                write_private_atomic(&root.join(PENDING), serde_json::to_vec(&intent).unwrap()).unwrap();
                if state == "before" {
                    write_private_atomic(&intent.stage_path(root), "never promote this").unwrap();
                }
            } else {
                create_page(root, &intent, &dir, "art", "complete page").unwrap();
                assert_eq!(fs::read_to_string(&page).unwrap(), "complete page");
                fs::hard_link(&page, intent.stage_path(root)).unwrap();
                match state {
                    "moved" => fs::rename(&page, root.join("moved.md")).unwrap(),
                    "deleted" => fs::remove_file(&page).unwrap(),
                    "edited" => fs::write(&page, "edited").unwrap(),
                    _ => write_atomic(&root.join(FILED), "7").unwrap(),
                }
            }
            assert!(file_entries(root, "another-site").is_err());
            assert!(root.join(PENDING).exists());
            let committed = state == "committed";
            assert_eq!(file_entries(root, "site").is_ok(), committed, "{state}");
            assert_eq!(root.join(PENDING).exists(), !committed);
            assert_eq!(fs::read_to_string(root.join(FILED)).unwrap(), if committed { "7" } else { "0" });
            assert!(!intent.stage_path(root).exists());
            assert_eq!(fs::read_dir(&dir).unwrap().count(), usize::from(committed || state == "edited"));
            if state == "edited" { assert_eq!(fs::read_to_string(&page).unwrap(), "edited"); }
            if state == "moved" { assert_eq!(fs::read_to_string(root.join("moved.md")).unwrap(), "complete page"); }
        }
    }
}
