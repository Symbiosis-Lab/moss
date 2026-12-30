//! Typed URL resolution: walk a [`Document`] and classify every
//! [`Url::Unresolved`] into a [`Url::Resolved`] with the right [`UrlKind`].
//!
//! One typed visitor does the classification. Two properties come from the
//! AST rather than from code here: `Inline::Image::src` (always an asset
//! URL) is structurally distinct from `Inline::Link::url` (may be a
//! markdown target), and code is never visited by [`visit_urls_mut`], so no
//! fence tracking is needed.
//!
//! `resolve_link_urls` emits a `moss-resolved:<path>` sentinel and leaves the
//! URL `Url::Unresolved` so `classify_url` can apply
//! `page_map` / `external_url_map` / wikilink-class-aware decoding. That
//! sentinel IS the moss-core ↔ moss-build layering seam: moss-core resolves
//! filesystem paths, moss-build owns the deployed URL space.
//!
//! ## OutgoingLink contract
//!
//! [`UrlResolution::outgoing`] carries a load-bearing shape (target_path,
//! link_type, document-order sequence). `display_text` holds parsed inline
//! text rather than the raw source between `[` and `]`; it has no production
//! consumer, so that divergence is non-breaking (see
//! `link_wrapping_image_target_path`).


use super::document::Document;
use super::node::{Block, Inline};
use super::shortcode::Shortcode;
use super::url::{ResolvedUrl, Url, UrlKind};
use super::visit::visit_urls_mut;
use crate::content_graph::ContentGraph;
use crate::resolve::asset_class::{resolve_file_target, AssetResolution};
use crate::resolve::embeds::missing_file_box;
use crate::resolve::fuzzy_path::{resolve_reference, split_url_path, ResolvedRef};
use crate::resolve::link_class::{is_external, is_off_site_source, is_resolver_sentinel};
use crate::resolve::{Diagnostic, DiagnosticKind, LinkType, OutgoingLink};

/// Classify a URL, delegating site paths to the host's URL mapping.
pub fn classify_url<R: Fn(&str) -> String>(raw: &str, resolve_link: &R) -> Url {
    if let Some(rest) = raw.strip_prefix("mailto:") {
        return Url::Resolved(ResolvedUrl::new(format!("mailto:{rest}"), UrlKind::Mailto));
    }
    if let Some(rest) = raw.strip_prefix("tel:") {
        return Url::Resolved(ResolvedUrl::new(format!("tel:{rest}"), UrlKind::Tel));
    }
    if raw.starts_with('#') {
        return Url::Resolved(ResolvedUrl::new(raw.to_string(), UrlKind::Anchor));
    }
    if is_external(raw) {
        return Url::Resolved(ResolvedUrl::new(raw.to_string(), UrlKind::External));
    }

    let resolved = resolve_link(raw);
    if let Some(href) = resolved.strip_prefix("wikilink:") {
        Url::Resolved(ResolvedUrl::new(href.to_string(), UrlKind::Wikilink))
    } else if let Some(href) = resolved.strip_prefix("moss-newtab:") {
        Url::Resolved(ResolvedUrl::new(href.to_string(), UrlKind::AssetNewtab))
    } else {
        Url::Resolved(ResolvedUrl::new(resolved, UrlKind::Internal))
    }
}

/// URL-prettification only. Converts `.md` / `.markdown` hrefs to pretty
/// URLs (trailing slash or folder-index collapse) and leaves external /
/// anchor / mailto URLs untouched.
///
/// This function does NOT perform content-graph resolution. By the time
/// an href reaches it, `moss-core`'s resolve pipeline has already rewritten
/// any resolvable reference through `ContentGraph::resolve_path`. Any href
/// here is either external, pre-resolved (then stripped of the
/// `moss-resolved:` prefix), or an already-absolute-like path that only
/// needs format normalization.
///
/// # Examples
/// - `transform_markdown_link("./roadmap.md")` → `"./roadmap/"`
/// - `transform_markdown_link("file.md#anchor")` → `"file/#anchor"`
/// - `transform_markdown_link("https://example.com/file.md")` → unchanged
pub fn transform_markdown_link(url: &str) -> String {
    if is_external(url) {
        return url.to_string();
    }

    // Split URL into path and fragment (the `#` stays with the fragment)
    let (path, fragment) = match url.find('#') {
        Some(pos) => (url.get(..pos).unwrap_or(url), url.get(pos..)),
        None => (url, None),
    };

    // Transform .md or .markdown to pretty URL format
    let transformed_path = if let Some(stem) = path.strip_suffix(".md").or_else(|| path.strip_suffix(".markdown")) {
        let filename = stem.rsplit('/').next().unwrap_or(stem);
        if crate::home::is_index_stem(filename) {
            let dir = stem.strip_suffix(filename).unwrap_or("");
            if dir.is_empty() {
                "./".to_string()
            } else {
                dir.to_string()
            }
        } else {
            format!("{}/", stem)
        }
    } else {
        path.to_string()
    };

    // Recombine with fragment if present
    if let Some(frag) = fragment {
        transformed_path + frag
    } else {
        transformed_path
    }
}

/// What one `resolve_urls` walk learned: the dependency edges the build needs,
/// and the references it could not resolve. A miss produces a diagnostic and
/// keeps the author's bytes — never a guessed URL. The host
/// surfaces diagnostics; moss-core does no I/O.
#[derive(Debug, Default)]
pub struct UrlResolution {
    pub outgoing: Vec<OutgoingLink>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Resolve a parsed document in the order shared by every page renderer.
/// Returns dispatch diagnostics first, then URL diagnostics, with outgoing
/// links in the same order. The host owns the final deployed URL mapping.
pub fn resolve_document(
    doc: &mut Document,
    snapshot: &crate::asset_snapshot::AssetSnapshot,
    graph: Option<&ContentGraph>,
    file_path: &str,
    implicit_figure: bool,
    resolve_link: &dyn Fn(&str) -> String,
) -> UrlResolution {
    let mut result = UrlResolution::default();
    if let Some(graph) = graph {
        // LOCKED ORDER: dispatch BEFORE resolve_urls. Dispatch reads unresolved
        // image sources; resolving first would double-resolve the reference.
        let dispatched = super::dispatch_wikilink_embeds(doc, snapshot, graph, file_path);
        result.outgoing.extend(dispatched.outgoing_links);
        result.diagnostics.extend(dispatched.diagnostics);
        // Dispatch creates figures after the parser's own unwrap pass.
        if !implicit_figure {
            super::unwrap_implicit_figures(doc);
        }
        // LOCKED ORDER: resolve AFTER dispatch (including its fresh blocks),
        // and BEFORE the caller extracts a hero or finds the first image.
        let urls = resolve_urls(doc, graph, file_path);
        result.outgoing.extend(urls.outgoing);
        result.diagnostics.extend(urls.diagnostics);
        dark_twin_shapes(doc, snapshot, file_path, &mut result.diagnostics);
    }
    // LOCKED ORDER: host classification comes last. Graph resolution leaves
    // moss-resolved:/moss-newtab:/wikilink: sentinels for the host to decode.
    visit_urls_mut(doc, |url| {
        if let Url::Unresolved(raw) = url {
            *url = classify_url(raw, &resolve_link);
        }
    });
    result
}

/// Walk every URL in `doc` and classify it into [`Url::Resolved`].
///
/// Returns the [`UrlResolution`] for the walk: the dependency edges discovered
/// plus a diagnostic per unresolvable reference.
///
/// # Arguments
///
/// * `doc` — the typed document. Every [`Url::Unresolved`] is replaced in
///   place with a [`Url::Resolved`]. URLs that are already [`Url::Resolved`]
///   are left untouched (idempotent on a resolved document).
/// * `graph` — the content graph for bare-filename / cross-page lookups.
/// * `source_path` — the file containing the URLs, used by
///   [`resolve_reference`] for relative-path
///   disambiguation. It does NOT enter the emitted URL (see
///   [`ContentGraph::pinned_url`]).
pub fn resolve_urls(
    doc: &mut Document,
    graph: &ContentGraph,
    source_path: &str,
) -> UrlResolution {
    // Walk asset URLs (image refs) and accumulate their OutgoingLink
    // entries. Only asset URLs are touched; resolved bare-filename images
    // produce an OutgoingLink. The AST visitor lives at `resolve_image_urls`
    // below.
    let mut found = UrlResolution::default();
    resolve_image_urls(doc, graph, source_path, &mut found);

    // Walk link URLs and accumulate their OutgoingLink entries. Only link
    // URLs are touched; resolved cross-page links produce an OutgoingLink.
    // The AST visitor lives at `resolve_link_urls` below.
    //
    // Image URLs resolve before link URLs. The image-URL display_text comes from alt; the link-URL
    // display_text comes from the link text. Each phase appends to the
    // shared `outgoing` Vec in document order.
    resolve_link_urls(doc, graph, source_path, &mut found);

    // Not done by default: the renderer's invariant requires
    // every URL be `Url::Resolved` at HTML emission time. For non-graph
    // URLs the visitor left as `Url::Unresolved` (resolver-prefixed,
    // anchors that fell through, edge cases), the caller is responsible
    // for one more classification pass before rendering. Callers that
    // need a complete classification can call
    // [`classify_remaining_urls`] explicitly. moss-build's host pipeline
    // chains a second `visit_urls_mut` to apply `classify_url`
    // for page_map-aware decoding of the three sentinel prefixes.

    found
}

// ---------------------------------------------------------------------------
// Image (Inline::Image::src) URL resolution
// ---------------------------------------------------------------------------

/// Walk every `Inline::Image::src` URL and resolve bare-filename references.
///
/// Contract:
/// - Only touches Inline::Image::src URLs (not Link URLs).
/// - Bare filename + has-extension + no-path-separators → graph lookup.
/// - On `Found`: rewrite to relative asset path; push OutgoingLink.
/// - On `Unresolved`: leave URL as author-input (mark resolved-as-asset so
///   the renderer accepts it).
/// - External / data / mailto / anchor / explicit-relative pass through.
fn resolve_image_urls(
    doc: &mut Document,
    graph: &ContentGraph,
    source_path: &str,
    found: &mut UrlResolution,
) {
    walk_inline_images_mut(doc, &mut |inline| {
        let Inline::Image { src, alt, wikilink_pothole, .. } = inline else { return None };
        let alt = alt.clone();
        if let Some(pothole) = wikilink_pothole.as_mut().filter(|p| p.contains("dark:")) {
            *pothole = resolve_dark_twin(pothole, &alt, graph, source_path, found);
        }
        let missing = resolve_asset_url(src, &alt, graph, source_path, found);
        match src {
            Url::Resolved(r) if missing => Some(r.href.clone()),
            _ => None,
        }
    });
    // Hero/Gallery shortcodes carry image URLs as typed fields on the
    // shortcode args (not as `Inline::Image`). Walk those structural
    // URLs through the same bare-filename resolver so wikilink targets
    // like `![[hero.jpg]]` resolve to `assets/hero.jpg` against the
    // graph, mirroring the `Inline::Image` path. Regression fix for
    // a real site's home hero (2026-05-29): the previous skip left
    // `args.image` as `Url::Unresolved("hero.jpg")` → the renderer
    // emitted `<img src="hero.jpg">` instead of the depth-correct
    // `assets/hero.jpg`.
    for block in &mut doc.blocks {
        resolve_shortcode_image_urls(block, graph, source_path, found);
    }
}

/// Resolve one image-kind `Url` field against the content graph.
///
/// Extracted from `resolve_image_urls`'s per-`Inline::Image` body so the
/// same logic can apply to structural image URLs that live on shortcode
/// args (Hero, Gallery). Behavior:
/// - Already `Url::Resolved` → no-op.
/// - External, anchor, data URLs → pass through (the resolver finds no file for
///   these, so they fall through to the verbatim passthrough arm).
/// - Separator-bearing, bare filename, or `/`-absolute → routed through
///   [`resolve_file_target`] (the one resolver, [`ContentGraph::resolve_path`]). On `Resolved` / `Ambiguous`:
///   emit the target's pinned URL and push an OutgoingLink. On `NotFound`: keep
///   the author's bytes and record a diagnostic — the build never hard-fails on
///   an unresolved asset ref, and never invents a path either. Returns `true`
///   in that one case.
///
/// Every resolved href is [`ContentGraph::pinned_url`], so the referencing
/// page's depth and the target folder's case are structurally out of the answer
/// (a past regression here had the same embed emit a working URL from the
/// vault root and a broken one from a note two folders down, because the
/// href was computed relative to the referencing file).
fn resolve_asset_url(
    url: &mut Url,
    alt: &str,
    graph: &ContentGraph,
    source_path: &str,
    found: &mut UrlResolution,
) -> bool {
    let raw = match url {
        Url::Unresolved(s) => s.clone(),
        Url::Resolved(_) => return false,
    };

    // External, anchor, and data URLs are not asset filesystem references.
    // Pass them through before resolving (which only understands
    // filesystem paths) so we don't misinterpret `https://...` as a path.
    if raw.starts_with('#') || is_off_site_source(&raw) {
        *url = Url::Resolved(ResolvedUrl::new(raw, UrlKind::Asset));
        return false;
    }

    // Route ALL remaining refs (bare filenames, separator paths, absolute
    // `/…` paths) through the one resolver. This replaces BOTH the
    // old `is_bare_filename` branch (which called `resolve_reference`) and
    // the old passthrough branch (which emitted the verbatim separator path,
    // causing 404s for cross-directory relative paths).
    //
    // NOTE: provenance (SeparatorFallback / CaseMismatch / Ambiguous) is
    // intentionally NOT logged here — moss-core is the pure, side-effect-free
    // kernel (no `log`/I/O). The advisory author-facing warning is surfaced by
    // the editor adapter (`editor::asset_resolver`) via the `@codemirror/lint`
    // hover tooltip. The build's job here is only to emit a correct URL; a
    // build-time console warning is a deferred follow-up (would require
    // surfacing provenance to moss-build's build layer).
    // A `?query` or `#fragment` is not part of the file's name: the file is
    // looked up without it and the emitted URL keeps it.
    let (path, suffix) = split_url_path(&raw);
    match resolve_file_target(path, source_path, graph) {
        AssetResolution::Resolved { root_rel, provenance: _ } => {
            pin_asset_url(url, root_rel, suffix, alt, graph, found);
            false
        }
        AssetResolution::Ambiguous { chosen, candidates: _ } => {
            pin_asset_url(url, chosen, suffix, alt, graph, found);
            false
        }
        AssetResolution::NotFound => {
            // Keep the author's bytes (an unresolved asset ref never fails the
            // build) and say so. Synthesizing a plausible-looking path is what
            // shipped a 404 that looked like a working link.
            //
            // A target containing `[[` or a raw newline can't legitimately be
            // a filename — both are signs the target is itself embed syntax,
            // almost always a paste landing inside an already-open `![[ ]]`.
            // Name the cause and the fix rather than the generic message.
            let message = if raw.contains("[[") || raw.contains('\n') {
                format!(
                    "Nested embed target — \"{raw}\" contains embed syntax \
                     instead of a filename, most likely from pasting an image \
                     inside empty `![[ ]]` brackets. Remove the outer `![[ ]]` \
                     and keep only the inner filename."
                )
            } else {
                format!("Unresolved asset reference: {raw}")
            };
            found.diagnostics.push(Diagnostic {
                message,
                source_path: source_path.to_string(),
                reference: raw.clone(),
                // The one blocking kind. `raw` is the author's literal
                // spelling, which is the string they will search for.
                kind: DiagnosticKind::MissingAsset,
            });
            *url = Url::Resolved(ResolvedUrl::new(raw, UrlKind::Asset));
            true
        }
    }
}

/// A `dark:` word names a second picture, resolved exactly as the image's own
/// source is, so both are named from the site root on a page at any depth. A
/// twin that is not found is reported and dropped: the picture stands alone.
fn resolve_dark_twin(
    pothole: &str,
    alt: &str,
    graph: &ContentGraph,
    source_path: &str,
    found: &mut UrlResolution,
) -> String {
    crate::media::map_dark_twin(pothole, |file| {
        let mut url = Url::Unresolved(file.to_string());
        let missing = resolve_asset_url(&mut url, alt, graph, source_path, found);
        match url {
            Url::Resolved(r) if !missing => Some(r.href),
            _ => None,
        }
    })
}

/// A pair is drawn in one frame, so a dark twin of another shape shifts the
/// page when the theme changes: the build says so.
fn dark_twin_shapes(
    doc: &mut Document,
    snapshot: &crate::asset_snapshot::AssetSnapshot,
    source_path: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let dims = |href: &str| {
        let key = crate::asset_snapshot::variant_key(crate::resolve::fuzzy_path::percent_decode_path(href));
        snapshot.dims(&key).filter(|&(w, h)| w > 0 && h > 0)
    };
    walk_inline_images_mut(doc, &mut |inline| {
        let Inline::Image { src: Url::Resolved(light), wikilink_pothole, .. } = inline else { return None };
        let dark = crate::media::dark_twin(wikilink_pothole.as_deref())?;
        let ((lw, lh), (dw, dh)) = (dims(&light.href)?, dims(&dark)?);
        if u64::from(lw) * u64::from(dh) != u64::from(dw) * u64::from(lh) {
            diagnostics.push(Diagnostic {
                message: format!("{} is {lw}x{lh} and its dark twin {dark} is {dw}x{dh}: draw both in the same shape", light.href),
                source_path: source_path.to_string(),
                reference: dark,
                kind: DiagnosticKind::Other,
            });
        }
        None
    });
}

/// Emit `root_rel`'s pinned URL and record the dependency edge — the one place a
/// resolved asset reference becomes an href. Neither the referencing page nor
/// the authored spelling of the reference reaches the emitted URL.
fn pin_asset_url(
    url: &mut Url,
    root_rel: String,
    suffix: &str,
    alt: &str,
    graph: &ContentGraph,
    found: &mut UrlResolution,
) {
    let pinned = graph.pinned_url(&root_rel) + suffix;
    found.outgoing.push(OutgoingLink {
        target_path: root_rel,
        display_text: alt.to_string(),
        link_type: LinkType::Standard,
    });
    *url = Url::Resolved(ResolvedUrl::new(pinned, UrlKind::Asset));
}

/// Recursively descend into shortcode-bearing blocks and resolve any
/// structural image `Url` fields (HeroShortcode::image, GalleryItem::src).
/// Container shortcodes (Grid, Hero overlay) may nest other shortcodes —
/// recurse through their inner blocks. Skips Inline::Image-bearing
/// blocks because the `walk_inline_images_mut` pass above already
/// handled them.
fn resolve_shortcode_image_urls(
    block: &mut Block,
    graph: &ContentGraph,
    source_path: &str,
    found: &mut UrlResolution,
) {
    match block {
        Block::Shortcode(sc) => match sc {
            Shortcode::Hero(args) => {
                if let Some(image_url) = args.image.as_mut() {
                    resolve_asset_url(image_url, "", graph, source_path, found);
                }
                if let Some(dark_url) = args.dark.as_mut() {
                    resolve_asset_url(dark_url, "", graph, source_path, found);
                }
                // Multi-image hero: every extra slide resolves exactly like
                // the primary — skipping this re-creates the 2026-05-29
                // home-hero regression (raw filenames at depth) per slide.
                for image_url in &mut args.extra_images {
                    resolve_asset_url(image_url, "", graph, source_path, found);
                }
                // Overlay may itself contain shortcodes (e.g. `::::buttons`
                // inside `:::hero`); recurse so any nested Hero/Gallery
                // structural image URLs resolve too.
                for nested in &mut args.overlay {
                    resolve_shortcode_image_urls(nested, graph, source_path, found);
                }
            }
            Shortcode::Gallery(args) => {
                for item in &mut args.items {
                    let alt = item.alt.clone();
                    resolve_asset_url(&mut item.src, &alt, graph, source_path, found);
                }
            }
            Shortcode::Grid(args) => {
                for cell in &mut args.cells {
                    for nested in cell {
                        resolve_shortcode_image_urls(nested, graph, source_path, found);
                    }
                }
            }
            Shortcode::Block(args) => {
                for nested in &mut args.body {
                    resolve_shortcode_image_urls(nested, graph, source_path, found);
                }
            }
            Shortcode::Buttons(_) | Shortcode::Recent(_) | Shortcode::Form(_) => {}
        },
        // Container blocks: recurse so nested shortcodes (Hero inside a
        // Callout, Grid inside a list, etc.) are reached.
        Block::Callout { children, .. }
        | Block::BlockQuote(children)
        | Block::DefinitionList(children)
        | Block::DefinitionDefinition(children)
        | Block::FootnoteDefinition { children, .. } => {
            for nested in children {
                resolve_shortcode_image_urls(nested, graph, source_path, found);
            }
        }
        Block::List { items, .. } => {
            for item_blocks in items {
                for nested in item_blocks {
                    resolve_shortcode_image_urls(nested, graph, source_path, found);
                }
            }
        }
        Block::LinkCard { children, .. } => {
            for nested in children {
                resolve_shortcode_image_urls(nested, graph, source_path, found);
            }
        }
        // Leaf / inline-only blocks: nothing structural to resolve here.
        Block::Heading { .. }
        | Block::Paragraph(_)
        | Block::DefinitionTitle(_)
        | Block::Table { .. }
        | Block::Figure { .. }
        | Block::CodeBlock { .. }
        | Block::ThematicBreak
        | Block::SourceMark { .. } | Block::BlockId(_) | Block::Embed(_)
        | Block::Other(_) => {}
    }
}

// ---------------------------------------------------------------------------
// Link (Inline::Link::url + Block::LinkCard::url) URL resolution
// ---------------------------------------------------------------------------

/// Walk every link URL (Inline::Link::url, Block::LinkCard::url) and
/// resolve markdown / asset targets via the content graph.
///
/// Mirrors `markdown_links::resolve_markdown_links`:
/// - Only touches Link URLs (image URLs were handled in phase 1).
/// - Resolvable targets (not external / not anchor / not protocol /
///   not already-prefixed, and not a `/…` published address unless it
///   exactly names a Markdown source file) → graph lookup.
/// - On `Found`: classify into Internal (markdown) / Asset (binary) and
///   push OutgoingLink with target_path = resolved path.
/// - On `Unresolved`: leave URL author-input and push a Diagnostic (a
///   separate stream from the OutgoingLink Vec).
/// - Anchor / mailto / tel / external pass through with the matching
///   UrlKind so the renderer attaches the right attributes.
fn resolve_link_urls(
    doc: &mut Document,
    graph: &ContentGraph,
    source_path: &str,
    found: &mut UrlResolution,
) {
    walk_links_mut(doc, &mut |link_url, display_text, is_wikilink| {
        let raw = match link_url {
            Url::Unresolved(s) => s.clone(),
            Url::Resolved(_) => return,
        };

        // Author-facing short-circuits: classify and stop.
        if let Some(rest) = raw.strip_prefix("mailto:") {
            *link_url = Url::Resolved(ResolvedUrl::new(format!("mailto:{rest}"), UrlKind::Mailto));
            return;
        }
        if let Some(rest) = raw.strip_prefix("tel:") {
            *link_url = Url::Resolved(ResolvedUrl::new(format!("tel:{rest}"), UrlKind::Tel));
            return;
        }
        if raw.starts_with('#') {
            // Same-page anchor. For wikilinks (`[[#Heading]]`) slug the
            // fragment so it matches the rendered heading id; markdown
            // anchors (`[x](#frag)`) stay raw (literal author-supplied id).
            let href = if is_wikilink {
                slug_wikilink_suffix(&raw)
            } else {
                raw
            };
            *link_url = Url::Resolved(ResolvedUrl::new(href, UrlKind::Anchor));
            return;
        }
        if is_external(&raw) {
            *link_url = Url::Resolved(ResolvedUrl::new(raw, UrlKind::External));
            return;
        }

        // URLs already prefixed with a resolver sentinel (`moss-resolved:`,
        // `moss-newtab:`, `wikilink:`) carry upstream state the visitor
        // cannot decode in isolation
        // — the final pretty URL depends on the host's `page_map`, which
        // lives in moss-build's pipeline context. Leave these as
        // `Url::Unresolved` so the host's per-URL classifier
        // (`classify_url`) can apply the
        // page_map-aware decoding. This preserves the byte-equivalence
        // contract (no OutgoingLink emitted for already-resolved targets,
        // which were counted upstream) while letting the host close the
        // prefix-decoding loop.
        if is_resolver_sentinel(&raw) {
            // Leave Unresolved; host pass classifies.
            return;
        }

        // A destination starting with `/` is a published address and is kept
        // as written, except when it exactly names a Markdown source file of
        // the site (`/notes/alpha.md`): that file is not served under its
        // source name, so the link resolves to the page like any other path.
        let (path_part, suffix) = split_url_path(&raw);
        let rooted_page = path_part.strip_prefix('/').filter(|rel| names_page_source(rel, graph));
        if !is_wikilink && raw.starts_with('/') && rooted_page.is_none() {
            *link_url = Url::Resolved(ResolvedUrl::new(raw, UrlKind::Internal));
            return;
        }

        // Resolvable: split query/fragment, look up the path against the
        // content graph, push OutgoingLink, emit the `moss-resolved:`
        // sentinel for the host classifier. Sentinel shape:
        // `moss-resolved:<path>[<suffix>]`.
        //
        // moss-core resolves the filesystem path; `classify_url` decodes the
        // sentinel into the final pretty / external / asset URL using
        // `page_map`, `external_url_map`, and the wikilink-class signal.
        // The sentinel IS the moss-core ↔ moss-build layering seam — the
        // visitor must NOT collapse it to a final `Url::Resolved` or
        // page_map decoding silently breaks.
        let target = match rooted_page {
            _ if is_wikilink => {
                let (target, warning) = crate::resolve::fuzzy_path::resolve_wikilink_warned(path_part, graph, source_path);
                found.diagnostics.extend(warning.map(|message| Diagnostic::about(message, source_path, &raw)));
                target
            }
            // The root address names this one file; no search, no language-tree
            // scoping from the referencing page.
            Some(rel) => ResolvedRef::Found(rel.to_string()),
            None => resolve_reference(path_part, graph, source_path),
        };
        match target {
            ResolvedRef::Found(resolved) => {
                found.outgoing.push(OutgoingLink {
                    target_path: resolved.clone(),
                    display_text: display_text.to_string(),
                    link_type: LinkType::Standard,
                });
                // For wikilinks, slug the `#fragment` so the emitted href
                // matches the rendered heading id. The `?query` portion (if
                // any) is preserved by `slug_wikilink_suffix`. Markdown links
                // keep their suffix raw — a literal author-supplied URL.
                let suffix = if is_wikilink { slug_wikilink_suffix(suffix) } else { suffix.to_string() };
                *link_url = Url::Unresolved(format!("moss-resolved:{resolved}{suffix}"));
            }
            // No source has this path, so it is an address, such as one a
            // page's `url:` sets. The link audit reports one nothing is served at.
            ResolvedRef::Unresolved if raw.starts_with('/') => {
                *link_url = Url::Resolved(ResolvedUrl::new(raw, UrlKind::Internal));
            }
            ResolvedRef::Unresolved => {
                // A wiki name is not a browser address. Leaving it clickable
                // could navigate to a different page with the same slug.
                found.diagnostics.push(Diagnostic::about(format!("Unresolved link target: {raw}"), source_path, &raw));
                let href = if is_wikilink { String::new() } else { raw };
                *link_url = Url::Resolved(ResolvedUrl::new(href, UrlKind::Internal));
            }
        }
    });
}

/// `true` iff `rel` (a site-root path without its leading `/`) is, spelled
/// exactly, a Markdown source file the graph holds.
fn names_page_source(rel: &str, graph: &ContentGraph) -> bool {
    let is_page = crate::path_ext::path_extension(rel)
        .is_some_and(|ext| crate::page_kind::PAGE_EXTENSIONS.contains(&ext.as_str()));
    is_page && graph.resolve_path(rel, "").as_deref() == Some(rel)
}

/// Slug the `#fragment` of a wikilink `suffix` so the emitted href matches
/// the rendered heading id (`obsidian_heading_anchor`). Only the fragment is
/// transformed: any leading `?query` is preserved verbatim. Block refs
/// (`#^id`) keep their id raw (minus the caret), mirroring
/// [`crate::resolve::wikilink_dispatch`]'s `build_anchor`. This must ONLY be
/// called for wikilinks (`is_wikilink: true`); regular markdown links keep
/// their fragment raw (it is a literal URL — `#L42`, hand-authored ids, etc.).
///
/// `suffix` is the second half of [`split_url_path`]: empty, or beginning
/// with `?` or `#`. Shapes handled:
/// - `#frag` → `#<slug>`
/// - `?query` → `?query` (no fragment, untouched)
/// - `?query#frag` → `?query#<slug>` (query verbatim, fragment slugged)
///
/// `pub`: the desktop app's `newsletter.rs` has no content
/// graph to resolve wikilinks through — it just needs this same fragment
/// half — so it calls this directly instead of carrying its own copy of the
/// block-ref-vs-heading-anchor branch.
pub fn slug_wikilink_suffix(suffix: &str) -> String {
    use crate::heading::anchor::obsidian_heading_anchor;

    // Find the fragment (`#…`); everything before it is a `?query` we leave
    // untouched. There is at most one `#` in a well-formed suffix.
    match suffix.find('#') {
        None => suffix.to_string(), // query-only (or empty) — nothing to slug
        Some(h) => {
            #[allow(clippy::string_slice)]
            let (head, frag_with_hash) = (&suffix[..h], &suffix[h + 1..]);
            let slugged = if let Some(block_id) = frag_with_hash.strip_prefix('^') {
                // Block ref: keep the id raw (caret stripped). Matches build_anchor.
                block_id.to_string()
            } else {
                obsidian_heading_anchor(frag_with_hash)
            };
            format!("{head}#{slugged}")
        }
    }
}

// ---------------------------------------------------------------------------
// Ensure no Url::Unresolved survives
// ---------------------------------------------------------------------------

/// Classify any URL left as `Url::Unresolved` after the image and link passes into a
/// best-effort `Url::Resolved`. The renderer's invariant requires no
/// `Url::Unresolved` reaches HTML emission; this is the safety net that
/// catches URLs the per-kind phases didn't visit (e.g., a future
/// `Inline::Link` variant added before its phase-2 arm is wired).
///
/// Callers that follow [`resolve_urls`] with their own per-URL classifier
/// (e.g., moss-build's pipeline calling `classify_url` for
/// resolver-prefix decoding) should NOT call this — let the secondary
/// classifier handle the remaining URLs. Callers that have no secondary
/// pass should call this to maintain the render invariant.
pub fn classify_remaining_urls(doc: &mut Document) {
    visit_urls_mut(doc, |url| {
        if let Url::Unresolved(raw) = url {
            // Conservative fallback: treat as External (opens in new tab,
            // no graph lookup). Unknown URLs are external by nature;
            // guessing Internal would be wrong and new-tab is safe.
            let kind = classify_unresolved_kind(raw);
            let raw_owned = std::mem::take(raw);
            *url = Url::Resolved(ResolvedUrl::new(raw_owned, kind));
        }
    });
}

/// Best-effort kind classification for an Unresolved URL that escaped the
/// per-kind phases. Mirrors the prefix-based detection in
/// `classify_url` for consistency.
fn classify_unresolved_kind(raw: &str) -> UrlKind {
    if raw.starts_with("mailto:") {
        UrlKind::Mailto
    } else if raw.starts_with("tel:") {
        UrlKind::Tel
    } else if raw.starts_with('#') {
        UrlKind::Anchor
    } else if is_external(raw) {
        UrlKind::External
    } else {
        UrlKind::Internal
    }
}

// ---------------------------------------------------------------------------
// Per-kind walkers (image-only / link-only)
// ---------------------------------------------------------------------------

/// Walk every `Inline::Image` in the document and invoke `f` with a `&mut`
/// reference to the inline. Used by phase 1 — separates image src
/// classification from link URL classification.
///
/// `f` returns the reference a picture was written with when no file answers
/// it, and the picture becomes a box naming it: the whole figure or paragraph
/// when the picture is all it holds, inline otherwise. A broken `<img>`, with
/// the size it was asked for and its caption, says nothing about what is wrong.
fn walk_inline_images_mut<F>(doc: &mut Document, f: &mut F)
where
    F: FnMut(&mut Inline) -> Option<String>,
{
    for block in &mut doc.blocks {
        walk_images_in_block(block, f);
    }
}

fn walk_images_in_block<F>(block: &mut Block, f: &mut F)
where
    F: FnMut(&mut Inline) -> Option<String>,
{
    let alone = match block {
        Block::Figure { image, .. } => Some(image),
        Block::Paragraph(children) => match children.as_mut_slice() {
            [only @ Inline::Image { .. }] => Some(only),
            _ => None,
        },
        _ => None,
    };
    // A picture alone in its block is visited once, here.
    if let Some(picture) = alone {
        if let Some(reference) = f(picture) {
            *block = Block::Other(missing_file_box("div", &reference));
            return;
        }
        if matches!(block, Block::Paragraph(_)) {
            return;
        }
    }
    match block {
        Block::Heading { children, .. } | Block::Paragraph(children) | Block::DefinitionTitle(children) => {
            for inline in children {
                walk_images_in_inline(inline, f);
            }
        }
        Block::Callout { children, .. }
        | Block::BlockQuote(children)
        | Block::DefinitionList(children)
        | Block::DefinitionDefinition(children)
        | Block::FootnoteDefinition { children, .. } => {
            for nested in children {
                walk_images_in_block(nested, f);
            }
        }
        Block::List { items, .. } => {
            for item_blocks in items {
                for nested in item_blocks {
                    walk_images_in_block(nested, f);
                }
            }
        }
        Block::Table { header, rows, .. } => {
            for cell in header {
                for inline in cell {
                    walk_images_in_inline(inline, f);
                }
            }
            for row in rows {
                for cell in row {
                    for inline in cell {
                        walk_images_in_inline(inline, f);
                    }
                }
            }
        }
        Block::Shortcode(sc) => {
            walk_images_in_shortcode(sc, f);
        }
        Block::Figure { image, caption, .. } => {
            // A bare picture was visited above; a linked one is walked here.
            if !matches!(image, Inline::Image { .. }) {
                walk_images_in_inline(image, f);
            }
            if let Some(cap) = caption {
                for inline in cap {
                    walk_images_in_inline(inline, f);
                }
            }
        }
        Block::LinkCard { children, .. } => {
            for nested in children {
                walk_images_in_block(nested, f);
            }
        }
        Block::CodeBlock { .. } | Block::ThematicBreak | Block::SourceMark { .. } | Block::BlockId(_) | Block::Embed(_) | Block::Other(_) => {}
    }
}

fn walk_images_in_shortcode<F>(sc: &mut Shortcode, f: &mut F)
where
    F: FnMut(&mut Inline) -> Option<String>,
{
    match sc {
        Shortcode::Buttons(_) | Shortcode::Recent(_) | Shortcode::Form(_) => {}
        Shortcode::Gallery(args) => {
            // An item's src is a structural `Url`, resolved by
            // `resolve_shortcode_image_urls`; only its caption holds inlines.
            for inline in args.items.iter_mut().flat_map(|i| i.caption.iter_mut()).chain(args.caption.iter_mut()) {
                walk_images_in_inline(inline, f);
            }
        }
        Shortcode::Hero(args) => {
            // Hero's image is a structural `Url` field, not an
            // `Inline::Image` — resolved by `resolve_shortcode_image_urls`.
            // The overlay blocks may still contain `Inline::Image`s
            // (e.g. inside markdown paragraphs); descend so those reach
            // the inline walker.
            for block in &mut args.overlay {
                walk_images_in_block(block, f);
            }
            for inline in &mut args.caption {
                walk_images_in_inline(inline, f);
            }
            for caption in &mut args.slide_captions {
                for inline in caption {
                    walk_images_in_inline(inline, f);
                }
            }
        }
        Shortcode::Grid(args) => {
            for cell_blocks in &mut args.cells {
                for block in cell_blocks {
                    walk_images_in_block(block, f);
                }
            }
        }
        Shortcode::Block(args) => {
            for block in &mut args.body {
                walk_images_in_block(block, f);
            }
        }
    }
}

fn walk_images_in_inline<F>(inline: &mut Inline, f: &mut F)
where
    F: FnMut(&mut Inline) -> Option<String>,
{
    match inline {
        Inline::Image { .. } => {
            if let Some(reference) = f(inline) {
                *inline = Inline::Other(missing_file_box("span", &reference));
            }
        }
        Inline::Link { children, .. } => {
            for nested in children {
                walk_images_in_inline(nested, f);
            }
        }
        Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children)
            | Inline::Mark(children) => {
            for nested in children {
                walk_images_in_inline(nested, f);
            }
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

/// Walk every link URL in the document (Inline::Link::url +
/// Block::LinkCard::url) and invoke `f` with `(&mut Url, display_text)`.
///
/// The `display_text` is the link text (concatenated from the Link's
/// children) — needed for the OutgoingLink::display_text contract.
fn walk_links_mut<F>(doc: &mut Document, f: &mut F)
where
    F: FnMut(&mut Url, &str, bool),
{
    for block in &mut doc.blocks {
        walk_links_in_block(block, f);
    }
}

fn walk_links_in_block<F>(block: &mut Block, f: &mut F)
where
    F: FnMut(&mut Url, &str, bool),
{
    match block {
        Block::Heading { children, .. } | Block::Paragraph(children) | Block::DefinitionTitle(children) => {
            for inline in children {
                walk_links_in_inline(inline, f);
            }
        }
        Block::Callout { children, .. }
        | Block::BlockQuote(children)
        | Block::DefinitionList(children)
        | Block::DefinitionDefinition(children)
        | Block::FootnoteDefinition { children, .. } => {
            for nested in children {
                walk_links_in_block(nested, f);
            }
        }
        Block::List { items, .. } => {
            for item_blocks in items {
                for nested in item_blocks {
                    walk_links_in_block(nested, f);
                }
            }
        }
        Block::Table { header, rows, .. } => {
            for cell in header {
                for inline in cell {
                    walk_links_in_inline(inline, f);
                }
            }
            for row in rows {
                for cell in row {
                    for inline in cell {
                        walk_links_in_inline(inline, f);
                    }
                }
            }
        }
        Block::Shortcode(sc) => {
            walk_links_in_shortcode(sc, f);
        }
        Block::Figure { image, caption, link, .. } => {
            if let (Some(url), Inline::Image { alt, .. }) = (link, &*image) { f(url, alt, false) }
            if let Some(cap) = caption {
                for inline in cap {
                    walk_links_in_inline(inline, f);
                }
            }
        }
        Block::LinkCard { url, children } => {
            // The card's own href, named by its text (empty if it has none);
            // a compound markdown link is never a wikilink.
            let display = gather_text_blocks(children);
            f(url, &display, false);
            for nested in children {
                walk_links_in_block(nested, f);
            }
        }
        Block::CodeBlock { .. } | Block::ThematicBreak | Block::SourceMark { .. } | Block::BlockId(_) | Block::Embed(_) | Block::Other(_) => {}
    }
}

fn walk_links_in_shortcode<F>(sc: &mut Shortcode, f: &mut F)
where
    F: FnMut(&mut Url, &str, bool),
{
    match sc {
        Shortcode::Recent(_) | Shortcode::Form(_) => {}
        Shortcode::Buttons(args) => {
            for item in &mut args.items {
                // A wikilink line's fragment is slugged when it is parsed,
                // so every button address is read as a markdown destination.
                let text = item.text.clone();
                f(&mut item.url, &text, false);
            }
        }
        Shortcode::Gallery(args) => {
            // An item's src is an image URL; a link can only be in its caption.
            for inline in args.items.iter_mut().flat_map(|i| i.caption.iter_mut()).chain(args.caption.iter_mut()) {
                walk_links_in_inline(inline, f);
            }
        }
        Shortcode::Hero(args) => {
            for block in &mut args.overlay {
                walk_links_in_block(block, f);
            }
            // Captions are inline markdown: their links are body links.
            for inline in &mut args.caption {
                walk_links_in_inline(inline, f);
            }
            for caption in &mut args.slide_captions {
                for inline in caption {
                    walk_links_in_inline(inline, f);
                }
            }
        }
        Shortcode::Grid(args) => {
            for cell_blocks in &mut args.cells {
                for block in cell_blocks {
                    walk_links_in_block(block, f);
                }
            }
        }
        Shortcode::Block(args) => {
            for block in &mut args.body {
                walk_links_in_block(block, f);
            }
        }
    }
}

fn walk_links_in_inline<F>(inline: &mut Inline, f: &mut F)
where
    F: FnMut(&mut Url, &str, bool),
{
    match inline {
        Inline::Link {
            url,
            children,
            is_wikilink,
            ..
        } => {
            // display_text = concatenated plain text of the children.
            // Matches markdown_links::rewrite_line, which uses the raw
            // text between `[` and `]` (no rendering, just the literal).
            let display = gather_text_inlines(children);
            f(url, &display, *is_wikilink);
            // Descend so nested Links (rare in CommonMark but possible
            // via parser quirks) get visited too.
            for nested in children {
                walk_links_in_inline(nested, f);
            }
        }
        Inline::Image { .. } => {
            // Image src is a Url but it's image-kind — handled by phase 1.
        }
        Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children)
            | Inline::Mark(children) => {
            for nested in children {
                walk_links_in_inline(nested, f);
            }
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

/// Concatenate the plain-text content of a list of inlines, mirroring
/// pulldown-cmark's behavior of treating link text as a verbatim string.
/// Used to populate `OutgoingLink::display_text`.
fn gather_text_inlines(inlines: &[Inline]) -> String {
    let mut s = String::new();
    for inline in inlines {
        gather_text_inline(inline, &mut s);
    }
    s
}

fn gather_text_inline(inline: &Inline, out: &mut String) {
    match inline {
        Inline::Text(t) => out.push_str(t),
        Inline::Code(c) => out.push_str(c),
        Inline::Emphasis(children) | Inline::Strong(children) | Inline::Strikethrough(children)
            | Inline::Mark(children) => {
            for nested in children {
                gather_text_inline(nested, out);
            }
        }
        Inline::Link { children, .. } => {
            for nested in children {
                gather_text_inline(nested, out);
            }
        }
        Inline::Image { alt, .. } => out.push_str(alt),
        Inline::LineBreak => out.push('\n'),
        // A marker is a pointer, not prose: it must not leak into a
        // description, a slug, or a numeric-column probe. A task checkbox is
        // the same — `- [x] Ship it` should summarize as "Ship it".
        Inline::FootnoteRef(_) | Inline::TaskMarker(_) | Inline::Embed(_) | Inline::Other(_) => {}
    }
}

/// Concatenate the plain-text content of a list of blocks. Used by
/// Block::LinkCard arm to populate the OutgoingLink::display_text.
fn gather_text_blocks(blocks: &[Block]) -> String {
    let mut s = String::new();
    for block in blocks {
        gather_text_block(block, &mut s);
    }
    s
}

fn gather_text_block(block: &Block, out: &mut String) {
    match block {
        Block::Heading { children, .. } | Block::Paragraph(children) | Block::DefinitionTitle(children) => {
            for inline in children {
                gather_text_inline(inline, out);
            }
        }
        Block::Figure { image, caption, .. } => {
            if let Inline::Image { alt, .. } = image {
                out.push_str(alt);
            }
            if let Some(cap) = caption {
                for inline in cap {
                    gather_text_inline(inline, out);
                }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "resolve_urls_tests.rs"]
mod tests;
