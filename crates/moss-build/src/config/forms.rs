//! `[forms.<name>]` tables: a request form's inbox folders and how its entries become pages.

use std::path::Path;

/// The keys a `[forms.<name>]` table may set.
pub(super) const KEYS: &[&str] = &["inbox", "held", "rejected", "key", "title"];

/// One `[forms.<name>]` table; every key is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormDecl {
    pub name: String,
    pub inbox: Option<String>,
    pub held: Option<String>,
    pub rejected: Option<String>,
    pub key: Vec<String>,
    pub title: Option<String>,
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
            })
        })
        .collect()
}

/// The `[forms.<name>]` tables of the site's config; none when it cannot be read.
pub fn declared(site_root: &Path) -> Vec<FormDecl> {
    super::read_config(site_root).map(|parsed| parsed.forms()).unwrap_or_default()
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
            t.iter().filter_map(move |(key, value)| {
                if !KEYS.contains(&key.as_str()) {
                    let near = crate::config::site_settings::nearest_known_key(key, KEYS).map_or(String::new(), |k| format!("; did you mean \"{k}\"?"));
                    return Some(format!("[forms.{name}] has an unknown key \"{key}\" (forms.{name}.{key}) in .moss/config.toml{near}"));
                }
                let folder = value.as_str().filter(|_| ["held", "rejected"].contains(&key.as_str()))?;
                (!is_plain_folder(folder)).then(|| format!("[forms.{name}] {key} = \"{folder}\" in .moss/config.toml must be one folder name inside the inbox; the default is used"))
            })
        })
        .collect()
}
