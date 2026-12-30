//! Centralized link resolution — ALL wikilink handling (body AND frontmatter) happens here.
//!
//! This module provides shared types for the resolve phase of the
//! build pipeline, a fuzzy path resolver that wraps
//! [`ContentGraph::resolve_path`](crate::content_graph::ContentGraph::resolve_path)
//! (in `content_graph.rs`, the one function that decides which site file a
//! target names; `asset_class::resolve_file_target` is its file-reference view),
//! and the top-level [`resolve_content`] function that ties all phases together.
//!
//! **Architectural boundary:** Downstream code (markdown.rs, render.rs) receives
//! already-resolved paths. Do NOT add wikilink parsing or resolution elsewhere.

use crate::asset_snapshot::AssetSnapshot;
use crate::content_graph::ContentGraph;
use std::collections::HashMap;

pub mod editor;
pub use editor::resolve_references;

pub mod asset_class;
pub mod asset_registry;
pub mod embed_renderer;
pub mod block_ids;
pub mod embeds;
pub mod ext_kind;
pub mod folder_class;
pub mod reference;
pub mod fuzzy_path;
pub mod link_class;
pub mod output_url;
pub mod title_params;
pub mod wikilink_dispatch;
pub mod md_extract;
pub mod authored_assets;
/// Text-level passes before parsing: CriticMarkup and `%%` comments.
pub mod source;
pub use source::{prepare_markdown_source, prepare_markdown_source_mapped};

/// A link going out from a document.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OutgoingLink {
    pub target_path: String,
    pub display_text: String,
    pub link_type: LinkType,
}

/// The kind of link syntax used.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LinkType {
    /// `[[target]]` or `[[target|display]]`
    Wikilink,
    /// `![[target]]` — an embedded/transcluded reference
    Embed,
    /// Standard markdown `[text](url)`
    Standard,
}

/// What a resolve diagnostic is about.
///
/// Only one variant carries a consequence today: `MissingAsset` is what moss
/// refuses to publish over. Everything else is a warning the build logs and
/// moves past, so it stays lumped under `Other` until something needs to act on
/// it — a kind nobody branches on is a kind that drifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagnosticKind {
    /// An image/video/audio reference that resolves to no file on disk. A
    /// published site cannot contain one, so a build that produces any of these
    /// cannot be deployed.
    MissingAsset,
    /// A `#text` embed of a file type no installed plugin derives text from.
    /// The embed shows no text, so the build counts it as a problem.
    UnderivedEmbed,
    /// Anything else — an unresolved wikilink, a broken embed, a bad heading
    /// anchor. Logged, never blocking.
    #[default]
    Other,
}

/// A diagnostic message from the resolve phase.
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub message: String,
    pub source_path: String,
    pub reference: String,
    pub kind: DiagnosticKind,
}

impl Diagnostic {
    /// A message about one reference, logged and never blocking.
    pub(crate) fn about(message: String, source_path: &str, reference: &str) -> Self {
        Self { message, source_path: source_path.to_string(), reference: reference.to_string(), kind: DiagnosticKind::Other }
    }
}

/// Result of resolving all Obsidian syntax in a markdown file.
#[derive(Debug)]
pub struct ResolveResult {
    /// Clean markdown with all Obsidian syntax resolved.
    pub content_markdown: String,
    /// All outgoing links from this document.
    pub outgoing_links: Vec<OutgoingLink>,
    /// Warnings and errors encountered during resolution.
    pub diagnostics: Vec<Diagnostic>,
    /// (target_path, source_path) pairs for embed dependency tracking.
    pub embed_deps: Vec<(String, String)>,
    /// See [`embeds::DeferredResult::drawn_files`].
    pub drawn_files: Vec<String>,
    /// The first ready derived embed's facts (`title`, `description`), for
    /// pages that infer those fields from what they embed.
    pub derived_facts: embeds::derived::DerivedFacts,
    /// Where each line of `content_markdown` was written; built only when asked for.
    pub line_map: Option<crate::resolve::embeds::line_map::LineMap>,
}

/// Resolve all Obsidian syntax in a markdown file, producing clean standard markdown.
///
/// Pipeline order:
/// 1. Separate frontmatter from body
/// 2. Resolve wikilinks (first pass) -- standard `[[…]]` and `![[…]]` to markdown links / embed markers
/// 3. Resolve embed placeholders -- inline `<!-- moss-embed:… -->` markers with file content
/// 4. Resolve wikilinks (second pass) -- catch wikilinks introduced by embedded content
/// 5. Rejoin frontmatter + resolved body
///
/// Block ids (`^id`), callout transformation, bare-filename image resolution and standard
/// markdown link resolution (`[text](target.md)`) are not done here; they
/// belong to the typed AST (`crates/moss-core/src/ast/`). For standard
/// markdown links, the AST visitor (`ast/resolve_urls::resolve_link_urls`)
/// emits a `moss-resolved:` sentinel, so `classify_url`
/// decoder drives page_map / external_url_map / wikilink-class decoding.
pub fn resolve_content(
    source_path: &str,
    raw_markdown: &str,
    graph: &ContentGraph,
    file_reader: &dyn Fn(&str) -> Option<String>,
) -> ResolveResult {
    let handlers = embeds::MarkerHandlers::new();
    resolve_content_with_handlers(source_path, raw_markdown, graph, file_reader, &handlers)
}

/// Variant of [`resolve_content`] that threads custom [`embeds::MarkerHandlers`]
/// (resolvers for Deferred markers: notebook, table, plugin renderers) through
/// the pipeline.
///
/// Built-in-only pipelines should call [`resolve_content`]. Pipelines that load
/// plugins at init time build a handler set once and call this variant.
///
/// The handler registry fires in a **new step 4.25** that runs after embed
/// resolution and before the second wikilink pass. This ordering lets
/// Deferred handlers splice content that may itself contain wikilinks.
pub fn resolve_content_with_handlers(
    source_path: &str,
    raw_markdown: &str,
    graph: &ContentGraph,
    file_reader: &dyn Fn(&str) -> Option<String>,
    handlers: &embeds::MarkerHandlers<'_>,
) -> ResolveResult {
    resolve_content_with_derivations(
        source_path,
        raw_markdown,
        graph,
        file_reader,
        handlers,
        &AssetSnapshot::new(),
        None,
    )
}

/// [`resolve_content_with_handlers`] plus an [`AssetSnapshot`] and derivations:
/// embeds of an `(extension, fragment)` pair in `derivations.table` splice what
/// the reader says instead of rendering a viewer. With `None` it is the plain
/// handler variant.
pub fn resolve_content_with_derivations(
    source_path: &str,
    raw_markdown: &str,
    graph: &ContentGraph,
    file_reader: &dyn Fn(&str) -> Option<String>,
    handlers: &embeds::MarkerHandlers<'_>,
    assets: &AssetSnapshot,
    derivations: Option<&embeds::derived::Derivations<'_>>,
) -> ResolveResult {
    resolve_content_mapped(source_path, raw_markdown, graph, file_reader, handlers, assets, derivations, false)
}

/// [`resolve_content_with_derivations`] that, when `track_lines`, also returns
/// where each line of the result was written.
#[allow(clippy::too_many_arguments)]
pub fn resolve_content_mapped(
    source_path: &str,
    raw_markdown: &str,
    graph: &ContentGraph,
    file_reader: &dyn Fn(&str) -> Option<String>,
    handlers: &embeds::MarkerHandlers<'_>,
    // Not yet consumed.
    _assets: &AssetSnapshot,
    derivations: Option<&embeds::derived::Derivations<'_>>,
    track_lines: bool,
) -> ResolveResult {
    // Step 1: Separate frontmatter from body.
    let (frontmatter, body) = split_frontmatter(raw_markdown);
    let fm_lines = frontmatter.map_or(0, |fm| fm.lines().count());
    let body_map = track_lines.then(|| crate::resolve::embeds::line_map::LineMap::seed(raw_markdown, None).skip(fm_lines));

    // pulldown-cmark parses `[[…]]` / `![[…]]` natively via
    // `Options::ENABLE_WIKILINKS` (set at every Parser::new_ext site),
    // and `process_markdown_file` dispatches each event directly (see
    // `moss_core::ast::dispatch_wikilink_embeds`), so this path does not
    // dispatch embeds. `![alt](file.pdf)` is not rewritten to a
    // `moss:kind=pdf` embed: authors who want non-image embeds use the
    // wikilink form `![[report.pdf]]`.
    let outgoing_links: Vec<OutgoingLink> = Vec::new();
    let diagnostics: Vec<Diagnostic> = Vec::new();

    // Pre-pass that lowers block-level wikilinks into marker comments BEFORE pulldown-cmark sees them. Two classes of
    // wikilink need this treatment because their output is block-level
    // HTML, and pulldown-cmark wraps single-image paragraphs in `<p>`
    // unconditionally:
    //   - **markdown transclusions** (`![[note]]`, `![[note.md]]`,
    //     `![[note#section]]`) → `<!-- moss-embed:TARGET -->` for
    //     `embeds::resolve_embeds` to inline the body.
    //   - **folder-list embeds** (`![[/dir/|limit:N]]`) →
    //     `<!-- MOSS_MARKER_FOLDER_LIST:… -->` for moss-build's marker
    //     handlers to expand into card grids.
    // Left to the wikilink dispatcher, the markers would be emitted inside
    // `<p>` (paragraph context), and `resolve_embeds` would never see them
    // (it scans markdown lines, not rendered HTML), so both shapes are
    // converted here.
    let mut lowering_diagnostics = Vec::new();
    let body = lower_transclusion_and_folder_wikilinks(body, graph, source_path, derivations, &mut lowering_diagnostics);

    // Step 3: Resolve markdown transclusion embeds. A transcluded note's own
    // block embeds (tables, notes, folders) are lowered from its own path
    // before its text is inlined, as its own page lowers them; that page
    // reports their diagnostics, so they are not repeated here. Its other
    // wikilinks reach the wikilink dispatcher with the host page's own.
    let lowering_reader = |path: &str| {
        file_reader(path).map(|raw| {
            let (fm, note_body) = split_frontmatter(&raw);
            let lowered = lower_transclusion_and_folder_wikilinks(note_body, graph, path, derivations, &mut Vec::new());
            format!("{}{lowered}", fm.unwrap_or(""))
        })
    };
    let embed_result = embeds::resolve_embeds_mapped(&body, source_path, &lowering_reader, body_map.as_ref());
    let mut diagnostics = diagnostics;
    diagnostics.extend(lowering_diagnostics);
    diagnostics.extend(embed_result.diagnostics);
    let mut embed_deps = embed_result.embed_deps;

    // Step 3.5: Resolve Deferred markers (notebook, table, plugins). The
    // output is parsed as markdown, but embeds were lowered above, so a
    // handler must not emit `![[…]]`: built-in handlers emit HTML, or (a
    // table's `style:list`) a markdown list whose cells have embeds escaped.
    // Skipped cheaply if handlers is empty.
    let deferred_result = embeds::resolve_deferred_markers_mapped(&embed_result.content, handlers, embed_result.line_map.as_ref());
    diagnostics.extend(deferred_result.diagnostics);
    let drawn_files = deferred_result.drawn_files;

    // Step 3.6: splice derived text. After the passes above so the text is
    // never scanned for embed markers; it still flows through the one
    // markdown pipeline like a transcluded note.
    let (deferred_content, derived_facts, body_lines) = match derivations {
        Some(d) => {
            let spliced = embeds::derived::splice_markers(&deferred_result.content, source_path, d, deferred_result.line_map.as_ref());
            embed_deps.extend(spliced.deps);
            (spliced.content, spliced.facts, spliced.line_map)
        }
        None => (deferred_result.content, Default::default(), deferred_result.line_map),
    };

    // Standard markdown links are not resolved here. The typed AST
    // visitor (`crates/moss-core/src/ast/resolve_urls.rs::resolve_link_urls`)
    // does it, emitting the `moss-resolved:<path>` sentinel that `classify_url`
    // decoder consumes for `page_map` / `external_url_map` / wikilink-class
    // decoding. `outgoing_links` remains empty at this layer; the AST
    // visitor's OutgoingLink Vec is consumed downstream in
    // `process_markdown_file`.

    // Step 5: Resolve frontmatter wikilinks + rejoin with resolved body.
    let content_markdown = match frontmatter {
        Some(fm) => {
            let resolved_fm = resolve_frontmatter_wikilinks(fm, graph, source_path);
            diagnostics.extend(resolved_fm.diagnostics);
            format!("{}{}", resolved_fm.content, deferred_content)
        }
        None => deferred_content,
    };
    // The frontmatter keeps its lines, so the page's own lines lead the map.
    let line_map = body_lines.map(|body| {
        let mut map = crate::resolve::embeds::line_map::LineMap::seed(raw_markdown, None);
        map.truncate(fm_lines);
        map.extend(&body);
        map
    });

    ResolveResult {
        content_markdown,
        outgoing_links,
        diagnostics,
        embed_deps,
        drawn_files,
        derived_facts,
        line_map,
    }
}

/// Lower wikilink-form markdown transclusions
/// (`![[note]]` / `![[note.md]]` / `![[note#section]]`) into the
/// `<!-- moss-embed:TARGET -->` marker shape that
/// [`embeds::resolve_embeds`] consumes. Pure text rewrite — no I/O.
///
/// Why this pre-pass exists: most wikilink handling goes through this
/// crate's own AST visitor ([`crate::ast::dispatch_wikilink_embeds`]),
/// called from moss-build's `process_markdown_file`. But
/// `embeds::resolve_embeds` runs BEFORE pulldown-cmark, so the
/// dispatcher cannot emit the marker in time. We pre-convert the
/// transclusion wikilinks here.
///
/// Only `.md`-extension wikilinks (and extension-less wikilinks
/// resolving to `.md` files) are rewritten. Image / pdf / iframe /
/// video / audio / 3d / notebook / table embeds still flow through the
/// wikilink dispatcher untouched.
///
/// Inert regions are honored via [`crate::inert_regions`], the one shared
/// scanner: a wikilink inside a code fence, an indented code block, an
/// inline code span or an HTML comment is left exactly as written. The
/// inline-code and comment cases are new — this pass used to carry its own
/// fence-only tracker, so `` `![[note]]` `` in prose was rewritten into a
/// marker and `<!-- ![[note]] -->` was rewritten into a nested comment.
fn lower_transclusion_and_folder_wikilinks(
    body: &str,
    graph: &ContentGraph,
    source_path: &str,
    derivations: Option<&embeds::derived::Derivations<'_>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> String {
    let mut output_lines: Vec<String> = Vec::with_capacity(body.lines().count() + 1);
    // The mask is byte-length- and line-preserving, so an offset in a masked
    // line indexes the real line: a `![[` that survives in the mask is live,
    // one that was blanked out is code or comment.
    let masked = crate::inert_regions::mask_inert(body);
    for (line, masked_line) in body.lines().zip(masked.lines()) {
        // Nothing live to rewrite — covers whole-line inert regions (fenced
        // and indented code) and ordinary prose alike.
        if !masked_line.contains("![") {
            output_lines.push(line.to_string());
            continue;
        }

        // Rewrite `![[…]]` wikilinks, and standard `![alt](dest)` images that
        // name the same kinds of target, where the resolved target is a
        // markdown file. Single-occurrence per line is the common case;
        // a loop handles multi-occurrence safely.
        let mut rewritten = String::with_capacity(line.len());
        let mut rest = line;
        let mut line_images: Option<HashMap<usize, (String, String, usize)>> = None;
        while let Some(start) = rest.find("![") {
            // Split once at the marker and name what follows. Every bail below is
            // a plain `break` or an unchanged `rest`: `rest` already points at the
            // unconsumed marker, and the `push_str(rest)` after the loop emits it
            // verbatim — which is the no-rewrite behaviour these paths want anyway.
            let Some((before, from_marker)) = rest.split_at_checked(start) else {
                break;
            };
            rewritten.push_str(before);
            rest = from_marker;
            // This occurrence is inert (inline code span or HTML comment on
            // an otherwise-live line): emit the author's `![` untouched and
            // keep scanning the rest of the line.
            let at = line.len() - rest.len();
            if masked_line.as_bytes().get(at..at + 2) != Some(b"![".as_slice()) {
                let Some(after) = rest.get(2..) else { break };
                rewritten.push_str("![");
                rest = after;
                continue;
            }
            // A backslash before the `!` escapes it: `\![](note.md)` is the
            // author's text, not an image. An even run of backslashes is
            // escaped backslashes and leaves the `!` live.
            let escaped = line.as_bytes()[..at].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1;
            if escaped {
                let Some(after) = rest.get(2..) else { break };
                rewritten.push_str("![");
                rest = after;
                continue;
            }
            // `token` is the whole `![[…]]` or `![alt](dest)`; `inner` is its
            // wiki-form content (`target|pothole`); `remainder` is everything
            // past it. For a standard image the bracket text is the pothole:
            // the two spellings are one reference, read by one rule.
            let (inner, token, remainder) = if rest.starts_with("![[") {
                let Some(after) = rest.get(3..) else { break };
                let Some(end) = after.find("]]") else { break };
                let (Some(inner), Some(token), Some(remainder)) =
                    (after.get(..end), rest.get(..3 + end + 2), after.get(end + 2..))
                else {
                    break;
                };
                (inner.to_string(), token, remainder)
            } else {
                // The line is scanned once, not once per marker: a line of
                // thousands of images would otherwise be quadratic.
                let images = line_images.get_or_insert_with(|| standard_embed_images(line));
                let Some((dest, alt, len)) = images.get(&at).cloned() else {
                    let Some(after) = rest.get(2..) else { break };
                    rewritten.push_str("![");
                    rest = after;
                    continue;
                };
                let (Some(token), Some(remainder)) = (rest.get(..len), rest.get(len..)) else {
                    break;
                };
                (format!("{dest}|{alt}"), token, remainder)
            };
            match lower_embed(&inner, token.starts_with("![["), graph, source_path, derivations, diagnostics) {
                // Derived text is spliced in place of a whole line, so an
                // embed sharing its line with anything else stays as written.
                Some(replacement) if embeds::derived::parse_marker(&replacement).is_some() && line.trim() != token => {
                    rewritten.push_str(token)
                }
                // A table that shares its line, indentation included, cannot become a list
                // without splitting what holds it.
                Some(replacement) if line.trim_end() != token && replacement.starts_with(&format!("<!-- {}:", embed_renderer::MARKER_TABLE)) => {
                    rewritten.push_str(&replacement.replace(" -->", "|inline -->"))
                }
                Some(replacement) => rewritten.push_str(&replacement),
                None => rewritten.push_str(token),
            }
            rest = remainder;
        }
        rewritten.push_str(rest);
        output_lines.push(rewritten);
    }
    let mut out = output_lines.join("\n");
    if body.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The standard `![alt](dest)` images of one line that lower like `![[…]]`:
/// offset of the `!` -> (destination, alt text, token length).
///
/// A linked image (`[![alt](x.md)](url)`, or an image anywhere in a link's
/// text) stays an image inside its link, and reference-style images keep the
/// ordinary path. A raw `|` in the destination would read as the pothole
/// separator; a path that holds one is spelled `%7C`.
fn standard_embed_images(line: &str) -> HashMap<usize, (String, String, usize)> {
    let mut images = HashMap::new();
    // References arrive in source order with an enclosing link before what
    // it holds, so anything starting before the last link's end is in it.
    let mut link_end = 0;
    for r in md_extract::extract_md_references(line) {
        match r.syntax {
            md_extract::RefSyntax::MarkdownLink { .. } => link_end = link_end.max(r.byte_to),
            md_extract::RefSyntax::MarkdownImage { alt }
                if r.byte_from >= link_end
                    && !r.text.contains('|')
                    && ext_kind::is_transclusion_site_embed(&r.text) =>
            {
                images.insert(r.byte_from, (r.text, alt, r.byte_to - r.byte_from));
            }
            _ => {}
        }
    }
    images
}

/// What one embed (`target|pothole`, the content of `![[…]]`) lowers to, or
/// `None` when it stays as the author wrote it: an empty or unresolvable
/// target, or a kind the later dispatcher renders itself.
pub(in crate::resolve) fn lower_embed(
    inner: &str,
    wiki: bool,
    graph: &ContentGraph,
    source_path: &str,
    derivations: Option<&embeds::derived::Derivations<'_>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    let (file_part, anchor) = embeds::split_embed_target(inner);
    let mut resolve = |file_part: &str| {
        if !wiki { return fuzzy_path::resolve_reference(file_part, graph, source_path) }
        let (target, warning) = fuzzy_path::resolve_wikilink_warned(file_part, graph, source_path);
        diagnostics.extend(warning.map(|message| Diagnostic::about(message, source_path, file_part)));
        target
    };

    // Folder-list embed: trailing slash dispatches to the
    // `MOSS_MARKER_FOLDER_LIST` marker that moss-build's marker
    // handler resolves into a card grid. The pothole carries
    // params (limit:N, more, sort:axis) in pipe-encoded form.
    if let Some(marker) = embed_renderer::folder_list::listing_marker(inner, source_path) {
        return Some(marker);
    }

    let pothole_raw = inner.split_once('|').map_or("", |(_, params)| params);
    let params = embed_renderer::folder_list::classify_folder_segments(pothole_raw);
    // `levels` is a country map's list on its own, placed where the author writes it.
    if matches!(params.style.as_deref(), Some("map" | "levels")) {
        let target = if file_part.is_empty() && anchor == Some("") {
            source_path.to_string()
        } else {
            match resolve(file_part) {
                fuzzy_path::ResolvedRef::Found(path) => path,
                fuzzy_path::ResolvedRef::Unresolved => file_part.to_string(),
            }
        };
        let target = match anchor.filter(|a| !a.is_empty()) {
            Some(section) => format!("{target}#{section}"),
            None => target,
        };
        return Some(embed_renderer::folder_list::emit_marker(
            &embed_renderer::folder_list::marker_encode(&target),
            &embed_renderer::folder_list::marker_encode(source_path),
            &params,
        ));
    }

    // Skip empty target (`![[]]` is meaningless).
    if file_part.is_empty() {
        return None;
    }

    // Resolve via ContentGraph. Bail to no-rewrite if the
    // reference doesn't resolve — the wikilink dispatcher will
    // emit the `[unresolved](moss-unresolved:…)` link form.
    let fuzzy_path::ResolvedRef::Found(target_path) =
        resolve(file_part)
    else {
        return None;
    };
    let ext = embeds::derived::extension_of(&target_path);
    // A fragment some derivation declares for this extension: the text the
    // plugin derived, not a viewer. Other fragments (`#page=3`) fall through.
    if let Some(marker) = embeds::derived::claim_marker(&target_path, anchor, derivations) {
        return Some(marker);
    }
    // Nothing claims `#text` for this file type, so the embed stays as
    // written and the viewer shows no text. Say so rather than fail silently.
    if anchor == Some("text") && !crate::source_edit::policy::is_page_source(&ext) {
        diagnostics.push(Diagnostic {
            message: format!(
                "embed shows no text: no installed plugin derives text from .{ext} files; add the folder under [derive] in .moss/config.toml, or install the plugin that derives text from .{ext} files"
            ),
            source_path: source_path.to_string(),
            reference: format!("![[{inner}]]"),
            kind: DiagnosticKind::UnderivedEmbed,
        });
    }
    // Markdown transclusion: `![[note.md]]` →
    // `<!-- moss-embed:note.md[#anchor] -->`.
    if crate::source_edit::policy::is_page_source(&ext) {
        let target_with_anchor = match anchor {
            Some(a) => format!("{}#{}", target_path, a),
            None => target_path,
        };
        return Some(format!("<!-- {}:{} -->", embed_renderer::MARKER_MARKDOWN, target_with_anchor));
    }
    // Deferred-handler embeds: `.ipynb` → notebook marker,
    // `.csv` / `.tsv` → table marker. These extensions route to
    // moss-build's marker handlers; the wikilink dispatcher would
    // also produce these markers, but it runs AFTER
    // `resolve_deferred_markers`, so pre-converting here keeps
    // the existing marker-handler pipeline working.
    let marker_prefix = match ext.as_str() {
        "ipynb" => embed_renderer::MARKER_IPYNB,
        "csv" | "tsv" => embed_renderer::MARKER_TABLE,
        // Other extensions (.pdf / .mp4 / .png / etc.) flow through
        // the wikilink dispatcher untouched — those renderers
        // produce HTML inline, not deferred markers.
        _ => return None,
    };
    // A table carries its options and its page, which the build's warnings name.
    let query = if marker_prefix == embed_renderer::MARKER_TABLE {
        let enc = embed_renderer::folder_list::marker_encode;
        format!("?opts={}|from={}", enc(pothole_raw), enc(source_path))
    } else {
        String::new()
    };
    Some(format!("<!-- {marker_prefix}:{target_path}{query} -->"))
}

/// `content` with its frontmatter's `[[wikilinks]]` resolved to source paths
/// and its body as written: the frontmatter every page fact is read from.
pub fn with_frontmatter_links_resolved(content: &str, graph: &ContentGraph, source_path: &str) -> String {
    match split_frontmatter(content) {
        (Some(fm), body) => format!("{}{}", resolve_frontmatter_wikilinks(fm, graph, source_path).content, body),
        (None, _) => content.to_string(),
    }
}

pub struct FrontmatterResolveResult {
    /// The frontmatter text with `[[wikilinks]]` replaced by resolved paths.
    pub content: String,
    /// Diagnostics for unresolved references.
    pub diagnostics: Vec<Diagnostic>,
}

/// Resolve `[[wikilink]]` patterns in frontmatter text to content graph paths.
///
/// Unlike body wikilink resolution (which produces markdown links like
/// `[text](url)`), this function replaces `[[ref]]` with just the resolved
/// path string.  Surrounding quotes are preserved.
///
/// # Examples
///
/// - `sidebar: "[[news]]"` → `sidebar: "news.md"` (or resolved path)
/// - `sidebar: [[news]]` → `sidebar: news.md`
/// - `cover: "[[photo.jpg]]"` → `cover: "assets/photo.jpg"`
/// - Unresolved: `[[missing]]` → `missing` (brackets stripped, diagnostic emitted)
///
/// The input `frontmatter` should include the delimiter(s) (e.g. `---`).
/// Wikilinks in delimiter lines are not expected but won't cause issues.
pub fn resolve_frontmatter_wikilinks(
    frontmatter: &str,
    graph: &ContentGraph,
    source_path: &str,
) -> FrontmatterResolveResult {
    let mut diagnostics = Vec::new();
    let mut result = String::with_capacity(frontmatter.len());
    let bytes = frontmatter.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        // Look for `![[` (embed wikilink) or `[[` (regular wikilink)
        // Embed prefix `!` is consumed — both resolve to the same path.
        // For embeds `![[path|attrs]]`, pipe content = display params (preserved).
        // For links `[[path|alias]]`, pipe content = alias text (discarded per Obsidian convention).
        let is_embed =
            i + 2 < len && bytes[i] == b'!' && bytes[i + 1] == b'[' && bytes[i + 2] == b'[';
        let is_wikilink = !is_embed && i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[';
        if is_embed || is_wikilink {
            let bracket_start = if is_embed { i + 3 } else { i + 2 };
            // Find closing `]]`
            if let Some(close_pos) = find_closing_brackets(bytes, bracket_start) {
                // Char-aligned: `bracket_start = i + 2` or `i + 3` where `i` is the
                // byte-cursor invariant of the outer loop (see else-branch comment),
                // and the offsets cross only ASCII bytes (`[`, `!`). `close_pos` is
                // returned by `find_closing_brackets` which scans for the ASCII pair
                // `]]`, so it lands on a char boundary.
                #[allow(clippy::string_slice)]
                let inner = &frontmatter[bracket_start..close_pos];

                // Split on | to separate path from pipe content
                let (ref_part, attrs_part) = crate::media::split_pipe(inner);

                // Resolve only the path part via the content graph
                let (target, warning) = fuzzy_path::resolve_wikilink_warned(ref_part, graph, source_path);
                diagnostics.extend(warning.map(|message| Diagnostic::about(message, source_path, ref_part)));
                let resolved_path = match target {
                    fuzzy_path::ResolvedRef::Found(mut path) => {
                        // Only preserve pipe attrs for embed syntax (![[...|attrs]])
                        // For regular wikilinks ([[...|alias]]), discard the alias
                        if is_embed && !attrs_part.is_empty() {
                            path.push('|');
                            path.push_str(attrs_part);
                        }
                        path
                    }
                    fuzzy_path::ResolvedRef::Unresolved => {
                        diagnostics.push(Diagnostic::about(
                            format!("Unresolved frontmatter wikilink: [[{ref_part}]]"), source_path, ref_part));
                        // Strip brackets, use the path text as-is
                        let mut fallback = ref_part.to_string();
                        // Only preserve attrs for embed syntax
                        if is_embed && !attrs_part.is_empty() {
                            fallback.push('|');
                            fallback.push_str(attrs_part);
                        }
                        fallback
                    }
                };

                result.push_str(&resolved_path);
                i = close_pos + 2; // skip past `]]`
            } else {
                // No closing `]]` found — emit the opening chars as-is
                if is_embed {
                    result.push_str("![[");
                    i += 3;
                } else {
                    result.push('[');
                    i += 1;
                }
            }
        } else {
            // Byte-cursor invariant: `i` is always at a UTF-8 char boundary.
            //   * Initial value `i = 0` is a boundary.
            //   * In the wikilink branch above, `i` is reassigned to either
            //     `close_pos + 2` (close_pos is the byte index of the first `]`
            //     in the ASCII pair `]]`, so +2 also lands on an ASCII byte) or
            //     advanced by `+= 3` / `+= 1` past ASCII chars (`!`, `[`).
            //   * In this else branch, we read one full char from the boundary
            //     and advance by exactly its UTF-8 length, preserving the boundary.
            // Therefore slicing `frontmatter[i..]` here is safe, and the
            // `let-else { break }` is a defensive fallback: the loop guard
            // `i < len` already ensures at least one byte is available, but
            // bailing cleanly is cheaper than a panic if the invariant ever
            // breaks.
            #[allow(clippy::string_slice)]
            let Some(ch) = frontmatter[i..].chars().next() else {
                break;
            };
            result.push(ch);
            i += ch.len_utf8();
        }
    }

    FrontmatterResolveResult {
        content: result,
        diagnostics,
    }
}

/// Find the position of the first `]]` in `bytes` starting from `start`.
/// Returns the byte index of the first `]` in the `]]` pair, or `None`.
fn find_closing_brackets(bytes: &[u8], start: usize) -> Option<usize> {
    let mut j = start;
    while j + 1 < bytes.len() {
        if bytes[j] == b']' && bytes[j + 1] == b']' {
            return Some(j);
        }
        // Wikilinks in frontmatter values are expected to be on a single line.
        // We allow multi-line scanning for robustness.
        j += 1;
    }
    None
}

/// Split content into (frontmatter_including_delimiters, body).
///
/// Supports two frontmatter formats:
///
/// **Standard YAML** — content starts with `---\n`:
/// ```text
/// ---
/// title: Hello
/// ---
/// Body here.
/// ```
///
/// **Simplified** — content does NOT start with `---`, but contains a
/// standalone `---` line that separates frontmatter from body:
/// ```text
/// children: false
/// sidebar: "[[news]]"
/// ---
///
/// # Page Title
/// ```
///
/// In both cases the frontmatter portion includes the delimiter(s) and
/// any trailing newline after the closing `---`.  Returns
/// `(None, full_content)` when no frontmatter is detected.
fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    // WHERE the frontmatter ends is `frontmatter_span`'s call, for both
    // dialects — never a local scan. A `---` inside a fenced code block or a
    // `:::` directive is a code sample or a grid-cell separator, and only that
    // one function knows it.
    match crate::frontmatter::frontmatter_span(content) {
        // Char-aligned: `body` is a line-boundary offset from the splitter.
        #[allow(clippy::string_slice)]
        Some(span) => (Some(&content[..span.body]), &content[span.body..]),
        None => (None, content),
    }
}

/// Whether `folder` is `root` or a folder inside it. The one test for "at or
/// under a passthrough root", shared by the listing plan and the breadcrumb.
pub fn folder_within(root: &str, folder: &str) -> bool {
    folder == root || folder.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'))
}

/// Extract the parent directory from a `/`-separated path.
///
/// `"posts/hello.md"` -> `"posts"`, `"hello.md"` -> `""`.
pub(crate) fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        // Char-aligned: '/' is an ASCII byte, so `pos` is a char boundary.
        #[allow(clippy::string_slice)]
        Some(pos) => &path[..pos],
        None => "",
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content_graph::ContentGraphBuilder;
    use std::collections::HashMap;

    fn test_graph() -> ContentGraph {
        let mut b = ContentGraphBuilder::new();
        b.add_file("guide.md", "guide");
        b.add_file("note.md", "note");
        b.add_file("disclaimer.md", "disclaimer");
        b.add_file("assets/photo.jpg", "photo");
        b.build()
    }

    #[test]
    fn article_map_projection_does_not_transclude_its_target() {
        for target in ["#", "note", "note.md"] {
            let input = format!("![[{target}|style:map|align-right 50%|A map]]");
            let resolved = resolve_content("note.md", &input, &test_graph(), &|_| {
                panic!("map projection must never read the target body")
            });
            assert!(resolved.content_markdown.contains("path=note.md|from=note.md|style=map"), "{}", resolved.content_markdown);
            assert!(resolved.content_markdown.contains("align=right|pct=50%|caption=A map"));
            assert!(!resolved.content_markdown.contains("moss-embed:"));
        }
    }

    #[test]
    fn a_self_map_marker_cannot_be_terminated_by_its_source_filename() {
        let resolved = resolve_content("a --> b|c.md", "![[#|style:map]]\nAfter", &test_graph(), &|_| None);
        assert!(resolved.content_markdown.contains("path=a --%3E b%7Cc.md|from=a --%3E b%7Cc.md"));
        assert!(resolved.content_markdown.ends_with("After"));
    }

    #[test]
    fn article_map_projection_respects_inert_regions() {
        let input = "`![[#|style:map]]`\n\n```md\n![[note|style:map]]\n```\n\n![[#|style:map]]";
        let output = lower_transclusion_and_folder_wikilinks(input, &test_graph(), "note.md", None, &mut Vec::new());
        assert_eq!(output.matches("MOSS_MARKER_FOLDER_LIST").count(), 1);
        assert!(output.contains("`![[#|style:map]]`"));
        assert!(output.contains("![[note|style:map]]"));
    }

    fn test_files() -> HashMap<String, String> {
        let mut files = HashMap::new();
        files.insert(
            "disclaimer.md".into(),
            "---\ntitle: Disclaimer\n---\nThis is the disclaimer.\n\nSee [[guide]] for details."
                .into(),
        );
        files
    }

    fn mock_reader(files: &HashMap<String, String>) -> impl Fn(&str) -> Option<String> + '_ {
        move |path: &str| files.get(path).cloned()
    }

    // ----- lower_transclusion_and_folder_wikilinks: inert regions -----

    fn lower(body: &str) -> String {
        lower_transclusion_and_folder_wikilinks(body, &test_graph(), "index.md", None, &mut Vec::new())
    }

    #[test]
    fn transclusion_lowers_to_a_marker() {
        assert_eq!(lower("![[note.md]]\n"), "<!-- moss-embed:note.md -->\n");
    }

    #[test]
    fn transclusion_in_a_code_fence_is_left_alone() {
        let md = "```\n![[note.md]]\n```\n";
        assert_eq!(lower(md), md);
    }

    #[test]
    fn transclusion_in_an_indented_code_block_is_left_alone() {
        let md = "how to embed:\n\n    ![[note.md]]\n";
        assert_eq!(lower(md), md);
    }

    #[test]
    fn transclusion_in_an_inline_code_span_is_left_alone() {
        // New with the shared inert scanner: this pass used to rewrite
        // wikilinks inside inline code, so documenting the syntax silently
        // transcluded the note being documented.
        let md = "write `![[note.md]]` to transclude a note\n";
        assert_eq!(lower(md), md);
    }

    #[test]
    fn transclusion_in_an_html_comment_is_left_alone() {
        // Also new: rewriting here produced `<!-- <!-- moss-embed:… --> -->`,
        // whose first `-->` closed the author's comment early.
        let md = "<!-- TODO: ![[note.md]] -->\n";
        assert_eq!(lower(md), md);
    }

    #[test]
    fn a_standard_image_of_a_page_lowers_to_the_marker_the_wiki_form_gets() {
        for (std, wiki) in [
            ("![](note.md)", "![[note.md]]"),
            ("![ignored words](guide.md)", "![[guide.md|ignored words]]"),
            ("![](note.md#Heading)", "![[note.md#Heading]]"),
            ("![](<note.md>) after", "![[note.md]] after"),
        ] {
            assert_eq!(lower(std), lower(wiki), "{std}");
            assert!(lower(std).contains("moss-embed:"), "{std}");
        }
    }

    #[test]
    fn a_standard_image_keeps_its_own_path_where_the_wiki_form_has_nothing_to_lower() {
        for md in [
            "![](assets/photo.jpg)\n",
            "![](missing.md)\n",
            "![](https://example.com/page.md)\n",
            "![note][ref]\n\n[ref]: note.md\n",
            "[![](note.md)](https://example.com)\n",
            "`![](note.md)` stays code\n",
        ] {
            assert_eq!(lower(md), md, "{md:?}");
        }
    }

    #[test]
    fn an_escaped_bang_is_the_authors_text_in_both_spellings() {
        for md in ["\\![](note.md)\n", "\\![[note.md]]\n", "see \\![x](guide.md) here\n"] {
            assert_eq!(lower(md), md, "{md:?}");
        }
        // An escaped backslash leaves the `!` live.
        assert_eq!(lower("\\\\![](note.md)\n"), format!("\\\\{}\n", lower("![](note.md)").trim_end()));
        assert!(lower("\\\\![](note.md)").contains("moss-embed:"));
    }

    #[test]
    fn an_image_inside_link_text_is_never_transcluded() {
        for md in [
            "[![](note.md)](https://example.com)\n",
            "[see ![](note.md)](https://example.com)\n",
            "[![](note.md) and more](https://example.com)\n",
            "[a ![x](note.md) b ![y](guide.md)](https://example.com)\n",
        ] {
            assert_eq!(lower(md), md, "{md:?}");
        }
        // An image after the link on the same line is not inside it.
        assert!(lower("[a](https://example.com) ![](note.md)").contains("moss-embed:"));
    }

    #[test]
    fn a_line_of_standard_images_is_scanned_once() {
        // Quadratic before the line was scanned once: ~11 s for this body.
        let body = "![](photo.jpg) ".repeat(5000) + "![](note.md)";
        let started = std::time::Instant::now();
        let out = lower(&body);
        assert!(out.ends_with("<!-- moss-embed:note.md -->"));
        assert!(started.elapsed() < std::time::Duration::from_secs(3), "{:?}", started.elapsed());
    }

    #[test]
    fn a_live_transclusion_beside_an_inert_one_still_lowers() {
        // Pins the per-occurrence offset check, not just the line fast path.
        assert_eq!(
            lower("`![[note.md]]` renders ![[note.md]] inline\n"),
            "`![[note.md]]` renders <!-- moss-embed:note.md --> inline\n"
        );
    }

    /// Run the real entry point, not just the pre-pass: the marker has to
    /// survive everything downstream of it, and it is what moss-build reads.
    fn marker_for(body: &str) -> String {
        resolve_content("index.md", body, &test_graph(), &|_| None).content_markdown
    }

    #[test]
    fn a_folder_embed_accepts_key_equals_value() {
        // `sort=date` used to be dropped on the floor: the comma grammar
        // only ever looked for `:`.
        let out = marker_for("![[/journal/|sort=date]]\n");
        assert!(out.contains("sort=date"), "got: {out}");
    }

    #[test]
    fn a_folder_embed_reads_params_placement_and_caption_from_one_pothole() {
        let out = marker_for("![[/journal/|style:grid|wide|A caption]]\n");
        assert!(out.contains("style=grid"), "style must not swallow the rest: {out}");
        assert!(out.contains("width=wide"), "got: {out}");
        assert!(out.contains("caption=A caption"), "got: {out}");
    }

    #[test]
    fn a_folder_embed_reads_a_float_and_its_size() {
        let out = marker_for("![[/journal/|align-right 33%|A caption]]\n");
        assert!(out.contains("align=right"), "got: {out}");
        // `pct`, not `size` — `size=` is the static-index iframe's own token.
        assert!(out.contains("pct=33%"), "got: {out}");
        assert!(!out.contains("size=33%"), "got: {out}");
    }

    #[test]
    fn a_bare_percent_still_sizes_the_static_index_iframe() {
        let out = marker_for("![[/journal/|80%]]\n");
        assert!(out.contains("size=80%"), "got: {out}");
        assert!(!out.contains("pct="), "got: {out}");
    }

    #[test]
    fn a_caption_survives_every_character_that_could_end_the_marker() {
        use crate::resolve::embed_renderer::folder_list::{marker_decode, marker_encode};
        for raw in [
            "a|b",
            "a,b",
            "a=b",
            "a --> b",
            "100% of it",
            "普通的標題",
        ] {
            assert_eq!(marker_decode(&marker_encode(raw)), raw, "round trip: {raw:?}");
        }
        // The marker's own terminator must not appear in the encoded form,
        // or everything after the caption is truncated away.
        assert!(!marker_encode("a --> b").contains("-->"));

        let out = marker_for("![[/journal/|wide|Then --> after]]\n");
        assert!(out.contains("caption=Then --%3E after"), "got: {out}");
        assert!(out.ends_with("-->\n"), "marker must still terminate: {out}");
    }

    #[test]
    fn folder_list_embed_in_a_comment_is_left_alone() {
        let md = "<!-- ![[/posts/|limit:3]] -->\n";
        assert_eq!(lower(md), md);
    }

    // ----- split_frontmatter unit tests -----

    #[test]
    fn test_split_fm_present() {
        let input = "---\ntitle: Hello\n---\nBody here.";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("---\ntitle: Hello\n---\n"));
        assert_eq!(body, "Body here.");
    }

    #[test]
    fn test_split_fm_absent() {
        let input = "Just body content.";
        let (fm, body) = split_frontmatter(input);
        assert!(fm.is_none());
        assert_eq!(body, input);
    }

    #[test]
    fn test_split_fm_no_closing() {
        let input = "---\ntitle: Hello\nno closing delimiter";
        let (fm, body) = split_frontmatter(input);
        assert!(fm.is_none());
        assert_eq!(body, input);
    }

    // ----- split_frontmatter: simplified frontmatter tests -----

    #[test]
    fn test_split_simplified_frontmatter() {
        // Simplified format: no opening `---`, frontmatter lines before a `---` delimiter.
        let input = "sidebar: [[news]]\n---\n\n# Hello";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("sidebar: [[news]]\n---\n"));
        assert_eq!(body, "\n# Hello");
    }

    #[test]
    fn test_split_simplified_preserves_body() {
        let input = "children: false\nuid: 1a2b3c4d\n---\n\n# Page Title\n\nBody content here\n";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("children: false\nuid: 1a2b3c4d\n---\n"));
        assert_eq!(body, "\n# Page Title\n\nBody content here\n");
    }

    #[test]
    fn test_split_does_not_treat_a_grid_cell_separator_as_frontmatter() {
        // `:::grid` separates its cells with `---`. A frontmatter-less file that
        // opens with a grid (a footer built as a link map) has no frontmatter at
        // all — the first cell is body, not a key/value block. Splitting there
        // fed cell 1 to the FRONTMATTER wikilink resolver, which rewrites
        // `[[alpha]]` to the bare path `alpha.md` (correct for `sidebar: [[x]]`,
        // silently destroying the link in prose).
        let input = ":::grid 2\n### [[alpha]]\n\n---\n\n### [[beta]]\n:::\n";
        let (fm, body) = split_frontmatter(input);
        assert!(fm.is_none(), "grid cell separator is not a delimiter; got fm={:?}", fm);
        assert_eq!(body, input);
    }

    #[test]
    fn test_split_does_not_treat_a_fenced_dash_line_as_frontmatter() {
        // Docs pages quote YAML frontmatter examples inside a code fence.
        let input = "Intro.\n\n```yaml\ntitle: Example\n---\n```\n\nMore prose.\n";
        let (fm, body) = split_frontmatter(input);
        assert!(fm.is_none(), "fenced `---` is a code sample; got fm={:?}", fm);
        assert_eq!(body, input);
    }

    #[test]
    fn test_split_finds_frontmatter_that_precedes_a_directive_block() {
        // Guard against over-correcting: a real frontmatter prefix must still
        // split, even when the body it introduces opens with a `---`-using grid.
        let input = "children: false\n---\n\n:::grid 2\nA\n\n---\n\nB\n:::\n";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("children: false\n---\n"));
        assert_eq!(body, "\n:::grid 2\nA\n\n---\n\nB\n:::\n");
    }

    #[test]
    fn test_split_no_delimiter() {
        // No `---` at all — everything is body, no frontmatter.
        let input = "Just some content\nwith multiple lines\nbut no delimiter";
        let (fm, body) = split_frontmatter(input);
        assert!(fm.is_none());
        assert_eq!(body, input);
    }

    #[test]
    fn test_split_simplified_with_quoted_wikilink() {
        let input = "sidebar: \"[[news]]\"\n---\nBody text";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("sidebar: \"[[news]]\"\n---\n"));
        assert_eq!(body, "Body text");
    }

    #[test]
    fn test_split_simplified_empty_body() {
        // Simplified frontmatter with nothing after the delimiter.
        let input = "title: Test\n---\n";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("title: Test\n---\n"));
        assert_eq!(body, "");
    }

    #[test]
    fn test_split_simplified_delimiter_at_eof_no_newline() {
        // Simplified frontmatter where `---` is the last line with no trailing newline.
        let input = "title: Test\n---";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("title: Test\n---"));
        assert_eq!(body, "");
    }

    #[test]
    fn test_split_simplified_multiple_dashes_in_body() {
        // Only the FIRST `---` should be treated as the delimiter.
        let input = "title: Test\n---\n\nSome body\n---\nMore body";
        let (fm, body) = split_frontmatter(input);
        assert_eq!(fm, Some("title: Test\n---\n"));
        assert_eq!(body, "\nSome body\n---\nMore body");
    }

    // ----- Integration tests for resolve_content -----

    #[test]
    fn test_full_resolve_pipeline() {
        let graph = test_graph();
        let files = test_files();

        let input = "---\ntitle: Test\n---\nSee [[guide#Setup]] for help.\n\nImportant point. ^my-block\n\n> [!warning] Watch Out\n> Be careful here.";

        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        // Frontmatter preserved
        assert!(result
            .content_markdown
            .starts_with("---\ntitle: Test\n---\n"));

        // `resolve_content` does not resolve body wikilinks — that's this
        // crate's own AST visitor's job, in
        // `crate::ast::dispatch_wikilink_embeds`, called from moss-build's
        // `process_markdown_file`.
        // The `[[guide#Setup]]` wikilink passes through unchanged here.
        assert!(result.content_markdown.contains("[[guide#Setup]]"));

        // Block ids pass through to the parser.
        assert!(result.content_markdown.contains(" ^my-block"));

        // Callout transformation lives in the typed AST parser
        // (`ast/parser.rs`'s Tag::BlockQuote arm) and renderer.
        // `resolve_content` returns raw markdown here — the `> [!warning]`
        // syntax passes through verbatim for downstream parsing.
        assert!(
            result.content_markdown.contains("> [!warning] Watch Out"),
            "Expected callout markdown to pass through verbatim, got: {}",
            result.content_markdown
        );
    }

    #[test]
    fn test_frontmatter_preserved() {
        let graph = test_graph();
        let files = HashMap::new();

        let input = "---\ntitle: My Page\ntags:\n  - rust\n  - wasm\n---\nPlain body.";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        assert!(result
            .content_markdown
            .starts_with("---\ntitle: My Page\ntags:\n  - rust\n  - wasm\n---\n"));
        assert!(result.content_markdown.ends_with("Plain body."));
    }

    #[test]
    fn test_no_obsidian_syntax() {
        let graph = test_graph();
        let files = HashMap::new();

        let input = "---\ntitle: Plain\n---\nJust a plain paragraph.\n\nAnother paragraph.";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        assert_eq!(result.content_markdown, input);
        assert!(result.outgoing_links.is_empty());
        assert!(result.diagnostics.is_empty());
        assert!(result.embed_deps.is_empty());
    }

    #[test]
    fn test_embedded_wikilinks_resolved() {
        let graph = test_graph();
        let files = test_files();

        // disclaimer.md body contains `See [[guide]] for details.`
        // The embedded body's wikilink is not resolved by
        // `resolve_content`; the wikilink dispatcher
        // (`ast::dispatch_wikilink_embeds`) handles it. `resolve_content` lowers
        // `![[disclaimer]]` into the `<!-- moss-embed:disclaimer.md -->`
        // marker, then `resolve_embeds` inlines the disclaimer body
        // verbatim — wikilinks inside survive into the markdown
        // returned here.
        let input = "![[disclaimer]]";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        // The embedded body's wikilink survives as raw `[[guide]]`
        // (handed off to the wikilink dispatcher downstream).
        assert!(
            result.content_markdown.contains("[[guide]]"),
            "Expected raw wikilink from embedded content, got: {}",
            result.content_markdown
        );
        // The disclaimer body text should be present
        assert!(result.content_markdown.contains("This is the disclaimer."));
    }

    #[test]
    fn test_diagnostics_merged() {
        let graph = test_graph();
        let files = HashMap::new();

        // Wikilink unresolved diagnostics surface from the wikilink
        // dispatcher (`ast::dispatch_wikilink_embeds`). `resolve_content` only
        // surfaces diagnostics from passes it still runs (transclusion
        // / deferred markers / block refs). `![[missing]]` with no
        // extension resolves to Unresolved in the lowering pass — but
        // the lowering pass leaves the raw `![[missing]]` for the dispatcher
        // to handle and does NOT emit a diagnostic itself. So this
        // test asserts zero diagnostics for body
        // wikilinks at this layer.
        let input = "[[nonexistent]] and ![[missing]]";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        // Body wikilinks pass through; no diagnostics from this layer.
        assert!(
            result.diagnostics.is_empty(),
            "Expected zero diagnostics (body wikilinks are resolved later), got: {:?}",
            result.diagnostics
        );
        // Raw wikilinks pass through to the markdown handed back.
        assert!(result.content_markdown.contains("[[nonexistent]]"));
        assert!(result.content_markdown.contains("![[missing]]"));
    }

    #[test]
    fn test_outgoing_links_tracked() {
        let graph = test_graph();
        let files = test_files();

        // Body wikilink outgoing-links are populated by
        // `ast::dispatch_wikilink_embeds` (not by `resolve_content`).
        // The wikilink body links `[[guide]]` and `![[disclaimer]]` pass
        // through to the wikilink dispatcher; standard markdown links pass through to
        // the AST visitor (`ast/resolve_urls`).
        let input = "[[guide]]\n\n![[disclaimer]]";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        // The disclaimer body got inlined (via `<!-- moss-embed -->`
        // lowering + resolve_embeds), but its `[[guide]]` is now raw
        // markdown for the dispatcher — none of these appear in
        // outgoing_links from this layer.
        let wikilinks: Vec<_> = result
            .outgoing_links
            .iter()
            .filter(|l| l.link_type == LinkType::Wikilink)
            .collect();
        let embeds: Vec<_> = result
            .outgoing_links
            .iter()
            .filter(|l| l.link_type == LinkType::Embed)
            .collect();

        assert!(
            wikilinks.is_empty(),
            "Expected zero wikilink outgoing links from resolve_content; got {}: {:?}",
            wikilinks.len(),
            wikilinks
        );
        // No-op smoke check that the rest of the assertions still
        // exercise the embed-tracking path through `embed_deps`.
        let _ = embeds; // not populated by this layer either
        assert!(
            !result.embed_deps.is_empty(),
            "Expected at least 1 embed outgoing link"
        );
    }

    #[test]
    fn test_embed_deps_tracked() {
        let graph = test_graph();
        let files = test_files();

        let input = "![[disclaimer]]";
        let result = resolve_content("note.md", input, &graph, &mock_reader(&files));

        assert!(
            result
                .embed_deps
                .contains(&("disclaimer.md".to_string(), "note.md".to_string())),
            "Expected embed dep (disclaimer.md, note.md), got: {:?}",
            result.embed_deps
        );
    }

    // ----- Regression test for deeply-nested Unicode paths -----

    #[test]
    fn test_deeply_nested_unicode_bare_filename() {
        let mut b = ContentGraphBuilder::new();
        b.add_file(
            "assets/00000000-1111-4222-8333-444444444444.jpg",
            "00000000",
        );
        b.add_file(
            "articles/\u{65e0}\u{540d}\u{4e4b}\u{65c5}/\u{6f2b}\u{957f}\u{7684}\u{65c5}\u{7a0b}.md",
            "articles/\u{65e0}\u{540d}\u{4e4b}\u{65c5}/\u{6f2b}\u{957f}\u{7684}\u{65c5}\u{7a0b}",
        );
        let graph = b.build();
        let files = HashMap::new();

        let input = "---\ndate: 2025-12-03\n---\n![](00000000-1111-4222-8333-444444444444.jpg)\n\nSome text.";
        let result = resolve_content(
            "articles/\u{65e0}\u{540d}\u{4e4b}\u{65c5}/\u{6f2b}\u{957f}\u{7684}\u{65c5}\u{7a0b}.md",
            input,
            &graph,
            &mock_reader(&files),
        );

        // Bare-filename image resolution happens in the
        // typed AST visitor (`ast/resolve_urls::resolve_image_urls`)
        // downstream of `resolve_content`. The image src passes through
        // verbatim here.
        assert!(
            result
                .content_markdown
                .contains("![](00000000-1111-4222-8333-444444444444.jpg)"),
            "Expected bare filename to pass through verbatim, got: {}",
            result.content_markdown
        );
    }

    // ----- Integration test for markdown image bare-filename resolution -----

    #[test]
    fn test_bare_filename_image_passes_through_in_pipeline() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("guide.md", "guide");
        b.add_file("note.md", "note");
        b.add_file("assets/photo.jpg", "photo");
        let graph = b.build();
        let files = HashMap::new();

        let input = "---\ntitle: Test\n---\n![My Image](photo.jpg)\n\nSome text.";
        let result = resolve_content("articles/post.md", input, &graph, &mock_reader(&files));

        // Frontmatter preserved
        assert!(result
            .content_markdown
            .starts_with("---\ntitle: Test\n---\n"));

        // The bare filename passes through `resolve_content`
        // verbatim; the typed AST visitor
        // (`ast/resolve_urls::resolve_image_urls`) resolves it later in
        // `process_markdown_file`. The visitor has its own coverage in
        // `resolve_urls.rs::tests::resolves_bare_filename_image_against_graph`.
        assert!(
            result.content_markdown.contains("![My Image](photo.jpg)"),
            "Expected bare filename to pass through verbatim, got: {}",
            result.content_markdown
        );

        // No Standard outgoing link from this layer either — the visitor
        // emits them downstream.
        let standard_links: Vec<_> = result
            .outgoing_links
            .iter()
            .filter(|l| l.link_type == LinkType::Standard)
            .collect();
        assert!(
            standard_links.is_empty(),
            "Expected zero standard outgoing links from resolve_content, got: {:?}",
            standard_links
        );
    }

    // ----- resolve_frontmatter_wikilinks unit tests -----

    fn fm_test_graph() -> ContentGraph {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("news.md", "news");
        b.add_file("news/index.md", "news-index");
        b.add_file("assets/photo.jpg", "photo");
        b.add_file("posts/ch-1.md", "ch-1");
        b.add_file("posts/ch-2.md", "ch-2");
        b.build()
    }

    #[test]
    fn test_fm_wikilink_basic_quoted() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: \"[[news]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\nsidebar: \"news.md\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_unquoted() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: [[news]]\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\nsidebar: news.md\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_cover_image() {
        let graph = fm_test_graph();
        let fm = "---\ncover: \"[[photo.jpg]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\ncover: \"assets/photo.jpg\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_folder_note() {
        // [[news]] when news/index.md exists should resolve to folder note path.
        // But news.md also exists and is an exact stem match, so it resolves to news.md.
        // Let's build a graph where only the folder note exists.
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("news/index.md", "news-index");
        let graph = b.build();

        let fm = "---\nsidebar: \"[[news]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\nsidebar: \"news/index.md\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_array_items() {
        let graph = fm_test_graph();
        let fm = "---\nseries: [\"[[ch-1]]\", \"[[ch-2]]\"]\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "---\nseries: [\"posts/ch-1.md\", \"posts/ch-2.md\"]\n---\n"
        );
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_unresolved() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: \"[[missing]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        // Brackets stripped, inner text used as fallback
        assert_eq!(result.content, "---\nsidebar: \"missing\"\n---\n");
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].reference, "missing");
        assert_eq!(result.diagnostics[0].source_path, "index.md");
        assert!(result.diagnostics[0].message.contains("[[missing]]"));
    }

    #[test]
    fn test_fm_wikilink_root() {
        // `children: '[[/]]'` lists the whole site and genuinely resolves
        // (the listing path treats "/" as the vault root), but the generic
        // diagnostics scanner has no per-key knowledge and was reporting it
        // "Unresolved frontmatter wikilink" on every build. Fixed at the
        // shared root: ContentGraph::resolve_path now resolves a bare "/"
        // reference to the literal string "/", not "" — normalize_children
        // (frontmatter_union.rs) treats an empty children value as "no
        // listing", so resolving to "" silently dropped the listing again
        // even once the diagnostic false-positive was gone.
        let graph = fm_test_graph();
        let fm = "---\nchildren: \"[[/]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\nchildren: \"/\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_multiple() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: \"[[news]]\"\ncover: \"[[photo.jpg]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "---\nsidebar: \"news.md\"\ncover: \"assets/photo.jpg\"\n---\n"
        );
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_no_wikilinks() {
        let graph = fm_test_graph();
        let fm = "---\ntitle: Hello\ntags:\n  - rust\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, fm);
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_simplified_frontmatter_wikilink() {
        let graph = fm_test_graph();
        // Simplified frontmatter (no opening ---)
        let fm = "sidebar: \"[[news]]\"\nchildren: false\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "sidebar: \"news.md\"\nchildren: false\n---\n"
        );
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_unclosed_wikilink_preserved() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: \"[[unclosed\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        // No closing ]] — the [[ is preserved as-is
        assert_eq!(result.content, "---\nsidebar: \"[[unclosed\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_mixed_resolved_and_unresolved() {
        let graph = fm_test_graph();
        let fm = "---\nsidebar: \"[[news]]\"\nrelated: \"[[missing]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "---\nsidebar: \"news.md\"\nrelated: \"missing\"\n---\n"
        );
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].reference, "missing");
    }

    // ----- Pipe-aware frontmatter wikilink resolution -----

    #[test]
    fn test_fm_wikilink_alias_discarded() {
        // [[photo.jpg|left]] — pipe content is alias (Obsidian convention), discarded
        let graph = fm_test_graph();
        let fm = "---\ncover: \"[[photo.jpg|left]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\ncover: \"assets/photo.jpg\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_embed_wikilink_with_attrs() {
        // ![[photo.jpg|cover left]] — embed syntax preserves display params
        let graph = fm_test_graph();
        let fm = "---\ncover: \"![[photo.jpg|cover left]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "---\ncover: \"assets/photo.jpg|cover left\"\n---\n"
        );
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_no_attrs_unchanged() {
        // [[photo.jpg]] without pipe should work exactly as before
        let graph = fm_test_graph();
        let fm = "---\ncover: \"[[photo.jpg]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\ncover: \"assets/photo.jpg\"\n---\n");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_fm_wikilink_alias_unresolved_discarded() {
        // [[missing.jpg|left]] — unresolved, alias still discarded
        let graph = fm_test_graph();
        let fm = "---\ncover: \"[[missing.jpg|left]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(result.content, "---\ncover: \"missing.jpg\"\n---\n");
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].reference, "missing.jpg");
    }

    #[test]
    fn test_fm_embed_wikilink_with_fit_and_position() {
        // ![[photo.jpg|contain top-right]] — embed syntax preserves both keywords
        let graph = fm_test_graph();
        let fm = "---\ncover: \"![[photo.jpg|contain top-right]]\"\n---\n";
        let result = resolve_frontmatter_wikilinks(fm, &graph, "index.md");
        assert_eq!(
            result.content,
            "---\ncover: \"assets/photo.jpg|contain top-right\"\n---\n"
        );
        assert!(result.diagnostics.is_empty());
    }

    // ----- Frontmatter wikilinks are now resolved to paths -----

    #[test]
    fn test_simplified_frontmatter_wikilink_resolved_to_path() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("news.md", "news");
        let graph = b.build();
        let files = HashMap::new();

        // Simplified frontmatter (no leading ---) with a wikilink in sidebar value.
        // Frontmatter wikilinks ARE still resolved here (to a path).
        let input = "children: false\nsidebar: \"[[news]]\"\nuid: 1a2b3c4d\n---\n\n# Welcome\n\nBody with [[news]] link.";
        let result = resolve_content("index.md", input, &graph, &mock_reader(&files));

        // Frontmatter wikilink [[news]] resolved to path "news.md", quotes preserved.
        assert!(
            result
                .content_markdown
                .starts_with("children: false\nsidebar: \"news.md\"\nuid: 1a2b3c4d\n---\n"),
            "Frontmatter wikilink not resolved to path: {}",
            result.content_markdown
        );

        // Body wikilink `[[news]]` passes through as raw
        // markdown — this crate's own `ast::dispatch_wikilink_embeds`
        // visitor resolves it via the `dispatch_wikilink_embed` arm.
        assert!(
            result.content_markdown.contains("[[news]]"),
            "Expected body wikilink to pass through verbatim, got: {}",
            result.content_markdown
        );
    }

    #[test]
    fn test_frontmatter_embed_wikilink_stripped() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("photos/hero.jpg", "hero");
        let graph = b.build();
        let files = HashMap::new();

        // Embed wikilink ![[hero.jpg]] in frontmatter cover — the ! prefix should be consumed.
        let input = "cover: \"![[hero.jpg]]\"\n---\n\n# Page";
        let result = resolve_content("index.md", input, &graph, &mock_reader(&files));

        // Should resolve to path without ! prefix
        assert!(
            result
                .content_markdown
                .starts_with("cover: \"photos/hero.jpg\"\n---"),
            "Embed wikilink ! prefix not stripped: {}",
            result.content_markdown
        );
    }

    #[test]
    fn test_frontmatter_embed_wikilink_with_attrs() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("photos/hero.jpg", "hero");
        let graph = b.build();
        let files = HashMap::new();

        // Embed wikilink with display attrs: ![[hero.jpg|cover left]]
        let input = "cover: \"![[hero.jpg|cover left]]\"\n---\n\n# Page";
        let result = resolve_content("index.md", input, &graph, &mock_reader(&files));

        // Should resolve path and preserve attrs
        assert!(
            result
                .content_markdown
                .starts_with("cover: \"photos/hero.jpg|cover left\"\n---"),
            "Embed wikilink with attrs not resolved correctly: {}",
            result.content_markdown
        );
    }

    #[test]
    fn standard_markdown_link_passes_through_in_pipeline() {
        // The markdown link passes through `resolve_content` verbatim;
        // the typed AST visitor
        // (`ast/resolve_urls::resolve_link_urls`) emits the
        // `moss-resolved:文字/文字.md` sentinel later in
        // `process_markdown_file`, and `classify_url`
        // decodes the sentinel into the final pretty URL. Visitor
        // coverage lives in
        // `resolve_urls.rs::tests::standard_markdown_link_emits_sentinel`.
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("文字/文字.md", "writings");
        let graph = b.build();

        let files = HashMap::new();
        let result = resolve_content(
            "index.md",
            "[文字](文字.md)\n",
            &graph,
            &mock_reader(&files),
        );

        // resolve_content now passes the link through verbatim.
        assert!(
            result.content_markdown.contains("[文字](文字.md)"),
            "expected verbatim pass-through, got: {}",
            result.content_markdown
        );
    }

    #[test]
    fn test_frontmatter_link_wikilink_alias_discarded() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("photos/hero.jpg", "hero");
        let graph = b.build();
        let files = HashMap::new();

        // Regular wikilink [[hero.jpg|My Hero]] — pipe content is alias, should be discarded
        let input = "cover: \"[[hero.jpg|My Hero]]\"\n---\n\n# Page";
        let result = resolve_content("index.md", input, &graph, &mock_reader(&files));

        // Should resolve path but discard alias (Obsidian convention: pipe = alias in [[...]])
        assert!(
            result
                .content_markdown
                .starts_with("cover: \"photos/hero.jpg\"\n---"),
            "Link wikilink alias should be discarded, got: {}",
            result.content_markdown
        );
    }

    #[test]
    fn a_transcluded_note_lowers_its_own_block_embeds() {
        let mut b = ContentGraphBuilder::new();
        b.add_file("index.md", "index");
        b.add_file("data/data.md", "data");
        b.add_file("data/levels.csv", "levels");
        b.add_file("inner.md", "inner");
        let graph = b.build();
        let mut files = HashMap::new();
        files.insert("data/data.md".to_string(), "# Data\n\n![[levels.csv]]\n\n![[inner]]\n".to_string());
        files.insert("inner.md".to_string(), "Inner words.\n".to_string());

        let result = resolve_content("index.md", "![[data]]\n", &graph, &mock_reader(&files));

        let md = &result.content_markdown;
        assert!(md.contains("<!-- moss-embed-table:data/levels.csv?"), "the table is lowered, got: {md}");
        assert!(md.contains("from=data/data.md"), "the table names the page that embeds it, got: {md}");
        assert!(md.contains("Inner words."), "the nested note is inlined, got: {md}");
        assert!(!md.contains("![["), "no block embed is left for the inline dispatcher, got: {md}");
    }
}
