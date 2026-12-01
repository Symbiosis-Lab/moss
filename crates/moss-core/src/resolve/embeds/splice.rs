//! Writing a block of text in place of one marker line.

use crate::resolve::md_extract::{blockquote_marker_len, list_item_marker_len, task_box_len};

/// The containers a marker line sits in (`> `, `- `, `1. `, `- [ ] `,
/// nested, or the indentation that continues a list item), so the text that
/// replaces the line stays inside them.
pub(in crate::resolve) struct Container<'a> {
    /// The prefix as written, for the first line.
    first: &'a str,
    /// The prefix of every later line: quote markers kept, list markers
    /// turned into the spaces that continue the item.
    rest: String,
}

impl<'a> Container<'a> {
    /// The containers `line` opens or continues, and what follows them.
    pub(in crate::resolve) fn of(line: &'a str) -> (Self, &'a str) {
        let mut rest = String::new();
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
                rest.extend(after.get(..n).unwrap_or("").chars().map(|c| if c.is_whitespace() { c } else { ' ' }));
                // A task box opens the item's text, so only the first line has it.
                after.get(..n + after.get(n..).and_then(task_box_len).unwrap_or(0)).unwrap_or("")
            } else {
                break;
            };
            at += marker.len();
        }
        let (first, after) = line.split_at_checked(at).unwrap_or((line, ""));
        (Container { first, rest }, after)
    }

    /// The line that separates blocks inside these containers.
    fn blank(&self) -> &str {
        self.rest.trim_end()
    }
}

/// Append `text`, line by line, to `out` inside `container`.
pub(in crate::resolve) fn push_block(out: &mut String, text: &str, container: &Container<'_>) {
    let mut lines = text.trim_end().lines().skip_while(|l| l.trim().is_empty()).peekable();
    if lines.peek().is_none() {
        out.push_str(container.first.trim_end());
        out.push('\n');
    }
    for (index, line) in lines.enumerate() {
        match index {
            0 => out.push_str(container.first),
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
}
