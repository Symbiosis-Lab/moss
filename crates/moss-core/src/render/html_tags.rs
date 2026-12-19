//! The tags of rendered HTML, read and rewritten in one pass.
//!
//! Text, comments and the contents of `<script>` and `<style>` are never
//! read as tags, so an attribute-shaped run of text is left alone. Attribute
//! values are given as written, entities and all.
//!
//! Every byte index here is 0, a length, or just past an ASCII byte that a
//! `find` or a byte loop stopped on, so each slice falls on a char boundary.

use std::borrow::Cow;
use std::ops::Range;

/// One tag, start or end, as written.
pub struct Tag<'h> {
    pub name: &'h str,
    pub closing: bool,
    /// From after the name up to the `>`.
    rest: &'h str,
}

/// One attribute of a start tag.
pub struct Attr<'h> {
    pub name: &'h str,
    /// Between its quotes, or unquoted; empty for a bare attribute.
    pub value: &'h str,
    /// As written, with the whitespace before it.
    raw: &'h str,
    /// The whitespace before it.
    lead: &'h str,
    quote: Option<char>,
}

/// What a rewrite does with one attribute.
pub enum Edit {
    Keep,
    Drop,
    Value(String),
}

impl<'h> Tag<'h> {
    /// Its attributes, in order.
    pub fn attrs(&self) -> impl Iterator<Item = Attr<'h>> {
        self.spans().map(|(attr, _)| attr)
    }

    /// Each attribute with where it ends in `rest`.
    fn spans(&self) -> impl Iterator<Item = (Attr<'h>, usize)> {
        let (rest, mut at) = (self.rest, 0);
        std::iter::from_fn(move || {
            let (attr, end) = next_attr(rest, at)?;
            at = end;
            Some((attr, end))
        })
    }

    pub fn attr(&self, name: &str) -> Option<&'h str> {
        self.attrs().find(|a| a.name == name).map(|a| a.value)
    }

    /// The tag under `name`, each attribute through `edit`, and `extra`
    /// written after the last.
    // char-aligned: see the module doc.
    #[allow(clippy::string_slice)]
    pub fn rewritten(&self, name: &str, mut edit: impl FnMut(&Attr<'h>) -> Edit, extra: &str) -> String {
        let mut out = String::with_capacity(self.rest.len() + name.len() + extra.len() + 2);
        out.push('<');
        if self.closing {
            out.push('/');
        }
        out.push_str(name);
        let mut tail = 0;
        for (attr, end) in self.spans() {
            match edit(&attr) {
                Edit::Keep => out.push_str(attr.raw),
                Edit::Drop => {}
                Edit::Value(value) => {
                    let q = attr.quote.unwrap_or('"');
                    out.extend([attr.lead, attr.name, "="]);
                    out.push(q);
                    out.push_str(&value);
                    out.push(q);
                }
            }
            tail = end;
        }
        out.push_str(extra);
        let tail = &self.rest[tail..];
        out.push_str(if extra.is_empty() { tail } else { tail.trim_start() });
        out.push('>');
        out
    }
}

/// Every tag in `html` with the byte range it spans, `<` to `>`.
// char-aligned: see the module doc.
#[allow(clippy::string_slice)]
pub fn tags(html: &str) -> impl Iterator<Item = (Range<usize>, Tag<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || loop {
        let open = at + html.get(at..)?.find('<')?;
        let after = &html[open + 1..];
        if after.starts_with("!--") {
            at = after.find("-->").map_or(html.len(), |end| open + 1 + end + 3);
            continue;
        }
        let closing = after.starts_with('/');
        let name_at = open + 1 + usize::from(closing);
        if !html[name_at..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            // `<!doctype>`, `<?…>`, or a `<` in text.
            at = if after.starts_with(['!', '?']) { after.find('>').map_or(html.len(), |end| open + 1 + end + 1) } else { open + 1 };
            continue;
        }
        let name_end = html[name_at..].find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>').map_or(html.len(), |n| name_at + n);
        let mut end = name_end;
        while let Some((_, next)) = next_attr(&html[name_end..], end - name_end) {
            end = name_end + next;
        }
        let close = end + html[end..].find('>').unwrap_or(html.len() - end);
        let tag = Tag { name: &html[name_at..name_end], closing, rest: &html[name_end..close] };
        let span = open..(close + 1).min(html.len());
        at = span.end;
        if !closing && (tag.name.eq_ignore_ascii_case("script") || tag.name.eq_ignore_ascii_case("style")) {
            at = raw_text_end(html, at, tag.name);
        }
        return Some((span, tag));
    })
}

/// `html` with each tag `rewrite` answers for replaced by its answer.
// char-aligned: see the module doc.
#[allow(clippy::string_slice)]
pub fn rewrite_tags<'h>(html: &'h str, mut rewrite: impl FnMut(&Tag<'h>) -> Option<String>) -> Cow<'h, str> {
    let mut out = String::new();
    let mut copied = 0;
    for (span, tag) in tags(html) {
        if let Some(new) = rewrite(&tag) {
            out.push_str(&html[copied..span.start]);
            out.push_str(&new);
            copied = span.end;
        }
    }
    if copied == 0 {
        return Cow::Borrowed(html);
    }
    out.push_str(&html[copied..]);
    Cow::Owned(out)
}

/// The attribute that starts at or after `at` in `rest`, and where it ends.
// char-aligned: see the module doc.
#[allow(clippy::string_slice)]
fn next_attr(rest: &str, at: usize) -> Option<(Attr<'_>, usize)> {
    let bytes = rest.as_bytes();
    let mut i = at;
    while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
        i += 1;
    }
    let name_at = i;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'/' | b'>' | b'=') {
        i += 1;
    }
    if i == name_at {
        return None;
    }
    let name = &rest[name_at..i];
    let mut j = i;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    let (value, quote, end) = if bytes.get(j) != Some(&b'=') {
        ("", None, i)
    } else {
        j += 1;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        match bytes.get(j) {
            Some(&q @ (b'"' | b'\'')) => {
                let close = rest[j + 1..].find(q as char).map_or(rest.len(), |n| j + 1 + n);
                (&rest[j + 1..close], Some(q as char), (close + 1).min(rest.len()))
            }
            _ => {
                let end = rest[j..].find(|c: char| c.is_ascii_whitespace() || c == '>').map_or(rest.len(), |n| j + n);
                (&rest[j..end], None, end)
            }
        }
    };
    Some((Attr { name, value, raw: &rest[at..end], lead: &rest[at..name_at], quote }, end))
}

/// Where the text of a `<script>` or `<style>` that starts at `at` ends: after
/// its end tag.
// char-aligned: see the module doc.
#[allow(clippy::string_slice)]
fn raw_text_end(html: &str, at: usize, name: &str) -> usize {
    let mut from = at;
    while let Some(n) = html[from..].find("</") {
        let tag_at = from + n + 2;
        if html.get(tag_at..tag_at + name.len()).is_some_and(|t| t.eq_ignore_ascii_case(name)) {
            return from + n;
        }
        from = tag_at;
    }
    html.len()
}

/// `html` without the editor's source annotations, which a published
/// page and a body drawn into another page leave out.
pub fn strip_source_annotations(html: &str) -> Cow<'_, str> {
    // By name, not by prefix: an author's own `data-source-url` stays.
    let source = |name: &str| {
        name.strip_prefix("data-source-").is_some_and(|kind| matches!(kind, "line" | "end" | "range" | "fm" | "file" | "host" | "none"))
    };
    if !html.contains("data-source-") {
        return Cow::Borrowed(html);
    }
    rewrite_tags(html, |tag| {
        tag.attrs().any(|a| source(a.name)).then(|| tag.rewritten(tag.name, |a| if source(a.name) { Edit::Drop } else { Edit::Keep }, ""))
    })
}

#[cfg(test)]
#[path = "html_tags_tests.rs"]
mod tests;
