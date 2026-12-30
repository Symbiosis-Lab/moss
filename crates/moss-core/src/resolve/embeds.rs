//! Embed (transclusion) resolution.
//!
//! Resolves `<!-- moss-embed:TARGET -->` placeholders produced by the wikilink
//! resolver into inlined file content.  Supports full-file and heading-scoped
//! embeds, recursive embedding with cycle detection, and frontmatter stripping.
//!
//! This module is pure Rust with zero I/O — the caller supplies a `file_reader`
//! closure that maps a relative path to file content.

use std::collections::HashSet;

use crate::heading::anchor::obsidian_heading_anchor;

use super::{Diagnostic, DiagnosticKind};
use line_map::{newlines, LineMap, Rebuilt};

pub mod derived;
pub mod expand;
pub mod line_map;
mod splice;

/// Maximum recursion depth for nested embeds.
///
/// Public because every consumer that walks the embed relation has to stop at
/// the same depth the resolver itself stopped at — notably
/// [`crate::dep_graph::DepGraph::embed_closure`], which bounds its traversal by
/// this constant rather than inventing a second limit that could disagree.
pub const MAX_EMBED_DEPTH: usize = 10;

/// Prefix for resolved embed markers.
const EMBED_PREFIX: &str = "<!-- moss-embed:";
/// Suffix for all embed markers.
const EMBED_SUFFIX: &str = " -->";

/// The result of resolving embed placeholders in a document.
#[derive(Debug)]
pub struct EmbedResult {
    /// The content with embed placeholders replaced by inlined file content.
    pub content: String,
    /// Diagnostics produced during resolution (missing files, cycles, etc.).
    pub diagnostics: Vec<Diagnostic>,
    /// `(target_path, source_path)` pairs for watch-mode invalidation.
    pub embed_deps: Vec<(String, String)>,
    /// Where each line of `content` was written, when the input's lines were mapped.
    pub line_map: Option<LineMap>,
}

/// Resolve embed placeholders by inlining target file content.
///
/// Convenience wrapper that creates the visited set internally.
pub fn resolve_embeds(
    content: &str,
    from_path: &str,
    file_reader: &dyn Fn(&str) -> Option<String>,
) -> EmbedResult {
    resolve_embeds_mapped(content, from_path, file_reader, None)
}

/// [`resolve_embeds`] that also maps the output's lines, given the map of `content`'s.
pub fn resolve_embeds_mapped(
    content: &str,
    from_path: &str,
    file_reader: &dyn Fn(&str) -> Option<String>,
    map: Option<&LineMap>,
) -> EmbedResult {
    let mut visited = HashSet::new();
    resolve_embeds_inner(content, from_path, file_reader, &mut visited, 0, map)
}

/// Inner recursive implementation with depth tracking.
fn resolve_embeds_inner(
    content: &str,
    from_path: &str,
    file_reader: &dyn Fn(&str) -> Option<String>,
    visited: &mut HashSet<String>,
    depth: usize,
    map: Option<&LineMap>,
) -> EmbedResult {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut out_map = map.map(LineMap::empty_like);
    let mut embed_deps: Vec<(String, String)> = Vec::new();
    let mut output = String::with_capacity(content.len());

    let lines: Vec<&str> = content.lines().collect();
    let mut above = None;
    for (index, line) in lines.iter().copied().enumerate() {
        // A marker in a quote or list item is replaced inside it.
        let (container, rest) = splice::Container::of(line);
        let Some(target) = parse_embed_marker(rest.trim()) else {
            output.push_str(line);
            output.push('\n');
            if let (Some(out), Some(map)) = (out_map.as_mut(), map) {
                out.push(map.get(index).unwrap_or_default());
            }
            above = (!rest.trim().is_empty()).then_some(container);
            continue;
        };
        let container = container.below(above.take());
        let (file_path, heading_anchor) = split_target(target);
        // Recorded whether or not it resolves.
        embed_deps.push((file_path.to_string(), from_path.to_string()));
        let mut fail = |message: String| {
            diagnostics.push(Diagnostic {
                message,
                source_path: from_path.to_string(),
                reference: target.to_string(),
                kind: DiagnosticKind::Other,
            });
            missing_embed(target)
        };
        let mut note_map = None;
        let text = if depth >= MAX_EMBED_DEPTH {
            fail(format!("Embed depth limit ({MAX_EMBED_DEPTH}) exceeded for '{file_path}'"))
        } else if visited.contains(file_path) {
            fail(format!("Circular embed detected: '{file_path}'"))
        } else {
            match file_reader(file_path) {
                None => fail(format!("Embed target not found: '{file_path}'")),
                Some(file_content) => 'note: {
                    let body = crate::frontmatter::body(&file_content);
                    let Some((section, first_line)) = select_section(body, heading_anchor) else {
                        let anchor = heading_anchor.unwrap_or_default();
                        break 'note fail(if anchor.starts_with('^') {
                            format!("Block reference '{anchor}' not found in '{file_path}'")
                        } else {
                            format!("Heading '#{anchor}' not found in '{file_path}'")
                        });
                    };
                    let seed = map.is_some().then(|| {
                        let above_body = file_content.lines().count().saturating_sub(body.lines().count());
                        LineMap::seed(&file_content, Some(file_path)).skip(above_body + first_line)
                    });
                    visited.insert(file_path.to_string());
                    let nested = resolve_embeds_inner(&section, file_path, file_reader, visited, depth + 1, seed.as_ref());
                    visited.remove(file_path);
                    note_map = nested.line_map;
                    diagnostics.extend(nested.diagnostics);
                    embed_deps.extend(nested.embed_deps);
                    nested.content
                }
            }
        };
        let blank_after = splice::needs_blank_after(lines.get(index + 1).copied());
        let mut sources = out_map.is_some().then(Vec::new);
        splice::push_block(&mut output, 0, &text, &container, blank_after, sources.as_mut());
        if let (Some(out), Some(map), Some(sources)) = (out_map.as_mut(), map, sources) {
            let marker = map.get(index).unwrap_or_default();
            let host = LineMap::host_of(marker);
            for source in sources {
                match (source, note_map.as_ref()) {
                    (Some(i), Some(note)) => out.push_spliced(note, i, host),
                    _ => out.push(marker),
                }
            }
        }
        above = Some(container);
    }

    // If the original content did not end with a newline, remove the trailing
    // one we added.
    if !content.ends_with('\n') && output.ends_with('\n') {
        output.pop();
    }

    EmbedResult {
        content: output,
        diagnostics,
        embed_deps,
        line_map: out_map,
    }
}

/// What stands where a picture or other media file is not in the folder: a
/// block of its own (`div`), or within a line of text (`span`).
pub(crate) fn missing_file_box(tag: &str, target: &str) -> String {
    let ext = crate::path_ext::path_extension(target);
    let is_picture = crate::resolve::ext_kind::reference_kind_for_ext(ext.as_deref().unwrap_or(""))
        == crate::resolve::ext_kind::ExtKind::Image;
    let what = if is_picture { "Picture" } else { "File" };
    format!("<{tag} class=\"moss-embed-missing\">{what} not found: {}</{tag}>", crate::media::html_escape(target))
}

/// Visible fallback using the same class as missing folder embeds.
fn missing_embed(target: &str) -> String {
    format!("<div class=\"moss-embed-missing\">Embed unavailable: {}</div>", crate::media::html_escape(target))
}

/// Parse an embed marker line and return the target string.
///
/// `<!-- moss-embed:path/to/file.md -->` => `Some("path/to/file.md")`
/// `<!-- moss-embed:path/to/file.md#heading -->` => `Some("path/to/file.md#heading")`
fn parse_embed_marker(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(EMBED_PREFIX)?;
    let target = rest.strip_suffix(EMBED_SUFFIX)?;
    if target.is_empty() {
        return None;
    }
    Some(target)
}

/// The file and `#anchor` of an embed as written (`file.ext#anchor|params`):
/// the params after `|` are dropped first. An empty anchor stays `Some("")`.
pub fn split_embed_target(inner: &str) -> (&str, Option<&str>) {
    let without_params = inner.split_once('|').map_or(inner, |(target, _)| target);
    match without_params.split_once('#') {
        Some((file, anchor)) => (file, Some(anchor)),
        None => (without_params, None),
    }
}

/// Split a target string into (file_path, optional heading_anchor).
///
/// `"guide.md#getting-started"` => `("guide.md", Some("getting-started"))`
/// `"guide.md"` => `("guide.md", None)`
fn split_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('#') {
        Some((file_path, anchor)) => {
            if anchor.is_empty() {
                (file_path, None)
            } else {
                (file_path, Some(anchor))
            }
        }
        None => (target, None),
    }
}

/// The part of `body` an embed's `#anchor` selects: the whole body without
/// one, the block for `^id`, the heading section otherwise. `None` when the
/// anchor names something `body` does not have.
/// With the index of the body line the part starts on.
pub(super) fn select_section(body: &str, anchor: Option<&str>) -> Option<(String, usize)> {
    match anchor {
        None => Some((body.to_string(), 0)),
        Some(a) => match a.strip_prefix('^') {
            Some(block_id) => extract_block_section(body, block_id),
            None => extract_heading_section(body, a),
        },
    }
}

/// Extract the section under a specific heading, identified by its anchor.
///
/// Returns everything from the heading line through the next heading of equal
/// or higher level (or end of file).
fn extract_heading_section(body: &str, target_anchor: &str) -> Option<(String, usize)> {
    let lines: Vec<&str> = body.lines().collect();
    let mut start_idx = None;
    let mut heading_level = 0;

    // Slug the target the same way headings are slugged. The wikilink resolver
    // emits the marker with the RAW anchor the author typed (`#Template slots`),
    // so comparing it directly against slugged heading anchors (`template-slots`)
    // would falsely miss. `obsidian_heading_anchor` is idempotent, so a target
    // that is already in slug form (`#getting-started`) still matches.
    let target = obsidian_heading_anchor(target_anchor);

    // Find the heading whose anchor matches.
    for (i, line) in lines.iter().enumerate() {
        if let Some((level, text)) = parse_heading(line) {
            // A heading with `{#id}` is found by that id or by its words.
            let attrs = crate::heading::attrs::heading_attrs(text);
            let words = obsidian_heading_anchor(attrs.as_ref().map_or(text, |a| a.title));
            let named = attrs.as_ref().and_then(|a| a.id).map(obsidian_heading_anchor);
            if words == target || named.as_deref() == Some(target.as_str()) {
                start_idx = Some(i);
                heading_level = level;
                break;
            }
        }
    }

    let start = start_idx?;

    // Find where the section ends: next heading of equal or higher level.
    let mut end_idx = lines.len();
    for i in (start + 1)..lines.len() {
        if let Some((level, _)) = parse_heading(lines[i]) {
            if level <= heading_level {
                end_idx = i;
                break;
            }
        }
    }

    let section = lines[start..end_idx].join("\n");
    Some((section, start))
}

/// The lines of the block `^block_id` names, as the parser reads it, without
/// the marker.
fn extract_block_section(body: &str, block_id: &str) -> Option<(String, usize)> {
    let doc = crate::ast::parse_with_config(body, &crate::ast::ParseConfig { emit_source_lines: true, ..Default::default() });
    let (first, last) = crate::resolve::block_ids::source_lines(&doc, block_id)?;
    let lines = body.lines().skip(first - 1).take((last + 1).saturating_sub(first)).map(|line| match crate::resolve::block_ids::split_trailing(line) {
        Some((text, id)) if id == block_id => text,
        _ => line,
    });
    Some((lines.collect::<Vec<_>>().join("\n").trim_end().to_string(), first - 1))
}

/// Parse a markdown heading line into (level, text).
///
/// `"## Getting Started"` => `Some((2, "Getting Started"))`
fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('#') {
        return None;
    }

    let level = trimmed.chars().take_while(|&c| c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }

    // Must be followed by a space (or be just hashes at end of line).
    // `level` counts ASCII '#' characters, each 1 byte, so byte-offset == count.
    #[allow(clippy::string_slice)]
    // Char-aligned: leading chars are all ASCII '#' (1-byte each), so `level` is a valid byte index.
    let rest = &trimmed[level..];
    if rest.is_empty() {
        return Some((level, ""));
    }
    let Some(after_space) = rest.strip_prefix(' ') else {
        return None;
    };

    Some((level, after_space.trim()))
}

// ---------------------------------------------------------------------------
// Deferred-marker post-pass
// ---------------------------------------------------------------------------

/// A resolver for one kind of Deferred embed marker.
///
/// Given the marker's target body (everything between `<!-- <prefix>:` and
/// ` -->`), returns the HTML to splice in. The `diagnostics` buffer is for
/// reporting I/O errors or invalid targets; the handler is expected to
/// return a best-effort fallback HTML even on failure so the build doesn't
/// stall.
pub type MarkerHandler<'a> = Box<dyn Fn(&str, &mut Vec<Diagnostic>) -> String + Send + Sync + 'a>;

/// Registry of marker-prefix → handler, used by
/// [`resolve_deferred_markers`] to dispatch the marker comments that
/// `resolve.rs`'s pre-pass emits for extensions that need file I/O
/// (notebook, table), in a post-pass.
///
/// The built-in `moss-embed:` (markdown transclusion) is **not** dispatched
/// here — it's resolved by [`resolve_embeds`] in an earlier pass. This
/// registry handles typed prefixes: `moss-embed-ipynb`, `moss-embed-table`,
/// `moss-embed-plugin-<name>`, etc.
///
/// Use [`super::embed_renderer::MARKER_IPYNB`] / [`super::embed_renderer::MARKER_TABLE`]
/// (etc.) as prefixes to avoid stringly-typed drift.
pub struct MarkerHandlers<'a> {
    handlers: Vec<(String, MarkerHandler<'a>)>,
}

impl<'a> MarkerHandlers<'a> {
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
        }
    }

    /// Register a handler for markers whose prefix is `<prefix>:`.
    ///
    /// `prefix` should NOT include the trailing colon — the scanner matches
    /// `<!-- <prefix>:` automatically.
    pub fn register(&mut self, prefix: impl Into<String>, handler: MarkerHandler<'a>) {
        self.handlers.push((prefix.into(), handler));
    }

    /// Find the handler whose prefix matches the body of this marker.
    /// Returns `(prefix, handler, target_body)`.
    fn find<'b>(
        &'b self,
        marker_body: &'b str,
    ) -> Option<(&'b str, &'b MarkerHandler<'a>, &'b str)> {
        self.handlers.iter().find_map(|(p, h)| {
            let needle = format!("{}:", p);
            marker_body
                .strip_prefix(needle.as_str())
                .map(|tail| (p.as_str(), h, tail))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

impl<'a> Default for MarkerHandlers<'a> {
    fn default() -> Self {
        Self::new()
    }
}

/// Scan `content` for Deferred markers and dispatch each to its registered
/// handler. Markers with no registered handler are left intact (so they
/// survive to the final HTML as comments — visible, greppable, not silently
/// swallowed if a resolver is missing).
///
/// This is a pure string transform. The handler closures may do I/O; this
/// function does not.
pub fn resolve_deferred_markers(content: &str, handlers: &MarkerHandlers<'_>) -> DeferredResult {
    resolve_deferred_markers_mapped(content, handlers, None)
}

/// [`resolve_deferred_markers`] that also maps the output's lines, given the
/// map of `content`'s. A notebook or table the marker names is written in
/// that file, so its lines say so.
pub fn resolve_deferred_markers_mapped(
    content: &str,
    handlers: &MarkerHandlers<'_>,
    map: Option<&LineMap>,
) -> DeferredResult {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    if handlers.is_empty() {
        return DeferredResult {
            content: content.to_string(),
            diagnostics,
            line_map: map.cloned(),
            drawn_files: Vec::new(),
        };
    }

    let track = map.is_some();
    let mut out = Rebuilt::new(content.len(), track);
    let mut typed: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut drawn_files = Vec::new();
    let mut remaining = content;
    let mut line = 0usize;

    loop {
        // Find the next "<!-- " marker start.
        let Some((before, after_start)) = remaining.split_once("<!-- ") else {
            out.push(remaining, line);
            break;
        };
        // Copy everything up to the marker verbatim.
        out.push(before, line);
        line += newlines(before, track);

        // Find the closing " -->".
        let Some((marker_body, rest)) = after_start.split_once(" -->") else {
            // Unclosed; copy from "<!-- " onwards verbatim.
            out.push("<!-- ", line);
            out.push(after_start, line);
            break;
        };
        let span_lines = newlines(marker_body, track) + 1;

        match handlers.find(marker_body) {
            Some((prefix, handler, target)) => {
                let resolved = handler(target, &mut diagnostics);
                let first = out.lines_written();
                let on_own_line = out.starts_line(&resolved);
                out.push_replacement(&resolved, line, span_lines);
                if let Some(file) = typed_file(prefix, target) {
                    drawn_files.push(file.to_string());
                    if on_own_line { typed.push((first..out.lines_written(), file.to_string())); }
                }
            }
            None => {
                out.push("<!-- ", line);
                out.push(marker_body, line);
                out.push(" -->", line);
            }
        }
        line += span_lines - 1;
        remaining = rest;
    }

    let (text, from) = out.finish();
    let line_map = map.zip(from).map(|(map, from)| {
        let mut mapped = map.through(&from);
        for (lines, file) in typed {
            mapped.relabel(lines, &file);
        }
        mapped
    });
    DeferredResult {
        content: text,
        diagnostics,
        line_map,
        drawn_files,
    }
}

/// The file a typed marker's output is the rendering of: a notebook or a table.
fn typed_file<'a>(prefix: &str, target: &'a str) -> Option<&'a str> {
    let kinds = [super::embed_renderer::MARKER_IPYNB, super::embed_renderer::MARKER_TABLE];
    kinds.contains(&prefix).then(|| target.split('?').next().unwrap_or(target))
}

/// Output of [`resolve_deferred_markers`].
#[derive(Debug)]
pub struct DeferredResult {
    pub content: String,
    pub diagnostics: Vec<Diagnostic>,
    pub line_map: Option<LineMap>,
    /// The notebook and table files whose content the markers were replaced
    /// with. A table's HTML does not name its file, so this is the only record.
    pub drawn_files: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn mock_reader(files: &HashMap<String, String>) -> impl Fn(&str) -> Option<String> + '_ {
        move |path: &str| files.get(path).cloned()
    }

    #[test]
    fn test_basic_embed() {
        let mut files = HashMap::new();
        files.insert(
            "note.md".to_string(),
            "---\ntitle: Note\n---\nHello from note.".to_string(),
        );

        let content = "Before.\n<!-- moss-embed:note.md -->\nAfter.";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert_eq!(result.content, "Before.\n\nHello from note.\n\nAfter.");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn the_lines_padding_a_note_take_the_markers_line_and_the_host_block_after_keeps_its_own() {
        let mut files = HashMap::new();
        files.insert("note.md".to_string(), "---\ntitle: Note\n---\nHello from note.".to_string());
        let content = "Before.\n<!-- moss-embed:note.md -->\nAfter.\n";
        let seed = LineMap::seed(content, None);
        let map = resolve_embeds_mapped(content, "index.md", &mock_reader(&files), Some(&seed)).line_map.unwrap();
        let lines: Vec<u32> = (0..5).map(|i| map.get(i).unwrap().line).collect();
        // Before, padding, the note's own first line, padding, After.
        assert_eq!(lines, [1, 2, 1, 2, 3]);
        assert_ne!(map.get(2).unwrap().file, 0);
    }

    #[test]
    fn test_heading_scoped_embed() {
        let mut files = HashMap::new();
        files.insert(
            "guide.md".to_string(),
            "---\ntitle: Guide\n---\n# Intro\nIntro text.\n## Getting Started\nStart here.\n## Advanced\nAdvanced stuff."
                .to_string(),
        );

        let content = "<!-- moss-embed:guide.md#getting-started -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result.content.contains("## Getting Started"));
        assert!(result.content.contains("Start here."));
        assert!(!result.content.contains("Advanced stuff."));
        assert!(!result.content.contains("Intro text."));
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_heading_scoped_embed_raw_anchor() {
        // Wikilinks preserve the raw heading, including spaces and case.
        let mut files = HashMap::new();
        files.insert(
            "slots.md".to_string(),
            "---\ntitle: Slots\n---\n## Template slots\nSlots are injection points. ^def-template-slots\n## How slots work\nOther content.".to_string(),
        );

        let content = "<!-- moss-embed:slots.md#Template slots -->";
        let result = resolve_embeds(content, "hooks.md", &mock_reader(&files));

        // No false "not found" diagnostic.
        assert!(
            result.diagnostics.is_empty(),
            "raw anchor should resolve cleanly, got diagnostics: {:?}",
            result.diagnostics
        );
        // Only the target section is inlined — the sibling section must NOT leak.
        assert!(
            result.content.contains("Slots are injection points."),
            "target section content missing: {}",
            result.content
        );
        assert!(
            !result.content.contains("Other content."),
            "whole-file leak: sibling section inlined:\n{}",
            result.content
        );
    }

    #[test]
    fn test_extract_heading_section_raw_anchor() {
        // `extract_heading_section` must accept a raw (un-slugged) target
        // anchor — spaces and mixed case — not just a pre-slugged one.
        let body = "## Template Slots\nBody.\n## Next\nNope.";
        let section =
            extract_heading_section(body, "Template Slots").map(|(s, _)| s).expect("raw anchor should match");
        assert!(section.contains("Body."));
        assert!(!section.contains("Nope."));
    }

    #[test]
    fn a_missing_heading_shows_only_the_unavailable_marker() {
        let files = HashMap::from([("guide.md".to_string(), "# Intro\nIntro text.".to_string())]);
        let result = resolve_embeds("<!-- moss-embed:guide.md#Gone -->", "index.md", &mock_reader(&files));

        assert_eq!(result.content, r#"<div class="moss-embed-missing">Embed unavailable: guide.md#Gone</div>"#);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].message, "Heading '#Gone' not found in 'guide.md'");
    }

    #[test]
    fn a_missing_nested_heading_stops_before_following_unselected_embeds() {
        let files = HashMap::from([
            ("outer.md".to_string(), "Before\n\n<!-- moss-embed:guide.md#Gone -->\n\nAfter".to_string()),
            ("guide.md".to_string(), "# Intro\n\n<!-- moss-embed:other.md -->".to_string()),
        ]);
        let result = resolve_embeds("<!-- moss-embed:outer.md -->", "index.md", &mock_reader(&files));

        assert!(result.content.starts_with("Before") && result.content.ends_with("After"));
        assert!(result.content.contains("Embed unavailable: guide.md#Gone"));
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].source_path, "outer.md");
        assert_eq!(result.embed_deps.len(), 2);
    }

    #[test]
    fn test_circular_embed_detection() {
        let mut files = HashMap::new();
        files.insert(
            "a.md".to_string(),
            "A content.\n<!-- moss-embed:b.md -->".to_string(),
        );
        files.insert(
            "b.md".to_string(),
            "B content.\n<!-- moss-embed:a.md -->".to_string(),
        );

        let content = "<!-- moss-embed:a.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        // A's content should be inlined (including B's content), but the
        // circular reference back to A should produce a diagnostic.
        assert!(result.content.contains("A content."));
        assert!(result.content.contains("B content."));
        let cycle_diag = result
            .diagnostics
            .iter()
            .find(|d| d.message.contains("Circular"));
        assert!(cycle_diag.is_some(), "Expected a circular embed diagnostic");
    }

    #[test]
    fn test_max_depth_protection() {
        // Build a chain: file0 embeds file1, file1 embeds file2, ..., up to 12.
        let mut files = HashMap::new();
        for i in 0..12 {
            let next = i + 1;
            files.insert(
                format!("file{i}.md"),
                format!("Content {i}.\n<!-- moss-embed:file{next}.md -->"),
            );
        }
        files.insert("file12.md".to_string(), "End.".to_string());

        let content = "<!-- moss-embed:file0.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        // Should have a depth-exceeded diagnostic.
        let depth_diag = result
            .diagnostics
            .iter()
            .find(|d| d.message.contains("depth limit"));
        assert!(
            depth_diag.is_some(),
            "Expected a depth limit diagnostic, got: {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_file_not_found() {
        let files = HashMap::new();

        let content = "<!-- moss-embed:missing.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert_eq!(result.diagnostics.len(), 1);
        assert!(result.diagnostics[0].message.contains("not found"));
        // A missing note must remain visible to the reader.
        assert!(result.content.contains("<div class=\"moss-embed-missing\">Embed unavailable: missing.md</div>"));
    }

    #[test]
    fn test_unresolved_marker_preserved() {
        let files = HashMap::new();

        let content = "Before.\n<!-- moss-embed-unresolved:some-ref -->\nAfter.";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result
            .content
            .contains("<!-- moss-embed-unresolved:some-ref -->"));
        assert!(result.diagnostics.is_empty());
        assert_eq!(
            result.content,
            "Before.\n<!-- moss-embed-unresolved:some-ref -->\nAfter."
        );
    }

    #[test]
    fn test_recursive_embed() {
        let mut files = HashMap::new();
        files.insert(
            "a.md".to_string(),
            "A content.\n<!-- moss-embed:b.md -->".to_string(),
        );
        files.insert("b.md".to_string(), "B content.".to_string());

        let content = "<!-- moss-embed:a.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result.content.contains("A content."));
        assert!(result.content.contains("B content."));
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_embed_deps_tracked() {
        let mut files = HashMap::new();
        files.insert(
            "a.md".to_string(),
            "A content.\n<!-- moss-embed:b.md -->".to_string(),
        );
        files.insert("b.md".to_string(), "B content.".to_string());

        let content = "<!-- moss-embed:a.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        // index.md -> a.md, a.md -> b.md
        assert!(
            result
                .embed_deps
                .contains(&("a.md".to_string(), "index.md".to_string())),
            "Missing dep: (a.md, index.md). Got: {:?}",
            result.embed_deps
        );
        assert!(
            result
                .embed_deps
                .contains(&("b.md".to_string(), "a.md".to_string())),
            "Missing dep: (b.md, a.md). Got: {:?}",
            result.embed_deps
        );
    }

    #[test]
    fn test_no_frontmatter() {
        let mut files = HashMap::new();
        files.insert(
            "plain.md".to_string(),
            "Just plain content.\nSecond line.".to_string(),
        );

        let content = "<!-- moss-embed:plain.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert_eq!(result.content, "Just plain content.\nSecond line.");
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_multiple_embeds() {
        let mut files = HashMap::new();
        files.insert("one.md".to_string(), "Content one.".to_string());
        files.insert("two.md".to_string(), "Content two.".to_string());

        let content = "<!-- moss-embed:one.md -->\n<!-- moss-embed:two.md -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result.content.contains("Content one."));
        assert!(result.content.contains("Content two."));
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_content_around_embed_preserved() {
        let mut files = HashMap::new();
        files.insert("note.md".to_string(), "Note content.".to_string());

        let content = "Paragraph before.\n\n<!-- moss-embed:note.md -->\n\nParagraph after.";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result.content.contains("Paragraph before."));
        assert!(result.content.contains("Note content."));
        assert!(result.content.contains("Paragraph after."));
        assert!(result.diagnostics.is_empty());
    }

    fn part_files() -> HashMap<String, String> {
        let mut files = HashMap::new();
        files.insert("part.md".to_string(), "---\ntitle: Part\n---\n\nFirst para.\n\nSecond para.\n".to_string());
        files
    }

    fn spliced(content: &str) -> String {
        let files = part_files();
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));
        assert!(!result.content.contains("moss-embed:"), "{}", result.content);
        result.content
    }

    #[test]
    fn a_note_embedded_in_a_quote_or_callout_carries_the_quote_on_every_line() {
        for host in ["> [!note] Title\n> <!-- moss-embed:part.md -->\n", "> <!-- moss-embed:part.md -->\n"] {
            let out = spliced(host);
            assert!(out.lines().all(|l| l.starts_with('>')), "{out}");
            assert!(out.contains("> First para.\n>\n> Second para.\n"), "{out}");
        }
        let out = spliced("> > <!-- moss-embed:part.md -->\n");
        assert!(out.lines().all(|l| l.starts_with("> >")), "{out}");
        assert!(out.contains("> > First para.\n> >\n> > Second para.\n"), "{out}");
    }

    #[test]
    fn a_note_embedded_in_a_list_item_continues_at_the_item_s_indentation() {
        let out = spliced("- one\n- <!-- moss-embed:part.md -->\n- three\n");
        assert!(out.contains("- First para.\n\n  Second para.\n"), "{out}");
        assert!(out.ends_with("- three\n"), "{out}");
        let out = spliced("- one\n  - <!-- moss-embed:part.md -->\n");
        assert!(out.contains("  - First para.\n\n    Second para.\n"), "{out}");
        let out = spliced("10. <!-- moss-embed:part.md -->\n");
        assert!(out.contains("10. First para.\n\n    Second para.\n"), "{out}");
        let out = spliced("- [ ] <!-- moss-embed:part.md -->\n- [x] done\n");
        assert!(out.starts_with("- [ ] First para.\n\n  Second para.\n"), "{out}");
        let out = spliced("- > <!-- moss-embed:part.md -->\n");
        assert!(out.contains("- > First para.\n  >\n  > Second para.\n"), "{out}");
        // A marker continuing an item without its own bullet stays in the item.
        let out = spliced("- item\n  <!-- moss-embed:part.md -->\n");
        assert!(out.contains("  First para.\n\n  Second para.\n"), "{out}");
    }

    #[test]
    fn a_spliced_note_is_a_block_of_its_own() {
        let mut files = HashMap::new();
        files.insert("bars.md".to_string(), "Bar text.\n".to_string());
        let splice = |content: &str| resolve_embeds(content, "index.md", &mock_reader(&files)).content;
        // `---` right under the note would make its last paragraph a heading.
        assert_eq!(splice("<!-- moss-embed:bars.md -->\n---\n"), "Bar text.\n\n---\n");
        assert_eq!(splice("Above.\n<!-- moss-embed:bars.md -->\nBelow.\n"), "Above.\n\nBar text.\n\nBelow.\n");
        assert_eq!(splice("Above.\n\n<!-- moss-embed:bars.md -->\n\nBelow.\n"), "Above.\n\nBar text.\n\nBelow.\n");
        assert_eq!(splice("> Above.\n> <!-- moss-embed:bars.md -->\n> Below.\n"), "> Above.\n>\n> Bar text.\n>\n> Below.\n");
        // A list item is a block already; blank lines would loosen the list.
        assert_eq!(splice("- one\n- <!-- moss-embed:bars.md -->\n- three\n"), "- one\n- Bar text.\n- three\n");
    }

    #[test]
    fn a_note_continuing_a_paragraph_is_spliced_in_its_containers_never_as_code() {
        let mut files = part_files();
        files.insert("bars.md".to_string(), "Bar text.\n".to_string());
        let splice = |content: &str| resolve_embeds(content, "index.md", &mock_reader(&files)).content;
        // Four spaces continue the paragraph; after the blank line they would open a code block.
        assert_eq!(splice("Para.\n    <!-- moss-embed:part.md -->\n"), "Para.\n\nFirst para.\n\nSecond para.\n");
        assert_eq!(
            splice("Para.\n    <!-- moss-embed:bars.md -->\n    <!-- moss-embed:bars.md -->\n"),
            "Para.\n\nBar text.\n\nBar text.\n"
        );
        assert_eq!(splice("> Para.\n>     <!-- moss-embed:bars.md -->\n"), "> Para.\n>\n> Bar text.\n");
        assert_eq!(splice("> Para.\n    <!-- moss-embed:bars.md -->\n"), "> Para.\n>\n> Bar text.\n");
        assert_eq!(splice("- a\n      <!-- moss-embed:bars.md -->\n"), "- a\n\n  Bar text.\n");
        // Four spaces that are a nested item's own indentation are kept.
        assert_eq!(splice("- a\n  - b\n    <!-- moss-embed:bars.md -->\n"), "- a\n  - b\n\n    Bar text.\n");
        // A line indented less than the one above never takes on its indentation.
        let code = "Intro.\n\n    let x = 1;\n";
        assert_eq!(splice(&format!("{code}<!-- moss-embed:bars.md -->\n")), format!("{code}\nBar text.\n"));
        assert_eq!(splice("* * *\n<!-- moss-embed:bars.md -->\n"), "* * *\n\nBar text.\n");
        assert_eq!(splice("- one\n<!-- moss-embed:bars.md -->\n- three\n"), "- one\n\nBar text.\n- three\n");
    }

    #[test]
    fn a_spliced_note_keeps_the_spaces_on_its_blank_lines() {
        let mut files = HashMap::new();
        files.insert("code.md".to_string(), "```\na\n  \nb\n```\n".to_string());
        let splice = |content: &str| resolve_embeds(content, "index.md", &mock_reader(&files)).content;
        assert_eq!(splice("<!-- moss-embed:code.md -->\n"), "```\na\n  \nb\n```\n");
        assert_eq!(splice("> <!-- moss-embed:code.md -->\n"), "> ```\n> a\n>   \n> b\n> ```\n");
    }

    #[test]
    fn a_missing_note_in_a_quote_stays_in_the_quote() {
        let out = resolve_embeds("> <!-- moss-embed:gone.md -->\n", "index.md", &mock_reader(&HashMap::new())).content;
        assert!(out.lines().all(|l| l.starts_with('>')) && out.contains("> <div class=\"moss-embed-missing\">"), "{out}");
    }

    // ----- Helper unit tests -----

    #[test]
    fn test_parse_embed_marker() {
        assert_eq!(
            parse_embed_marker("<!-- moss-embed:path/to/file.md -->"),
            Some("path/to/file.md")
        );
        assert_eq!(
            parse_embed_marker("<!-- moss-embed:file.md#heading -->"),
            Some("file.md#heading")
        );
        assert_eq!(parse_embed_marker("<!-- moss-embed: -->"), None);
        assert_eq!(parse_embed_marker("not an embed marker"), None);
        assert_eq!(
            parse_embed_marker("<!-- moss-embed-unresolved:ref -->"),
            None
        );
    }

    #[test]
    fn test_split_target() {
        assert_eq!(split_target("file.md"), ("file.md", None));
        assert_eq!(
            split_target("file.md#heading"),
            ("file.md", Some("heading"))
        );
        assert_eq!(split_target("file.md#"), ("file.md", None));
        assert_eq!(
            split_target("path/to/file.md#deep-heading"),
            ("path/to/file.md", Some("deep-heading"))
        );
    }

    #[test]
    fn test_extract_heading_section_by_named_id_or_words() {
        let body = "## Opening hours {#hours}\nOpen daily.\n## Next\nNope.";
        for target in ["hours", "Opening hours", "opening-hours"] {
            let s = extract_heading_section(body, target).map(|(s, _)| s).unwrap_or_else(|| panic!("{target} should match"));
            assert!(s.contains("Open daily."), "{target}: {s}");
            assert!(!s.contains("Nope."), "{target}: {s}");
        }
        assert!(extract_heading_section(body, "opening-hours-{hours}").is_none());
    }

    #[test]
    fn test_extract_heading_section_basic() {
        let body = "# Intro\nIntro text.\n## Getting Started\nStart here.\n## Advanced\nAdvanced.";
        let section = extract_heading_section(body, "getting-started").map(|(s, _)| s);
        assert!(section.is_some());
        let s = section.unwrap();
        assert!(s.contains("## Getting Started"));
        assert!(s.contains("Start here."));
        assert!(!s.contains("Advanced."));
        assert!(!s.contains("Intro text."));
    }

    #[test]
    fn test_extract_heading_section_last() {
        let body = "# Intro\nIntro text.\n## Last Section\nLast content.";
        let section = extract_heading_section(body, "last-section").map(|(s, _)| s);
        assert!(section.is_some());
        let s = section.unwrap();
        assert!(s.contains("## Last Section"));
        assert!(s.contains("Last content."));
    }

    #[test]
    fn test_extract_heading_section_not_found() {
        let body = "# Intro\nIntro text.";
        assert!(extract_heading_section(body, "nonexistent").is_none());
    }

    #[test]
    fn test_parse_heading() {
        assert_eq!(parse_heading("# Title"), Some((1, "Title")));
        assert_eq!(parse_heading("## Sub Title"), Some((2, "Sub Title")));
        assert_eq!(parse_heading("###### Deep"), Some((6, "Deep")));
        assert_eq!(parse_heading("Not a heading"), None);
        assert_eq!(parse_heading("#NoSpace"), None);
        assert_eq!(parse_heading(""), None);
    }

    #[test]
    fn test_block_ref_embed() {
        let mut files = HashMap::new();
        files.insert(
            "concepts.md".to_string(),
            "---\ntitle: Concepts\n---\nA **stem** is a folder's own page. ^def-stem\n\nA **leaf** is an article. ^def-leaf"
                .to_string(),
        );

        let content = "<!-- moss-embed:concepts.md#^def-stem -->";
        let result = resolve_embeds(content, "index.md", &mock_reader(&files));

        assert!(result.content.contains("stem"), "Should contain 'stem'");
        assert!(
            !result.content.contains("leaf"),
            "Should not contain 'leaf'"
        );
        assert!(
            !result.content.contains("^def-stem"),
            "Should strip block ref marker"
        );
        assert!(result.diagnostics.is_empty(), "Should have no diagnostics");
    }

    #[test]
    fn an_own_line_block_id_after_a_list_embeds_the_whole_list() {
        let mut files = HashMap::new();
        files.insert("page.md".to_string(), "Intro.\n\n- one\n- two\n\n^nodes\n\nAfter.".to_string());

        let result = resolve_embeds("<!-- moss-embed:page.md#^nodes -->", "index.md", &mock_reader(&files));

        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert!(result.content.contains("- one\n- two"), "{}", result.content);
        assert!(!result.content.contains("Intro") && !result.content.contains("After"), "{}", result.content);
        assert!(!result.content.contains("^nodes"), "{}", result.content);
    }

    #[test]
    fn a_block_id_inside_a_quote_embeds_the_whole_quote() {
        let mut files = HashMap::new();
        files.insert("page.md".to_string(), "Intro.\n\n> First.\n>\n> Quoted ^q\n\nAfter.".to_string());

        let result = resolve_embeds("<!-- moss-embed:page.md#^q -->", "index.md", &mock_reader(&files));

        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert!(result.content.contains("> First.\n>\n> Quoted"), "{}", result.content);
        assert!(!result.content.contains("Intro") && !result.content.contains("^q"), "{}", result.content);
    }

    #[test]
    fn an_unresolved_block_never_embeds_the_whole_note() {
        let files = HashMap::from([("note.md".to_string(), "# About\n\nSibling text.\n\nNamed paragraph. ^about".to_string())]);
        for anchor in ["^about", "^nonexistent", "^"] {
            let marker = format!("<!-- moss-embed:note.md#{anchor} -->");
            let result = resolve_embeds(&marker, "index.md", &mock_reader(&files));

            assert_eq!(result.diagnostics.len(), 1);
            assert!(result.diagnostics[0].message.contains("Block reference"));
            assert_eq!(result.content, format!(r#"<div class="moss-embed-missing">Embed unavailable: note.md#{anchor}</div>"#));
        }
    }

    #[test]
    fn test_extract_block_section_basic() {
        let body =
            "First paragraph.\n\nA **stem** is a folder's own page. ^def-stem\n\nLast paragraph.";
        let section = extract_block_section(body, "def-stem").map(|(s, _)| s);
        assert!(section.is_some());
        let s = section.unwrap();
        assert!(s.contains("stem"));
        assert!(!s.contains("^def-stem"));
        assert!(!s.contains("Last paragraph"));
    }

    #[test]
    fn test_extract_block_section_not_found() {
        let body = "No block refs here.";
        assert!(extract_block_section(body, "missing").is_none());
    }

    #[test]
    fn test_extract_block_section_no_substring_collision() {
        let body = "About stems. ^stem\n\nA **stem** is a folder's own page. ^def-stem";
        // Looking for "stem" must match the line tagged ^stem, not ^def-stem
        let section = extract_block_section(body, "stem").map(|(s, _)| s);
        assert!(section.is_some());
        assert!(section.as_ref().unwrap().contains("About stems"));
        assert!(!section.unwrap().contains("folder"));
    }

    // --- MarkerHandlers / resolve_deferred_markers ---

    #[test]
    fn test_deferred_markers_empty_handlers_noop() {
        let content = "before <!-- moss-embed-ipynb:x.ipynb --> after";
        let handlers = MarkerHandlers::new();
        let r = resolve_deferred_markers(content, &handlers);
        assert_eq!(r.content, content);
    }

    #[test]
    fn test_deferred_markers_dispatches_single() {
        let content = "before <!-- moss-embed-ipynb:nb.ipynb --> after";
        let mut h = MarkerHandlers::new();
        h.register(
            "moss-embed-ipynb",
            Box::new(|target, _| format!("<div class=\"nb\">{}</div>", target)),
        );
        let r = resolve_deferred_markers(content, &h);
        assert_eq!(r.content, "before <div class=\"nb\">nb.ipynb</div> after");
    }

    #[test]
    fn test_deferred_markers_dispatches_multiple_different_prefixes() {
        let content = "a <!-- moss-embed-ipynb:n.ipynb --> b <!-- moss-embed-table:d.csv --> c";
        let mut h = MarkerHandlers::new();
        h.register("moss-embed-ipynb", Box::new(|t, _| format!("[nb:{}]", t)));
        h.register("moss-embed-table", Box::new(|t, _| format!("[tbl:{}]", t)));
        let r = resolve_deferred_markers(content, &h);
        assert_eq!(r.content, "a [nb:n.ipynb] b [tbl:d.csv] c");
    }

    #[test]
    fn test_deferred_markers_unknown_prefix_left_intact() {
        let content = "before <!-- moss-embed-unknown:foo --> after";
        let mut h = MarkerHandlers::new();
        h.register("moss-embed-ipynb", Box::new(|_, _| String::new()));
        let r = resolve_deferred_markers(content, &h);
        // Unknown marker preserved verbatim so bugs are visible.
        assert!(r.content.contains("<!-- moss-embed-unknown:foo -->"));
    }

    #[test]
    fn test_deferred_markers_handler_can_emit_diagnostics() {
        let content = "<!-- moss-embed-ipynb:bad -->";
        let mut h = MarkerHandlers::new();
        h.register(
            "moss-embed-ipynb",
            Box::new(|t, diags| {
                diags.push(Diagnostic {
                    message: format!("synthetic failure for {}", t),
                    source_path: "".to_string(),
                    reference: t.to_string(),
                    kind: DiagnosticKind::Other,
                });
                "<div class=\"error\"></div>".to_string()
            }),
        );
        let r = resolve_deferred_markers(content, &h);
        assert_eq!(r.diagnostics.len(), 1);
        assert!(r.diagnostics[0].message.contains("synthetic failure"));
    }

    #[test]
    fn test_deferred_markers_prefix_matching_exact() {
        // A handler for "moss-embed" must NOT swallow "moss-embed-ipynb".
        let content = "<!-- moss-embed-ipynb:nb.ipynb -->";
        let mut h = MarkerHandlers::new();
        h.register("moss-embed", Box::new(|_, _| "WRONG".to_string()));
        let r = resolve_deferred_markers(content, &h);
        // "moss-embed:" would match; "moss-embed-ipynb:" would not.
        // Our format!("{}:", prefix) matches "moss-embed:", which doesn't
        // prefix "moss-embed-ipynb:" — correct disjoint behavior.
        assert!(r.content.contains("moss-embed-ipynb"), "got: {}", r.content);
    }

    #[test]
    fn test_deferred_markers_unclosed_marker_preserved() {
        let content = "before <!-- moss-embed-ipynb:no-closing";
        let mut h = MarkerHandlers::new();
        h.register("moss-embed-ipynb", Box::new(|_, _| "NO".to_string()));
        let r = resolve_deferred_markers(content, &h);
        assert_eq!(r.content, content);
    }
}
