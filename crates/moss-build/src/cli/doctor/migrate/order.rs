//! The older spellings of `order` rewritten to the current ones: a page's
//! `weight:` to `order:`, an `order:` list to `sort:`, `sort: weight` to
//! `sort: order`, a folder embed's `sort:weight` to `sort:order`, and
//! `[terms.<key>] weight` to `order`. moss reads both spellings the same way,
//! so the site does not change.

use std::sync::LazyLock;

use moss_core::frontmatter::{edit_fields, frontmatter_span, FieldEdit};
use moss_core::frontmatter_typed::{order_as_sort, order_place};
use regex::Regex;

use super::{FileChange, Skipped};

/// `sort:weight` among the options of a wiki embed or a `from="…"` listing.
static EMBED_SORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"((?:!\[\[[^\]|]*\|[^\]]*?|\bfrom\s*=\s*"[^"|]*\|[^"]*?)\bsort\s*:\s*)weight\b"#).expect("valid regex")
});

/// `sort: weight` as a whole front-matter line, quoted or not, comment kept.
static SORT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(sort[ \t]*:[ \t]*["']?)weight(["']?[ \t]*(#.*)?\r?\n?)$"#).expect("valid regex"));

/// Each page rewritten to the current spellings. `pages` holds site-relative
/// paths and file texts.
pub fn plan(pages: &[(String, String)]) -> (Vec<FileChange>, Vec<Skipped>) {
    let (mut changes, mut skipped) = (Vec::new(), Vec::new());
    for (rel, text) in pages {
        match rewrite(text) {
            Ok(after) if after != *text => changes.push(FileChange { path: rel.clone(), before: text.clone(), after }),
            Ok(_) => {}
            Err(reason) => skipped.push(Skipped { path: rel.clone(), line: None, reason: format!("`weight` not renamed: {reason}") }),
        }
    }
    (changes, skipped)
}

fn rewrite(text: &str) -> Result<String, String> {
    let mut after = text.to_string();
    if let Some(span) = frontmatter_span(text) {
        let (Some(head), Some(field_text), Some(tail)) = (text.get(..span.fields.start), text.get(span.fields.clone()), text.get(span.fields.end..)) else {
            return Ok(after);
        };
        let fields: serde_yaml::Mapping = serde_yaml::from_str(field_text).unwrap_or_default();
        let order_at = fields.get("order").and_then(order_place);
        let mut lines: Vec<String> = field_text.split_inclusive('\n').map(str::to_string).collect();
        let mut order_free = !fields.contains_key("order");
        if let (Some(order), None) = (fields.get("order"), order_at) {
            if !order_as_sort(order) {
                return Err("`order` is neither a whole number nor a sort; correct it, then migrate again".into());
            }
            if fields.contains_key("sort") {
                return Err("`order` lists pages beside a `sort:`, which wins; delete one".into());
            }
            rename_key(&mut lines, "order", "sort")?;
            order_free = true;
        }
        if let Some(weight) = fields.get("weight") {
            if order_free {
                if order_place(weight).is_none() {
                    return Err("`weight` is not a whole number".into());
                }
                rename_key(&mut lines, "weight", "order")?;
            }
        }
        for line in &mut lines {
            *line = SORT_LINE.replace(line, "${1}order${2}").into_owned();
        }
        after = format!("{head}{}{tail}", lines.concat());
        if fields.contains_key("weight") && order_at.is_some() {
            after = edit_fields(&after, &[FieldEdit::Remove { key: "weight".to_string() }])?;
        }
    }
    let body_at = frontmatter_span(&after).map_or(0, |span| span.body);
    let (Some(head), Some(body)) = (after.get(..body_at), after.get(body_at..)) else {
        return Ok(after);
    };
    Ok(format!("{head}{}", outside_fences(body, |prose| EMBED_SORT.replace_all(prose, "${1}order").into_owned())))
}

/// `body` with `edit` applied to every line outside a fenced code block.
fn outside_fences(body: &str, edit: impl Fn(&str) -> String) -> String {
    let mut fence: Option<&str> = None;
    body.split_inclusive('\n')
        .map(|line| {
            let marker = ["```", "~~~"].into_iter().find(|m| line.trim_start().starts_with(m));
            match (fence, marker) {
                (None, Some(m)) => { fence = Some(m); line.to_string() }
                (Some(open), Some(m)) if open == m => { fence = None; line.to_string() }
                (Some(_), _) => line.to_string(),
                (None, None) => edit(line),
            }
        })
        .collect()
}

/// Rename the top-level key `from` to `to` where it starts a line.
fn rename_key(lines: &mut [String], from: &str, to: &str) -> Result<(), String> {
    for line in lines.iter_mut() {
        if let Some(rest) = line.strip_prefix(from).filter(|rest| rest.trim_start().starts_with(':')) {
            *line = format!("{to}{rest}");
            return Ok(());
        }
    }
    Err(format!("`{from}` is not written as a plain top-level key; rename it by hand"))
}

/// The config text with each `[terms.<key>] weight` named `order`, or `None`
/// when none needs it.
pub fn plan_config(config_text: &str) -> Result<Option<String>, String> {
    let mut table: toml::Table = toml::from_str(config_text).map_err(|e| format!("could not read .moss/config.toml: {e}"))?;
    let mut changed = false;
    for kind in table.get_mut("terms").and_then(toml::Value::as_table_mut).into_iter().flat_map(|terms| terms.iter_mut().map(|(_, kind)| kind)) {
        let Some(kind) = kind.as_table_mut() else { continue };
        if let Some(weight) = kind.remove("weight") {
            kind.entry("order").or_insert(weight);
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    crate::infra::toml_rewrite::apply_changes(config_text, &table).map(Some)
}

/// The config text with `[site] header_scroll = "hide"` written as
/// `floating_nav = true`, the one key for a header that returns on scroll up,
/// or `None` when it has no such value.
pub fn plan_header_scroll(config_text: &str) -> Result<Option<String>, String> {
    let mut table: toml::Table = toml::from_str(config_text).map_err(|e| format!("could not read .moss/config.toml: {e}"))?;
    let Some(site) = table.get_mut("site").and_then(toml::Value::as_table_mut) else { return Ok(None) };
    if site.get("header_scroll").and_then(toml::Value::as_str) != Some("hide") {
        return Ok(None);
    }
    site.remove("header_scroll");
    site.insert("floating_nav".to_string(), toml::Value::Boolean(true));
    crate::infra::toml_rewrite::apply_changes(config_text, &table).map(Some)
}

/// The config text with `[site] archival` written as `publish_source`, the
/// setting that replaced it (dropped when `publish_source` is already set), or
/// `None` when it has no `archival`.
pub fn plan_publish_source(config_text: &str) -> Result<Option<String>, String> {
    let mut table: toml::Table = toml::from_str(config_text).map_err(|e| format!("could not read .moss/config.toml: {e}"))?;
    let Some(site) = table.get_mut("site").and_then(toml::Value::as_table_mut) else { return Ok(None) };
    let Some(archival) = site.remove("archival") else { return Ok(None) };
    site.entry("publish_source").or_insert(archival);
    crate::infra::toml_rewrite::apply_changes(config_text, &table).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_scroll_hide_becomes_floating_nav_once_and_keeps_comments() {
        let before = "# my site\n[site]\nname = \"A\" # the name\nheader_scroll = \"hide\"\nfloating_nav = false\n";
        let after = plan_header_scroll(before).unwrap().expect("a change");
        assert!(after.contains("# my site") && after.contains("# the name"), "{after}");
        assert!(!after.contains("header_scroll") && after.contains("floating_nav = true"), "{after}");
        assert_eq!(plan_header_scroll(&after).unwrap(), None, "a second run changes nothing");
        assert_eq!(plan_header_scroll("[site]\nheader_scroll = \"sticky\"\n").unwrap(), None);
    }

    #[test]
    fn archival_becomes_publish_source_once_and_yields_to_one_already_set() {
        let after = plan_publish_source("# my site\n[site]\narchival = true\nlang = \"en\" # keep\n").unwrap().expect("a change");
        assert!(after.contains("# my site") && after.contains("# keep"), "{after}");
        assert!(!after.contains("archival") && after.contains("publish_source = true"), "{after}");
        assert_eq!(plan_publish_source(&after).unwrap(), None, "a second run changes nothing");
        let both = plan_publish_source("[site]\narchival = true\npublish_source = false\n").unwrap().expect("a change");
        assert!(!both.contains("archival") && both.contains("publish_source = false"), "{both}");
    }

    fn page(text: &str) -> String {
        rewrite(text).unwrap()
    }

    #[test]
    fn weight_becomes_order_on_its_own_line() {
        assert_eq!(page("---\ntitle: t\nweight: 3 # first\ndate: 2024\n---\nbody\n"), "---\ntitle: t\norder: 3 # first\ndate: 2024\n---\nbody\n");
    }

    #[test]
    fn weight_beside_an_order_is_deleted() {
        assert_eq!(page("---\ntitle: t\norder: 2\nweight: 3\n---\nbody\n"), "---\ntitle: t\norder: 2\n---\nbody\n");
    }

    #[test]
    fn an_order_list_becomes_sort_and_a_page_weight_then_takes_order() {
        assert_eq!(
            page("---\norder:\n  - b\n  - a\nweight: 1\n---\n"),
            "---\nsort:\n  - b\n  - a\norder: 1\n---\n"
        );
    }

    #[test]
    fn sort_weight_becomes_sort_order_in_front_matter_and_in_embeds() {
        assert_eq!(
            page("---\nsort: \"weight\"\n---\n![[Opera/|style:grid,sort:weight]] and ![[Other/|sort : weight,limit:3]]\nsort: weight in prose\n"),
            "---\nsort: \"order\"\n---\n![[Opera/|style:grid,sort:order]] and ![[Other/|sort : order,limit:3]]\nsort: weight in prose\n"
        );
    }

    #[test]
    fn a_weight_beside_an_order_the_build_ignores_is_skipped_not_doubled() {
        for text in ["---\norder: [b]\nsort: date\nweight: 1\n---\n", "---\norder: 1.5\nweight: 1\n---\n", "---\norder: 9999999999\nweight: 1\n---\n"] {
            let (changes, skipped) = plan(&[("a.md".to_string(), text.to_string())]);
            assert!(changes.is_empty() && skipped.len() == 1, "{text}: {changes:?} {skipped:?}");
        }
    }

    #[test]
    fn an_order_that_is_neither_a_place_nor_a_sort_is_skipped_not_moved() {
        for text in ["---\norder: first\n---\n", "---\norder: [b]\nsort: date\n---\n"] {
            let (changes, skipped) = plan(&[("a.md".to_string(), text.to_string())]);
            assert!(changes.is_empty() && skipped.len() == 1, "{text}: {changes:?} {skipped:?}");
        }
        assert_eq!(page("---\norder: title\n---\n"), "---\nsort: title\n---\n");
    }

    #[test]
    fn a_quoted_whole_order_is_a_place_and_its_weight_is_deleted() {
        assert_eq!(page("---\norder: \"3\"\nweight: 1\n---\n"), "---\norder: \"3\"\n---\n");
    }

    #[test]
    fn a_weight_written_other_than_as_a_plain_key_is_reported() {
        let (changes, skipped) = plan(&[("a.md".to_string(), "---\n\"weight\": 3\n---\n".to_string())]);
        assert!(changes.is_empty() && skipped.len() == 1, "{changes:?} {skipped:?}");
    }

    #[test]
    fn a_listing_sort_weight_is_renamed_outside_code_fences_only() {
        assert_eq!(
            page(":::hero {from=\"work/|sort:weight\" align=end}\n:::\n```\n![[A/|sort:weight]]\n```\n"),
            ":::hero {from=\"work/|sort:order\" align=end}\n:::\n```\n![[A/|sort:weight]]\n```\n"
        );
    }

    #[test]
    fn a_page_already_current_is_left_alone() {
        let (changes, skipped) = plan(&[("a.md".to_string(), "---\norder: 2\nsort: [a]\n---\nbody\n".to_string())]);
        assert!(changes.is_empty() && skipped.is_empty(), "{changes:?} {skipped:?}");
    }

    #[test]
    fn a_term_kinds_weight_becomes_order() {
        let after = plan_config("[terms.authors]\nnav = true\nweight = 4\n").unwrap().expect("a change");
        assert!(after.contains("order = 4") && !after.contains("weight"), "{after}");
        assert_eq!(plan_config("[terms.authors]\nnav = true\norder = 4\n").unwrap(), None);
    }
}
