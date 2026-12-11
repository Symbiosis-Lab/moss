//! A folder's `cascade:` onto a page's declared fields, one copy for the build
//! and the preview.
//!
//! A page's own value wins, a blank one included; so does the value a nearer
//! folder, applied first, already stated, even one that does not fit.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{declare_one, FieldDecl, FieldKind, PageFormat, TypedValue};
use crate::page::inherit::CascadeStep;

/// Every key cascade carries as a built-in. Any other key cascades only as a
/// declared field.
pub const CASCADE_KEYS: &[&str] = &[
    "nav",
    "breadcrumb",
    "footer",
    "children",
    "children_style",
    "children_group",
    "children_depth",
    "tags",
    "author",
    "description",
    "content_width",
    "block_width",
    "sections",
    "title_block",
    "reader_controls",
    "sort",
    "timezone",
    "syndicate",
];

/// The declared field a cascade key names. A group holds no value, so its name
/// is not a key cascade carries.
pub fn cascadable_field<'a>(decls: &'a [FieldDecl], key: &str) -> Option<&'a FieldDecl> {
    decls.iter().find(|d| d.name == key && d.kind != FieldKind::Group)
}

/// What a page's declared fields hold so far: the typed values, the reasons
/// other values did not fit, and every field its frontmatter names, blank or not.
pub struct PageDeclared<'a> {
    pub values: &'a mut BTreeMap<String, TypedValue>,
    pub errors: &'a mut BTreeMap<String, String>,
    pub written: &'a BTreeSet<String>,
}

/// What one cascaded key did to a page.
#[derive(Debug, PartialEq, Eq)]
pub enum Cascaded {
    /// The page now holds the value.
    Took,
    /// The value does not fit the field, for this reason; the page records it.
    Rejected(String),
    /// Nothing changed: not a declared field, already stated, or no value for this page.
    Skipped,
}

/// Carry one cascaded key to the page at `file`, checked as the page's own value is.
pub fn merge_cascaded_field(decls: &[FieldDecl], key: &str, value: &serde_yaml::Value, file: &str, format: PageFormat, page: &mut PageDeclared) -> Cascaded {
    if CASCADE_KEYS.contains(&key) {
        return Cascaded::Skipped;
    }
    let Some(decl) = cascadable_field(decls, key) else { return Cascaded::Skipped };
    if page.written.contains(key) || page.values.contains_key(key) || page.errors.contains_key(key) {
        return Cascaded::Skipped;
    }
    match declare_one(decl, file, Some(value), format) {
        Some(Ok(typed)) => {
            page.values.insert(decl.name.clone(), typed);
            Cascaded::Took
        }
        Some(Err(reason)) => {
            page.errors.insert(decl.name.clone(), reason.clone());
            Cascaded::Rejected(reason)
        }
        None => Cascaded::Skipped,
    }
}

/// Every folder's cascade onto the page at `index`, the nearest folder first as
/// `plan` orders them. `cascades` holds each page's own `cascade:` by index.
pub fn cascade_declared(
    decls: &[FieldDecl],
    file: &str,
    format: PageFormat,
    index: usize,
    plan: &[CascadeStep],
    cascades: &[Option<HashMap<String, serde_yaml::Value>>],
    page: &mut PageDeclared,
) {
    for step in plan.iter().filter(|s| s.targets.contains(&index)) {
        let Some(cascade) = cascades[step.source].as_ref() else { continue };
        for (key, value) in cascade {
            merge_cascaded_field(decls, key, value, file, format, page);
        }
    }
}
