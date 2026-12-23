//! Writing a block of text in place of one marker line.

use crate::resolve::md_extract::{blockquote_marker_len, list_item_marker_len, task_box_len};

/// The containers a marker line sits in (`> `, `- `, `1. `, `- [ ] `,
/// nested, or the indentation that continues a list item), so the text that
/// replaces the line stays inside them.
#[derive(Default)]
pub(in crate::resolve) struct Container {
    /// The prefix as written, for the first line.
    first: String,
    /// The prefix of every later line: quote markers kept, list markers
    /// turned into the spaces that continue the item.
    rest: String,
    /// The line opens a list item, which starts a block of its own.
    opens_item: bool,
}

impl Container {
    /// The containers `line` opens or continues, and what follows them.
    pub(in crate::resolve) fn of(line: &str) -> (Self, &str) {
        let mut rest = String::new();
        let mut opens_item = false;
        let mut at = 0;
        loop {
            let tail = line.get(at..).unwrap_or("");
            let indent = tail.len() - tail.trim_start_matches([' ', '\t']).len();
            let (Some(spaces), Some(after)) = (tail.get(..indent), tail.get(indent..)) else { break };
            rest.push_str(spaces);
            at += indent;
            let marker = if let Some(n) = blockquote_marker_len(after) {
                let marker = after.get(..n).unwrap_or("");
                rest.push_str(marker);
                marker
            } else if let Some(n) = list_item_marker_len(after) {
                opens_item = true;
                rest.extend(after.get(..n).unwrap_or("").chars().map(|c| if c.is_whitespace() { c } else { ' ' }));
                // A task box opens the item's text, so only the first line has it.
                after.get(..n + after.get(n..).and_then(task_box_len).unwrap_or(0)).unwrap_or("")
            } else {
                break;
            };
            at += marker.len();
        }
        let (first, after) = line.split_at_checked(at).unwrap_or((line, ""));
        (Container { first: first.to_string(), rest, opens_item }, after)
    }

    /// The containers of a marker line below `above`, the line before it
    /// unless that is blank. A line that opens no list item, adds no quote and
    /// is indented past the line above continues its paragraph, so it takes
    /// that line's shallower prefix: its own indentation would make the note
    /// an indented code block once a blank line parts it from the paragraph.
    pub(in crate::resolve) fn below(self, above: Option<Container>) -> Self {
        let quotes = |c: &Container| c.rest.matches('>').count();
        match above {
            Some(above) if !self.opens_item && quotes(&self) <= quotes(&above) && above.rest.len() <= self.rest.len() => {
                Container { first: above.rest.clone(), rest: above.rest, opens_item: false }
            }
            _ => self,
        }
    }

    /// The line that separates blocks inside these containers.
    fn blank(&self) -> &str {
        self.rest.trim_end()
    }
}

/// True for a line with nothing in it but quote markers and white space.
fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c.is_whitespace() || c == '>')
}

/// Whether the line after a block, `next`, would run into it: one that is
/// neither blank nor the start of a list item.
pub(in crate::resolve) fn needs_blank_after(next: Option<&str>) -> bool {
    next.is_some_and(|line| !is_blank(line) && !Container::of(line).0.opens_item)
}

/// Append `text`, line by line, to `out` as a block of its own inside
/// `container`. Blank lines around it keep it from fusing with a neighbour or
/// turning the line before it into a setext heading: one before, unless what
/// `out` holds from `start` is empty or ends in a blank line, or the block
/// opens a list item; one after when `blank_after`.
///
/// When `sources` is given, it gains one entry per line written: the index of
/// the `text` line it holds, or `None` for a padding line.
pub(in crate::resolve) fn push_block(
    out: &mut String,
    start: usize,
    text: &str,
    container: &Container,
    blank_after: bool,
    mut sources: Option<&mut Vec<Option<usize>>>,
) {
    let mut note = |source: Option<usize>| {
        if let Some(sources) = sources.as_deref_mut() {
            sources.push(source);
        }
    };
    let written = out.get(start..).unwrap_or("");
    let last_line = written.strip_suffix('\n').unwrap_or(written).rsplit('\n').next().unwrap_or("");
    if !written.is_empty() && !is_blank(last_line) && !container.opens_item {
        out.push_str(container.blank());
        out.push('\n');
        note(None);
    }
    let skipped = text.trim_end().lines().take_while(|l| l.trim().is_empty()).count();
    let mut lines = text.trim_end().lines().skip(skipped).peekable();
    if lines.peek().is_none() {
        out.push_str(container.first.trim_end());
        out.push('\n');
        note(None);
    }
    for (index, line) in lines.enumerate() {
        note(Some(skipped + index));
        match index {
            0 => out.push_str(&container.first),
            _ if line.is_empty() => {
                out.push_str(container.blank());
                out.push('\n');
                continue;
            }
            _ => out.push_str(&container.rest),
        }
        out.push_str(line);
        out.push('\n');
    }
    if blank_after {
        out.push_str(container.blank());
        out.push('\n');
        note(None);
    }
}
