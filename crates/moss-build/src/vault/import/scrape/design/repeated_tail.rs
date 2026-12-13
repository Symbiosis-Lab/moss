//! The footer a site builder prints inside every page's body.
//!
//! Some builders give the footer no `<footer>` element, class or id, so the
//! chrome pass cannot name it and each imported page ends with the same
//! blocks. Only the finished crawl can tell: when the same trailing blocks
//! close nearly every written page, they are the site's footer. They are
//! written once as `footer.md` and cut from the pages.
//!
//! Pages are only cut when the tail matches exactly (text with whitespace
//! collapsed and each relative link resolved against its page's folder to a
//! path from the site root), and only when the same tail closes at least
//! [`SHARE`] of the pages and at least [`MIN_PAGES`]. Pages are cut only after
//! a footer was written or the folder's own `footer.md` said the same.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use moss_core::frontmatter::frontmatter_span;

use super::footer::is_credit;
use super::write::{place_footer, Placed};
use super::ChromeSummary;

/// The fraction of written pages that must share a tail.
const SHARE: f64 = 0.8;
/// The fewest pages that can share one.
const MIN_PAGES: usize = 3;

/// One page's body, split into top-level blocks.
struct Body {
    relative: String,
    /// The page's folder from the site root, `""` at the root.
    dir: String,
    content: String,
    /// Byte offset of each block's first line, and the block's text.
    blocks: Vec<(usize, String)>,
}

/// Split `text` (starting at byte `base` of the file) at blank lines outside code fences.
fn blocks_of(text: &str, base: usize) -> Vec<(usize, String)> {
    let mut blocks: Vec<(usize, String)> = Vec::new();
    let mut open: Option<(usize, String)> = None;
    let mut fenced = false;
    let mut offset = base;
    for line in text.split_inclusive('\n') {
        let at = offset;
        offset += line.len();
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
        if trimmed.is_empty() && !fenced {
            blocks.extend(open.take());
            continue;
        }
        match &mut open {
            Some((_, block)) => block.push_str(line),
            None => open = Some((at, line.to_string())),
        }
    }
    blocks.extend(open);
    blocks.into_iter().map(|(at, block)| (at, block.trim_end().to_string())).collect()
}

/// Resolve every relative link destination in `text` against `dir` (a folder
/// from the site root) to a path from the root.
fn resolved(text: &str, dir: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let (head, tail) = rest.split_at(at + 2);
        out.push_str(head);
        let end = tail.find([')', ' ']).unwrap_or(tail.len());
        let (dest, after) = tail.split_at(end);
        let relative = !dest.is_empty() && !dest.starts_with(['/', '#']) && !dest.contains(':');
        if relative {
            out.push_str(&from_root(dir, dest));
        } else {
            out.push_str(dest);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn from_root(dir: &str, dest: &str) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in dest.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// What two blocks must share to be the same block.
fn key(block: &str, dir: &str) -> String {
    resolved(block, dir).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tail_key(body: &Body, len: usize) -> String {
    body.blocks[body.blocks.len() - len..].iter().map(|(_, b)| key(b, &body.dir)).collect::<Vec<_>>().join("\n\n")
}

fn read_bodies(out_dir: &Path, written: &[String]) -> Result<Vec<Body>, String> {
    let mut bodies = Vec::new();
    for relative in written.iter().filter(|r| r.ends_with(".md") && r.as_str() != "footer.md") {
        // allow:raw_read the importer's own output, written moments ago in this run — not a cloud-evictable vault input
        let content = fs::read_to_string(out_dir.join(relative)).map_err(|e| format!("Failed to read {relative}: {e}"))?;
        let start = frontmatter_span(&content).map_or(0, |span| span.body);
        let blocks = blocks_of(content.get(start..).unwrap_or(""), start);
        let dir = relative.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
        bodies.push(Body { relative: relative.clone(), dir, content, blocks });
    }
    Ok(bodies)
}

/// The longest tail (in blocks) that enough pages end with, and its key. A
/// page keeps at least one block of its own.
fn shared_tail(bodies: &[Body]) -> Option<(usize, String)> {
    let needed = MIN_PAGES.max((bodies.len() as f64 * SHARE).ceil() as usize);
    let mut best = None;
    for len in 1..=bodies.iter().map(|b| b.blocks.len()).max()? {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for body in bodies.iter().filter(|b| b.blocks.len() > len) {
            *counts.entry(tail_key(body, len)).or_default() += 1;
        }
        match counts.into_iter().find(|(_, n)| *n >= needed) {
            Some((tail, _)) => best = Some((len, tail)),
            None => break,
        }
    }
    best
}

/// Write the tail the written pages share as `footer.md` and cut it from them.
/// Returns how many pages were cut.
pub(crate) fn lift_repeated_tail(out_dir: &Path, written: &[String], summary: &mut ChromeSummary) -> Result<usize, String> {
    let bodies = read_bodies(out_dir, written)?;
    let Some((len, tail)) = shared_tail(&bodies) else { return Ok(0) };
    let matching: Vec<&Body> = bodies.iter().filter(|b| b.blocks.len() > len && tail_key(b, len) == tail).collect();

    // The footer's links are written from the root, where footer.md sits.
    let text: Vec<String> = matching
        .first()
        .map(|b| b.blocks[b.blocks.len() - len..].iter().map(|(_, block)| resolved(block, &b.dir)).filter(|t| !is_credit(t)).collect())
        .unwrap_or_default();
    let how = match place_footer(out_dir, &text.join("\n\n"), summary)? {
        Placed::Written => "written once",
        Placed::Nothing => {
            log::info!("import: footer: the tail {} pages share is only a credit; pages left as written", matching.len());
            return Ok(0);
        }
        Placed::Existing => {
            // allow:raw_read the folder's own footer, read to compare, never changed here
            let theirs = fs::read_to_string(out_dir.join("footer.md")).map_err(|e| format!("Failed to read footer.md: {e}"))?;
            let ours: Vec<String> = blocks_of(&theirs, 0).iter().map(|(_, b)| key(b, "")).collect();
            if ours.join("\n\n") != tail {
                log::info!("import: footer.md differs from the tail {} pages share; pages left as written", matching.len());
                return Ok(0);
            }
            "matches the existing footer.md"
        }
    };

    for body in &matching {
        let cut = body.blocks[body.blocks.len() - len].0;
        let kept = body.content.get(..cut).unwrap_or("").trim_end();
        // allow:raw_write the author's own source content, not `.moss/build.nosync/` output — a page the importer wrote
        fs::write(out_dir.join(&body.relative), format!("{kept}\n")).map_err(|e| format!("Failed to write {}: {e}", body.relative))?;
    }
    log::info!("import: footer: repeated tail on {} of {} pages, {how}", matching.len(), bodies.len());
    Ok(matching.len())
}

#[cfg(test)]
#[path = "repeated_tail_tests.rs"]
mod tests;
