//! `style:bars`: one row per group a listing holds (a term on a kind's root,
//! a subfolder in a folder), each a bar of how many pages the group lists.

use moss_core::page::listing::KeepFilter;
use moss_core::sort::{sort_by_resolved, ResolvedSort, SortAxis, SortField, SortableDoc, SortableLabel};
use moss_core::terms::index::TermIndex;
use moss_core::terms::kinds::TermKind;
use moss_core::terms::term_slug;

use super::{html_escape, members, ParsedMarker};
use crate::build::types::ParsedDocument;
use moss_core::PageKind;
use crate::types::content::ProjectStructure;

/// More segments than this cannot be told apart by colour.
const MAX_SEGMENTS: usize = 7;

/// A group's address: the term a claiming page stands for, else its folder.
pub(super) fn group_key(doc: &ParsedDocument) -> Option<&str> {
    doc.term_listing.as_deref().or_else(|| doc.url_path.strip_suffix("/index.html"))
}

/// `style:bars` over a listing's groups: in the order the folder or kind
/// declares, else most pages first.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    parsed: &ParsedMarker<'_>,
    from: &str,
    target_doc: Option<&ParsedDocument>,
    listed: &[&ParsedDocument],
    all_docs: &[ParsedDocument],
    project: &ProjectStructure,
    terms: Option<&moss_core::terms::index::TermIndex>,
    site_lang: crate::i18n::Language,
    now: chrono::NaiveDateTime,
) -> Result<String, String> {
    let groups: Vec<&ParsedDocument> = listed.iter().copied().filter(|d| d.kind == PageKind::Folder || d.term_listing.is_some()).collect();
    if groups.is_empty() {
        return Err(format!("`style:bars` needs groups to count, and {} lists only pages", parsed.path));
    }
    let declared = target_doc.and_then(|t| t.direct_children_sort.as_ref()).filter(|s| s.explicit_order.is_some());
    let groups = match declared {
        Some(order) => moss_core::sort::sort_by_resolved(&groups, order),
        None => groups,
    };
    let counted = match parsed.count.as_deref() {
        Some(name) => Some(counted_kind(name, terms)?),
        None => None,
    };
    let host = all_docs.iter().find(|d| d.source_path.as_deref() == Some(from));
    let mut rows = group_members(&groups, parsed, counted, from, host, all_docs, project, now);
    // A bar is a share of its group's pages: a group with none has nothing to show.
    rows.retain(|(_, members)| !members.is_empty());
    if declared.is_none() {
        rows.sort_by(|(a, am), (b, bm)| bm.len().cmp(&am.len()).then_with(|| a.title.cmp(&b.title)));
    }
    let lang = host.map_or(site_lang, |h| h.lang);
    render(&rows, parsed.by.as_deref(), terms, lang)
}

/// The kind `count:<kind>` names, by its config key.
fn counted_kind<'t>(name: &str, terms: Option<&'t TermIndex>) -> Result<(&'t TermIndex, &'t TermKind), String> {
    let terms = terms.ok_or_else(|| format!("`count:{name}` names a kind, and this site declares none"))?;
    let kinds = terms.kinds();
    kinds.iter().find(|k| k.key == name).map(|k| (terms, k)).ok_or_else(|| {
        let known: Vec<&str> = kinds.iter().map(|k| k.key.as_str()).collect();
        format!("`count:{name}` names no kind; the kinds are {}", known.join(", "))
    })
}

/// The pages each group lists, as `(group, members)`, kept by the embed's `where:`.
/// With `count:<kind>`, a group lists its namesake term in that kind instead.
#[allow(clippy::too_many_arguments)]
fn group_members<'a>(
    groups: &[&'a ParsedDocument],
    parsed: &ParsedMarker<'_>,
    counted: Option<(&TermIndex, &TermKind)>,
    from: &str,
    host: Option<&ParsedDocument>,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
    now: chrono::NaiveDateTime,
) -> Vec<(&'a ParsedDocument, Vec<&'a ParsedDocument>)> {
    let filter = KeepFilter { wheres: &parsed.wheres, ..Default::default() };
    let mut termless = Vec::new();
    let rows = groups
        .iter()
        .filter_map(|g| Some((*g, group_key(g)?)))
        .map(|(g, key)| {
            let key = match counted {
                None => Some(key.to_string()),
                Some((terms, kind)) => {
                    let name = terms.display(key).unwrap_or(&g.title);
                    Some(kind.key_in(&g.edition, name)).filter(|k| terms.display(k).is_some())
                }
            };
            let members = match key {
                Some(key) => members::select(&key, false, false, false, filter, now, host, all_docs, project),
                None => {
                    termless.push(g.title.as_str());
                    Vec::new()
                }
            };
            (g, members)
        })
        .collect::<Vec<_>>();
    // A group without a term in the counted kind is a true zero; only a kind
    // that names none of the groups is a mistake.
    if let (Some((_, kind)), false) = (counted, termless.len() < rows.len() || rows.is_empty()) {
        crate::build::cli_output::log_warn_problem!(
            "[{from}] `style:bars` of {} counts `{}`, which has no term for any of {}, so every bar is empty",
            parsed.path,
            kind.key,
            termless.join(", ")
        );
    }
    rows
}

/// The values of `field` across every counted page, in the order of the term
/// kind it feeds (its `sort` list, matched as the kind's root matches it), then
/// most pages first, then by name.
fn segment_order(rows: &[(&ParsedDocument, Vec<&ParsedDocument>)], field: &str, terms: Option<&TermIndex>) -> Vec<String> {
    let mut totals: Vec<(String, usize)> = Vec::new();
    for member in rows.iter().flat_map(|(_, members)| members) {
        for value in crate::build::terms::field_names(member, field) {
            match totals.iter_mut().find(|(v, _)| *v == value) {
                Some((_, n)) => *n += 1,
                None => totals.push((value, 1)),
            }
        }
    }
    totals.sort_by(|(a, an), (b, bn)| bn.cmp(an).then(a.cmp(b)));
    let values: Vec<Value> = totals.into_iter().enumerate().map(|(i, (name, _))| Value { name, rank: i as i32 }).collect();
    let resolved = ResolvedSort {
        axis: SortAxis::Order,
        explicit_order: terms
            .and_then(|t| t.kinds().iter().find(|k| k.fields.iter().any(|f| f == field)))
            .filter(|k| !k.sort.is_empty())
            .map(|k| k.sort.clone()),
    };
    sort_by_resolved(&values.iter().collect::<Vec<_>>(), &resolved).into_iter().map(|v| v.name.clone()).collect()
}

/// A `by:` value as a sortable row; `rank` carries the count-then-name tie-break.
struct Value {
    name: String,
    rank: i32,
}

impl SortableDoc for Value {
    fn url_path(&self) -> &str { &self.name }
    fn date(&self) -> Option<&str> { None }
    fn order(&self) -> Option<i32> { Some(self.rank) }
    fn declared_sort(&self) -> Option<&SortField> { None }
    fn clean_stem(&self) -> &str { &self.name }
}

impl SortableLabel for Value {
    fn label(&self) -> &str { &self.name }
}

/// The bars, or the problem that keeps them from being drawn. `rows` are in
/// the order they are drawn.
pub(super) fn render(
    rows: &[(&ParsedDocument, Vec<&ParsedDocument>)],
    by: Option<&str>,
    terms: Option<&TermIndex>,
    lang: crate::i18n::Language,
) -> Result<String, String> {
    let values = by.map(|field| segment_order(rows, field, terms)).unwrap_or_default();
    if values.len() > MAX_SEGMENTS {
        return Err(format!("`by:{}` has {} values; bars colour at most {MAX_SEGMENTS}", by.unwrap_or_default(), values.len()));
    }
    if let Some((field, page)) = by.and_then(|f| rows.iter().flat_map(|(_, m)| m).find(|m| crate::build::terms::field_names(m, f).len() > 1).map(|m| (f, m))) {
        return Err(format!("`by:{field}` splits each page once, and {} has more than one value", page.title));
    }
    let largest = rows.iter().map(|(_, m)| m.len()).max().unwrap_or(0).max(1);
    let mut out = String::from("<ul class=\"moss-bars\">");
    for (group, members) in rows {
        let segments: Vec<(&str, usize)> = match by {
            Some(field) => values
                .iter()
                .map(|v| (v.as_str(), members.iter().filter(|m| crate::build::terms::field_names(m, field).contains(v)).count()))
                .collect(),
            None => vec![("", members.len())],
        };
        let (bar, label) = bar(&segments, members.len());
        let count = match by {
            Some(_) => crate::i18n::t(lang, "bars_part_of").replace("{n}", &segments.first().map_or(0, |s| s.1).to_string()).replace("{total}", &members.len().to_string()),
            None => members.len().to_string(),
        };
        out.push_str(&format!(
            "<li><a href=\"/{}\"><span class=\"moss-bar-label\">{}</span><svg class=\"moss-bar\" viewBox=\"0 0 {largest} 1\" preserveAspectRatio=\"none\" role=\"img\" aria-label=\"{}\">{bar}</svg><span class=\"moss-bar-count\">{count}</span></a></li>",
            html_escape(&moss_core::resolve::output_url::to_pretty_url(&group.url_path)),
            html_escape(&group.title),
            html_escape(&label),
        ));
    }
    out.push_str("</ul>");
    if !values.is_empty() {
        out.push_str("<p class=\"moss-bars-key\">");
        for (i, v) in values.iter().enumerate() {
            out.push_str(&format!("<span data-segment=\"{}\" data-value=\"{}\">{}</span>", i + 1, html_escape(&term_slug(v)), html_escape(v)));
        }
        out.push_str("</p>");
    }
    Ok(out)
}

/// One `<rect>` per segment laid end to end, a bare one for the pages with no
/// value, and the bar's spoken text.
fn bar(segments: &[(&str, usize)], total: usize) -> (String, String) {
    let mut x = 0;
    let mut rects = String::new();
    let mut spoken = Vec::new();
    for (i, (value, n)) in segments.iter().enumerate() {
        let value_attr = if value.is_empty() { String::new() } else { format!(" data-value=\"{}\"", html_escape(&term_slug(value))) };
        rects.push_str(&format!("<rect x=\"{x}\" width=\"{n}\" height=\"1\" data-segment=\"{}\"{value_attr}/>", i + 1));
        x += n;
        spoken.push(if value.is_empty() { n.to_string() } else { format!("{n} {value}") });
    }
    if x < total {
        rects.push_str(&format!("<rect x=\"{x}\" width=\"{}\" height=\"1\"/>", total - x));
    }
    (rects, spoken.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_lie_end_to_end_and_are_spoken_by_value() {
        let (rects, spoken) = bar(&[("Funded", 2), ("Waiting", 3)], 5);
        assert_eq!(
            rects,
            "<rect x=\"0\" width=\"2\" height=\"1\" data-segment=\"1\" data-value=\"funded\"/><rect x=\"2\" width=\"3\" height=\"1\" data-segment=\"2\" data-value=\"waiting\"/>"
        );
        assert_eq!(spoken, "2 Funded, 3 Waiting");
    }
}
