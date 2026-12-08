//! Source preparation shared by build and standalone page rendering.

use crate::resolve::embeds::line_map::{newlines, LineMap, Rebuilt};

/// The pre-parse source-hygiene pass: everything moss does to a page's
/// markdown *before* it becomes an AST.
///
/// In order: accept CriticMarkup edits, strip `%%…%%` Obsidian comments, then
/// warn if the body ends inside an unterminated `<!--`. One entry point rather
/// than three call-site-sequenced passes, because the order is load-bearing
/// (CriticMarkup first — a `{--…--}` deletion can contain a `%%` delimiter)
/// and a caller that gets it wrong has no way to notice.
///
/// `frontmatter_line_count` offsets warning lines into the author's file.
pub fn prepare_markdown_source(body: &str, frontmatter_line_count: usize) -> (String, Vec<String>) {
    let (text, warnings, _) = prepare_markdown_source_mapped(body, frontmatter_line_count, None);
    (text, warnings)
}

/// [`prepare_markdown_source`] that also carries the body's [`LineMap`]
/// through the passes, when given one.
pub fn prepare_markdown_source_mapped(
    body: &str,
    frontmatter_line_count: usize,
    map: Option<&LineMap>,
) -> (String, Vec<String>, Option<LineMap>) {
    let track = map.is_some();
    let mut warnings = Vec::new();
    let (accepted, accepted_from) = accept_tracked(body, track);
    if let Some(warning) = unbalanced_percent_warning(&accepted, frontmatter_line_count) {
        warnings.push(warning);
    }
    let (stripped, stripped_from) = strip_tracked(&accepted, track);
    let stripped = stripped.into_owned();
    if let Some(warning) = unterminated_comment_warning(&stripped, frontmatter_line_count) {
        warnings.push(warning);
    }
    let map = map.map(|m| {
        let accepted = accepted_from.as_deref().map(|from| m.through(from));
        match (stripped_from.as_deref(), accepted) {
            (Some(from), accepted) => accepted.as_ref().unwrap_or(m).through(from),
            (None, Some(accepted)) => accepted,
            (None, None) => m.clone(),
        }
    });
    (stripped, warnings, map)
}

/// Message for a body that ends inside an unterminated `<!--`, or `None` when
/// every comment is closed.
///
/// An unterminated comment swallows the rest of the page: CommonMark runs an
/// unclosed HTML comment to end-of-input, and moss's inert-regions scanner
/// agrees, so a mistyped `-->` silently deletes everything after it. The
/// pre-parse scanners are deliberately quiet about author syntax; this is the
/// one shape where quiet means "half your page is gone".
///
/// `frontmatter_line_count` is added so the line number names a line in the
/// author's file — this function receives the frontmatter-stripped body. Pure
/// so the message and the arithmetic are testable; the caller logs.
fn unterminated_comment_warning(body: &str, frontmatter_line_count: usize) -> Option<String> {
    let at = crate::inert_regions::InertRegions::scan(body).unterminated_comment()?;
    let line = frontmatter_line_count
        + body
            .get(..at)
            .map_or(1, |head| head.matches('\n').count() + 1);
    Some(format!(
        "unterminated HTML comment: the `<!--` on line {line} is never closed by a \
         `-->`, so everything after it on this page is treated as comment text \
         and will not render."
    ))
}

/// CriticMarkup's marks: opening, the `~>` of a substitution, closing, and
/// whether the text before the closing is kept.
const CRITIC_MARKS: [(&str, Option<&str>, &str, bool); 5] = [
    ("{~~", Some("~>"), "~~}", true),
    ("{++", None, "++}", true),
    ("{--", None, "--}", false),
    ("{==", None, "==}", true),
    ("{>>", None, "<<}", false),
];

/// Each mark in `text`, leftmost first and not overlapping, as (whole, kept):
/// the kept range runs from the opening (or the `middle`) to the nearest
/// closing after it, across lines.
fn critic_spans<'a>(
    text: &'a str,
    open: &'a str,
    middle: Option<&'a str>,
    close: &'a str,
) -> impl Iterator<Item = (std::ops::Range<usize>, std::ops::Range<usize>)> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = from + text.get(from..)?.find(open)?;
        let mut kept = start + open.len();
        if let Some(middle) = middle {
            kept += text.get(kept..)?.find(middle)? + middle.len();
        }
        let end = kept + text.get(kept..)?.find(close)?;
        from = end + close.len();
        Some((start..from, kept..end))
    })
}

/// Accept every CriticMarkup edit in the input and return the clean markdown.
/// Highlights and insertions are kept, deletions and comments are removed,
/// substitutions resolve to the "new" side. Inert content — fenced and
/// indented code, inline code spans, HTML comments — is left untouched, so
/// documentation examples survive and an annotation parked inside a comment
/// stays parked (see [`crate::inert_regions::mask_inert`]).
pub fn accept_criticmarkup(text: &str) -> std::borrow::Cow<'_, str> {
    accept_tracked(text, false).0
}

/// [`accept_criticmarkup`], and when `track`, the input line each output line came from
/// (`None` when the text is unchanged).
fn accept_tracked(text: &str, track: bool) -> (std::borrow::Cow<'_, str>, Option<Vec<usize>>) {
    if !text.contains('{') {
        return (std::borrow::Cow::Borrowed(text), None);
    }

    let masked = crate::inert_regions::mask_inert(text);

    // Collect (start, end, replacement) from all five marks.
    let mut reps: Vec<(usize, usize, String)> = Vec::new();
    // The mask is byte-length-preserving, so a range in it indexes `text`.
    // `get` keeps a future mask change from aborting a build.
    for (open, middle, close, keeps) in CRITIC_MARKS {
        for (whole, kept) in critic_spans(&masked, open, middle, close) {
            let Some(kept) = (if keeps { text.get(kept) } else { Some("") }) else { continue };
            reps.push((whole.start, whole.end, kept.to_string()));
        }
    }

    if reps.is_empty() {
        return (std::borrow::Cow::Borrowed(text), None);
    }

    reps.sort_by_key(|r| r.0);

    let mut out = Rebuilt::new(text.len(), track);
    let mut pos = 0usize;
    let mut line = 0usize;
    for (start, end, repl) in reps {
        if start < pos {
            continue; // overlap guard — patterns shouldn't overlap in well-formed input
        }
        let before = text.get(pos..start).unwrap_or_default();
        out.push(before, line);
        line += newlines(before, track);
        let span = text.get(start..end).unwrap_or_default();
        out.push_replacement(&repl, line, newlines(span, track) + 1);
        line += newlines(span, track);
        pos = end;
    }
    out.push(text.get(pos..).unwrap_or_default(), line);
    let (rebuilt, from) = out.finish();
    (std::borrow::Cow::Owned(rebuilt), from)
}

/// Strip `%%...%%` Obsidian-style comments from markdown before rendering.
///
/// Every `%%` outside inert content pairs with the next one, on the same line
/// or any later line, and the span between them (delimiters included) is
/// removed. When both delimiters stand alone on their lines the whole lines go,
/// so no blank line is left behind. A final `%%` with no partner is left visible;
/// [`unbalanced_percent_warning`] reports it.
///
/// Inert content is never read for delimiters — [`crate::inert_regions::mask_inert`] guards
/// fenced and indented code, inline code spans and HTML comments, so
/// `` `%%code%%` `` survives.
pub fn strip_percent_comments(text: &str) -> std::borrow::Cow<'_, str> {
    strip_tracked(text, false).0
}

/// [`strip_percent_comments`], and when `track`, the input line each output line came from
/// (`None` when the text is unchanged).
fn strip_tracked(text: &str, track: bool) -> (std::borrow::Cow<'_, str>, Option<Vec<usize>>) {
    if !text.contains("%%") {
        return (std::borrow::Cow::Borrowed(text), None);
    }

    let masked = crate::inert_regions::mask_inert(text);
    let markers = percent_markers(&masked);
    let alone_before = |at: usize| masked.get(..at).and_then(|h| h.rsplit('\n').next()).is_some_and(|l| l.trim().is_empty());
    let alone_after = |at: usize| masked.get(at..).and_then(|t| t.split('\n').next()).is_some_and(|l| l.trim().is_empty());

    let mut out = Rebuilt::new(text.len(), track);
    let mut pos = 0usize;
    let mut line = 0usize;
    for pair in markers.chunks_exact(2) {
        let (mut start, mut end) = (pair[0], pair[1] + 2);
        if alone_before(start) && alone_after(end) {
            start = masked.get(..start).and_then(|h| h.rfind('\n')).map_or(0, |i| i + 1);
            end = masked.get(end..).and_then(|t| t.find('\n')).map_or(text.len(), |i| end + i + 1);
        }
        let kept = text.get(pos..start).unwrap_or_default();
        out.push(kept, line);
        line += newlines(kept, track) + newlines(text.get(start..end).unwrap_or_default(), track);
        pos = end;
    }
    if pos == 0 {
        return (std::borrow::Cow::Borrowed(text), None);
    }
    out.push(text.get(pos..).unwrap_or_default(), line);
    let (rebuilt, from) = out.finish();
    (std::borrow::Cow::Owned(rebuilt), from)
}

/// Byte offsets of every `%%` in `masked`, left to right, none overlapping.
fn percent_markers(masked: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut from = 0usize;
    while let Some(i) = masked.get(from..).and_then(|s| s.find("%%")) {
        found.push(from + i);
        from += i + 2;
    }
    found
}

/// Message for a `%%` left without a partner, or `None` when every marker pairs.
///
/// Takes the text *before* stripping so the line number names a line in the
/// author's file once `frontmatter_line_count` is added.
fn unbalanced_percent_warning(body: &str, frontmatter_line_count: usize) -> Option<String> {
    if !body.contains("%%") {
        return None;
    }
    let markers = percent_markers(&crate::inert_regions::mask_inert(body));
    if markers.len() % 2 == 0 {
        return None;
    }
    let at = *markers.last()?;
    let line = frontmatter_line_count + body.get(..at).map_or(1, |head| head.matches('\n').count() + 1);
    Some(format!(
        "the `%%` on line {line} has no closing `%%`, so it shows on the page as written. \
         A `%% note %%` comment is removed when its two markers are on the same line \
         or any later line."
    ))
}


#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
