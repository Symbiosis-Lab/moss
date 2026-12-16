//! A page's front matter cut down to the fields a reader may see, each copied
//! as written without its comments: the header of a published source file.
//!
//! Fields are kept by a list, never cleaned by removals. Inside a kept field,
//! one walk owns every comment, at every depth; text inside a block scalar or
//! a quoted scalar is never a comment and is copied whole.

use super::{entries, frontmatter_span, FrontmatterKind};

/// `content` with its front matter reduced to the top-level fields `keep`
/// names, or `None` when the front matter can't be read or the walk would
/// change a kept value. The check compares values, so it can't see a comment
/// the walk missed; the tests guard that.
pub fn kept_fields(content: &str, keep: impl Fn(&str) -> bool) -> Option<String> {
    let Some(span) = frontmatter_span(content) else { return Some(content.to_string()) };
    let mut fields = String::new();
    let mut kept = Vec::new();
    for entry in entries(content, span.fields.clone()).into_iter().filter(|entry| keep(&entry.key)) {
        #[allow(clippy::string_slice)]
        // `entries` cuts at line starts.
        fields.push_str(&without_comments(&content[entry.lines]));
        kept.push(entry.key);
    }
    if span.kind == FrontmatterKind::Yaml {
        #[allow(clippy::string_slice)]
        // The splitter's ranges are line boundaries.
        let before = serde_yaml::from_str::<serde_yaml::Mapping>(&content[span.fields.clone()]).ok()?;
        let after = if fields.trim().is_empty() { serde_yaml::Mapping::new() } else { serde_yaml::from_str::<serde_yaml::Mapping>(&fields).ok()? };
        let same = |key: &String| after.get(key.as_str()).is_some_and(|value| before.get(key.as_str()) == Some(value));
        if after.len() != kept.len() || !kept.iter().all(same) {
            return None;
        }
    }
    #[allow(clippy::string_slice)]
    // The splitter's ranges are line boundaries.
    let (head, tail) = (&content[..span.fields.start], &content[span.fields.end..]);
    Some(format!("{head}{fields}{tail}"))
}

enum State {
    Plain,
    /// Inside a block scalar opened on a line at this indent.
    Block(usize),
    /// Inside a quoted scalar still open at the end of a line.
    Quoted(u8),
}

/// One entry's lines with their comment lines and trailing comments taken out.
fn without_comments(text: &str) -> String {
    let indent = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let mut out = String::new();
    let mut state = State::Plain;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let eol = raw.get(line.len()..).unwrap_or_default();
        match state {
            State::Block(at) if line.trim().is_empty() || indent(line) > at => {
                out.push_str(raw);
                continue;
            }
            State::Quoted(quote) => {
                let Some(close) = closes(line.as_bytes(), 0, quote) else {
                    out.push_str(raw);
                    continue;
                };
                state = State::Plain;
                let (end, open) = scan(line, close + 1, false);
                #[allow(clippy::string_slice)]
                // `scan` stops on ASCII bytes.
                out.push_str(line[..end].trim_end());
                out.push_str(eol);
                if let Some(quote) = open {
                    state = State::Quoted(quote);
                }
                continue;
            }
            _ => state = State::Plain,
        }
        if line.trim_start().starts_with('#') {
            continue;
        }
        let (end, open) = scan(line, 0, true);
        #[allow(clippy::string_slice)]
        // `scan` stops on ASCII bytes.
        let kept = line[..end].trim_end();
        if let Some(quote) = open {
            state = State::Quoted(quote);
        } else if let Some(at) = opens_block(kept) {
            state = State::Block(at);
        }
        out.push_str(kept);
        out.push_str(eol);
    }
    out
}

/// Where `line`'s trailing comment starts (or its end), and the quote of a
/// scalar left open at the end, reading from `from` where a scalar `starts` or not. A quote opens a scalar only where a scalar
/// starts, so the `'` in `don't` is text.
fn scan(line: &str, from: usize, mut starts: bool) -> (usize, Option<u8>) {
    let bytes = line.as_bytes();
    let (mut flow, mut i) = (0usize, from);
    while i < bytes.len() {
        let b = bytes[i];
        let spaced = |at: usize| at + 1 >= bytes.len() || bytes[at + 1] == b' ' || bytes[at + 1] == b'\t';
        match b {
            b' ' | b'\t' => {}
            b'#' if i == 0 || bytes[i - 1] == b' ' || bytes[i - 1] == b'\t' => return (i, None),
            b'"' | b'\'' if starts => match closes(bytes, i + 1, b) {
                Some(close) => {
                    i = close;
                    starts = false;
                }
                None => return (bytes.len(), Some(b)),
            },
            b'-' | b'?' if starts && spaced(i) => {}
            b':' if spaced(i) || flow > 0 => starts = true,
            b'[' | b'{' if starts => flow += 1,
            b']' | b'}' if flow > 0 => {
                flow -= 1;
                starts = false;
            }
            b',' if flow > 0 => starts = true,
            _ => starts = false,
        }
        i += 1;
    }
    (bytes.len(), None)
}

/// The index of the quote that closes a scalar quoted with `quote`, searching
/// from `from`: `\` escapes in double quotes, `''` in single ones.
fn closes(bytes: &[u8], from: usize, quote: u8) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quote == b'"' => i += 1,
            b if b == quote && quote == b'\'' && bytes.get(i + 1) == Some(&b'\'') => i += 1,
            b if b == quote => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The column a block scalar's text must be deeper than, when a line (its
/// comment taken off) opens one: its whole value after `key:` or `- ` is `|`
/// or `>` with indicators. After `- key:` that is the key's column.
fn opens_block(line: &str) -> Option<usize> {
    let token = line.split_whitespace().last()?;
    let indicator = token.strip_prefix(['|', '>']).is_some_and(|rest| rest.len() <= 2 && rest.bytes().all(|b| b == b'-' || b == b'+' || (b'1'..=b'9').contains(&b)));
    #[allow(clippy::string_slice)]
    // `token` is a suffix of `line`.
    let before = line[..line.len() - token.len()].trim_end();
    let dashes = before.trim_start_matches([' ', '-']);
    let after_dashes = before.len() - dashes.len();
    match () {
        _ if !indicator => None,
        _ if before.ends_with(':') && dashes.is_empty() => None,
        _ if before.ends_with(':') => Some(after_dashes),
        _ if !before.trim().is_empty() && dashes.is_empty() => before.rfind('-'),
        _ => None,
    }
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
