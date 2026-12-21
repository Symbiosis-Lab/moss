//! Markdown block to email HTML: the tree walk that turns a parsed
//! `Document` into inline-styled markup, plus the URL resolution it needs
//! first. Lives beside `newsletter.rs` (the send path and plain text).

use moss_core::media::html_escape;
use moss_core::ast::math_text::{math_node_parts, math_source};
use moss_core::ast::node::ColumnAlignment;
use moss_core::ast::{footnotes::FootnoteIndex, Block, Document, Inline, Url, UrlKind};
use moss_core::content_graph::ContentGraph;
use moss_core::resolve::asset_class::{resolve_file_target, AssetResolution};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};

/// The article's place in its vault: the content graph the site build
/// resolves references against, the article's own source path, and the
/// site-root-absolute paths the resolved images turned out to need.
pub struct ArticleVault<'a> {
    graph: &'a ContentGraph,
    source_path: &'a str,
    images: RefCell<BTreeSet<String>>,
    unresolved: RefCell<BTreeSet<String>>,
}

impl<'a> ArticleVault<'a> {
    pub fn new(graph: &'a ContentGraph, source_path: &'a str) -> Self {
        Self { graph, source_path, images: RefCell::default(), unresolved: RefCell::default() }
    }

    pub(super) fn graph(&self) -> &ContentGraph {
        self.graph
    }

    pub(super) fn source_path(&self) -> &str {
        self.source_path
    }

    /// Paths (no leading `/`) of the site files the rendered email points
    /// images at, so a caller can check they are published before sending.
    pub fn image_paths(&self) -> Vec<String> {
        self.images.borrow().iter().cloned().collect()
    }

    /// Image references (as the author wrote them) that name no file in the
    /// vault. They ship as dead URLs, and publishing cannot fix them.
    pub fn unresolved_images(&self) -> Vec<String> {
        self.unresolved.borrow().iter().cloned().collect()
    }

    fn record(&self, root_absolute: &str) {
        self.images.borrow_mut().insert(root_absolute.trim_start_matches('/').to_string());
    }

    /// Root-absolute path the published site serves the file `reference`
    /// names, or `None` when the vault has no such file (the caller then
    /// keeps its string-concatenation fallback).
    ///
    /// Asks `resolve_file_target` and `ContentGraph::pinned_url` — the pair
    /// `moss_core::ast::resolve_urls` uses for the site's own `<img src>` — so
    /// bare wikilink names, article-relative paths and nested asset folders
    /// all land where the build put them.
    fn published_path(&self, reference: &str) -> Option<String> {
        let found = match resolve_file_target(reference, self.source_path, self.graph) {
            AssetResolution::Resolved { root_rel, .. }
            | AssetResolution::Ambiguous { chosen: root_rel, .. } => self.graph.pinned_url(&root_rel),
            AssetResolution::NotFound => return None,
        };
        self.record(&found);
        Some(found)
    }
}

/// What `resolve_url` resolves against: the site and article URLs, plus the
/// vault when the caller has one (welcome and confirmation mail have none).
pub(super) struct UrlBase<'a> {
    pub site_url: &'a str,
    pub article_url: &'a str,
    pub vault: Option<&'a ArticleVault<'a>>,
}

/// Resolve every `Url::Unresolved` in `doc` against the email's site/article
/// base, in place.
///
/// Mirrors `moss_core::ast::visit_urls_mut`'s traversal shape, but that
/// visitor only ever sees the bare `Url` — not the owning `Inline::Link`/
/// `Image` — so it cannot tell `resolve_url` whether the node came from a
/// wikilink, which its `#fragment` case needs. This walk carries
/// `is_wikilink` down from each node instead.
pub(super) fn resolve_document_urls(doc: &mut Document, base: &UrlBase) {
    for block in &mut doc.blocks {
        resolve_urls_in_block(block, base);
    }
}

fn resolve_urls_in_block(block: &mut Block, base: &UrlBase) {
    match block {
        Block::Heading { children, .. } | Block::Paragraph(children) | Block::DefinitionTitle(children) => {
            resolve_urls_in_inlines(children, base);
        }
        Block::Callout { children, .. }
        | Block::FootnoteDefinition { children, .. }
        | Block::BlockQuote(children)
        | Block::DefinitionList(children)
        | Block::DefinitionDefinition(children)
        | Block::LinkCard { children, .. } => {
            for nested in children {
                resolve_urls_in_block(nested, base);
            }
        }
        Block::List { items, .. } => {
            for item in items {
                for nested in item {
                    resolve_urls_in_block(nested, base);
                }
            }
        }
        Block::Table { header, rows, .. } => {
            for cell in header.iter_mut().chain(rows.iter_mut().flatten()) {
                resolve_urls_in_inlines(cell, base);
            }
        }
        Block::Figure { image, caption, .. } => {
            resolve_urls_in_inline(image, base);
            if let Some(cap) = caption {
                resolve_urls_in_inlines(cap, base);
            }
        }
        Block::CodeBlock { .. } | Block::ThematicBreak | Block::SourceMark { .. } | Block::BlockId(_) | Block::Embed(_) | Block::Other(_) | Block::Shortcode(_) => {}
    }
}

fn resolve_urls_in_inlines(inlines: &mut [Inline], base: &UrlBase) {
    for inline in inlines {
        resolve_urls_in_inline(inline, base);
    }
}

fn resolve_urls_in_inline(inline: &mut Inline, base: &UrlBase) {
    match inline {
        Inline::Link { url, children, is_wikilink, .. } => {
            resolve_one_url(url, base, *is_wikilink, UrlKind::Internal);
            resolve_urls_in_inlines(children, base);
        }
        Inline::Image { src, is_wikilink, .. } => {
            resolve_one_url(src, base, *is_wikilink, UrlKind::Asset);
        }
        Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children) | Inline::Mark(children) => {
            resolve_urls_in_inlines(children, base);
        }
        Inline::Text(_)
        | Inline::Code(_)
        | Inline::LineBreak
        | Inline::FootnoteRef(_)
        | Inline::TaskMarker(_)
        | Inline::Embed(_)
        | Inline::Other(_) => {}
    }
}

fn resolve_one_url(url: &mut Url, base: &UrlBase, is_wikilink: bool, kind: UrlKind) {
    let site = base.site_url.trim_end_matches('/');
    match url {
        Url::Unresolved(raw) => {
            // An image the vault names resolves through the same engine the
            // site build uses, so the email points at the file the published
            // site serves, not at `{site}/{path as typed}`.
            let published = (kind == UrlKind::Asset)
                .then(|| base.vault.and_then(|v| v.published_path(raw)))
                .flatten();
            let href = match published {
                Some(path) => format!("{site}{path}"),
                None => {
                    let href = resolve_url(raw, base.site_url, base.article_url, is_wikilink);
                    // A reference the vault cannot name still ships as a URL on
                    // this site; remember it so the send can refuse and say so.
                    if let (Some(v), UrlKind::Asset) = (base.vault, kind) {
                        if href.strip_prefix(site).is_some_and(|p| p.starts_with('/')) {
                            v.unresolved.borrow_mut().insert(raw.clone());
                        }
                    }
                    href
                }
            };
            *url = Url::resolved(href, kind);
        }
        // The embed dispatcher already resolved a lone `![[…]]` to the
        // published root-absolute path; an email needs it absolute.
        Url::Resolved(r) if r.kind == UrlKind::Asset && r.href.starts_with('/') && !r.href.starts_with("//") => {
            if let Some(v) = base.vault {
                // The dispatcher percent-encodes; the vault records real names.
                v.record(&urlencoding::decode(&r.href).map_or_else(|_| r.href.clone(), |d| d.into_owned()));
            }
            r.href = format!("{site}{}", r.href);
        }
        Url::Resolved(_) => {}
    }
}

fn resolved_href(url: &Url) -> String {
    match url {
        Url::Resolved(r) => r.href.clone(),
        Url::Unresolved(s) => {
            debug_assert!(
                false,
                "Url::Unresolved({s:?}) reached the email renderer — resolve_document_urls missing or buggy"
            );
            s.clone()
        }
    }
}

/// True when a container HAD children and they all rendered to nothing —
/// which today means the only thing inside it was a footnote definition that
/// got hoisted to the endnote section. Ported from
/// `moss_core::ast::render::hoist_emptied` (`pub(super)`, not reachable from
/// here) — same contract: exact emptiness, never `.trim()`, so a child that
/// rendered nothing but whitespace stays.
fn hoist_emptied(children: &[Block], rendered: &str) -> bool {
    !children.is_empty() && rendered.is_empty()
}

/// Per-email-send state threaded through the HTML tree walk: the footnote
/// numbering (built once, up front, so it agrees with the numbers the plain-
/// text sibling assigns the same document), which labels have already been
/// hoisted to the endnote section, and the endnote bodies collected so far.
struct EmailHtmlState<'a> {
    site_url: &'a str,
    /// The language a diagram picture's alt text is written in.
    lang: moss_build::i18n::Language,
    index: FootnoteIndex,
    hoisted: HashSet<String>,
    endnotes: Vec<(usize, String)>,
}

/// Render a parsed, URL-resolved email `Document` to email-safe HTML with
/// inline styles.
///
/// A dedicated tree walk rather than `moss_core::ast::render::render_document`
/// because `RenderHooks` only ever hooked link/image/math/shortcode/heading
/// decisions, never the block-level HTML (paragraph/list/table/blockquote/
/// code), because the page has always hardcoded those as class-based HTML for
/// its external stylesheet. Email needs the opposite — every element styled
/// inline, since mail clients strip `<style>` blocks and external CSS — so
/// reusing `render_document` would mean growing `RenderHooks` to cover every
/// block variant for a single, non-representative caller. Walking the same
/// `Block`/`Inline` tree directly gets the "parse once" win (one parser, one
/// footnote index, one URL-resolution pass) without that trait bloat.
pub(super) fn render_email_body_html(doc: &Document, site_url: &str, lang: moss_build::i18n::Language) -> String {
    let mut state = EmailHtmlState {
        site_url,
        lang,
        index: FootnoteIndex::build(&doc.blocks),
        hoisted: HashSet::new(),
        endnotes: Vec::new(),
    };
    let mut out = String::new();
    render_email_blocks(&doc.blocks, &mut state, &mut out);
    state.endnotes.sort_by_key(|(n, _)| *n);
    if !state.endnotes.is_empty() {
        out.push_str(r#"<hr style="border: none; border-top: 1px solid #e5e5e5; margin: 32px 0 16px;">"#);
        out.push('\n');
        for (n, body) in &state.endnotes {
            out.push_str(&format!(
                r#"<div style="margin: 0 0 8px; color: #666; font-size: 14px; line-height: 1.6;"><sup style="font-size: 12px;">{n}</sup>&nbsp;{body}</div>"#
            ));
            out.push('\n');
        }
    }
    out
}

fn render_email_blocks(blocks: &[Block], state: &mut EmailHtmlState, out: &mut String) {
    for block in blocks {
        render_email_block(block, state, out);
    }
}

fn render_email_blocks_to_string(blocks: &[Block], state: &mut EmailHtmlState) -> String {
    let mut buf = String::new();
    render_email_blocks(blocks, state, &mut buf);
    buf
}

/// A footnote body's paragraphs render without their own `<p>` wrapper (the
/// endnote `<div>` already supplies block context) — consecutive paragraphs
/// get a `<br><br>` separator instead. Any other block shape (a list, a
/// nested quote) falls back to the normal block renderer.
fn render_footnote_body(children: &[Block], state: &mut EmailHtmlState) -> String {
    let mut buf = String::new();
    let mut prev_was_paragraph = false;
    for block in children {
        if let Block::Paragraph(inlines) = block {
            if prev_was_paragraph {
                buf.push_str("<br><br>");
            }
            render_email_inlines(inlines, state, &mut buf);
            prev_was_paragraph = true;
        } else {
            render_email_block(block, state, &mut buf);
            prev_was_paragraph = false;
        }
    }
    buf
}

fn render_email_block(block: &Block, state: &mut EmailHtmlState, out: &mut String) {
    match block {
        Block::Heading { level, children, .. } => {
            let (size, margin_top) = match level {
                1 => (28u32, 0u32),
                2 => (24, 32),
                3 => (20, 28),
                _ => (18, 24),
            };
            out.push_str(&format!(
                r#"<div style="font-size: {size}px; font-weight: 600; color: #111; margin: {margin_top}px 0 16px; line-height: 1.3;">"#
            ));
            render_email_inlines(children, state, out);
            out.push_str("</div>\n");
        }
        Block::Paragraph(children) => {
            out.push_str(r#"<p style="margin: 0 0 16px; color: #333; font-size: 16px; line-height: 1.6;">"#);
            render_email_inlines(children, state, out);
            out.push_str("</p>\n");
        }
        Block::Callout { kind, title, children, .. } => {
            let display_title = title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(html_escape)
                .unwrap_or_else(|| kind.default_title().to_string());
            out.push_str(r#"<div style="border-left: 3px solid #999; background: #f7f7f7; padding: 12px 16px; margin: 0 0 16px; border-radius: 4px;">"#);
            out.push_str(&format!(
                r#"<div style="font-weight: 600; color: #333; margin: 0 0 8px;">{display_title}</div>"#
            ));
            render_email_blocks(children, state, out);
            out.push_str("</div>\n");
        }
        Block::List { ordered, start, items, .. } => {
            // Single-paragraph items render their inline content inline (no
            // extra `<p>`), matching `ast::render::render_block`'s tight-list
            // heuristic and (structurally) pulldown-cmark's own behavior for
            // genuinely tight lists, which is what the raw event stream gives.
            let mut body = String::new();
            let mut kept = 0usize;
            for item_blocks in items {
                let mut item = String::new();
                if let [Block::Paragraph(inlines)] = item_blocks.as_slice() {
                    render_email_inlines(inlines, state, &mut item);
                } else {
                    render_email_blocks(item_blocks, state, &mut item);
                }
                if hoist_emptied(item_blocks, &item) {
                    continue;
                }
                kept += 1;
                body.push_str("<li>");
                body.push_str(&item);
                body.push_str("</li>\n");
            }
            if items.is_empty() || kept > 0 {
                let list_style = r#"margin: 0 0 16px; padding-left: 24px; color: #333; font-size: 16px; line-height: 1.6;"#;
                if *ordered {
                    out.push_str("<ol");
                    if let Some(n) = start {
                        if *n != 1 {
                            out.push_str(&format!(r#" start="{n}""#));
                        }
                    }
                    out.push_str(&format!(r#" style="{list_style}">"#));
                } else {
                    out.push_str(&format!(r#"<ul style="{list_style}">"#));
                }
                out.push('\n');
                out.push_str(&body);
                out.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
            }
        }
        Block::DefinitionList(children) => {
            out.push_str(r#"<dl style="margin: 0;">"#);
            out.push('\n');
            render_email_blocks(children, state, out);
            out.push_str("</dl>\n");
        }
        Block::DefinitionTitle(children) => {
            out.push_str(r#"<dt style="margin: 0 0 4px; color: #111; font-weight: 600; font-size: 16px; line-height: 1.6;">"#);
            render_email_inlines(children, state, out);
            out.push_str("</dt>\n");
        }
        Block::DefinitionDefinition(children) => {
            out.push_str(r#"<dd style="margin: 0 0 16px; padding-left: 24px; color: #333; font-size: 16px; line-height: 1.6;">"#);
            // A tight definition (one paragraph) renders its inlines without a
            // `<p>`, the same as a tight list item.
            if let [Block::Paragraph(inlines)] = children.as_slice() {
                render_email_inlines(inlines, state, out);
            } else {
                render_email_blocks(children, state, out);
            }
            out.push_str("</dd>\n");
        }
        Block::CodeBlock { lang, value } => {
            // A diagram is sent as its picture hosted on the site; one with no
            // picture (it does not draw) is sent as its source.
            let picture = lang
                .as_deref()
                .filter(|info| moss_core::ast::is_diagram_lang(info))
                .and_then(|_| crate::build::emit::diagram_png::email_diagram_html(value, state.site_url, state.lang));
            if let Some(img) = picture {
                out.push_str(r#"<p style="margin: 0 0 16px;">"#);
                out.push_str(&img);
                out.push_str("</p>\n");
            } else {
                out.push_str(r#"<pre style="background: #f5f5f5; padding: 16px; border-radius: 4px; overflow-x: auto; margin: 0 0 16px;"><code style="font-family: monospace; font-size: 14px; color: #333;">"#);
                out.push_str(&html_escape(value));
                out.push_str("</code></pre>\n");
            }
        }
        Block::Table { header, rows, alignments, .. } => {
            let cell_style = |col: usize| -> &'static str {
                match alignments.get(col) {
                    Some(ColumnAlignment::Left) => "text-align: left; ",
                    Some(ColumnAlignment::Center) => "text-align: center; ",
                    Some(ColumnAlignment::Right) => "text-align: right; ",
                    _ => "",
                }
            };
            out.push_str(r#"<table style="border-collapse: collapse; width: 100%; margin: 0 0 16px;">"#);
            out.push_str("<thead><tr>");
            for (col, cell) in header.iter().enumerate() {
                out.push_str(&format!(r#"<th style="{}padding: 8px; border: 1px solid #eee;">"#, cell_style(col)));
                render_email_inlines(cell, state, out);
                out.push_str("</th>");
            }
            out.push_str("</tr></thead>\n");
            for row in rows {
                out.push_str("<tr>");
                for (col, cell) in row.iter().enumerate() {
                    out.push_str(&format!(r#"<td style="{}padding: 8px; border: 1px solid #eee;">"#, cell_style(col)));
                    render_email_inlines(cell, state, out);
                    out.push_str("</td>");
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</table>\n");
        }
        Block::BlockQuote(children) => {
            let body = render_email_blocks_to_string(children, state);
            if !hoist_emptied(children, &body) {
                out.push_str(r#"<blockquote style="border-left: 3px solid #ddd; padding: 8px 16px; margin: 0 0 16px; color: #666;">"#);
                out.push_str(&body);
                out.push_str("</blockquote>\n");
            }
        }
        Block::Shortcode(_) => {
            // `:::name ... :::` blocks are stripped pre-parse by
            // `expand_recent_then_strip` — never reached.
        }
        // Where a block was written; an email has no source to point back to.
        Block::SourceMark { .. } | Block::BlockId(_) => {}
        Block::ThematicBreak => {
            out.push_str(r#"<hr style="border: none; border-top: 1px solid #eee; margin: 24px 0;">"#);
            out.push('\n');
        }
        Block::Figure { image, caption, .. } => {
            // `implicit_figure: false` in `email_parse_config` means the
            // parser never promotes an image-only paragraph to a Figure;
            // this arm is defensive (render the image plus a plain caption
            // line) rather than reachable.
            render_email_inline(image, state, out);
            if let Some(cap) = caption {
                if !cap.is_empty() {
                    out.push_str(r#"<div style="color: #666; font-size: 14px; margin: 4px 0 16px;">"#);
                    render_email_inlines(cap, state, out);
                    out.push_str("</div>");
                }
            }
        }
        Block::LinkCard { children, .. } => {
            // Grid-cell-only construct; `:::grid` is stripped pre-parse the
            // same as any other shortcode — never reached.
            render_email_blocks(children, state, out);
        }
        Block::FootnoteDefinition { label, children } => {
            if state.hoisted.insert(label.clone()) {
                let body = render_footnote_body(children, state);
                let n = state.index.number(label).unwrap_or(usize::MAX);
                state.endnotes.push((n, body));
            } else {
                render_email_blocks(children, state, out);
            }
        }
        // Draws nothing, and an email is parsed without source lines, so none is here.
        Block::SourceMark { .. } | Block::BlockId(_) => {}
        Block::Other(_) | Block::Embed(_) => {
            // Raw HTML passthrough — dropped for email-client safety.
        }
    }
}

fn render_email_inlines(inlines: &[Inline], state: &mut EmailHtmlState, out: &mut String) {
    for inline in inlines {
        render_email_inline(inline, state, out);
    }
}

fn render_email_inline(inline: &Inline, state: &mut EmailHtmlState, out: &mut String) {
    match inline {
        Inline::Text(t) => out.push_str(&html_escape(t)),
        Inline::Link { url, title, children, .. } => {
            let href = resolved_href(url);
            let mut content = String::new();
            render_email_inlines(children, state, &mut content);
            let title_attr = match title.as_deref() {
                Some(t) if !t.is_empty() => format!(r#" title="{}""#, html_escape(t)),
                _ => String::new(),
            };
            out.push_str(&format!(
                r#"<a href="{}"{title_attr} style="color: #0066cc;">{content}</a>"#,
                html_escape(&href),
            ));
        }
        Inline::Image { src, alt, .. } => {
            let href = resolved_href(src);
            out.push_str(&moss_core::render::image::synthesize_image_html(
                &href,
                alt,
                &moss_core::asset_snapshot::AssetSnapshot::new(),
                moss_core::render::image::ImageContext::EmailBody { width: None, height: None },
                &moss_core::render::image::ImageRenderOptions::default(),
            ));
        }
        Inline::Emphasis(children) => {
            out.push_str("<em>");
            render_email_inlines(children, state, out);
            out.push_str("</em>");
        }
        Inline::Strong(children) => {
            out.push_str(r#"<strong style="font-weight: 600;">"#);
            render_email_inlines(children, state, out);
            out.push_str("</strong>");
        }
        Inline::Code(c) => out.push_str(&email_code_span(c)),
        Inline::Strikethrough(children) => {
            out.push_str("<del>");
            render_email_inlines(children, state, out);
            out.push_str("</del>");
        }
        Inline::Mark(children) => {
            out.push_str("<mark>");
            render_email_inlines(children, state, out);
            out.push_str("</mark>");
        }
        Inline::FootnoteRef(label) => {
            let marker = match state.index.number(label) {
                Some(n) => n.to_string(),
                None => format!("[^{label}]"),
            };
            out.push_str(&format!(
                r#"<sup style="font-size: 12px; line-height: 0;">{}</sup>"#,
                html_escape(&marker)
            ));
        }
        Inline::TaskMarker(checked) => {
            out.push_str(if *checked { "[x]&nbsp;" } else { "[ ]&nbsp;" });
        }
        Inline::LineBreak => out.push_str("<br>\n"),
        // An embedded film, sound or frame is raw HTML too.
        Inline::Embed(_) => {}
        Inline::Other(html) => {
            if let Some((tex, display)) = math_node_parts(html) {
                match crate::build::emit::math_png::email_math_html(&tex, display, state.site_url) {
                    Some(img) => out.push_str(&img),
                    None => out.push_str(&email_code_span(&math_source(&tex, display))),
                }
            }
            // A non-math `Inline::Other` is raw HTML passthrough — dropped
            // for email-client safety, same as `Block::Other` above.
        }
    }
}
/// Wrap `text` in the email-safe styled code span both the body and the
/// endnote section use for `Inline::Code` and a refused math fallback.
///
/// Unlike an event walker, this never needs an `in_image`
/// branch: `Inline::Image.alt` is a flat `String` the shared parser already
/// built (moss-core's `Tag::Image` alt-collection loop applies the exact same
/// bare-code / delimited-math / space-for-break rules this file's walker used
/// to apply by hand — see `ast::parser`), so by the time this renderer sees a
/// `Code` or `Other` (math) inline, it is never inside an alt buffer.
fn email_code_span(text: &str) -> String {
    format!(
        r#"<code style="background: #f0f0f0; padding: 2px 4px; border-radius: 3px; font-family: monospace; font-size: 14px;">{}</code>"#,
        html_escape(text)
    )
}

/// Resolve a possibly-relative URL against a site base URL.
///
/// `article_url` is the article's OWN published URL (the caller's
/// `read_on_web_url`). A destination that is only a fragment (`#section`)
/// names a place in the CURRENT article, so it must resolve against
/// `article_url`, not `site_url` — resolving it against the site base
/// pointed every same-page link at the HOMEPAGE, where the section does
/// not exist. The page-side resolver gets this for free by keeping such
/// links raw (`ast::resolve_urls`, `UrlKind::Anchor`); email has no
/// "current page" unless it is passed one. `article_url` is already a
/// full URL, so concatenating the leading-`#` fragment onto it is valid
/// with or without a trailing slash.
///
/// Non-relative schemes pass through untouched. The list mirrors the
/// page-side `classify_unresolved_kind` — `tel:` and `data:` included,
/// because prefixing the site base onto `tel:+15551234567` produces a
/// nonexistent site URL instead of a dialable number.
///
/// `is_wikilink` mirrors `resolve_urls.rs::resolve_link_urls`'s own
/// `is_wikilink` branch on a `#fragment` destination: a wikilink fragment
/// (`[[#My Heading]]`) names a HEADING, which the page renders with a
/// slugged id, while a markdown-link fragment (`[x](#my-heading)`) is
/// already the literal id the author typed and must stay raw.
fn resolve_url(url: &str, site_url: &str, article_url: &str, is_wikilink: bool) -> String {
    if url.starts_with('#') {
        // `moss_core::ast::resolve_urls::slug_wikilink_suffix` takes the
        // suffix WITH its leading `#` and returns it the same way, so no
        // reassembly is needed beyond appending it to the article URL.
        let frag = if is_wikilink {
            moss_core::ast::resolve_urls::slug_wikilink_suffix(url)
        } else {
            url.to_string()
        };
        return format!("{article_url}{frag}");
    }
    if moss_core::resolve::link_class::is_external(url) {
        return url.to_string();
    }
    let base = site_url.trim_end_matches('/');
    let path = url
        .strip_prefix("./")
        .or_else(|| url.strip_prefix('/'))
        .unwrap_or(url);
    format!("{base}/{path}")
}

