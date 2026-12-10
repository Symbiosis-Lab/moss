//! `style:stream` in the build: the features a stream host takes from the
//! pages it draws whole, and a page's own thread drawn as the stream draws it.
//! The listing itself is moss-core's (`render::cards::stream`).

use std::collections::{BTreeSet, HashMap};

use moss_core::fields::{LinkTarget, TypedValue, IN_REPLY_TO};
use moss_core::media::html_escape;
use moss_core::page::card::ChildItemProps;
use moss_core::render::cards::stream;

use crate::build::markdown::pipeline::absolute_pretty_url;
use crate::build::types::ParsedDocument;
use crate::i18n::Language;

/// Whether the page's own `children_style` is `stream`.
pub(crate) fn is_stream_host(doc: &ParsedDocument) -> bool {
    doc.children_style.as_ref().is_some_and(|s| s.value == "stream")
}

/// Give each page with `children_style: stream` the features of the pages it
/// draws whole, so the scripts and styles their bodies need load on it.
pub(super) fn absorb_listed_features(documents: &mut [ParsedDocument], project: &crate::types::content::ProjectStructure, now: chrono::NaiveDateTime) {
    for i in 0..documents.len() {
        if !is_stream_host(&documents[i]) {
            continue;
        }
        let host = &documents[i];
        let urls: BTreeSet<String> = super::members::listing_members(host, documents, project, now)
            .into_iter()
            .filter(|d| drawn_whole(d, &host.url_path))
            .map(|d| d.url_path.clone())
            .collect();
        absorb_into(documents, i, &urls);
    }
}

/// Mark `documents[host]` as drawing a stream and give it the features of the
/// pages at `urls`, which it draws whole.
pub(super) fn absorb_into(documents: &mut [ParsedDocument], host: usize, urls: &BTreeSet<String>) {
    let inlined: Vec<_> = documents.iter().filter(|d| urls.contains(&d.url_path)).map(|d| d.features.clone()).collect();
    documents[host].features.stream = true;
    for features in &inlined {
        documents[host].features.absorb(features);
    }
}

/// Whether the listing draws `doc`'s own body.
pub(super) fn drawn_whole(doc: &ParsedDocument, host_url: &str) -> bool {
    stream::drawn_whole(doc, host_url) && !doc.lists_folders
}

// ---- a page's thread ---------------------------------------------------------
//
// The pages it continues above its title, the pages continuing it below, each
// drawn as the stream draws it; and the outside post it answers.

/// What a page draws above its title and after its body.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadHtml {
    pub before: String,
    pub after: String,
}

/// `draw` draws pages as the stream does.
fn thread_parts<'d>(doc: &ParsedDocument, all_docs: &'d [ParsedDocument], draw: &dyn Fn(&[&'d ParsedDocument]) -> String) -> ThreadHtml {
    let lang = doc.lang;
    let mut out = ThreadHtml { before: outside_reply(doc, lang), after: String::new() };
    let page = |source: &str| all_docs.iter().find(|p| p.source_path.as_deref() == Some(source));
    let members: Vec<(&'d ParsedDocument, usize)> = doc.thread.iter().filter_map(|m| Some((page(&m.source_path)?, m.depth))).collect();
    let Some(at) = members.iter().position(|(m, _)| m.source_path == doc.source_path) else {
        return out;
    };
    let label = html_escape(&crate::i18n::t(lang, "thread_label"));
    let section = |part: &str, inner: String| format!("<section class=\"moss-thread\" data-part=\"{part}\" aria-label=\"{label}\">{inner}</section>");
    let earlier: Vec<&'d ParsedDocument> = members[..at].iter().map(|(m, _)| *m).collect();
    let later: Vec<&'d ParsedDocument> = members[at + 1..].iter().map(|(m, _)| *m).collect();
    // The parent is the nearest earlier member one step shallower.
    let depth = members[at].1;
    let parent = members[..at].iter().rev().find(|(_, d)| *d + 1 == depth).map(|(m, _)| *m);
    let reply = parent.map(|p| format!("<data class=\"u-in-reply-to\" value=\"{}\"></data>", html_escape(&absolute_pretty_url(&p.url_path)))).unwrap_or_default();
    let drawn = if earlier.is_empty() { String::new() } else { draw(&earlier) };
    // The root has nothing above it.
    if !(drawn.is_empty() && reply.is_empty()) {
        out.before.push_str(&section("before", format!("{drawn}{reply}")));
    }
    if !later.is_empty() {
        out.after = section("after", draw(&later));
    }
    out
}

/// "In reply to example.social/@someone/1" for a page answering a post elsewhere.
fn outside_reply(doc: &ParsedDocument, lang: Language) -> String {
    let Some(TypedValue::Page(link)) = doc.declared.get(IN_REPLY_TO) else { return String::new() };
    let LinkTarget::Outside(url) = &link.target else { return String::new() };
    let name = crate::build::components::field_places::link_name(link);
    format!(
        "<p class=\"moss-in-reply-to\">{} <a class=\"u-in-reply-to\" href=\"{}\">{}</a></p>",
        html_escape(&crate::i18n::t(lang, "in_reply_to")),
        html_escape(url),
        html_escape(name)
    )
}

/// `doc`'s thread among `all_docs`, its members drawn as the stream draws them.
pub(crate) fn page_thread(
    doc: &ParsedDocument,
    all_docs: &[ParsedDocument],
    dir_overrides: &HashMap<String, String>,
    typesetting: Option<&str>,
    date_style: moss_core::i18n::dates::DateStyle,
    now: chrono::NaiveDateTime,
) -> ThreadHtml {
    if doc.thread.is_empty() && !doc.declared.contains_key(IN_REPLY_TO) {
        return ThreadHtml::default();
    }
    let draw = |pages: &[&ParsedDocument]| {
        let cards = crate::build::components::child_list::BuildCards::new(dir_overrides, typesetting, date_style, now);
        let props: Vec<ChildItemProps> = pages.iter().map(|p| moss_core::page::card::props_for(*p, all_docs, &cards, None)).collect();
        let sorted: Vec<&ChildItemProps> = props.iter().collect();
        let ask = stream::StreamAsk {
            host_url_path: &doc.url_path,
            rebase: true,
            is_embed: false,
            placement: &Default::default(),
            lazy_cards: true,
            id_scopes: None,
            fold_threads: false,
        };
        stream::render(&sorted, pages, &cards, &ask)
    };
    thread_parts(doc, all_docs, &draw)
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
