//! Term resolution for the editor: cmd+click on a name chip needs to know
//! whether a real page claims the term (open that page's source) or the term
//! page is generated (navigate the preview to its URL — the page always
//! exists). The answer is read from the build's own record,
//! `ArticleMap::kinds` and `ArticleMap::terms`, never re-derived here: the
//! build resolves the kinds table, the claims and their tie-breaks once, and
//! the editor's link classifier reads the same record. Term
//! identity (fold, slug, key) comes from `moss_core::terms`, so the key the
//! chip asks for is the key the build wrote.

use moss_core::terms::term_folder_key;
use tauri::State;

use crate::build::scan::article_map::ArticleMap;
use crate::build::terms::TermKind;
use crate::editor::commands::run_safely;
use crate::state::AppState;

/// Where a term's page lives, from the editor's point of view.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct TermResolution {
    /// Absolute source path of the page claiming this term, when one exists.
    /// The editor opens this file; the URL below is not used then.
    pub claimed_by: Option<String>,
    /// Site-relative URL of the generated term page (`/people/<name>/`),
    /// where cmd+click lands when no page claims the term.
    pub url: String,
}

/// Resolve one term to its page. `field` is the FRONTMATTER FIELD (`author` /
/// `editor` / `tags`), which is all the chip knows; the URL namespace
/// (`people/`, `tags/`) is a build fact resolved here through
/// [`kind_for_field`]. Errors when no kind claims the field — the frontend
/// falls back to the ordinary chip click.
#[tauri::command]
#[specta::specta]
pub async fn resolve_term(
    field: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<TermResolution, String> {
    run_safely("resolve_term", move || {
        let project_path = state.require_project_path()?;
        let map = ArticleMap::load(&project_path.join(".moss")).unwrap_or_default();
        resolve_term_in(&project_path, &map, &field, &name)
    })
}

/// The kind a frontmatter field feeds, from the build's own kinds table. A
/// field belongs to at most one kind, so the first match is the answer.
///
/// Three cases share one `Err`, and all three are the same graceful no-op for
/// the caller — `resolve_term`'s frontend treats any `Err` as "quietly do
/// nothing, the plain click still opens the editor":
///
/// 1. the field feeds no kind (`title`, or an `editor:` on a site that never
///    declared it);
/// 2. the kind that would claim it currently lists no fields;
/// 3. `map.kinds` is empty — a vault with no build yet, or one last built by
///    a moss older than term kinds (`ArticleMap::kinds` is `#[serde(default)]`,
///    so such a map loads with `kinds: []`). Every field errors then. It heals
///    itself the moment the next build writes a real kinds table; nothing has
///    to be migrated.
fn kind_for_field<'a>(map: &'a ArticleMap, field: &str) -> Result<&'a TermKind, String> {
    map.kinds
        .iter()
        .find(|kind| kind.fields.iter().any(|f| f == field))
        .ok_or_else(|| format!("field '{}' belongs to no term kind", field))
}

/// The whole of `resolve_term` minus Tauri. A term the last build did not
/// record (typed since, or never built) resolves to its generated URL: that
/// page exists as soon as the next build runs.
pub(crate) fn resolve_term_in(
    project_root: &std::path::Path,
    map: &ArticleMap,
    field: &str,
    name: &str,
) -> Result<TermResolution, String> {
    let key = term_folder_key(&kind_for_field(map, field)?.key, name.trim());
    let claimed_by = map
        .terms
        .get(&key)
        .and_then(|rec| rec.claimed_by.as_deref())
        .and_then(|url| crate::editor::resolve::links::source_path_for_url(map, url))
        .filter(|src| !src.is_empty())
        .map(|src| project_root.join(src).to_string_lossy().to_string());
    Ok(TermResolution { claimed_by, url: format!("/{}/", key) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::scan::article_map::ArticleInfo;
    use crate::build::terms::TermSite;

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
            sort: Vec::new(),
            key: key.to_string(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
            title: key.to_string(),
            titles: vec![],
            counts: Vec::new(),
            is_place: false,
            parents: Default::default(),
            explorer: None,
            line: None,
            slugs: Default::default(),
            cards: false,
            roles: Default::default(), values: Default::default(), lang: String::new(),
        }
    }

    /// The two built-in kinds, as every build writes them for a site that
    /// declares nothing.
    fn built_in_kinds() -> Vec<TermKind> {
        vec![kind("authors", &["author"]), kind("tags", &["tags"])]
    }

    fn map_with(kinds: Vec<TermKind>, terms: &[(&str, &str, Option<&str>)]) -> ArticleMap {
        let mut map = ArticleMap::new();
        map.kinds = kinds;
        map.articles.insert("about/shen/".into(), article("關於/作者/shen.md", "about/shen/"));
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
    fn claimed_term_resolves_to_the_claiming_source_file() {
        let project_root = std::env::temp_dir().join("vault");
        let map = map_with(built_in_kinds(), &[("authors/沈潮汐", "沈潮汐", Some("about/shen/"))]);
        let r = resolve_term_in(&project_root, &map, "author", "沈潮汐").unwrap();
        let expected = project_root.join("關於/作者/shen.md");
        assert_eq!(r.claimed_by.as_deref(), Some(expected.to_string_lossy().as_ref()));
    }

    /// Recorded or not, an unclaimed term resolves to its generated URL: the
    /// page exists as soon as the next build runs.
    #[test]
    fn unclaimed_terms_resolve_to_the_generated_url() {
        let map = map_with(built_in_kinds(), &[("authors/沈潮汐", "沈潮汐", None)]);
        let r = resolve_term_in("/vault".as_ref(), &map, "author", "沈潮汐").unwrap();
        assert_eq!((r.claimed_by, r.url), (None, "/authors/沈潮汐/".into()));
        let r = resolve_term_in("/vault".as_ref(), &map, "tags", " City ").unwrap();
        assert_eq!((r.claimed_by, r.url), (None, "/tags/city/".into()));
    }

    /// The whole point of kinds: a site that declares `[terms.people] fields
    /// = ["author", "editor"]` resolves BOTH fields into the one namespace,
    /// with no field-to-namespace table anywhere in this file.
    #[test]
    fn editor_field_resolves_through_a_declared_people_kind() {
        let map = map_with(
            vec![kind("people", &["author", "editor"]), kind("tags", &["tags"])],
            &[("people/沈潮汐", "沈潮汐", None)],
        );
        let r = resolve_term_in("/vault".as_ref(), &map, "editor", "沈潮汐").unwrap();
        assert_eq!(r.url, "/people/沈潮汐/");
        let r = resolve_term_in("/vault".as_ref(), &map, "author", "沈潮汐").unwrap();
        assert_eq!(r.url, "/people/沈潮汐/");
    }

    #[test]
    fn a_field_no_kind_claims_errors() {
        let map = map_with(built_in_kinds(), &[]);
        assert!(resolve_term_in("/vault".as_ref(), &map, "title", "X").is_err());
        // `editor` is a real schema field, but this site never declared it.
        assert!(resolve_term_in("/vault".as_ref(), &map, "editor", "X").is_err());
    }

    #[test]
    fn a_kind_with_no_fields_claims_nothing() {
        let map = map_with(vec![kind("people", &[])], &[]);
        assert!(resolve_term_in("/vault".as_ref(), &map, "author", "X").is_err());
    }

    /// A vault with no build, or one last built by a pre-kinds moss: every
    /// field errors, and the gesture is a no-op until the next build.
    #[test]
    fn empty_kinds_table_errors_gracefully_for_every_field() {
        let map = map_with(vec![], &[("authors/沈潮汐", "沈潮汐", None)]);
        for field in ["author", "tags", "editor", "title"] {
            assert!(
                resolve_term_in("/vault".as_ref(), &map, field, "沈潮汐").is_err(),
                "field {field} should not resolve without a kinds table"
            );
        }
    }
}
