//! Attribute-block parser for the unified shortcode grammar.
//!
//! Parses the `{ ... }` portion of an opening fence into structured
//! classes, an optional id, and key/value pairs. Pure, no I/O.
//!
//! Grammar:
//!
//! ```text
//! Attrs    := "{" AttrItem (whitespace AttrItem)* "}"
//! AttrItem := "." classname
//!           | "#" id
//!           | key "=" value
//! key      := [A-Za-z][A-Za-z0-9_-]*
//! value    := bareword | quoted
//! bareword := (Unicode-alphanumeric | [:_/.\-])+
//! quoted   := "\"" any-char-except-unescaped-quote* "\""
//! ```
//!
//! Whitespace inside `{}` (spaces, tabs, newlines) all separate items
//! identically — multi-line attribute blocks are first-class.
//!
//! The parser is forgiving on malformed bareword values (returns the
//! malformed token verbatim rather than erroring); it errors only on
//! structural problems (unterminated quote, bad key, no closing brace).
//! Renderers are responsible for validating typed values like `cols=int`.

/// Parsed attribute block.
///
/// `kvs` is a `Vec<(String, String)>` (not a `HashMap`) so iteration is
/// stable and matches source order — important for deterministic HTML
/// attribute output, snapshot tests, and diagnostics that point at the
/// offending entry. Last-write-wins on duplicate keys is enforced in the
/// parser, so callers can use [`AttrBlock::get`] without seeing stale
/// values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttrBlock {
    /// `.classname` shortcuts, in source order. Duplicates preserved so
    /// the renderer can detect explicit doubles if it wants.
    pub classes: Vec<String>,
    /// Last `#id` shortcut wins (multiple ids is malformed but not fatal).
    pub id: Option<String>,
    /// `key=value` pairs in source order. Last write wins when a key
    /// repeats — the parser drops earlier entries on collision.
    pub kvs: Vec<(String, String)>,
    /// Width flag (spec § P9): `body | wide | page | screen`. Recognized
    /// as a bare token in the attribute block; `{full}` is normalized to
    /// `"screen"`. Last write wins on repeats. `None` means the author did
    /// not specify a width — emitters should omit `data-width` in that
    /// case so the HTML stays sparse and themes can target the absence.
    pub width: Option<&'static str>,
    /// `scroll` bare flag. Recognized here — alongside the width tokens —
    /// so the attribute parser doesn't reject a block on an unrelated
    /// `AttrError::InvalidKey` just because a shortcode's fence carries this
    /// keyword. Only `:::grid` reads it (a horizontally scrolling row);
    /// every other shortcode that shares this parser leaves it unread, so
    /// writing `scroll` on one is inert rather than an error.
    pub scroll: bool,
    /// `collage` bare flag, read only by `:::grid` (a lead picture beside a
    /// packed set of smaller tiles); inert on every other shortcode, like
    /// `scroll`.
    pub collage: bool,
    /// `summary` bare flag, read only by `:::grid`: its page cells draw as a
    /// listing's summary rows, as the `.summary` class does. Inert elsewhere.
    pub summary: bool,
    /// `accordion` bare flag, read only by a plain fenced div: the folded
    /// callouts directly inside it open one at a time. Inert elsewhere.
    pub accordion: bool,
}

impl AttrBlock {
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
            && self.id.is_none()
            && self.kvs.is_empty()
            && self.width.is_none()
            && !self.scroll
            && !self.collage
            && !self.summary
            && !self.accordion
    }

    /// Convenience for renderers: get the value for a key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.kvs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Space-joined class list, ready for `class="..."`.
    pub fn class_string(&self) -> String {
        self.classes.join(" ")
    }

    /// A `:::grid`'s classes: the `summary` flag reads as the `.summary` class.
    pub fn grid_class_string(&self) -> String {
        let flag = self.summary && !self.classes.iter().any(|c| c == "summary");
        if !flag {
            return self.class_string();
        }
        self.classes.iter().map(String::as_str).chain(["summary"]).collect::<Vec<_>>().join(" ")
    }

    /// Set a key/value pair, replacing any existing entry for `key`
    /// in place to preserve source order of unrelated entries.
    fn set_kv(&mut self, key: String, value: String) {
        if let Some(slot) = self.kvs.iter_mut().find(|(k, _)| k == &key) {
            slot.1 = value;
        } else {
            self.kvs.push((key, value));
        }
    }
}

/// Errors parsing an attribute block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttrError {
    /// Input did not start with `{`.
    MissingOpenBrace,
    /// Block opened with `{` but no matching `}` was found.
    UnclosedBrace,
    /// A `"` opened but had no closing `"` before the block ended.
    UnterminatedQuote,
    /// A `key=` was followed by no value (end of input or whitespace).
    EmptyValue { key: String },
    /// A token started with `=` (no key before it) or had a malformed key.
    InvalidKey { token: String },
}

/// Byte spans of one `key=value` item inside an attribute block.
///
/// Produced as a by-product of [`parse_attrs_spanned`] so a caller that
/// wants to REWRITE one attribute value (rename tracking for
/// `:::hero {image=…}`) can do a surgical byte replacement instead of
/// re-serializing the block and losing the author's spacing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KvSpan {
    /// The item's key.
    pub key: String,
    /// RAW value span, quotes INCLUDED, relative to `input`.
    pub value: std::ops::Range<usize>,
    /// The whole `key=value` item, relative to `input`.
    pub item: std::ops::Range<usize>,
    /// Only ever `None` or `Some('"')` — this grammar has no single-quote
    /// form (`'` is not in [`is_bareword`], so `image='a b.jpg'` is an
    /// `EmptyValue` error, not a quoted value).
    pub quote: Option<char>,
}

/// Parse an attribute block.
///
/// `input` must include the surrounding braces: `{.foo key=bar}`.
/// Whitespace between items (including newlines) is permitted.
///
/// Errors only on structural problems. Unrecognized characters at the start
/// of an item — anything not `.`, `#`, or a valid key character — produce
/// `InvalidKey { token }` so the caller can surface a useful diagnostic.
pub fn parse_attrs(input: &str) -> Result<AttrBlock, AttrError> {
    parse_attrs_spanned(input).map(|(block, _)| block)
}

/// A build warning for a fence's `{…}` block that does not parse, or `None`.
///
/// Every shortcode reader falls back to "no attributes" when [`parse_attrs`]
/// fails, so the whole block vanishes without a trace — `{image=a.jpg|cover}`
/// builds a hero with no image, because an unquoted value stops at `|` or a
/// space. Call this once per opener, before the per-name readers, so none of
/// them has to report the failure itself. `opener` is the fence line, used
/// only to show the author which block it was.
pub fn attr_block_warning(opener: &str, args: &str) -> Option<String> {
    #[allow(clippy::string_slice)] // `find` returns the byte index of an ASCII `{`
    let block = &args[args.find('{')?..];
    let err = parse_attrs(block).err()?;
    let shown: String = opener.chars().take(80).collect();
    let why = match err {
        AttrError::EmptyValue { key } => format!("`{key}=` has no usable value"),
        AttrError::InvalidKey { token } => format!("unexpected `{token}`"),
        AttrError::UnterminatedQuote => "a quote is never closed".to_string(),
        AttrError::UnclosedBrace => "the `{` is never closed".to_string(),
        AttrError::MissingOpenBrace => "no opening `{`".to_string(),
    };
    Some(format!(
        "shortcode attributes in `{shown}` could not be read ({why}), so the whole `{{…}}` block is ignored. \
         A value containing a space, `|` or any character other than letters, digits and `: / . - _` must be quoted: `image=\"cover.jpg|cover top\"`."
    ))
}

/// [`parse_attrs`] plus one [`KvSpan`] per `key=value` item.
///
/// Same loop, same grammar, same errors — the spans are pushed by the
/// existing `char_indices()` walk rather than by a second tokenizer, so
/// both of this parser's quirks are preserved by construction: an empty
/// `.`/`#` bareword is silently skipped, and the FIRST malformed item
/// aborts the whole block (discarding everything accumulated so far).
///
/// # Parsing past the closing brace
///
/// `parse_attrs_spanned` returns `Ok` at the first `}` **at item position**,
/// and a `}` inside a quoted value is consumed by `read_quoted`. That is what
/// lets [`crate::ast::shortcode_extract::shortcode_asset_spans`] hand it
/// `&source[brace_start..]` — the rest of the document — and get spans that
/// terminate exactly where the gathered-args form would, without duplicating
/// [`gather_multi_line_attrs`]. **If this grammar ever gains a nested `{`,
/// that equivalence breaks silently.**
pub fn parse_attrs_spanned(input: &str) -> Result<(AttrBlock, Vec<KvSpan>), AttrError> {
    let mut kv_spans: Vec<KvSpan> = Vec::new();
    let mut chars = input.char_indices().peekable();

    // Expect leading `{`.
    skip_ws(&mut chars);
    match chars.next() {
        Some((_, '{')) => {}
        _ => return Err(AttrError::MissingOpenBrace),
    }

    let mut block = AttrBlock::default();

    loop {
        skip_ws(&mut chars);
        match chars.peek().copied() {
            None => return Err(AttrError::UnclosedBrace),
            Some((_, '}')) => {
                chars.next();
                return Ok((block, kv_spans));
            }
            Some((_, '.')) => {
                chars.next();
                let class = read_bareword(&mut chars);
                if !class.is_empty() {
                    block.classes.push(class);
                }
            }
            Some((_, '#')) => {
                chars.next();
                let id = read_bareword(&mut chars);
                if !id.is_empty() {
                    block.id = Some(id);
                }
            }
            Some((item_start, c)) if is_key_start(c) => {
                let key = read_key(&mut chars);
                skip_ws_inline(&mut chars);
                match chars.peek().copied() {
                    Some((_, '=')) => {
                        chars.next();
                        skip_ws_inline(&mut chars);
                        let value_start = chars.peek().map_or(input.len(), |&(i, _)| i);
                        let quote = match chars.peek() {
                            Some(&(_, '"')) => Some('"'),
                            _ => None,
                        };
                        let value = read_value(&mut chars, &key)?;
                        // `read_value` stops on the first char it did not
                        // consume, so the peeked index IS the exclusive end.
                        let value_end = chars.peek().map_or(input.len(), |&(i, _)| i);
                        kv_spans.push(KvSpan {
                            key: key.clone(),
                            value: value_start..value_end,
                            item: item_start..value_end,
                            quote,
                        });
                        block.set_kv(key, value);
                    }
                    _ => {
                        // Bare keyword (no `=value`). Spec § P9 reserves four
                        // width tokens (`body | wide | page | screen`) plus
                        // the alias `full` (→ `screen`) as bare flags for
                        // hero / gallery / grid / embed / image-wrapper
                        // sizing. `scroll` is a second bare flag, grid-only
                        // in practice but recognized generically here for the
                        // same reason the width tokens are. Any other bare
                        // keyword is still an error.
                        if let Some(width) = match_width_token(&key) {
                            block.width = Some(width);
                        } else if key == "scroll" {
                            block.scroll = true;
                        } else if key == "collage" {
                            block.collage = true;
                        } else if key == "summary" {
                            block.summary = true;
                        } else if key == "accordion" {
                            block.accordion = true;
                        } else {
                            return Err(AttrError::InvalidKey { token: key });
                        }
                    }
                }
            }
            Some((_, c)) => {
                // Anything else at item-start is invalid. Capture the run
                // up to the next whitespace/`}` for the diagnostic.
                let mut token = String::new();
                token.push(c);
                chars.next();
                while let Some(&(_, ch)) = chars.peek() {
                    if ch.is_whitespace() || ch == '}' {
                        break;
                    }
                    token.push(ch);
                    chars.next();
                }
                return Err(AttrError::InvalidKey { token });
            }
        }
    }
}

fn is_key_start(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// The bare width words an attribute block accepts, each with the width it
/// sets. `full` is the author-facing alias for `screen`; `body` is the
/// default width.
pub const WIDTH_TOKENS: &[(&str, &str)] = &[
    ("body", "body"),
    ("wide", "wide"),
    ("page", "page"),
    ("screen", "screen"),
    ("full", "screen"),
];

/// Recognize the spec § P9 width tokens (`body | wide | page | screen | full`).
///
/// `full` is the author-facing alias for `screen` (the spec keeps both shapes
/// because `{full}` reads naturally in authoring contexts while the emitted
/// attribute value is the value-space term `screen`). All five tokens are
/// ASCII lowercase per the grammar; the parser feeds keys verbatim, so any
/// case-folding decision lives here.
fn match_width_token(s: &str) -> Option<&'static str> {
    WIDTH_TOKENS.iter().find(|(word, _)| *word == s).map(|(_, value)| *value)
}

fn is_key_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Whether `c` can appear in an unquoted attribute value.
///
/// Unicode-alphanumeric (not just ASCII) so a non-ASCII filename — `頭像.png`,
/// `café.jpg` — can be written unquoted in `:::hero {image=…}` the same way
/// it can appear bare anywhere else a path is written (gallery body,
/// frontmatter, wikilinks). Before this widened, `read_value` treated the
/// first non-ASCII byte as "not bareword", `parse_attrs` returned
/// `EmptyValue`, and every caller's `.unwrap_or_default()` silently dropped
/// the ENTIRE attribute block — not just the offending value, so `image=`
/// disappeared along with `width`/`classes`/`mobile` and the hero rendered
/// with no image at all. `required_quote` in moss-build's `editor/ref_rewrite.rs`
/// must accept exactly this same set — it calls this function rather than
/// keeping its own copy, so the two can't drift apart again.
pub fn is_bareword(c: char) -> bool {
    matches!(c, ':' | '/' | '.' | '-' | '_') || c.is_alphanumeric()
}

fn skip_ws<I>(iter: &mut std::iter::Peekable<I>)
where
    I: Iterator<Item = (usize, char)>,
{
    while let Some(&(_, c)) = iter.peek() {
        if c.is_whitespace() {
            iter.next();
        } else {
            break;
        }
    }
}

/// Like `skip_ws` but stops at the first newline — used after a `key`
/// before checking for `=`. Newline-after-key without `=` is a malformed
/// item, but the user might have written `key\n=value` which we should
/// accept (whitespace is whitespace inside `{}`). Today we treat all
/// whitespace identically — so this is currently equivalent to skip_ws.
/// Kept as a separate helper in case future grammars distinguish.
fn skip_ws_inline<I>(iter: &mut std::iter::Peekable<I>)
where
    I: Iterator<Item = (usize, char)>,
{
    skip_ws(iter);
}

fn read_bareword<I>(iter: &mut std::iter::Peekable<I>) -> String
where
    I: Iterator<Item = (usize, char)>,
{
    let mut s = String::new();
    while let Some(&(_, c)) = iter.peek() {
        if is_bareword(c) {
            s.push(c);
            iter.next();
        } else {
            break;
        }
    }
    s
}

fn read_key<I>(iter: &mut std::iter::Peekable<I>) -> String
where
    I: Iterator<Item = (usize, char)>,
{
    let mut s = String::new();
    if let Some(&(_, c)) = iter.peek() {
        if is_key_start(c) {
            s.push(c);
            iter.next();
        } else {
            return s;
        }
    }
    while let Some(&(_, c)) = iter.peek() {
        if is_key_continue(c) {
            s.push(c);
            iter.next();
        } else {
            break;
        }
    }
    s
}

fn read_value<I>(iter: &mut std::iter::Peekable<I>, key: &str) -> Result<String, AttrError>
where
    I: Iterator<Item = (usize, char)>,
{
    match iter.peek().copied() {
        Some((_, '"')) => {
            iter.next();
            read_quoted(iter)
        }
        Some((_, c)) if is_bareword(c) => Ok(read_bareword(iter)),
        _ => Err(AttrError::EmptyValue { key: key.to_string() }),
    }
}

/// Read until the closing `"`, supporting `\"` and `\\` escapes.
fn read_quoted<I>(iter: &mut std::iter::Peekable<I>) -> Result<String, AttrError>
where
    I: Iterator<Item = (usize, char)>,
{
    let mut s = String::new();
    loop {
        match iter.next() {
            None => return Err(AttrError::UnterminatedQuote),
            Some((_, '"')) => return Ok(s),
            Some((_, '\\')) => match iter.next() {
                None => return Err(AttrError::UnterminatedQuote),
                Some((_, ch)) => s.push(ch),
            },
            Some((_, ch)) => s.push(ch),
        }
    }
}

// ── Multi-line opener support ────────────────────────────────────────
//
// The shortcode extractor needs to know when an opener line's `{`
// doesn't close on the same line, so it can absorb subsequent lines
// into the attribute block before parsing. These helpers live here
// (next to `parse_attrs`) because they're grammar primitives, not
// extraction helpers — any future consumer that sees a partial attr
// block (e.g. an editor decoration that wants to highlight the live
// state of a fenced div as the user types) needs them too.

/// Quote-aware brace-depth tracker. Returns the depth after consuming
/// `s`, starting from `start_depth`.
///
/// Tracks `"`-quoted strings so that `{` and `}` inside a value like
/// `key="{name}"` don't shift the depth. Backslash escapes inside a
/// string consume the next character verbatim.
pub fn brace_depth(s: &str, start_depth: i32) -> i32 {
    let mut depth = start_depth;
    let mut in_quote = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if in_quote {
            match c {
                '"' => in_quote = false,
                '\\' => {
                    chars.next();
                }
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_quote = true,
            '{' => depth += 1,
            '}' => depth = (depth - 1).max(0),
            _ => {}
        }
    }
    depth
}

/// If `single_line_args` opens a `{` that doesn't close on the same line,
/// scan `following_lines` and join them onto args until the brace closes.
///
/// Returns `(extended_args_owned, lines_consumed)` where:
/// - `extended_args_owned = Some(s)` when multi-line scanning happened.
///   `None` means the single-line args already balance and the caller
///   should keep using the original `&str`.
/// - `lines_consumed` is how many lines after the opener were absorbed
///   into the attribute block. The body starts at
///   `following_lines[lines_consumed..]`.
///
/// Brace balancing tracks ASCII `{` and `}` outside quoted strings. A
/// `\"`-escape inside a quoted string is recognized so authored content
/// like `key="say \"hi\""` doesn't desynchronize the scanner.
///
/// If the brace never closes (ill-formed input), returns the gathered
/// content verbatim so the caller can pass it on; the attribute parser
/// will emit a structural error and the block falls through to the
/// pass-through path.
pub fn gather_multi_line_attrs(
    single_line_args: &str,
    following_lines: &[&str],
) -> (Option<String>, usize) {
    let depth_after_first = brace_depth(single_line_args, 0);
    if depth_after_first == 0 {
        return (None, 0);
    }

    let mut combined = single_line_args.to_string();
    let mut depth = depth_after_first;
    let mut consumed = 0;
    for &line in following_lines {
        // Insert a newline so the attribute parser sees the line break
        // as whitespace (its grammar treats all whitespace identically).
        combined.push('\n');
        combined.push_str(line);
        consumed += 1;
        depth = brace_depth(line, depth);
        if depth == 0 {
            return (Some(combined), consumed);
        }
    }

    // Brace never closed within the document.
    (Some(combined), consumed)
}

// The attribute names a fenced div's `key=value` pair may keep as written.
//
// Copied from pandoc's HTML5 writer: `html5Attributes` and `rdfaAttributes` in
// `src/Text/Pandoc/XML.hs`, which `toAttrs` in `Text/Pandoc/Writers/HTML.hs`
// consults (pandoc's `main` branch, October 2026). `label` is left out, as
// pandoc leaves it out. Sorted, so a lookup is a binary search.
const STANDARD: &[&str] = &[
    "abbr", "about", "accept", "accept-charset", "accesskey", "action", "allow", "allowfullscreen",
    "allowpaymentrequest", "allowusermedia", "alt", "as", "async", "autocapitalize",
    "autocomplete", "autofocus", "autoplay", "charset", "checked", "cite", "class", "color",
    "cols", "colspan", "content", "contenteditable", "controls", "coords", "crossorigin", "data",
    "datatype", "datetime", "decoding", "default", "defer", "dir", "dirname", "disabled",
    "download", "draggable", "enctype", "enterkeyhint", "fetchpriority", "for", "form",
    "formaction", "formenctype", "formmethod", "formnovalidate", "formtarget", "headers", "height",
    "hidden", "high", "href", "hreflang", "http-equiv", "id", "imagesizes", "imagesrcset",
    "inputmode", "integrity", "is", "ismap", "itemid", "itemprop", "itemref", "itemscope",
    "itemtype", "kind", "lang", "list", "loading", "loop", "low", "manifest", "max", "maxlength",
    "media", "method", "min", "minlength", "multiple", "muted", "name", "nomodule", "nonce",
    "novalidate", "onabort", "onafterprint", "onauxclick", "onbeforeprint", "onbeforeunload",
    "onblur", "oncancel", "oncanplay", "oncanplaythrough", "onchange", "onclick", "onclose",
    "oncontextmenu", "oncopy", "oncuechange", "oncut", "ondblclick", "ondrag", "ondragend",
    "ondragenter", "ondragexit", "ondragleave", "ondragover", "ondragstart", "ondrop",
    "ondurationchange", "onemptied", "onended", "onerror", "onfocus", "onhashchange", "oninput",
    "oninvalid", "onkeydown", "onkeypress", "onkeyup", "onlanguagechange", "onload",
    "onloadeddata", "onloadedmetadata", "onloadend", "onloadstart", "onmessage", "onmessageerror",
    "onmousedown", "onmouseenter", "onmouseleave", "onmousemove", "onmouseout", "onmouseover",
    "onmouseup", "onoffline", "ononline", "onpagehide", "onpageshow", "onpaste", "onpause",
    "onplay", "onplaying", "onpopstate", "onprogress", "onratechange", "onrejectionhandled",
    "onreset", "onresize", "onscroll", "onsecuritypolicyviolation", "onseeked", "onseeking",
    "onselect", "onstalled", "onstorage", "onsubmit", "onsuspend", "ontimeupdate", "ontoggle",
    "onunhandledrejection", "onunload", "onvolumechange", "onwaiting", "onwheel", "open",
    "optimum", "pattern", "ping", "placeholder", "playsinline", "poster", "prefix", "preload",
    "property", "readonly", "referrerpolicy", "rel", "required", "resource", "rev", "reversed",
    "role", "rows", "rowspan", "sandbox", "scope", "selected", "shape", "size", "sizes", "slot",
    "span", "spellcheck", "src", "srcdoc", "srclang", "srcset", "start", "step", "style",
    "tabindex", "target", "title", "translate", "type", "typemustmatch", "typeof",
    "updateviacache", "usemap", "value", "vocab", "width", "workertype", "wrap",
];

/// The HTML attribute name a fenced div's `key=value` pair is written as, by
/// pandoc's HTML5 writer rule: a key in pandoc's own list, a `data-` or
/// `aria-` key, or a key with a `:` in it is kept as written; any other key
/// becomes `data-<key>`. `id` and `class` are not passed through, since the
/// fence owns those two attributes.
pub fn html_attribute_name(key: &str) -> String {
    let kept = key != "id"
        && key != "class"
        && (STANDARD.binary_search(&key).is_ok()
            || key.contains(':')
            || key.starts_with("data-")
            || key.starts_with("aria-"));
    if kept {
        key.to_string()
    } else {
        format!("data-{key}")
    }
}

#[cfg(test)]
#[path = "attrs_tests.rs"]
mod tests;
