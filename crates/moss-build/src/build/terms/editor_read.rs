//! Every name the last build saw, grouped by kind, for the editor's name
//! chip completion. Split out of `terms.rs` (sibling-file pattern) so the
//! editor-facing readout of the finished [`super::TermKind`]/`ArticleMap`
//! tables stays apart from the derivation pass that produces them — this file
//! only reads what a build already wrote, never derives anything itself.
//!
//! Two carriers reach this: the desktop Tauri command and the HTTP editor
//! carrier both call [`list_vault_terms_in`] with the article map they load
//! for their own session, so the two answers cannot drift.

use std::collections::{BTreeMap, BTreeSet};

use moss_core::terms::index::sluggable;

use crate::build::scan::article_map::ArticleMap;

/// Every name in the vault, by kind, for chip completion, in slug order.
/// `fields` is the kind's own field list, so the caller can map the field a
/// chip speaks (`editor`) to the names it should complete against — every
/// field of one kind shares one name list.
#[derive(Debug, Default, serde::Serialize, specta::Type)]
pub struct VaultTerms {
    pub kinds: BTreeMap<String, KindTerms>,
}

/// One kind's fields and the names pages give in them.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct KindTerms {
    pub fields: Vec<String>,
    /// Each name once, whichever editions use it.
    pub names: Vec<String>,
}

/// The names of every term the last build derived, and those only pages that
/// join no term give (a draft's tags), as the page writes them. A kind nothing
/// feeds lists nothing; a vault with no build lists no kinds at all.
pub fn list_vault_terms_in(map: &ArticleMap) -> VaultTerms {
    let mut kinds = BTreeMap::new();
    for kind in &map.kinds {
        let mut by_slug: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (key, rec) in &map.terms {
            if let Some(term) = super::TermKey::parse(key).filter(|term| term.ns == kind.key) {
                by_slug.entry(term.slug.to_string()).or_default().insert(rec.display.clone());
            }
        }
        let values = map.articles.values().flat_map(|page| kind.fields.iter().filter_map(|f| page.frontmatter.get(f)));
        let written: BTreeSet<String> = values.flat_map(super::raw_names).filter(|name| sluggable(name)).collect();
        for name in written.iter().map(|name| name.trim()) {
            let key = kind.key_in("", name);
            if let Some(term) = super::TermKey::parse(&key) {
                by_slug.entry(term.slug.to_string()).or_insert_with(|| BTreeSet::from([name.to_string()]));
            }
        }
        let names = by_slug.into_values().flatten().collect();
        kinds.insert(kind.key.clone(), KindTerms { fields: kind.fields.clone(), names });
    }
    VaultTerms { kinds }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::scan::article_map::ArticleInfo;
    use crate::build::terms::{TermKind, TermSite};

    fn article(source_path: &str, url_path: &str) -> ArticleInfo {
        ArticleInfo {
            source_path: source_path.into(),
            title: String::new(),
            body: None,
            frontmatter: Default::default(),
            url_path: url_path.into(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        }
    }

    fn kind(key: &str, fields: &[&str]) -> TermKind {
        TermKind {
            key: key.to_string(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
            title: key.to_string(),
            ..Default::default()
        }
    }

    fn map_with(kinds: Vec<TermKind>, terms: &[(&str, &str, Option<&str>)]) -> ArticleMap {
        let mut map = ArticleMap::new();
        map.kinds = kinds;
        map.articles.insert("about/jo/".into(), article("about/jo.md", "about/jo/"));
        for (key, display, claimed_by) in terms {
            map.terms.insert(
                key.to_string(),
                TermSite {
                    display: display.to_string(),
                    claimed_by: claimed_by.map(String::from),
                    parent: None,
                },
            );
        }
        map
    }

    #[test]
    fn vault_terms_group_by_kind_in_key_order() {
        let map = map_with(
            vec![kind("people", &["author", "editor"]), kind("tags", &["tags"])],
            &[
                ("tags/city", "City", None),
                ("people/sorrel", "Sorrel", None),
                ("tags/prose", "Prose", Some("x/")),
            ],
        );
        let t = list_vault_terms_in(&map);
        assert_eq!(t.kinds["people"].fields, vec!["author", "editor"]);
        assert_eq!(t.kinds["people"].names, vec!["Sorrel"]);
        assert_eq!(t.kinds["tags"].names, vec!["City", "Prose"]);
    }

    #[test]
    fn a_name_two_editions_use_is_listed_once() {
        let map = map_with(
            vec![kind("people", &["author"])],
            &[("de/people/sorrel", "Sorrel", None), ("people/sorrel", "Sorrel", None), ("de/people/nur", "Nur", None)],
        );
        assert_eq!(list_vault_terms_in(&map).kinds["people"].names, vec!["Nur", "Sorrel"]);
    }

    #[test]
    fn a_name_only_a_page_outside_the_index_gives_is_listed_once() {
        let mut map = map_with(vec![kind("people", &["author", "editor"])], &[("people/sorrel", "Sorrel", None)]);
        let mut draft = article("draft.md", "draft/");
        draft.frontmatter.insert("author".into(), serde_json::json!(["Nur", "sorrel", "?!"]));
        draft.frontmatter.insert("editor".into(), serde_json::json!("Nur"));
        draft.frontmatter.insert("title".into(), serde_json::json!("Unlisted"));
        map.articles.insert("draft/".into(), draft);
        assert_eq!(list_vault_terms_in(&map).kinds["people"].names, vec!["Nur", "Sorrel"]);
    }

    #[test]
    fn a_kind_nothing_feeds_lists_no_names() {
        let map = map_with(vec![kind("people", &["author"])], &[]);
        let t = list_vault_terms_in(&map);
        assert_eq!(t.kinds["people"].names, Vec::<String>::new());
    }

    #[test]
    fn no_build_lists_no_kinds() {
        let map = ArticleMap::new();
        assert!(list_vault_terms_in(&map).kinds.is_empty());
    }
}
