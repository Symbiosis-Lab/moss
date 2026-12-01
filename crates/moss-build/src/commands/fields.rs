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

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
