//! Obsidian block ids. `text ^id` at the end of a paragraph names that
//! paragraph, or the list item whose own text it ends; a paragraph that is only
//! `^id` names the block before it: a whole list, quote, callout or table. The
//! parser moves the id onto the block it names and drops the marker, so the
//! renderer writes `id` on that block's element and the marker never shows.

use std::collections::HashSet;

use crate::ast::{Block, BlockMeta, Document, Inline};

/// The id `word` spells when it is a `^id` marker.
fn marker(word: &str) -> Option<&str> {
    let id = word.strip_prefix('^')?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(id)
}

/// `line` without its trailing ` ^id`, and the id.
pub fn split_trailing(line: &str) -> Option<(&str, &str)> {
    let (text, word) = line.trim_end().rsplit_once(' ')?;
    Some((text.trim_end(), marker(word)?))
}

/// `markdown` without the block ids the parser takes from it: a marker on a
/// line that ends its block (before a blank line or the end), outside code.
pub fn without_block_end_markers(markdown: &str) -> String {
    let inert = crate::inert_regions::inert_lines(markdown);
    let lines: Vec<&str> = markdown.lines().collect();
    let kept = lines.iter().enumerate().map(|(i, &line)| {
        let ends_block = lines.get(i + 1).is_none_or(|next| next.trim().is_empty());
        if !ends_block || inert.get(i).copied().unwrap_or(false) {
            return line;
        }
        match split_trailing(line) {
            Some((text, _)) => text,
            None if marker(line.trim()).is_some() => "",
            None => line,
        }
    });
    kept.collect::<Vec<_>>().join("\n")
}

/// Move every block id in a parse's top-level `blocks` onto the block it
/// names: a top-level block's goes in its meta, a nested one's is a
/// [`Block::BlockId`] before it.
pub(crate) fn apply(blocks: &mut Vec<Block>, metas: &mut Vec<BlockMeta>) {
    let mut i = 0;
    while i < blocks.len() {
        let named = own_line(&blocks[i]).filter(|_| i > 0 && nameable(&blocks[i - 1])).map(str::to_string);
        if let Some(id) = named {
            if let Some(meta) = metas.get_mut(i - 1) {
                meta.id.get_or_insert(id);
            }
            blocks.remove(i);
            if i < metas.len() {
                metas.remove(i);
            }
            continue;
        }
        if let (Some(id), Some(meta)) = (name_within(&mut blocks[i]), metas.get_mut(i)) {
            meta.id.get_or_insert(id);
        }
        i += 1;
    }
}

fn apply_nested(blocks: &mut Vec<Block>) {
    let mut i = 0;
    while i < blocks.len() {
        if let Some(id) = own_line(&blocks[i]).map(str::to_string) {
            let before = blocks[..i].iter().rposition(|b| !matches!(b, Block::SourceMark { .. }));
            if let Some(at) = before.filter(|&at| nameable(&blocks[at])) {
                blocks.remove(i);
                blocks.insert(at, Block::BlockId(id));
                i += 1;
                continue;
            }
        }
        if let Some(id) = name_within(&mut blocks[i]) {
            blocks.insert(i, Block::BlockId(id));
            i += 1;
        }
        i += 1;
    }
}

/// The id a trailing marker gives `block` itself; the ids inside it are moved
/// onto the blocks they name.
fn name_within(block: &mut Block) -> Option<String> {
    match block {
        Block::Paragraph(inlines) => take_trailing(inlines),
        Block::BlockQuote(children)
        | Block::Callout { children, .. }
        | Block::DefinitionDefinition(children)
        | Block::FootnoteDefinition { children, .. } => {
            apply_nested(children);
            None
        }
        Block::List { items, .. } => {
            for item in items {
                name_item(item);
            }
            None
        }
        _ => None,
    }
}

/// A marker ending the item's own text names the `<li>`.
fn name_item(item: &mut Vec<Block>) {
    let li = match item.iter_mut().find(|b| !matches!(b, Block::SourceMark { .. })) {
        Some(Block::Paragraph(inlines)) => take_trailing(inlines),
        _ => None,
    };
    apply_nested(item);
    if let Some(id) = li {
        item.insert(0, Block::BlockId(id));
    }
}

pub(crate) fn take_trailing(inlines: &mut Vec<Inline>) -> Option<String> {
    let Some(Inline::Text(text)) = inlines.last_mut() else { return None };
    let (kept, id) = split_trailing(text).map(|(kept, id)| (kept.to_string(), id.to_string()))?;
    if kept.is_empty() {
        inlines.pop();
    } else {
        *text = kept;
    }
    Some(id)
}

/// The id a paragraph that is only `^id` spells.
fn own_line(block: &Block) -> Option<&str> {
    match block {
        Block::Paragraph(inlines) => match inlines.as_slice() {
            [Inline::Text(text)] => marker(text.trim()),
            _ => None,
        },
        _ => None,
    }
}

fn nameable(block: &Block) -> bool {
    matches!(block, Block::Paragraph(_) | Block::List { .. } | Block::BlockQuote(_) | Block::Callout { .. } | Block::Table { .. })
}

/// A block id that a heading on the page also has would be a duplicate HTML
/// id. The heading keeps it, since the contents and its own link read it, and
/// the block gets none, with a warning; so does a repeated block id.
pub(crate) fn settle_heading_collisions(doc: &mut Document) {
    let mut taken = crate::ast::parser::heading_ids(&mut doc.blocks);
    let mut warnings = Vec::new();
    for (block, meta) in doc.blocks.iter_mut().zip(doc.block_meta.iter_mut()) {
        claim(&mut meta.id, &mut taken, &mut warnings);
        settle_within(block, &mut taken, &mut warnings);
    }
    doc.warnings.extend(warnings);
}

fn settle_within(block: &mut Block, taken: &mut HashSet<String>, warnings: &mut Vec<String>) {
    match block {
        Block::Callout { children, .. }
        | Block::BlockQuote(children)
        | Block::DefinitionList(children)
        | Block::DefinitionDefinition(children)
        | Block::FootnoteDefinition { children, .. } => settle_all(children, taken, warnings),
        Block::List { items, .. } => items.iter_mut().for_each(|item| settle_all(item, taken, warnings)),
        _ => {}
    }
}

fn settle_all(blocks: &mut Vec<Block>, taken: &mut HashSet<String>, warnings: &mut Vec<String>) {
    blocks.retain_mut(|block| match block {
        Block::BlockId(id) => {
            let mut slot = Some(std::mem::take(id));
            claim(&mut slot, taken, warnings);
            slot.map(|kept| *id = kept).is_some()
        }
        other => {
            settle_within(other, taken, warnings);
            true
        }
    });
}

fn claim(id: &mut Option<String>, taken: &mut HashSet<String>, warnings: &mut Vec<String>) {
    let Some(dup) = id.as_ref().filter(|i| !taken.insert(i.to_string())) else { return };
    warnings.push(format!("block id `^{dup}` is already an id on this page, a heading's or an earlier block's, so this block gets none"));
    *id = None;
}

/// The 1-based first and last source lines of the block `id` names, in a
/// document parsed with source lines on. A list item runs to the next item; a
/// block nested anywhere else answers with its top-level block's lines.
pub fn source_lines(doc: &Document, id: &str) -> Option<(usize, usize)> {
    doc.blocks.iter().zip(&doc.block_meta).find_map(|(block, meta)| {
        let first = meta.source_line?;
        let last = meta.source_end_line.unwrap_or(first);
        if meta.id.as_deref() == Some(id) {
            return Some((first, last));
        }
        if let Block::List { items, item_source_lines, .. } = block {
            if let Some(at) = items.iter().position(|item| matches!(item.first(), Some(Block::BlockId(i)) if i == id)) {
                let start = item_source_lines.get(at).copied().flatten()?;
                let end = item_source_lines.get(at + 1).copied().flatten().map_or(last, |next| next - 1);
                return Some((start, end));
            }
        }
        holds(block, id).then_some((first, last))
    })
}

fn holds(block: &Block, id: &str) -> bool {
    !crate::ast::for_each_child_sequence(block, |blocks| {
        blocks.iter().all(|b| !matches!(b, Block::BlockId(i) if i == id) && !holds(b, id))
    })
}
