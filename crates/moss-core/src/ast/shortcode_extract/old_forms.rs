//! Block openers written in an older form, and the form that replaced it.
//!
//! The parser reads an opener through [`cleaner`] and `moss migrate` writes the
//! same function's result into the page, so the migrated page is the page the
//! build already drew. Openers only: nothing here reads a block's body or a file.

use crate::ast::attrs::{gather_multi_line_attrs, parse_attrs_spanned};
use crate::media::match_width_token;
use crate::contract::retired::{self, Retired, RetiredKind};
use std::ops::Range;

/// An opener's arguments without the old forms in them, and the row of each
/// form found, or `None` when there is none. Every other byte stays as written,
/// and so do arguments that cannot be read. `args` is trimmed, as
/// [`parse_shortcode_opener`](super::parse_shortcode_opener) returns it.
pub fn cleaner(name: &str, args: &str) -> Option<(String, Vec<&'static Retired>)> {
    if !matches!(name, "grid" | "gallery") {
        return None;
    }
    let mut args = args.to_string();
    let mut rows = Vec::new();
    let forms: [(&str, Form); 3] = [(".summary", summary), ("summary", summary_flag), ("cols", cols)];
    for (row, form) in forms {
        if let Some(edits) = Opener::read(&args).and_then(|opener| form(name, &opener)) {
            args = apply(&args, edits);
            rows.push(retired::row(RetiredKind::ShortcodeAttr, row));
        }
    }
    (!rows.is_empty()).then_some((args, rows))
}

/// A page's markdown with every opener the parser would read through
/// [`cleaner`] rewritten in place, or `None` when there is none.
pub fn clean_openers(markdown: &str) -> Option<String> {
    let inert = crate::inert_regions::inert_lines(markdown);
    let lines: Vec<&str> = markdown.lines().collect();
    let mut edits = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if inert.get(i).copied().unwrap_or(false) {
            continue;
        }
        let Some((name, args)) = super::parse_shortcode_opener(line.trim()) else { continue };
        let (_, more) = gather_multi_line_attrs(args, &lines[i + 1..]);
        let at = |s: &str| s.as_ptr() as usize - markdown.as_ptr() as usize;
        let last = lines[i + more];
        let span = at(args)..if more == 0 { at(args) + args.len() } else { at(last) + last.len() };
        #[allow(clippy::string_slice)] // both ends are ends of slices of `markdown`
        if let Some((new, _)) = cleaner(name, &markdown[span.clone()]) {
            // `:::grid{.summary}` needs a space before a count.
            let touching = markdown[..span.start].ends_with(name) && !new.starts_with('{');
            edits.push((span, if touching { format!(" {new}") } else { new }));
        }
    }
    (!edits.is_empty()).then(|| apply(markdown, edits))
}

type Edit = (Range<usize>, String);
/// Reads one old form from an opener: the edits that remove it, if present.
type Form = fn(&str, &Opener) -> Option<Vec<Edit>>;

/// `text` with each range replaced. Ranges are ascending and do not overlap.
fn apply(text: &str, edits: Vec<Edit>) -> String {
    let mut out = text.to_string();
    for (range, new) in edits.into_iter().rev() {
        out.replace_range(range, &new);
    }
    out
}

/// One opener's arguments, cut into the words before its braces and the items in them.
struct Opener<'a> {
    args: &'a str,
    words: Vec<(Range<usize>, &'a str)>,
    braces: Range<usize>,
    items: Vec<(Range<usize>, &'a str)>,
}

impl<'a> Opener<'a> {
    #[allow(clippy::string_slice)] // every index is an ASCII brace, or an end the attribute parser reported
    fn read(args: &'a str) -> Option<Self> {
        let open = args.find('{')?;
        let (_, spans) = parse_attrs_spanned(&args[open..]).ok()?;
        let mut items = Vec::new();
        let mut from = open + 1;
        for span in &spans {
            let item = open + span.item.start..open + span.item.end;
            items.extend(words(args, from..item.start));
            from = item.end;
            items.push((item.clone(), &args[item]));
        }
        let close = from + args[from..].find('}')?;
        items.extend(words(args, from..close));
        Some(Self { args, words: words(args, 0..open), braces: open..close + 1, items })
    }

    fn has(&self, word: &str) -> bool {
        self.items.iter().any(|(_, item)| *item == word)
    }

    /// The edits that take the matching items out, each with the space before
    /// it, and the braces with them when nothing else is left inside.
    fn without(&self, drop: impl Fn(&str) -> bool) -> Vec<Edit> {
        let space_before = |at: usize| {
            #[allow(clippy::string_slice)] // `at` starts an item or the braces
            let before = &self.args[..at];
            before.trim_end().len()
        };
        if self.items.iter().all(|(_, item)| drop(item)) {
            return vec![(space_before(self.braces.start)..self.braces.end, String::new())];
        }
        let mut edits: Vec<Edit> = Vec::new();
        let mut first = true;
        for (range, item) in &self.items {
            if !drop(item) {
                first = false;
                continue;
            }
            // The space after the first item goes with it, the space before any other.
            let cut = if first {
                #[allow(clippy::string_slice)]
                let after = &self.args[range.end..];
                range.start..range.end + (after.len() - after.trim_start().len())
            } else {
                space_before(range.start)..range.end
            };
            edits.push((cut, String::new()));
        }
        edits
    }
}

/// The words of `args[range]`, a `#id` one of its own also when it touches the word before it.
fn words(args: &str, range: Range<usize>) -> Vec<(Range<usize>, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    #[allow(clippy::string_slice)] // `char_indices` boundaries inside a caller's char-aligned range
    for (i, c) in args[range.clone()].char_indices().map(|(i, c)| (range.start + i, c)).chain([(range.end, ' ')]) {
        if let Some(s) = start.filter(|_| c.is_whitespace() || c == '#') {
            out.push((s..i, &args[s..i]));
            start = None;
        }
        if !c.is_whitespace() && start.is_none() && i < range.end {
            start = Some(i);
        }
    }
    out
}

/// The key of a `key=value` item, with or without spaces round its `=`.
fn key(item: &str) -> Option<&str> {
    item.split_once('=').map(|(key, _)| key.trim_end())
}

fn summary(name: &str, opener: &Opener) -> Option<Vec<Edit>> {
    summary_as(".summary", name, opener)
}

fn summary_flag(name: &str, opener: &Opener) -> Option<Vec<Edit>> {
    summary_as("summary", name, opener)
}

/// `:::grid {.summary}`, and the `summary` flag that spelled it, was one page
/// per row whatever else the opener asked of the layout, so the layout words go
/// with it. In a `{.no-cards}` grid it did nothing, and goes alone.
fn summary_as(word: &str, name: &str, opener: &Opener) -> Option<Vec<Edit>> {
    if name != "grid" || !opener.has(word) {
        return None;
    }
    if opener.has(".no-cards") {
        return Some(opener.without(|item| item == word));
    }
    let count = |word: &str| word.contains(':') || word.parse::<u32>().is_ok();
    let shape = match opener.words.as_slice() {
        [(a, first), (b, second), ..] if count(first) && !first.contains(':') && second.contains(':') => a.start..b.end,
        [(a, first), ..] if count(first) => a.clone(),
        _ => 0..0,
    };
    let layout = opener.without(|item| {
        matches!(item, ".summary" | "summary" | "scroll" | "collage")
            || match_width_token(item).is_some()
            || matches!(key(item), Some("per-line" | "cols" | "mid" | "rows"))
    });
    let alone = layout.first().is_some_and(|(cut, _)| *cut == (0..opener.args.len()));
    let one = if alone || !shape.is_empty() { "1" } else { "1 " };
    Some([(shape, one.to_string())].into_iter().chain(layout).collect())
}

/// `cols=` is `per-line=`, which wins where both are written.
fn cols(_: &str, opener: &Opener) -> Option<Vec<Edit>> {
    let is_cols = |item: &str| key(item) == Some("cols");
    if !opener.items.iter().any(|(_, item)| is_cols(item)) {
        return None;
    }
    if opener.items.iter().any(|(_, item)| key(item) == Some("per-line")) {
        return Some(opener.without(is_cols));
    }
    let keys = opener.items.iter().filter(|(_, item)| is_cols(item));
    Some(keys.map(|(range, _)| (range.start..range.start + "cols".len(), "per-line".to_string())).collect())
}

#[cfg(test)]
#[path = "old_forms_tests.rs"]
mod tests;
