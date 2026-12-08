//! Whether a page has a contents list worth a bar.
//!
//! A page of two headings over a card grid and a few links has nothing to navigate, so the floating
//! contents bar shows when at least two of the sections a reader would pick from hold real text.

use crate::ast::{Block, Inline};

/// Half-words of text a section needs to count as long (80 words).
const LONG_SECTION_HALF_WORDS: u32 = 160;
/// Long sections a page needs before it has a contents list.
const LONG_SECTIONS_NEEDED: usize = 2;

/// Measure a page's top-level blocks and decide whether its sections are worth a contents bar.
///
/// The sections are the headings at the shallowest level from H2 down that the page uses, the
/// list the bar would show; each runs to the next heading at that level or above, its subsections
/// included. Paragraphs, quotes, callouts and list items count, since a how-to section is often a
/// list. Tables, code, figures, shortcodes (grids, card listings, buttons), raw HTML, link cards and
/// footnote definitions don't, and an image's alt text is not read.
pub fn wants_contents_list(blocks: &[Block]) -> bool {
    let levels = blocks.iter().filter_map(|b| match b {
        Block::Heading { level, .. } if *level >= 2 => Some(*level),
        _ => None,
    });
    let Some(top) = levels.min() else { return false };
    let mut sections = Vec::new();
    let mut open: Option<u32> = None;
    for block in blocks {
        match block {
            Block::Heading { level, .. } if *level <= top => {
                sections.extend(open.take());
                open = (*level == top).then_some(0);
            }
            other => {
                if let Some(n) = open.as_mut() {
                    *n += prose_half_words(other) + listed_half_words(other);
                }
            }
        }
    }
    sections.extend(open);
    sections.into_iter().filter(|&n| n >= LONG_SECTION_HALF_WORDS).count() >= LONG_SECTIONS_NEEDED
}

fn prose_half_words(block: &Block) -> u32 {
    match block {
        Block::Paragraph(inlines) => {
            let mut text = String::new();
            push_reading_text(inlines, &mut text);
            half_words(&text)
        }
        Block::BlockQuote(children) | Block::Callout { children, .. } => children.iter().map(prose_half_words).sum(),
        _ => 0,
    }
}

fn listed_half_words(block: &Block) -> u32 {
    match block {
        Block::List { items, .. } => items.iter().flatten().map(|b| prose_half_words(b) + listed_half_words(b)).sum(),
        _ => 0,
    }
}

/// The words a reader reads: link text counts, an image's alt text does not.
fn push_reading_text(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Code(t) => out.push_str(t),
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strikethrough(c) | Inline::Link { children: c, .. } => {
                push_reading_text(c, out)
            }
            Inline::LineBreak => out.push(' '),
            _ => {}
        }
    }
}

/// A run of non-CJK letters and digits is one word (two half-words); each CJK character is one half-word.
fn half_words(text: &str) -> u32 {
    let mut total = 0;
    let mut in_word = false;
    for c in text.chars() {
        if super::opening::is_cjk(c) {
            total += 1;
            in_word = false;
        } else if c.is_alphanumeric() {
            if !in_word {
                total += 2;
            }
            in_word = true;
        } else {
            in_word = false;
        }
    }
    total
}

#[cfg(test)]
#[path = "contents_rule_tests.rs"]
mod tests;
