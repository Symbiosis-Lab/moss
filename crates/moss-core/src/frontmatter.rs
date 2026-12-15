//! Frontmatter: where it ends, and (for the YAML dialect) what it says.
//!
//! [`frontmatter_span`] is the ONE answer to "where does this file's
//! frontmatter end?", for both dialects moss supports. Every other splitter in
//! the tree is built on it; none re-derives the boundary. See its doc comment
//! for the rule.
//!
//! [`parse`] then deserializes the YAML dialect with `serde_yaml` directly
//! (NOT `gray_matter`, whose `Pod` type doesn't properly deserialize YAML
//! arrays). The simplified dialect is typed by
//! [`crate::frontmatter_typed::parse_simplified_frontmatter`], which reads the
//! same span.
//!
//! The body is preserved byte-for-byte via boundary-aware splitting.
//! `frontmatter_range` records the byte offsets of the `---` delimiters
//! so callers can do surgical replacement without re-serializing.

pub mod kept;
pub mod members;
pub mod plain_folders;
pub mod plain_text;
pub mod source_policy;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// Which frontmatter dialect a document opens with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrontmatterKind {
    /// Opens with a `---` line and closes with one. The field text is YAML.
    Yaml,
    /// No opening delimiter: a prefix of `key` / `key: value` lines starting at
    /// byte 0, closed by a standalone `---`.
    Simplified,
}

/// Byte offsets of a document's frontmatter, in the ORIGINAL string's
/// coordinates — no CRLF normalization, no BOM rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterSpan {
    pub kind: FrontmatterKind,
    /// Field text only — no delimiters. `content[span.fields]` is the YAML for
    /// [`FrontmatterKind::Yaml`], the simplified field lines otherwise.
    pub fields: Range<usize>,
    /// Byte offset where the body starts: just past the closing `---` line and
    /// its newline. `content[span.body..]` is the body, byte-for-byte.
    pub body: usize,
}

/// Where this document's frontmatter ends — the single splitter, for both
/// dialects.
///
/// Returns `None` when the document has no frontmatter, which is also the
/// answer for every shape that is *ambiguous*; see the bail-outs below.
///
/// ## The rule
///
/// **Frontmatter is a prefix.** Optionally a BOM, then either
///
/// - **YAML** — a first line that trims to exactly `---`, closed by a later
///   line that trims to `---`; or
/// - **Simplified** — a run of `key` / `key: value` lines (see
///   [`crate::frontmatter_typed::is_frontmatter_field_line`]) starting at byte
///   0, closed by a standalone `---`.
///
/// The first non-field line ends the simplified search, so a later `---` is a
/// thematic break, a `:::grid` cell separator, or a line of a quoted YAML
/// example — never a delimiter. Asking the weaker question ("is there a `---`
/// at the top level?") is what makes a false positive destructive: uid stamping
/// **writes its answer back to the author's file**, so a false positive splices
/// `uid:` into the middle of their prose.
///
/// ## Bail-outs, and why each is the safe answer
///
/// - A first line that starts with `---` but is not exactly `---` — `----`
///   (a thematic break) or `---yaml` — is NOT an opening delimiter, and the
///   document does not fall through to the simplified branch either. Otherwise
///   [`parse`] would read `----\nprose\n---\n` as a frontmatter block, fail to
///   deserialize `prose` as a mapping, and `render_body()` would drop
///   everything above the `---`.
/// - Content whose first *non-whitespace* is `---` but which does not open on
///   `---` — a leading blank line, or an indented `   ---` (a legal CommonMark
///   thematic break) — matches neither dialect. Treating it as YAML
///   would read the opening delimiter as the closing one and split the
///   frontmatter in half.
/// - An unclosed block is no frontmatter at all, in both dialects.
///
/// ## CRLF
///
/// Offsets are exact under `\r\n`: the scan uses `split_inclusive('\n')`,
/// which keeps the terminator. `lines()` drops the `\r` and the byte count
/// goes wrong — callers that normalize CRLF first must index the normalized
/// string, not the original.
pub fn frontmatter_span(content: &str) -> Option<FrontmatterSpan> {
    // A BOM before the opening delimiter is invisible to authors and to every
    // editor; it must not decide whether a file has frontmatter.
    let start = bom_len(content);
    // Char-aligned: `start` is 0 or the length of the leading BOM char.
    #[allow(clippy::string_slice)]
    let rest = &content[start..];

    if rest.trim_start().starts_with("---") {
        // Claimed by the YAML dialect — including the shapes it then rejects.
        // Falling through to `simplified_span` here is what would read an
        // opening delimiter as a closing one.
        return yaml_span(content, start);
    }
    simplified_span(content, start)
}

/// Length of a leading UTF-8 byte-order mark: 3, or 0 without one. Windows
/// tools still write it; it is the file's encoding marker, never text.
pub fn bom_len(content: &str) -> usize {
    if content.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    }
}

/// The page's text without its frontmatter, in either dialect, or without the
/// byte-order mark when it has none: what an embed transcludes and where a
/// first-line heading is found.
pub fn body(content: &str) -> &str {
    let start = frontmatter_span(content).map_or_else(|| bom_len(content), |span| span.body);
    // Char-aligned: a line-boundary offset from the splitter, or the BOM's length.
    #[allow(clippy::string_slice)]
    &content[start..]
}

fn yaml_span(content: &str, start: usize) -> Option<FrontmatterSpan> {
    // Char-aligned: `start` is 0 or the length of the leading BOM char.
    #[allow(clippy::string_slice)]
    let mut lines = content[start..].split_inclusive('\n');
    let opening = lines.next()?;
    // `trim_end`, not `trim`: three leading spaces is a legal CommonMark thematic
    // break, and accepting it as an opening delimiter re-opens that earlier failure
    // one notch over — uid stamping would splice `uid:` into the author's prose
    // and save it. The CLOSING test stays `trim()`, matching every prior
    // implementation.
    if opening.trim_end() != "---" {
        return None;
    }
    let mut offset = start + opening.len();
    let fields_start = offset;
    for raw in lines {
        let line_start = offset;
        offset += raw.len();
        if raw.trim() == "---" {
            return Some(FrontmatterSpan {
                kind: FrontmatterKind::Yaml,
                fields: fields_start..line_start,
                body: offset,
            });
        }
    }
    None
}

fn simplified_span(content: &str, start: usize) -> Option<FrontmatterSpan> {
    let mut offset = start;
    // Char-aligned: `start` is 0 or the length of the leading BOM char.
    #[allow(clippy::string_slice)]
    for raw in content[start..].split_inclusive('\n') {
        let line_start = offset;
        offset += raw.len();
        let trimmed = raw.trim();
        if trimmed == "---" {
            return Some(FrontmatterSpan {
                kind: FrontmatterKind::Simplified,
                fields: start..line_start,
                body: offset,
            });
        }
        if !crate::frontmatter_typed::is_frontmatter_field_line(trimmed) {
            return None;
        }
    }
    None
}

/// Frontmatter as an untyped map, for EITHER dialect.
///
/// [`parse`] answers the YAML dialect only, because its `ParsedDocument` also
/// carries a byte-for-byte body and a delimiter range that only the YAML shape
/// has. A caller that just wants to read a field — the file tree's `date:` and
/// `home:` probe, for one — wants this instead: a simplified-frontmatter file
/// used to come back empty from `parse`, so its page showed no date in the tree
/// and its `home: true` never flagged.
///
/// A bare flag (`nav`) is `true`. A simplified value is coerced only when YAML
/// reads it as a SCALAR — so `date: 2025-11-15` and `home: true` mean the same
/// thing in both dialects, while `children: [[News]]` stays the string the author
/// typed instead of becoming a nested sequence. Anything else stays a string.
///
/// The boundary this does NOT claim: the typed
/// [`crate::frontmatter_typed::parse_simplified_frontmatter`] applies its own
/// per-field coercions (comma lists, wikilink refs) that this untyped view has no
/// schema to apply. The two agree on which lines are fields and what their KEYS
/// are — `simplified_field_pairs` is the one owner of that — and deliberately not
/// on what a value means. Read fields here; read the typed struct for semantics.
pub fn frontmatter_map(content: &str) -> HashMap<String, serde_yaml::Value> {
    match frontmatter_span(content).map(|s| s.kind) {
        Some(FrontmatterKind::Yaml) => parse(content).frontmatter,
        Some(FrontmatterKind::Simplified) => {
            crate::frontmatter_typed::simplified_field_pairs(content)
                .into_iter()
                .map(|(key, value)| {
                    let key = key.to_string();
                    let value = match value {
                        None => serde_yaml::Value::Bool(true),
                        Some(raw) => match serde_yaml::from_str(raw) {
                            // Scalars only. A simplified value is one line of
                            // moss's own dialect, not YAML: reading `[[News]]`
                            // as a nested sequence would be a second, wrong
                            // interpretation of a wikilink.
                            Ok(v @ (serde_yaml::Value::Bool(_)
                                | serde_yaml::Value::Number(_)
                                | serde_yaml::Value::String(_))) => v,
                            _ => serde_yaml::Value::String(raw.to_string()),
                        },
                    };
                    (key, value)
                })
                .collect()
        }
        None => HashMap::new(),
    }
}

/// A field left blank (`start:` or `start: ""`), as a page copied from a
/// template carries it. Blank means absent: nothing validates or draws it.
pub fn is_blank(value: &serde_yaml::Value) -> bool {
    match value {
        serde_yaml::Value::Null => true,
        serde_yaml::Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

/// The value under `key`, or `None` when it is missing or blank.
pub fn get_present<'a>(
    map: &'a HashMap<String, serde_yaml::Value>,
    key: &str,
) -> Option<&'a serde_yaml::Value> {
    map.get(key).filter(|v| !is_blank(v))
}

/// A parsed markdown document with frontmatter separated from body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedDocument {
    /// Parsed frontmatter key-value pairs.
    pub frontmatter: HashMap<String, serde_yaml::Value>,
    /// The markdown body (everything after the closing `---`).
    pub body: String,
    /// Byte offsets of the frontmatter block: (start_of_opening_delimiter, end_of_closing_delimiter).
    /// `None` if no frontmatter was found.
    pub frontmatter_range: Option<(usize, usize)>,
    /// serde_yaml error message when a delimited `---...---` block failed to
    /// parse as YAML. `None` when the block parsed cleanly or there was no
    /// delimited block. When `Some`, `frontmatter` is empty and `body` still
    /// holds the WHOLE document (so the editor can show/repair the bad block);
    /// use `render_body()` for the HTML-render view that excludes it.
    ///
    /// `#[serde(default)]` is defensive: the type derives Deserialize but is
    /// transient (no code deserializes INTO it).
    #[serde(default)]
    pub frontmatter_error: Option<String>,
}

impl ParsedDocument {
    /// Body suitable for RENDERING to HTML (build pipeline): excludes a
    /// delimited frontmatter block that FAILED to parse, so malformed YAML never
    /// leaks verbatim into output. Equal to `body` when the frontmatter parsed
    /// cleanly or there was no block.
    ///
    /// The EDITOR must NOT use this — it needs the raw `body` so the author can
    /// see/repair the bad block and a full-reserialize save preserves it.
    #[allow(clippy::string_slice)]
    // `fm_end` is a line-boundary offset (the `frontmatter_range` contract); on
    // the error path `body` == the CRLF-normalized content that `fm_end` indexes,
    // so the slice is char-aligned and CRLF-safe.
    pub fn render_body(&self) -> &str {
        match (self.frontmatter_error.as_ref(), self.frontmatter_range) {
            (Some(_), Some((_, fm_end))) => &self.body[fm_end..],
            _ => &self.body,
        }
    }
}

/// A page's typed frontmatter, in either dialect, with field warnings dropped.
pub fn typed(content: &str) -> crate::frontmatter_typed::FrontMatter {
    read_page(content).0
}

/// A page's typed frontmatter and its body as the build parses it, in either
/// dialect, the YAML body normalized by [`normalize_body`].
pub fn read_page(content: &str) -> (crate::frontmatter_typed::FrontMatter, String) {
    use crate::frontmatter_typed::{is_simplified_frontmatter, parse_simplified_frontmatter, project_typed};
    if is_simplified_frontmatter(content) {
        return parse_simplified_frontmatter(content);
    }
    let parsed = parse(content);
    let mapping = parsed.frontmatter.iter().map(|(k, v)| (serde_yaml::Value::String(k.clone()), v.clone())).collect();
    (project_typed(&mapping).0, normalize_body(parsed.render_body()))
}

/// A YAML page's body as the build has always read it: lines joined by `\n`
/// (no `\r`, no final newline) and blank leading lines dropped.
pub fn normalize_body(body: &str) -> String {
    let joined = body.lines().collect::<Vec<&str>>().join("\n");
    joined.trim_start_matches('\n').to_string()
}

/// Parse a markdown document, extracting frontmatter and body.
///
/// If the content starts with `---\n`, the YAML frontmatter is extracted
/// and deserialized into a `HashMap`. The body is everything after the
/// closing `---` delimiter (preserved byte-for-byte).
///
/// If no frontmatter is found, returns an empty map with the full content as body.
pub fn parse(content: &str) -> ParsedDocument {
    // Normalize CRLF → LF so `frontmatter_range` and `body` agree with each
    // other; the span is computed on the SAME normalized string, so its offsets
    // index what the caller gets back.
    let owned;
    let content = if content.contains("\r\n") {
        owned = content.replace("\r\n", "\n");
        owned.as_str()
    } else {
        content
    };

    // Left in the body, a BOM sits before the first block and a first-line
    // `# Heading` is no longer one. Char-aligned: the BOM's length.
    #[allow(clippy::string_slice)]
    let none = || ParsedDocument {
        frontmatter: HashMap::new(),
        body: content[bom_len(content)..].to_string(),
        frontmatter_range: None,
        frontmatter_error: None,
    };

    // Where the block ends is `frontmatter_span`'s call. The simplified dialect
    // is not YAML, so it is not this function's business — `frontmatter_map`
    // (untyped) and `frontmatter_typed::parse_simplified_frontmatter` (typed)
    // read it, off the same span.
    let Some(span) = frontmatter_span(content) else {
        return none();
    };
    if span.kind != FrontmatterKind::Yaml {
        return none();
    }

    // Char-aligned: `fields` and `body` are line-boundary offsets from the
    // splitter, which splits on the ASCII '\n'.
    #[allow(clippy::string_slice)]
    let yaml_text = &content[span.fields.clone()];

    let frontmatter: HashMap<String, serde_yaml::Value> = match serde_yaml::from_str(yaml_text) {
        Ok(map) => map,
        Err(e) => {
            // Invalid YAML. Record the block range + surface the error instead
            // of silently swallowing it (which used to dump the raw `---...---`
            // block into `body`, leaking it verbatim into rendered HTML with no
            // warning — the "Europe - A Prophecy.md" bug). `body` stays the
            // WHOLE document so the editor can still show/repair the block and a
            // re-serialize save preserves the file; the build renders
            // `render_body()` (block-excluded) so nothing leaks.
            return ParsedDocument {
                frontmatter: HashMap::new(),
                body: content.to_string(),
                frontmatter_range: Some((0, span.body)),
                frontmatter_error: Some(e.to_string()),
            };
        }
    };

    #[allow(clippy::string_slice)]
    let body = &content[span.body..];

    ParsedDocument {
        frontmatter,
        body: body.to_string(),
        frontmatter_range: Some((0, span.body)),
        frontmatter_error: None,
    }
}

/// Serialize frontmatter and body back into a markdown document.
///
/// Produces `---\n{yaml}\n---\n{body}`. If frontmatter is empty,
/// returns just the body.
///
/// String values that look like YAML numbers (integers, floats, scientific
/// notation like `753659e7`) are forced to `serde_yaml::Value::String` before
/// serialization so that serde_yaml quotes them. This prevents silent data
/// corruption on the next parse.
pub fn serialize(
    frontmatter: &HashMap<String, serde_yaml::Value>,
    body: &str,
) -> Result<String, String> {
    if frontmatter.is_empty() {
        return Ok(body.to_string());
    }

    // Ensure string values that look numeric are serialized as quoted strings.
    // Also strip stray control characters (defense-in-depth mirror of the
    // frontend `beforeinput` guard, see below) before either transform.
    let safe_fm: HashMap<String, serde_yaml::Value> = frontmatter
        .iter()
        .map(|(k, v)| (k.clone(), ensure_strings_quoted(&strip_control_chars(v))))
        .collect();

    let yaml =
        serde_yaml::to_string(&safe_fm).map_err(|e| format!("YAML serialize error: {}", e))?;

    // serde_yaml adds a trailing newline; no need to add another.
    Ok(format!("---\n{}---\n{}", yaml, body))
}

/// Recursively strip stray C0/C1 control characters from `serde_yaml::Value`
/// strings (write-boundary defense-in-depth).
///
/// ── Why this exists (root cause) ─────────────────────────────────────────
/// On macOS, Tauri v2's multiwebview path (moss enables the `unstable`
/// feature and creates the editor as a child webview via `window.add_child`)
/// hits an unfixed wry bug: arrow keys forward into AppKit's
/// `interpretKeyEvents:` -> `insertText:`, which types the arrow key's
/// legacy control code (Left 0x1C, Right 0x1D, Up 0x1E, Down 0x1F) into a
/// plain `<input>`/`<textarea>` instead of only moving the caret. See
/// `tauri-apps/tauri#10194` (open upstream issue).
///
/// The frontend guards this at the DOM `beforeinput` boundary (see
/// the frontend's control-char guard), but this Rust strip mirrors it
/// at the write boundary as defense-in-depth — any control char that reaches
/// this point (e.g. a value set before the guard was installed, or via a
/// path that bypasses the DOM entirely) is stripped before it is ever
/// persisted to disk.
///
/// Removes C0 controls (0x00-0x1F) EXCEPT TAB (0x09), LF (0x0A), CR (0x0D);
/// DEL (0x7F); and C1 controls (0x80-0x9F). This numeric-range approach
/// mirrors the frontend guard's `CONTROL_RANGES` table exactly.
fn strip_control_chars(value: &serde_yaml::Value) -> serde_yaml::Value {
    match value {
        serde_yaml::Value::String(s) => serde_yaml::Value::String(strip_control_chars_str(s)),
        serde_yaml::Value::Sequence(seq) => {
            serde_yaml::Value::Sequence(seq.iter().map(strip_control_chars).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut new_map = serde_yaml::Mapping::new();
            for (k, v) in map {
                new_map.insert(k.clone(), strip_control_chars(v));
            }
            serde_yaml::Value::Mapping(new_map)
        }
        // Leave other types as-is
        other => other.clone(),
    }
}

/// True if `c` is a C0/C1 control character that must never survive into
/// saved frontmatter (excludes TAB/LF/CR, which are legitimate whitespace).
fn is_stray_control_char(c: char) -> bool {
    matches!(c as u32,
        0x00..=0x08 | 0x0b..=0x0c | 0x0e..=0x1f | 0x7f..=0x9f
    )
}

/// Remove all stray C0/C1 control characters (excluding TAB/LF/CR) from `s`.
///
/// The shared control-char stripper: this is the same string-level primitive
/// `strip_control_chars` (above) applies recursively to `serde_yaml::Value`
/// trees. It is `pub` so other crates (e.g. moss-build's scrape/email write
/// paths) can apply the identical defense-in-depth strip at their own
/// hand-rolled or `serde_yaml`-based frontmatter funnels — see
/// `tauri-apps/tauri#10194`.
pub fn strip_control_chars_str(s: &str) -> String {
    s.chars().filter(|c| !is_stray_control_char(*c)).collect()
}

/// Recursively ensure that `serde_yaml::Value::Number` values that were
/// originally strings (e.g., UIDs like "753659e7") remain as strings.
///
/// This is a defensive measure: if a value is already a `String`, leave it.
/// If it's a `Number`, convert it to `String` representation so serde_yaml
/// will quote it. This handles the case where a previous parse already
/// corrupted a hex-like UID into a float.
///
/// For sequences and mappings, recurse.
fn ensure_strings_quoted(value: &serde_yaml::Value) -> serde_yaml::Value {
    match value {
        serde_yaml::Value::Sequence(seq) => {
            serde_yaml::Value::Sequence(seq.iter().map(ensure_strings_quoted).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut new_map = serde_yaml::Mapping::new();
            for (k, v) in map {
                new_map.insert(k.clone(), ensure_strings_quoted(v));
            }
            serde_yaml::Value::Mapping(new_map)
        }
        // Leave other types as-is
        other => other.clone(),
    }
}

/// Extract a frontmatter value as a string, handling the case where YAML
/// parsed a hex-like string (e.g., `753659e7`) as a number.
///
/// Returns `Some(string)` if the value is a String or a Number that can be
/// converted to string. Returns `None` for other types.
pub fn value_as_string(value: &serde_yaml::Value) -> Option<String> {
    match value {
        serde_yaml::Value::String(s) => Some(s.clone()),
        serde_yaml::Value::Number(n) => Some(format!("{}", n)),
        serde_yaml::Value::Bool(b) => Some(format!("{}", b)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

// ── Structural asset paths in frontmatter ────────────────────────────────

/// Byte spans of frontmatter values that name a project file.
///
/// The field set is derived from the schema
/// ([`crate::schema_fields::asset_field_names`]), never listed here.
///
/// # Why this does not use `parse`
///
/// [`parse`] CRLF-normalizes before computing `frontmatter_range`, so those
/// offsets index a COPY and are unsafe for rewriting a CRLF source.
/// [`frontmatter_span`] does not normalize — its offsets index the raw source
/// this is about to rewrite — so the boundary is its call here too, and both
/// dialects are covered: a simplified-frontmatter page's `cover:` used to get no
/// span at all and go un-rewritten on publish. Only the LINE TABLE is
/// local, because the fields have to be walked as YAML mapping lines.
///
/// # Why this does not use the inert mask
///
/// Frontmatter is YAML, not markdown. A 4-space-indented `cover:` under
/// `cascade:` after a blank line reads as an indented code block to
/// [`crate::inert_regions`] and would be silently dropped.
///
/// Nothing is deserialized and nothing re-serialized: only the value span is
/// ever replaced, so YAML comments, key order and quoting style survive.
pub fn frontmatter_asset_spans(source: &str) -> Vec<crate::resolve::md_extract::AssetPathSpan> {
    use crate::resolve::md_extract::{AssetPathSpan, PathContainer};

    let mut out = Vec::new();
    let Some(span) = frontmatter_span(source) else {
        return out;
    };
    let table = crate::resolve::md_extract::line_table(source);
    let line_at = |k: usize| -> &str {
        let (base, content, _) = table[k];
        #[allow(clippy::string_slice)]
        // Line boundaries from `line_table`, which splits on ASCII '\n'/'\r'.
        &source[base..base + content]
    };

    let keys: Vec<&str> = crate::schema_fields::asset_field_names().collect();
    // Indent of the key that opened a `|`/`>` block scalar, if we are inside
    // one. Every deeper-indented line below it is content, not a mapping —
    // this is what stops a `description: |` body containing `cover: x.png`
    // from being rewritten.
    let mut block_scalar_indent: Option<usize> = None;

    // Field lines only: the rows the splitter's `fields` range covers.
    for k in 0..table.len() {
        let (base, content_len, term_len) = table[k];
        if base < span.fields.start {
            continue;
        }
        if base >= span.fields.end {
            break;
        }
        let line = line_at(k);
        let indent = line.len() - line.trim_start().len();

        if let Some(bi) = block_scalar_indent {
            if line.trim().is_empty() || indent > bi {
                continue;
            }
            block_scalar_indent = None;
        }
        if line.trim().is_empty() {
            continue;
        }

        let Some(colon) = line.find(':') else { continue };
        #[allow(clippy::string_slice)]
        // `find` on ASCII ':' → char boundary; `indent` counts leading ASCII
        // whitespace.
        let key = line[indent..colon].trim();
        #[allow(clippy::string_slice)]
        let after = &line[colon + 1..];

        // `key: |` / `key: >-` / `key: |2` opens a block scalar.
        let t = after.trim();
        if t.starts_with('|') || t.starts_with('>') {
            #[allow(clippy::string_slice)]
            // '|' and '>' are ASCII.
            let tail = t[1..].trim_start_matches(['+', '-']);
            if tail.chars().all(|c| c.is_ascii_digit()) {
                block_scalar_indent = Some(indent);
                continue;
            }
        }

        if !keys.contains(&key) {
            continue;
        }

        // Value start: first non-space after the colon.
        let vrel = colon + 1 + (after.len() - after.trim_start().len());
        if vrel >= content_len {
            continue;
        }
        #[allow(clippy::string_slice)]
        let raw_tail = &line[vrel..];
        let quote = match raw_tail.as_bytes()[0] {
            b'"' => Some('"'),
            b'\'' => Some('\''),
            _ => None,
        };
        let Some(value_len) = scalar_len(raw_tail) else { continue };
        #[allow(clippy::string_slice)]
        // `scan_quoted` / `scan_plain` return char-boundary lengths.
        let raw = &raw_tail[..value_len];
        let inner = match quote {
            Some('"') => unescape_double(raw),
            Some('\'') => raw
                .trim_matches('\'')
                .replace("''", "'"),
            _ => raw.to_string(),
        };
        if inner.trim().is_empty() {
            continue;
        }
        let (path, attrs) = crate::media::split_pipe(&inner);
        let path = crate::media::strip_wikilink(path).trim().to_string();
        if path.is_empty() {
            continue;
        }

        out.push(AssetPathSpan {
            path,
            attrs: attrs.to_string(),
            quote,
            value: base + vrel..base + vrel + value_len,
            outer: base..base + content_len + term_len,
            container: PathContainer::FrontmatterField {
                key: key.to_string(),
            },
        });
    }

    out
}

/// Byte length of a quoted YAML scalar starting at `s[0]` (the open quote),
/// INCLUDING both quotes. `None` when the quote never closes on this line.
fn scan_quoted(s: &str, q: char) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        if q == '"' && bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == q as u8 {
            // YAML single quotes escape by doubling.
            if q == '\'' && bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// Byte length of a plain (unquoted) YAML scalar: to end of line, minus a
/// trailing ` #` comment, minus trailing whitespace.
fn scan_plain(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            end = i;
            break;
        }
    }
    while end > 0 && (bytes[end - 1] == b' ' || bytes[end - 1] == b'\t') {
        end -= 1;
    }
    if end == 0 {
        None
    } else {
        Some(end)
    }
}

/// Decode a double-quoted YAML scalar's inner text (`\"` and `\\`).
fn unescape_double(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// One change to a page's top-level YAML frontmatter, for [`edit_fields`].
#[derive(Debug, Clone, PartialEq)]
pub enum FieldEdit {
    /// Set `key` to a string, number, bool or a list of those. An unchanged
    /// value is left as written.
    Set { key: String, value: serde_yaml::Value },
    /// Remove `key`, its value lines and the comment lines directly above it.
    /// Absent keys are fine.
    Remove { key: String },
    /// Set `key` inside the mapping `parent`, or remove it with `None`, leaving
    /// the mapping's other lines and their comments as written. An absent
    /// `parent` is added; removing its last key removes it.
    SetChild { parent: String, key: String, value: Option<serde_yaml::Value> },
}

impl FieldEdit {
    pub fn key(&self) -> &str {
        match self {
            FieldEdit::Set { key, .. } | FieldEdit::Remove { key } => key,
            FieldEdit::SetChild { parent, .. } => parent,
        }
    }
}

/// A top-level entry of a YAML block: its key and the lines it spans.
struct Entry {
    key: String,
    /// The key as written, quotes included.
    key_span: Range<usize>,
    /// Start of the comment lines directly above the key line, or of the key line.
    comment_from: usize,
    /// From the key line's start to the end of its last value line, terminator included.
    lines: Range<usize>,
    /// The scalar after `key:` on a one-line entry, without a trailing comment.
    value: Option<Range<usize>>,
}

/// Byte length of the scalar at the start of `tail` (the text after `key: `),
/// or `None` when it is not a one-line scalar: empty, a comment, a block
/// scalar, a flow collection, an anchor, alias or tag.
fn scalar_len(tail: &str) -> Option<usize> {
    match tail.as_bytes().first()? {
        b'|' | b'>' | b'[' | b'{' | b'&' | b'*' | b'!' | b'#' => None,
        b'"' => scan_quoted(tail, '"'),
        b'\'' => scan_quoted(tail, '\''),
        _ => scan_plain(tail),
    }
}

/// The top-level entries of the YAML text at `content[fields]`. The margin is
/// the least indent of a key line, so a uniformly indented block reads like
/// one at column 0. A line indented past the margin, starting with `- `, or
/// blank between value lines belongs to the entry above it; a run of comments
/// at the margin belongs to the key right below it.
fn entries(content: &str, fields: Range<usize>) -> Vec<Entry> {
    #[allow(clippy::string_slice)]
    // `fields` is a line-boundary range from the splitter.
    let block = &content[fields.clone()];
    let indent = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let margin = block.lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(indent).min().unwrap_or(0);
    let mut out: Vec<Entry> = Vec::new();
    let mut comment_from: Option<usize> = None;
    let mut offset = fields.start;
    for raw in block.split_inclusive('\n') {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        let at = indent(line).min(margin);
        #[allow(clippy::string_slice)]
        // `at` counts ASCII spaces.
        let rest = &line[at..];
        if indent(line) > margin || rest.starts_with('\t') || rest == "-" || rest.starts_with("- ") {
            if let Some(entry) = out.last_mut() {
                entry.lines.end = offset;
                entry.value = None;
            }
            comment_from = None;
            continue;
        }
        if rest.starts_with('#') {
            comment_from.get_or_insert(start);
            continue;
        }
        let Some((key, written, colon)) = key_of(rest) else {
            comment_from = None;
            continue;
        };
        #[allow(clippy::string_slice)]
        // `colon` is an ASCII ':' found by `key_of`.
        let after = &rest[colon + 1..];
        let value_from = colon + 1 + (after.len() - after.trim_start().len());
        #[allow(clippy::string_slice)]
        let len = scalar_len(&rest[value_from..]);
        let base = start + at;
        out.push(Entry {
            key,
            key_span: base..base + written,
            comment_from: comment_from.take().unwrap_or(start),
            lines: start..offset,
            value: len.map(|len| base + value_from..base + value_from + len),
        });
    }
    out
}

/// A key line's decoded key, the byte length of the key as written and the
/// index of its `:`. A quoted key may itself hold `: `; a plain key ends at
/// the first `: ` or a trailing `:`.
fn key_of(line: &str) -> Option<(String, usize, usize)> {
    let quote = line.chars().next().filter(|c| *c == '"' || *c == '\'');
    let (key, written) = match quote {
        Some(q) => {
            let len = scan_quoted(line, q)?;
            #[allow(clippy::string_slice)]
            // `scan_quoted` ends on the ASCII closing quote.
            let raw = &line[..len];
            // YAML's own decoding, so escapes mean what the parser reads.
            (serde_yaml::from_str::<String>(raw).ok()?, len)
        }
        None => {
            let colon = line.find(": ").or_else(|| line.ends_with(':').then(|| line.len() - 1))?;
            #[allow(clippy::string_slice)]
            // ASCII ':' found by `find`.
            let written = line[..colon].trim_end();
            (written.to_string(), written.len())
        }
    };
    #[allow(clippy::string_slice)]
    // `written` ends on a char boundary: a quote or the end of trimmed text.
    let tail = &line[written..];
    let colon = written + tail.len() - tail.trim_start_matches(' ').len();
    let after = line.get(colon + 1..)?;
    (line.get(colon..colon + 1) == Some(":") && (after.is_empty() || after.starts_with([' ', '\t'])))
        .then_some((key, written, colon))
}

/// Each top-level frontmatter key and its byte range as written, in source
/// order, from the scanners that edit (YAML) and parse (simplified) those
/// keys. A flow mapping (`{a: 1}`) has no top-level key lines, so no spans.
pub fn key_spans(content: &str) -> Vec<(String, Range<usize>)> {
    match frontmatter_span(content) {
        Some(span) if span.kind == FrontmatterKind::Yaml => entries(content, span.fields)
            .into_iter().map(|e| (e.key, e.key_span)).collect(),
        Some(_) => crate::frontmatter_typed::simplified_field_pairs(content).into_iter().map(|(key, _)| {
            // `key` is a subslice of `content`.
            let from = key.as_ptr() as usize - content.as_ptr() as usize;
            (key.to_string(), from..from + key.len())
        }).collect(),
        None => Vec::new(),
    }
}

/// Whether two values are the same field value. Numbers compare by value,
/// so a `1.0` that came back from the editor as `1` is not a change.
fn same_value(a: &serde_yaml::Value, b: &serde_yaml::Value) -> bool {
    use serde_yaml::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_f64().is_some_and(|x| y.as_f64() == Some(x)),
        (Value::Sequence(x), Value::Sequence(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_value(x, y)),
        _ => a == b,
    }
}

/// `key: value` as the lines of one entry.
fn entry_text(key: &str, value: &serde_yaml::Value, newline: &str) -> Result<String, String> {
    let key = scalar_text(&serde_yaml::Value::String(key.to_string()))?;
    match value {
        serde_yaml::Value::Sequence(items) if items.is_empty() => Ok(format!("{key}: []{newline}")),
        serde_yaml::Value::Sequence(items) => {
            let mut text = format!("{key}:{newline}");
            for item in items {
                text.push_str(&format!("  - {}{newline}", scalar_text(item)?));
            }
            Ok(text)
        }
        scalar => Ok(format!("{key}: {}{newline}", scalar_text(scalar)?)),
    }
}

/// `key: value` as its lines, each indented `indent` spaces.
fn child_text(key: &str, value: &serde_yaml::Value, indent: usize, newline: &str) -> Result<String, String> {
    let pad = " ".repeat(indent);
    Ok(entry_text(key, value, newline)?.split_inclusive('\n').map(|line| format!("{pad}{line}")).collect())
}

/// A new mapping `parent` holding one key.
fn new_parent_text(parent: &str, key: &str, value: &serde_yaml::Value, newline: &str) -> Result<String, String> {
    let name = scalar_text(&serde_yaml::Value::String(parent.to_string()))?;
    Ok(format!("{name}:{newline}{}", child_text(key, value, 2, newline)?))
}

/// The splices for one [`FieldEdit::SetChild`], recording the result in
/// `expected`. `entry` is `parent` as written; a new parent goes at `end`.
#[allow(clippy::too_many_arguments)]
fn child_splices(
    content: &str,
    entry: Option<&Entry>,
    end: usize,
    parent: &str,
    key: &str,
    value: Option<&serde_yaml::Value>,
    newline: &str,
    expected: &mut HashMap<String, serde_yaml::Value>,
) -> Result<Vec<(Range<usize>, String)>, String> {
    use serde_yaml::{Mapping, Value};
    let mut map = match expected.get(parent) {
        None => Mapping::new(),
        Some(Value::Mapping(map)) => map.clone(),
        Some(_) => return Err(format!("`{parent}` does not hold keys")),
    };
    let child = Value::String(key.to_string());
    let unchanged = match value {
        Some(v) => map.get(&child).is_some_and(|old| same_value(old, v)),
        None => !map.contains_key(&child),
    };
    if unchanged {
        return Ok(Vec::new());
    }
    match value {
        Some(v) => map.insert(child, v.clone()),
        None => map.remove(&child),
    };
    let Some(entry) = entry else {
        let value = value.ok_or("nothing to remove")?;
        expected.insert(parent.to_string(), Value::Mapping(map));
        return Ok(vec![(end..end, new_parent_text(parent, key, value, newline)?)]);
    };
    if map.is_empty() {
        expected.remove(parent);
        return Ok(vec![(entry.comment_from..entry.lines.end, String::new())]);
    }
    expected.insert(parent.to_string(), Value::Mapping(map.clone()));
    #[allow(clippy::string_slice)]
    // `lines.start` is a line boundary.
    let first_line_end = entry.lines.start + content[entry.lines.start..].find('\n').map_or(0, |at| at + 1);
    if first_line_end >= entry.lines.end {
        // Written inline: there are no comments to keep, so it becomes a block.
        let mut text = format!("{}:{newline}", scalar_text(&Value::String(parent.to_string()))?);
        for (k, v) in &map {
            let k = k.as_str().ok_or("only text keys can be written")?;
            text.push_str(&child_text(k, v, 2, newline)?);
        }
        return Ok(vec![(entry.lines.clone(), text)]);
    }
    let children = entries(content, first_line_end..entry.lines.end);
    let indent = children.first().map_or(2, |c| c.key_span.start - c.lines.start);
    let found = children.iter().find(|c| c.key == key);
    Ok(vec![match (found, value) {
        (Some(c), Some(v)) => (c.lines.clone(), child_text(key, v, indent, newline)?),
        (Some(c), None) => (c.comment_from..c.lines.end, String::new()),
        (None, Some(v)) => (entry.lines.end..entry.lines.end, child_text(key, v, indent, newline)?),
        (None, None) => return Ok(Vec::new()),
    }])
}

/// `value` as YAML scalar text: plain when YAML reads it back as the same
/// value, else double-quoted. Stray control characters are dropped, as
/// [`serialize`] drops them.
fn scalar_text(value: &serde_yaml::Value) -> Result<String, String> {
    let value = &strip_control_chars(value);
    match value {
        serde_yaml::Value::Bool(b) => Ok(b.to_string()),
        serde_yaml::Value::Number(n) => Ok(n.to_string()),
        serde_yaml::Value::String(s) => {
            let reads_back = |text: &str| {
                serde_yaml::from_str::<HashMap<String, serde_yaml::Value>>(&format!("k: {text}\n"))
                    .ok()
                    .and_then(|m| m.get("k").cloned())
                    == Some(value.clone())
            };
            if !s.is_empty() && s.trim() == s && !s.contains(['\n', '\r', '#']) && reads_back(s) {
                return Ok(s.clone());
            }
            Ok(double_quoted(s))
        }
        _ => Err("only text, a number, true/false or a list of those can be written".to_string()),
    }
}

fn double_quoted(s: &str) -> String {
    let mut quoted = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// [`scalar_text`] in the quotes of `old`, the text it replaces. Text that
/// single quotes cannot hold on one line is double-quoted. An empty value
/// needs its quotes, so they are no style to keep.
fn scalar_text_like(old: &str, value: &serde_yaml::Value) -> Result<String, String> {
    match strip_control_chars(value) {
        _ if matches!(old, "''" | "\"\"") => scalar_text(value),
        serde_yaml::Value::String(s) if old.starts_with('\'') && !s.chars().any(char::is_control) => {
            Ok(format!("'{}'", s.replace('\'', "''")))
        }
        serde_yaml::Value::String(s) if old.starts_with(['\'', '"']) => Ok(double_quoted(&s)),
        _ => scalar_text(value),
    }
}

/// [`edit_fields`] with the edits that turn the page's fields into `fields`:
/// a key `fields` lacks is removed, one whose value differs is set. A new key
/// that `order` names goes back to its place there ([`field_order`] when the
/// page was read), beside its nearest neighbour still in the file.
pub fn set_fields(content: &str, fields: &HashMap<String, serde_yaml::Value>, order: &[String]) -> Result<String, String> {
    let old = parse(content).frontmatter;
    let edits: Vec<FieldEdit> = fields
        .iter()
        .map(|(key, value)| FieldEdit::Set { key: key.clone(), value: value.clone() })
        .chain(old.keys().filter(|key| !fields.contains_key(*key)).map(|key| FieldEdit::Remove { key: key.clone() }))
        .collect();
    edit_fields_in_order(content, &edits, order)
}

/// The page's top-level keys in the order the file writes them; empty when
/// there is no `---` block to edit.
pub fn field_order(content: &str) -> Vec<String> {
    frontmatter_span(content)
        .filter(|span| span.kind == FrontmatterKind::Yaml)
        .map(|span| entries(content, span.fields).into_iter().map(|e| e.key).collect())
        .unwrap_or_default()
}

/// Apply `edits` to the frontmatter of `content`, changing only the lines of
/// the keys they name. Every other byte of the file, comments and quoting
/// included, stays as written. New keys go one per line at the end of the
/// block, in key order; a page with no frontmatter gets a new block.
///
/// A one-line scalar is replaced in place, keeping any trailing comment; any
/// other entry being set is rewritten as its own lines.
///
/// Refuses, with the reason, rather than write a result it cannot vouch for:
/// moss's simplified dialect, a key written twice, a [`FieldEdit::Set`] value
/// that is a map ([`FieldEdit::SetChild`] edits inside one), and any result
/// whose fields do not read back as exactly the old ones with the edits applied.
pub fn edit_fields(content: &str, edits: &[FieldEdit]) -> Result<String, String> {
    edit_fields_in_order(content, edits, &[])
}

fn edit_fields_in_order(content: &str, edits: &[FieldEdit], order: &[String]) -> Result<String, String> {
    let mut seen = std::collections::HashSet::new();
    if let Some(dup) = edits.iter().map(FieldEdit::key).find(|k| !seen.insert(*k)) {
        return Err(format!("`{dup}` is edited twice"));
    }
    let newline = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let place = |key: &str| order.iter().position(|k| k == key);
    let new_text = |mut new: Vec<(&String, &serde_yaml::Value)>| -> Result<String, String> {
        new.sort_by_key(|(key, _)| (place(key).unwrap_or(usize::MAX), *key));
        new.into_iter().map(|(key, value)| entry_text(key, value, newline)).collect()
    };

    let Some(span) = frontmatter_span(content) else {
        let mut lines = new_text(edits.iter().filter_map(|e| match e {
            FieldEdit::Set { key, value } => Some((key, value)),
            FieldEdit::Remove { .. } | FieldEdit::SetChild { .. } => None,
        }).collect())?;
        for edit in edits {
            if let FieldEdit::SetChild { parent, key, value: Some(value) } = edit {
                lines.push_str(&new_parent_text(parent, key, value, newline)?);
            }
        }
        if lines.is_empty() {
            return Ok(content.to_string());
        }
        let bom = bom_len(content);
        #[allow(clippy::string_slice)]
        // `bom` is 0 or the length of the leading BOM char.
        return Ok(format!("{}---{newline}{lines}---{newline}{}", &content[..bom], &content[bom..]));
    };
    if span.kind != FrontmatterKind::Yaml {
        return Err("this page's frontmatter has no `---` line above it; only a `---` block is edited".to_string());
    }
    let before = parse(content);
    if let Some(error) = before.frontmatter_error {
        return Err(format!("the frontmatter is not valid YAML: {error}"));
    }

    let found = entries(content, span.fields.clone());
    let mut seen = std::collections::HashSet::new();
    if let Some(dup) = found.iter().find(|e| !seen.insert(e.key.as_str())) {
        return Err(format!("`{}` is written twice in the frontmatter", dup.key));
    }

    // Replacements on the original, applied back to front.
    let mut splices: Vec<(Range<usize>, String)> = Vec::new();
    let mut inserted: std::collections::BTreeMap<usize, Vec<_>> = Default::default();
    let insert_at = |key: &str| {
        let stays = |k: &String| found.iter().find(|e| e.key == *k)
            .filter(|_| !edits.iter().any(|edit| matches!(edit, FieldEdit::Remove { key } if key == k)));
        let (earlier, later) = order.split_at(place(key).unwrap_or(order.len()));
        place(key)
            .and_then(|_| earlier.iter().rev().find_map(stays).map(|e| e.lines.end)
                .or_else(|| later.iter().find_map(stays).map(|e| e.comment_from)))
            .unwrap_or(span.fields.end)
    };
    let mut expected = before.frontmatter.clone();
    for edit in edits {
        let entry = found.iter().find(|e| e.key == edit.key());
        match (edit, entry) {
            (FieldEdit::SetChild { parent, key, value }, entry) => {
                splices.extend(child_splices(content, entry, span.fields.end, parent, key, value.as_ref(), newline, &mut expected)?);
            }
            (FieldEdit::Remove { .. }, None) => {}
            (FieldEdit::Remove { key }, Some(entry)) => {
                splices.push((entry.comment_from..entry.lines.end, String::new()));
                expected.remove(key);
            }
            (FieldEdit::Set { key, value }, _) if before.frontmatter.get(key).is_some_and(|old| same_value(old, value)) => {}
            (FieldEdit::Set { key, value }, None) => {
                inserted.entry(insert_at(key)).or_default().push((key, value));
                expected.insert(key.clone(), value.clone());
            }
            (FieldEdit::Set { key, value }, Some(entry)) => {
                match (&entry.value, value) {
                    (Some(range), v) if !v.is_sequence() => splices.push((range.clone(), scalar_text_like(content.get(range.clone()).unwrap_or_default(), v)?)),
                    _ => splices.push((entry.lines.clone(), entry_text(key, value, newline)?)),
                }
                expected.insert(key.clone(), value.clone());
            }
        }
    }
    for (at, new) in inserted {
        splices.push((at..at, new_text(new)?));
    }
    // Where one starts, an insertion goes in after the entry there is replaced.
    splices.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    let mut out = content.to_string();
    for (range, text) in splices {
        out.replace_range(range, &text);
    }

    let after = parse(&out);
    let body_kept = frontmatter_span(&out).is_some_and(|s| out.get(s.body..) == content.get(span.body..));
    if after.frontmatter_error.is_some() || after.frontmatter != expected || !body_kept {
        return Err("the edit would change more than the fields it names; nothing was changed".to_string());
    }
    Ok(out)
}

#[cfg(test)]
#[path = "frontmatter_tests.rs"]
mod tests;
