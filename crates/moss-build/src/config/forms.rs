//! `[forms.<name>]` tables: a request form's inbox folders and how its entries become pages.

use std::path::Path;

use moss_core::ast::{FieldKind, FormField, FormShortcode};

/// The keys a `[forms.<name>]` table may set.
pub(super) const KEYS: &[&str] = &["inbox", "held", "rejected", "key", "title", "publish_fields"];

/// One `[forms.<name>]` table; every key is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormDecl {
    pub name: String,
    pub inbox: Option<String>,
    pub held: Option<String>,
    pub rejected: Option<String>,
    pub key: Vec<String>,
    pub title: Option<String>,
    pub publish_fields: Vec<String>,
}

impl FormDecl {
    /// Resolve the entire list by wire ID. Label matching and historical aliases
    /// belong to private review, where a guess cannot publish a different answer.
    pub fn selected_fields<'a>(&self, form: &'a FormShortcode) -> Option<Vec<&'a FormField>> {
        if !form.well_formed || self.publish_fields.is_empty() || form.entry_name() != Some(self.name.as_str()) {
            return None;
        }
        let mut seen = std::collections::BTreeSet::new();
        self.publish_fields.iter().map(|id| {
            let mut matches = form.fields.iter().filter(|f| f.name == *id);
            let field = matches.next()?;
            if matches.next().is_some() || !seen.insert(id)
                || matches!(field.kind, FieldKind::Email | FieldKind::Tel)
                || matches!(id.as_str(), "entry" | "reason" | "source_url" | "also" | "weight")
                || id.ends_with("_other")
                || !id.chars().all(|c| c.is_alphanumeric() || c == '_')
                || (!matches!(id.as_str(), "title" | "description") && moss_core::schema_fields::builtin_field(id).is_some())
            {
                return None;
            }
            Some(field)
        }).collect()
    }
}

fn selection(value: &toml::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|v| v.as_str().map(String::from)).collect()
}

pub(super) fn parse_forms(forms: Option<&toml::Value>) -> Vec<FormDecl> {
    let Some(table) = forms.and_then(|v| v.as_table()) else { return Vec::new() };
    table
        .iter()
        .filter_map(|(name, value)| {
            let t = value.as_table()?;
            let text = |key: &str| t.get(key).and_then(|v| v.as_str()).map(String::from);
            let folder = |key: &str| text(key).filter(|name| is_plain_folder(name));
            let key = t.get("key").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
            Some(FormDecl {
                name: name.clone(),
                inbox: text("inbox"),
                held: folder("held"),
                rejected: folder("rejected"),
                key,
                title: text("title"),
                publish_fields: t.get("publish_fields").and_then(selection).unwrap_or_default(),
            })
        })
        .collect()
}

/// Filing must retry an unreadable config instead of consuming the entries.
pub(crate) fn declared(site_root: &Path) -> Result<Vec<FormDecl>, String> {
    let path = crate::moss_paths::MossPaths::new(site_root).config();
    let Some(text) = crate::build::site_config::read_managed_toml(&path)? else { return Ok(Vec::new()) };
    let parsed = super::ConfigFile::parse(&text)?;
    if let Some(version) = parsed.schema_version_ahead() {
        return Err(format!("Cannot file form entries with newer config version {version}"));
    }
    Ok(parsed.forms())
}

/// `held` and `rejected` live inside the inbox, so each is one folder name:
/// `../Notes` or an absolute path would file entries where they are published.
fn is_plain_folder(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(_)), None))
}

/// One note per `[forms.<name>]` key the build does not read, so a mistyped
/// `inbx` is told rather than silently leaving the inbox published, and one per
/// `held` or `rejected` that is not a single folder name.
pub(super) fn notes(forms: Option<&toml::Value>) -> Vec<String> {
    let Some(table) = forms.and_then(|v| v.as_table()) else { return Vec::new() };
    table
        .iter()
        .filter_map(|(name, value)| Some((name, value.as_table()?)))
        .flat_map(|(name, t)| {
            let unlisted = (t.contains_key("inbox") && !t.contains_key("publish_fields"))
                .then(|| format!("[forms.{name}] has an inbox but no publish_fields in .moss/config.toml. New entries stay in the archive until publish_fields names the answers a page may hold."));
            unlisted.into_iter().chain(t.iter().filter_map(move |(key, value)| {
                if !KEYS.contains(&key.as_str()) {
                    let near = crate::config::site_settings::nearest_known_key(key, KEYS).map_or(String::new(), |k| format!("; did you mean \"{k}\"?"));
                    return Some(format!("[forms.{name}] has an unknown key \"{key}\" (forms.{name}.{key}) in .moss/config.toml{near}"));
                }
                if key == "publish_fields" && selection(value).is_none() {
                    return Some(format!("[forms.{name}] publish_fields must be a list of field names. Entries stay in the archive."));
                }
                let folder = value.as_str().filter(|_| ["held", "rejected"].contains(&key.as_str()))?;
                (!is_plain_folder(folder)).then(|| format!("[forms.{name}] {key} = \"{folder}\" in .moss/config.toml must be one folder name inside the inbox; the default is used"))
            }))
        })
        .collect()
}
