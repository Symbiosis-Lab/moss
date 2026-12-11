//! `[forms.<name>]` tables: a request form's folders. Only `inbox` is read by
//! the build so far; the other keys parse so a config can declare them.

use std::path::Path;

use moss_core::source_edit::policy::LeftOut;

/// One `[forms.<name>]` table; every key is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormDecl {
    pub name: String,
    pub inbox: Option<String>,
    pub held: Option<String>,
    pub rejected: Option<String>,
    pub key: Vec<String>,
    pub title: Option<String>,
    pub publish_to: Option<String>,
}

pub(super) fn parse_forms(forms: Option<&toml::Value>) -> Vec<FormDecl> {
    let Some(table) = forms.and_then(|v| v.as_table()) else { return Vec::new() };
    table
        .iter()
        .filter_map(|(name, value)| {
            let t = value.as_table()?;
            let text = |key: &str| t.get(key).and_then(|v| v.as_str()).map(String::from);
            let key = t.get("key").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
            Some(FormDecl {
                name: name.clone(),
                inbox: text("inbox"),
                held: text("held"),
                rejected: text("rejected"),
                key,
                title: text("title"),
                publish_to: text("publish_to"),
            })
        })
        .collect()
}

/// The folders the config keeps out of the published site, as logical paths:
/// each map layer's `source` and each form's `inbox`. A config that cannot be
/// read or parsed declares none.
pub fn unpublished_folders(site_root: &Path) -> Vec<(String, LeftOut)> {
    let Some(parsed) = super::map_layers::read_config(site_root) else { return Vec::new() };
    let layers = super::map_layers::sources_in(&parsed).into_iter().map(|path| (path, LeftOut::LayerSource));
    let inboxes = parsed.forms().into_iter().filter_map(|form| super::map_layers::logical_folder(&form.inbox?)).map(|path| (path, LeftOut::FormInbox));
    layers.chain(inboxes).collect()
}

/// The `[forms.<name>]` tables of the site's config; none when it cannot be read.
pub fn declared(site_root: &Path) -> Vec<FormDecl> {
    super::map_layers::read_config(site_root).map(|parsed| parsed.forms()).unwrap_or_default()
}
