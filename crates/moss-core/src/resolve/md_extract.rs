//! Pure markdown reference extractor — zero I/O, no resolve, no indexes.
//!
//! Scans raw markdown source for every reference token (wikilink / embed /
//! markdown link / markdown image) and returns the raw text plus byte offsets
//! covering the whole token. The offsets let callers rewrite the source without
//! re-scanning.
//!
//! **No resolution** happens here. The caller (moss-build) resolves each
//! `RawRef` against the project's indexes.
//!
//! Recognition runs over [`crate::inert_regions`]'s mask rather than a
//! private fence tracker, so this scanner and
//! [`crate::ast::shortcode_extract::shortcode_asset_spans`] give one
//! identical answer to "which bytes are live syntax". Two behaviours changed
//! when the private tracker was deleted (2026-08-03): references inside an
//! authored `<!-- … -->` comment and inside an indented code block are no
//! longer extracted. The old doc justified scanning comments with
//! build-internal `<!-- moss-embed:… -->` sentinels, which never appear in
//! the author files this module's only consumer (moss-build's
//! `editor::ref_scan`) reads from disk.

/// Which surface syntax produced this reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefSyntax {
    /// `[[stem]]` — bare wikilink, stem only (no `/`)
    WikilinkStem,
    /// `[[a/b]]` — wikilink with a path component
    WikilinkPath,
    /// `![[x]]` — embed, bare stem
    WikilinkStemEmbed,
    /// `![[a/b]]` — embed, path
    WikilinkPathEmbed,
    /// `[[stem|Display]]` — wikilink with alias
    WikilinkAliased { display: String },
    /// `![[stem|Display]]` / `![[stem|500]]` — embed with pothole
    WikilinkAliasedEmbed { display: String },
    /// `[label](path)` — standard markdown link
    MarkdownLink { label: String },
    /// `![alt](path)` — standard markdown image
    MarkdownImage { alt: String },
    /// `[id]: path` — a link reference definition. pulldown-cmark resolves
    /// `[text][id]` uses against it into a normal link, so only the
    /// definition's own destination is a reference to rewrite; a `[text][id]`
    /// use names no path itself and needs no edit.
    Definition { label: String },
    /// A bare path or attribute value from a rendered `:::hero` or
    /// `:::gallery` block, or the `src` of a raw HTML media tag. It behaves as
    /// an embed for resolution, but has no markdown token of its own.
    StructuralAsset,
}

/// A raw reference extracted from a markdown source string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRef {
    /// The resolved/target text (the inner `stem`, `a/b`, or `path` part — no
    /// brackets, no alias, no pothole). This is the string to pass to the
    /// classifier.
    pub text: String,
    /// Which syntax form produced this reference.
    pub syntax: RefSyntax,
    /// Byte offset in the source string where the token starts (inclusive).
    pub byte_from: usize,
    /// Byte offset in the source string where the token ends (exclusive).
    pub byte_to: usize,
    /// Byte span of [`text`](Self::text) itself inside the source — the
    /// wikilink target, or the markdown destination with any title stripped.
    /// `source[ref_from..ref_to] == text`.
    ///
    /// A RENAME replaces exactly this span, which is narrower than
    /// `byte_from..byte_to` and never covers a nested reference. That is what
    /// makes `[![[hero.png]]](/album/)` rewritable: the inner embed's span and
    /// the outer link's destination span are disjoint, so both can be edited
    /// in one pass. Rebuilding the whole token from `syntax` instead would
    /// re-emit the label verbatim and silently drop the inner rewrite.
    pub ref_from: usize,
    /// Exclusive end of [`ref_from`](Self::ref_from).
    pub ref_to: usize,
}

/// Extract all markdown references from `source`.
///
/// Recognition runs over [`crate::inert_regions::mask_inert`], the one
/// shared answer to "which bytes are not live syntax" — so references
/// inside fenced code blocks, indented code blocks, inline code spans and
/// HTML comments are skipped. Every *string* (`text`, `label`, `alt`, the
/// wikilink alias) is sliced from the ORIGINAL source, because the mask
/// blanks inline code spans and would otherwise corrupt a label like
/// ``[a `b` c](x.md)``.
///
/// External URLs (`http://…`, `https://…`, `//`, `mailto:`, `tel:`, `data:`)
/// are included as `MarkdownLink` / `MarkdownImage` — the caller decides
/// whether to filter them out.
///
/// **Nested references are reported too.** The label of a markdown link is
/// re-scanned, so `[![[hero.png]]](/album/)` — a link-wrapped embed —
/// yields the outer `MarkdownLink` AND the inner `WikilinkStemEmbed`, and
/// `[![a](hero.png)](/album/)` yields the outer link and the inner image.
/// Otherwise the inner reference would exist only as a substring of the outer
/// ref's `label`, and a rename would leave it dangling with no report. Results stay in
/// source order, with an enclosing reference immediately preceding the ones
/// nested inside it.
///
/// An image's `alt` is deliberately NOT re-scanned: `![alt [![[x]]](/u)](y.png)`
/// is one image whose alt text happens to contain brackets, and rewriting
/// inside it would edit prose.
pub fn extract_md_references(source: &str) -> Vec<RawRef> {
    let mask = crate::inert_regions::mask_inert(source);
    let mut refs = Vec::new();
    scan_range(source, mask.as_bytes(), 0, source.len(), &mut refs);
    scan_definitions(source, &mut refs);
    refs.sort_by_key(|r| r.byte_from);
    refs
}

/// Scan `source` for link reference definitions (`[id]: path`) and append one
/// `RawRef` per destination found. A separate line-based pass rather than
/// part of [`scan_range`]: `[id]:` never opens a bracket token that scanner
/// recognizes (no `(` follows the `]`), so the two passes can't double-count
/// the same bytes; a definition is inert wherever [`crate::inert_regions`]
/// already says the whole LINE is (a fenced/indented code block), the same
/// rule every other pass in this module defers to.
fn scan_definitions(source: &str, refs: &mut Vec<RawRef>) {
    let inert = crate::inert_regions::inert_lines(source);
    for (idx, &(base, content_len, _)) in line_table(source).iter().enumerate() {
        if inert.get(idx).copied().unwrap_or(false) {
            continue;
        }
        // SAFETY: base/content_len come from line_table, which only ever
        // splits on ASCII '\n'/'\r' bytes — both bounds are char boundaries.
        #[allow(clippy::string_slice)]
        let line = &source[base..base + content_len];
        if let Some(def) = parse_definition_line(line) {
            refs.push(RawRef {
                text: def.path,
                syntax: RefSyntax::Definition { label: def.label },
                byte_from: base,
                byte_to: base + content_len,
                ref_from: base + def.path_from,
                ref_to: base + def.path_to,
            });
        }
    }
}

/// One `[label]: destination` line, with the destination's LINE-RELATIVE
/// span. Single-line only — CommonMark also allows the destination to start
/// on the line after the label, which this does not recognize, matching
/// `parse_md_link`'s own newline bail-out for the same shape of case.
struct DefinitionLine {
    label: String,
    path: String,
    path_from: usize,
    path_to: usize,
}

fn parse_definition_line(line: &str) -> Option<DefinitionLine> {
    let (rest, prefix_len) = strip_container_prefixes(line);
    let mut def = parse_definition_line_inner(rest)?;
    def.path_from += prefix_len;
    def.path_to += prefix_len;
    Some(def)
}

/// Strip CommonMark container-block prefixes — blockquote markers and
/// list-item markers — from the start of `line`, returning what's left plus
/// how many bytes were consumed. Loops, so `> - [id]: x.md` (a list item
/// inside a blockquote) strips both layers before the definition scanner
/// below ever sees it; pulldown-cmark resolves a `[text][id]` reference the
/// same way regardless of which containers its definition sits inside, so a
/// scanner that only recognized a bare top-level `[id]: path` missed exactly
/// the definitions the build still rendered as working links.
///
/// Single-line only, matching this scanner's own definition-line limitation:
/// a real container can continue onto a later line without repeating its
/// marker (lazy continuation), which this does not attempt to track.
fn strip_container_prefixes(line: &str) -> (&str, usize) {
    let mut rest = line;
    let mut consumed = 0usize;
    loop {
        let n = blockquote_marker_len(rest).or_else(|| list_item_marker_len(rest));
        match n {
            Some(n) if n > 0 => {
                // SAFETY: blockquote_marker_len/list_item_marker_len only
                // ever count single-byte ASCII characters (spaces, digits,
                // '>', '-', '*', '+', '.', ')', a tab), so `n` always lands
                // on a char boundary.
                #[allow(clippy::string_slice)]
                let sliced = &rest[n..];
                rest = sliced;
                consumed += n;
            }
            _ => break,
        }
    }
    (rest, consumed)
}

/// `> ` (0-3 leading spaces, `>`, at most one following space or tab).
pub(in crate::resolve) fn blockquote_marker_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let indent = bytes.iter().take(3).take_while(|&&b| b == b' ').count();
    if bytes.get(indent) != Some(&b'>') {
        return None;
    }
    let mut n = indent + 1;
    if matches!(bytes.get(n), Some(b' ') | Some(b'\t')) {
        n += 1;
    }
    Some(n)
}

/// A bullet (`-`/`*`/`+`) or ordered (`1.`/`1)`, up to 9 digits) list-item
/// marker (0-3 leading spaces), which CommonMark requires at least one
/// trailing space or tab before the item's own content.
pub(in crate::resolve) fn list_item_marker_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let indent = bytes.iter().take(3).take_while(|&&b| b == b' ').count();
    let marker_end = match bytes.get(indent) {
        Some(b'-') | Some(b'*') | Some(b'+') => indent + 1,
        _ => {
            let digits = bytes[indent..].iter().take(9).take_while(|b| b.is_ascii_digit()).count();
            if digits == 0 {
                return None;
            }
            match bytes.get(indent + digits) {
                Some(b'.') | Some(b')') => indent + digits + 1,
                _ => return None,
            }
        }
    };
    matches!(bytes.get(marker_end), Some(b' ') | Some(b'\t')).then_some(marker_end + 1)
}

/// A task-list box (`[ ]`, `[x]`, `[X]`) and the space or tab after it, as
/// it opens a list item's text.
pub(in crate::resolve) fn task_box_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let boxed = bytes.first() == Some(&b'[') && matches!(bytes.get(1), Some(b' ' | b'x' | b'X')) && bytes.get(2) == Some(&b']');
    (boxed && matches!(bytes.get(3), Some(b' ' | b'\t'))).then_some(4)
}

fn parse_definition_line_inner(line: &str) -> Option<DefinitionLine> {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take(3).take_while(|&&b| b == b' ').count();
    if bytes.get(indent) != Some(&b'[') {
        return None;
    }
    let label_start = indent + 1;
    // SAFETY: label_start is one past the ASCII '[' just confirmed at
    // `indent`, and `close` is a byte offset `str::find` returned into that
    // same slice — both are char boundaries.
    #[allow(clippy::string_slice)]
    let close = line[label_start..].find(']').map(|p| label_start + p)?;
    #[allow(clippy::string_slice)]
    let label = line[label_start..close].trim();
    // `[^1]: body` is a footnote definition, whose body is prose (it may hold
    // an ordinary link, which the main scan finds), never a destination.
    if label.is_empty() || label.starts_with('^') {
        return None;
    }
    let mut j = close + 1;
    if bytes.get(j) != Some(&b':') {
        return None;
    }
    j += 1;
    while matches!(bytes.get(j), Some(b' ') | Some(b'\t')) {
        j += 1;
    }
    let dest_raw = line.get(j..)?.trim_end();
    if dest_raw.is_empty() {
        return None;
    }

    if let Some((inner, offset)) = strip_angle_brackets(dest_raw) {
        let path_from = j + offset;
        return Some(DefinitionLine {
            label: label.to_string(),
            path: inner.to_string(),
            path_from,
            path_to: path_from + inner.len(),
        });
    }

    // Bare destination: CommonMark allows no whitespace inside it, so it ends
    // at the first whitespace (a title, if any, follows — irrelevant here
    // since the path span stops before it).
    let path = dest_raw.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
    if path.is_empty() {
        return None;
    }
    Some(DefinitionLine { label: label.to_string(), path: path.to_string(), path_from: j, path_to: j + path.len() })
}

/// Scan `source[from..to]` for reference tokens, appending to `refs`.
///
/// `bytes` is the whole-source inert mask (byte-length preserving, so an
/// offset in it is an offset in `source`); `to` bounds every lookahead, which
/// is what keeps a nested scan of a link label from claiming a `]]` or a `)`
/// that lives past the label's end.
fn scan_range(source: &str, bytes: &[u8], from: usize, to: usize, refs: &mut Vec<RawRef>) {
    let len = to;
    let mut i = from;

    while i < len {
        // ── Backslash escape: `\[[note]]` / `\[t](p)` are NOT references ──
        // An escape is not an inert region (the mask leaves it alone), so it
        // stays a case here. Skip the backslash and the next char so the
        // escaped bracket can't start a reference token. Advance by a full
        // char (not a byte) so `i` stays on a UTF-8 boundary for later slices.
        if bytes[i] == b'\\' {
            i += 1; // past the backslash (ASCII, boundary-safe)
            if i < len {
                // SAFETY: `i` is a char boundary here; read one full char.
                #[allow(clippy::string_slice)]
                if let Some(ch) = source[i..].chars().next() {
                    i += ch.len_utf8();
                }
            }
            continue;
        }

        // ── Wikilink / embed: ![[…]] or [[…]] ───────────────────────────
        let is_embed_wikilink = i + 4 < len
            && bytes[i] == b'!'
            && bytes[i+1] == b'['
            && bytes[i+2] == b'[';
        let is_wikilink = !is_embed_wikilink
            && i + 3 < len
            && bytes[i] == b'['
            && bytes[i+1] == b'[';

        if is_embed_wikilink || is_wikilink {
            let token_start = i;
            let inner_start = if is_embed_wikilink { i + 3 } else { i + 2 };
            // Find closing ]] — in the MASK, so a `]]` hidden in inline code
            // does not close a live wikilink.
            if let Some(close) = find_double_bracket(bytes, inner_start, len) {
                // SAFETY: inner_start and close are valid UTF-8 char boundaries
                // because we only advance past ASCII bytes ([, !, ]) to reach them.
                #[allow(clippy::string_slice)]
                let inner = &source[inner_start..close];
                let token_end = close + 2;
                // Split on | for alias/pothole
                // In a table cell the separator is written `\|`; the
                // backslash belongs to the escape, not to the target.
                let (path_part, pipe_part) = match inner.split_once('|') {
                    Some((before, after)) => (before.strip_suffix('\\').unwrap_or(before), Some(after)),
                    None => (inner, None),
                };
                // Only record non-empty targets
                if !path_part.trim().is_empty() {
                    let text = path_part.trim().to_string();
                    let has_slash = text.contains('/');
                    let syntax = match (is_embed_wikilink, pipe_part) {
                        (false, None) => {
                            if has_slash { RefSyntax::WikilinkPath } else { RefSyntax::WikilinkStem }
                        }
                        (false, Some(alias)) => RefSyntax::WikilinkAliased { display: alias.to_string() },
                        (true, None) => {
                            if has_slash { RefSyntax::WikilinkPathEmbed } else { RefSyntax::WikilinkStemEmbed }
                        }
                        (true, Some(pot)) => RefSyntax::WikilinkAliasedEmbed { display: pot.to_string() },
                    };
                    // `text` is `path_part` trimmed; its span starts past the
                    // leading whitespace `trim` removed.
                    let ref_from = inner_start + (path_part.len() - path_part.trim_start().len());
                    let ref_to = ref_from + text.len();
                    refs.push(RawRef {
                        text,
                        syntax,
                        byte_from: token_start,
                        byte_to: token_end,
                        ref_from,
                        ref_to,
                    });
                }
                i = token_end;
                continue;
            }
        }

        // ── Markdown image ![alt](path) ──────────────────────────────────
        if i + 3 < len && bytes[i] == b'!' && bytes[i+1] == b'[' {
            if let Some(link) = parse_md_link(source, bytes, i + 1, len) {
                let token_start = i;
                refs.push(RawRef {
                    text: link.path,
                    syntax: RefSyntax::MarkdownImage { alt: link.label },
                    byte_from: token_start,
                    byte_to: link.token_end,
                    ref_from: link.path_from,
                    ref_to: link.path_to,
                });
                i = link.token_end;
                continue;
            }
        }

        // ── Markdown link [label](path) ──────────────────────────────────
        if bytes[i] == b'[' {
            // Guard: not a wikilink (already handled above)
            if i + 1 < len && bytes[i+1] != b'[' {
                if let Some(link) = parse_md_link(source, bytes, i, len) {
                    let (label_from, label_to) = (link.label_from, link.label_to);
                    let end = link.token_end;
                    refs.push(RawRef {
                        text: link.path,
                        syntax: RefSyntax::MarkdownLink { label: link.label },
                        byte_from: i,
                        byte_to: end,
                        ref_from: link.path_from,
                        ref_to: link.path_to,
                    });
                    // The label can itself hold references —
                    // `[![[hero.png]]](/album/)`, or the CommonMark spelling
                    // `[![a](hero.png)](/album/)`. Scan it, bounded by the
                    // label's own end.
                    scan_range(source, bytes, label_from, label_to, refs);
                    i = end;
                    continue;
                }
            }
        }

        i += 1;
    }
}

/// Find the byte index of the first `]]` in `bytes[start..limit]`.
/// Returns the index of the first `]` in the `]]` pair, or `None`.
fn find_double_bracket(bytes: &[u8], start: usize, limit: usize) -> Option<usize> {
    let bytes = &bytes[..limit];
    let mut j = start;
    while j + 1 < bytes.len() {
        if bytes[j] == b']' && bytes[j+1] == b']' {
            return Some(j);
        }
        // Bail on newline — wikilinks are single-line
        if bytes[j] == b'\n' {
            return None;
        }
        j += 1;
    }
    None
}

/// One parsed `[label](path)` / `![alt](path)` token, with the byte spans a
/// rewriter needs: `label_from..label_to` (re-scanned for nested references)
/// and `path_from..path_to` (the only bytes a rename touches).
struct ParsedLink {
    label: String,
    label_from: usize,
    label_to: usize,
    path: String,
    path_from: usize,
    path_to: usize,
    token_end: usize,
}

/// Parse a `[label](path)` or `![alt](path)` link starting at `bracket_pos`
/// (the position of the opening `[`), scanning no further than `limit`.
fn parse_md_link(
    source: &str,
    bytes: &[u8],
    bracket_pos: usize,
    limit: usize,
) -> Option<ParsedLink> {
    let len = limit;
    // Find closing ] — but respect nested brackets and bail on newline
    let mut depth = 0usize;
    let mut j = bracket_pos;
    while j < len {
        match bytes[j] {
            b'[' => { depth += 1; j += 1; }
            b']' => {
                depth -= 1;
                if depth == 0 { break; }
                j += 1;
            }
            b'\n' => return None,
            _ => { j += 1; }
        }
    }
    if j >= len || bytes[j] != b']' { return None; }
    let label_start = bracket_pos + 1;
    let label_end = j;
    #[allow(clippy::string_slice)]
    let label = source[label_start..label_end].to_string();

    // Expect `(` immediately after `]`
    let paren_open = j + 1;
    if paren_open >= len || bytes[paren_open] != b'(' { return None; }

    // Find closing `)` — respect nesting, bail on newline
    let mut depth = 0usize;
    let mut k = paren_open;
    while k < len {
        match bytes[k] {
            b'(' => { depth += 1; k += 1; }
            b')' => {
                depth -= 1;
                if depth == 0 { break; }
                k += 1;
            }
            b'\n' => return None,
            _ => { k += 1; }
        }
    }
    if k >= len || bytes[k] != b')' { return None; }
    let path_start = paren_open + 1;
    let path_end = k;
    #[allow(clippy::string_slice)]
    let raw = &source[path_start..path_end];
    // The destination is a prefix of the trimmed slice, so its span is
    // arithmetic, not a search (a `find` would land on the wrong copy of a
    // repeated path). Anything after it is a title and stays out of the span.
    let trimmed = raw.trim();
    let (dest_off, dest_len) = destination_span(trimmed);
    let path_from = path_start + (raw.len() - raw.trim_start().len()) + dest_off;
    let path_to = path_from + dest_len;
    // SAFETY: `destination_span` returns char boundaries of `trimmed`.
    #[allow(clippy::string_slice)]
    let path = trimmed[dest_off..dest_off + dest_len].to_string();

    Some(ParsedLink {
        label,
        label_from: label_start,
        label_to: label_end,
        path,
        path_from,
        path_to,
        token_end: k + 1,
    })
}

/// If `s` (already trimmed) is wrapped in CommonMark's alternate `<dest>`
/// destination form, return the inner text plus the byte offset (into `s`)
/// where it starts — always `1`, past the `<`, but named for the caller
/// rather than inlined so the "why 1" question has one answer. Shared by
/// `parse_md_link`'s `(<dest>)` and the link-reference-definition scanner's
/// `[id]: <dest>`, so the two forms decode the wrapper identically.
fn strip_angle_brackets(s: &str) -> Option<(&str, usize)> {
    s.strip_prefix('<').and_then(|rest| rest.strip_suffix('>')).map(|inner| (inner, 1))
}

/// A CommonMark link title: `"…"`, `'…'` or `(…)`, any spaces inside.
fn is_link_title(s: &str) -> bool {
    s.len() >= 2
        && matches!((s.as_bytes()[0], s.as_bytes()[s.len() - 1]), (b'"', b'"') | (b'\'', b'\'') | (b'(', b')'))
}

/// A link's destination as CommonMark reads what sits between its
/// parentheses: spaces around it and a title after it are not part of it.
// SAFETY: `destination_span` returns char boundaries of the trimmed text.
#[allow(clippy::string_slice)]
pub(crate) fn destination(between_parens: &str) -> &str {
    let trimmed = between_parens.trim();
    let (offset, len) = destination_span(trimmed);
    &trimmed[offset..offset + len]
}

/// Where the destination sits in the trimmed inside of `( … )`: `(offset,
/// len)`, with the optional title after it left out. The `<…>` form excludes
/// the brackets, so a rewrite replaces only the inside and the brackets
/// survive; that is what lets a new path that gained a space stay wrapped.
// SAFETY: every index is the position of an ASCII byte found in `s`, or one
// past it, so each is a char boundary.
#[allow(clippy::string_slice)]
fn destination_span(s: &str) -> (usize, usize) {
    if let Some((inner, offset)) = strip_angle_brackets(s) {
        return (offset, inner.len());
    }
    if let Some(close) = s.strip_prefix('<').and_then(|rest| rest.find('>')) {
        let after = &s[close + 2..];
        if after.starts_with(|c: char| c.is_ascii_whitespace()) && is_link_title(after.trim()) {
            return (1, close);
        }
    }
    // A bare destination holds no whitespace, so it ends at the first.
    if let Some(ws) = s.find(|c: char| c.is_ascii_whitespace()) {
        if is_link_title(s[ws..].trim()) {
            return (0, ws);
        }
        // Lenient: an unquoted space in the destination, then a title.
        if let Some(ws) = s.rfind(|c: char| c.is_ascii_whitespace()) {
            if is_link_title(s[ws..].trim()) {
                return (0, s[..ws].trim_end().len());
            }
        }
    }
    (0, s.len())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "md_extract_tests.rs"]
mod tests;

// ── Structural asset paths ────────────────────────────────────────────────
//
// `extract_md_references` above sees only BRACKETED markdown tokens. A
// `:::gallery` body line, a `:::hero {image=…}` attribute and a frontmatter
// `cover:` value are asset references with no reference syntax around them,
// so they were invisible to rename tracking and silently broke on rename.
// The types below are the second half of the answer; moss-build's
// `editor::ref_scan` unions the two.

/// Which container a structurally-extracted path was found in.
/// Decides quoting when the value is rebuilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathContainer {
    /// A body line of a `:::gallery` block.
    GalleryBody,
    /// A body media line of a `:::hero` block.
    HeroBodyMedia,
    /// The positional path on a `:::hero <path>` directive line.
    HeroDirective,
    /// A `key=value` attribute of a `:::` block (today only `image=`).
    ShortcodeAttr { key: String },
    /// A frontmatter field whose value names a project file.
    FrontmatterField { key: String },
}

/// An asset path that occupies a span with NO markdown reference syntax
/// around it.
///
/// # Contract
///
/// A rename replaces `value` with `render_bare_value(container, quote, path,
/// attrs)`; a delete removes `outer`. `attrs` is the `|attrs` suffix that
/// lives INSIDE `value` — it is empty when the author's attrs sit outside it
/// (`![alt](x.png)|cover`, where the attrs follow the closing paren), so
/// re-rendering never duplicates or drops them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetPathSpan {
    /// Decoded and trimmed: no quotes, no `|attrs`, no `[[ ]]`.
    pub path: String,
    /// The `|attrs` suffix inside `value`, or `""` — rebuilt verbatim.
    pub attrs: String,
    /// Quote character the value was wrapped in, if any.
    pub quote: Option<char>,
    /// Span a RENAME rewrites — the whole value, quotes included.
    pub value: std::ops::Range<usize>,
    /// Span a DELETE removes — the whole gallery/frontmatter line
    /// (including its terminator) or the whole `key=value` attr item.
    pub outer: std::ops::Range<usize>,
    /// Where the path was found.
    pub container: PathContainer,
}

/// One recognized media reference on a single line, with LINE-RELATIVE
/// offsets. Produced by the gallery and hero line recognizers; lifted to
/// absolute offsets by the block-level scanner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaLineSpan {
    /// The path text as the parser would read it.
    pub path: String,
    /// Alt text (`![alt](…)`), or `""`.
    pub alt: String,
    /// The full `|attrs` suffix the parser reads (may sit outside `value`).
    pub attrs: String,
    /// Line-relative span a rename replaces.
    pub value: std::ops::Range<usize>,
    /// The `|attrs` suffix contained WITHIN `value`.
    pub value_attrs: String,
    /// The line carried markdown reference syntax (`![[…]]` / `![…](…)`),
    /// so [`extract_md_references`] already sees it as a token.
    pub is_token: bool,
}

/// `(base, content_len, terminator_len)` per physical line of `source`,
/// index-aligned with [`str::lines`].
pub(crate) fn line_table(source: &str) -> Vec<(usize, usize, usize)> {
    let bytes = source.as_bytes();
    let mut table = Vec::new();
    let mut base = 0usize;
    while base <= bytes.len() {
        let nl = bytes[base..].iter().position(|&b| b == b'\n');
        match nl {
            Some(off) => {
                let mut content = off;
                if content > 0 && bytes[base + content - 1] == b'\r' {
                    content -= 1;
                }
                table.push((base, content, off - content + 1));
                base += off + 1;
            }
            None => {
                if base < bytes.len() {
                    table.push((base, bytes.len() - base, 0));
                }
                break;
            }
        }
    }
    table
}

/// Every structural asset path in `source`, ascending by `value.start`.
///
/// Complements [`extract_md_references`], which sees only bracketed markdown
/// tokens. A caller that REWRITES must union the two and resolve overlaps —
/// see `apply_edits` in moss-build's `editor::ref_rewrite`.
pub fn extract_structural_asset_refs(source: &str) -> Vec<AssetPathSpan> {
    let mut v = crate::ast::shortcode_extract::shortcode_asset_spans(source);
    v.extend(crate::frontmatter::frontmatter_asset_spans(source));
    v.sort_by_key(|s| s.value.start);
    v
}
