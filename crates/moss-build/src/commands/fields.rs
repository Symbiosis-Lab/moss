//! A setting of the writer's own, declared from the editor's property list.

use super::{site_root, CommandHost};

#[derive(Debug, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DeclareFieldArgs {
    /// The words the person typed; the field's key is made from them.
    pub name: String,
    /// A declared field `type`: `text`, `number`, `date`, `url`, `page` and the others that need no `of`.
    pub kind: String,
}

/// The declared field's key, and the schema with it, which the editor takes in place of the one it opened with.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct DeclaredField {
    pub key: String,
    pub schema: moss_core::schema::ContentSchema,
}

pub async fn declare_field(host: &dyn CommandHost, a: DeclareFieldArgs) -> Result<DeclaredField, String> {
    let root = site_root(host)?;
    let key = crate::vault::config::declare_field(&root.to_string_lossy(), &a.name, &a.kind)?;
    Ok(DeclaredField { key, schema: host.editor_schema() })
}

#[derive(Debug, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PublishCopyArgs {
    /// Site-relative source path of the page held back as a drive's copy.
    pub copy: String,
    /// Site-relative source path of the page it copies.
    pub original: String,
}

/// A page held back as a cloud drive's copy, published as a page of its own.
pub async fn publish_copy_as_page(host: &dyn CommandHost, a: PublishCopyArgs) -> Result<(), String> {
    crate::build::render::drive_copies::publish_copy_as_page(&site_root(host)?, &a.copy, &a.original)
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
