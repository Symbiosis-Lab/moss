//! Root-relative links this build's own output cannot satisfy.
//!
//! A `<a href="/authors/ling/">` is unambiguous: no base to guess, nothing to
//! fetch. Either the build wrote something at that path or it did not, and moss
//! holds the complete list of what it wrote by the time the manifest seals. So
//! the check is a set difference, and until this module existed it was simply never made
//! — a term-page namespace rename (`/author/` → `/authors/`, same day, one
//! release apart) turned 36 already-authored links on a live site into 404s and
//! the build said `Build complete` and nothing else.
//!
//! # What counts as satisfied
//!
//! Three answers, cheapest first, and a reference needs only one of them:
//!
//! 1. **A manifest key**, exact or as `<path>/index.html` for a directory URL.
//!    Redirect stubs are in here too — `feeds::redirects::emit_redirect_table`
//!    writes a real meta-refresh file through the same `emit`, so a link to a
//!    renamed page's OLD url resolves against the stub and this module needs no
//!    knowledge of `.moss/redirects.json` at all.
//! 2. **A file in the stage**, for the same candidates. The manifest is meant to
//!    cover everything moss ships, but a passthrough root is a directory moss
//!    copies rather than renders, and an advisory that cries wolf gets muted —
//!    so presence on disk settles it regardless of registration.
//! 3. Otherwise it is reported.
//!
//! Percent-decoding runs on the href. moss emits a CJK slug percent-encoded
//! from one code path and literal from another, and both name the same file —
//! whose manifest key is always the literal one, because `ServedPath` is built
//! from a source path and only lowercases directory segments. So decoding the
//! reference is what makes the two encodings meet.
//!
//! # Advisory, not a `--strict` failure
//!
//! Reported as a `[NOTE]` through `log_note!`: printed, counted in the closing
//! line's note tally, and never part of the problem count `--strict` reads. An
//! unresolved `[[wikilink]]` is
//! unambiguously the author's mistake — moss owns the whole resolution — and so
//! it earns `log_warn_problem!`. A root-relative href does not have that
//! property: a site can legitimately name a path served by a proxy, a redirect
//! rule, or a host in front of moss, and none of those are visible from here.
//! Counting it would fail an existing `--strict` CI on upgrade for a site that
//! is not broken, which is a worse outcome than the miss this closes. Promoting
//! it later is a one-word change once the field tells us the false-positive rate.
//!
//! One exception, added 2026-09-16: [`dead_links_among_promises`] scopes this
//! audit's output down to the references THIS build itself made and has not
//! yet kept — a video (or its poster) dispatched to a background encode
//! before the page that embeds it was sealed. That subset is not a maybe;
//! moss knows for certain it will produce the file, on this same folder, from
//! this same build. `deploy::refuse_publish` refuses on it, the same way it
//! already refuses on missing files — closing the window where a publish
//! could land between a generation's seal and the follow-up rebuild that
//! completes it, shipping a live page with a dead `<video>`. Every other dead
//! link this module finds stays exactly as advisory as before.

use std::collections::HashSet;
use std::path::Path;

pub(crate) mod drafts;

use super::SealedManifest;
use crate::build::media::orphan_prune::PageLinks;
use crate::build::served_path::ServedPath;

/// Attribute names whose value can be a root-relative URL. Held as data rather
/// than written into the scan loop so the HTML-mutation ratchet — which reads a literal
/// `href=\"` inside a `find`/`split` argument as an HTML string-mutation pass —
/// does not count a read-only audit as one.
///
/// `poster=` joined the other two 2026-09-16: `moss_core::render::video`
/// emits it unconditionally (the still frame shown before a `<video>`'s real
/// source lands), derived from the same source path as `src=` via the same
/// `to_thumb`/`to_mp4` pair — so a video still mid-encode leaves exactly the
/// same kind of unsatisfied reference in `poster=` that it does in `src=`,
/// and until now this module could not see it.
const URL_ATTRS: [&str; 3] = ["href=", "src=", "poster="];

/// One root-relative reference whose target the build did not write.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeadLink {
    /// Manifest key of the page carrying it, e.g. `about/fellows/index.html`.
    pub page: String,
    /// The attribute value verbatim, so the author can grep their source for it.
    pub href: String,
}

/// Manifest keys a root-relative reference could name, or `None` when the
/// reference is not this module's business.
///
/// `None` covers everything that is not a root-relative path: a scheme
/// (`https:`, `mailto:`, `data:`, `moss-source:`), a protocol-relative `//host`,
/// an anchor, a relative path — plus a decoded path escaping the site root,
/// which is a reference no output tree can satisfy and no author wrote on
/// purpose.
///
/// Both forms are always returned for a directory-shaped URL, because moss
/// writes `slug/index.html` and authors write `/slug/`, `/slug`, and
/// `/slug/index.html` interchangeably.
pub fn candidate_keys(href: &str) -> Option<Vec<String>> {
    // The value is attribute text, so entities come off first: `&#39;` holds a
    // `#` that would otherwise read as a fragment, and `&amp;` is not a file name.
    let href = moss_core::html_entities::decode(href);
    let path = href.split(['?', '#']).next().unwrap_or("");
    if !path.starts_with('/') || path.starts_with("//") {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    let trimmed = decoded.trim_start_matches('/');
    if trimmed.split('/').any(|seg| seg == ".." || seg == ".") {
        return None;
    }
    let mut keys = Vec::with_capacity(2);
    if !trimmed.is_empty() {
        keys.push(trimmed.to_string());
    }
    let dir = trimmed.trim_end_matches('/');
    keys.push(if dir.is_empty() {
        "index.html".to_string()
    } else {
        format!("{dir}/index.html")
    });
    keys.dedup();
    Some(keys)
}

/// `html` without its `<template>` elements: their content is inert DOM the
/// browser never treats as a link, so a link in one is not a dead link.
fn without_templates(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<template") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</template>") {
            Some(end) => rest = &rest[start + end + "</template>".len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Every `href`/`src` attribute value in `html`, in document order.
///
/// A substring scan, not a parse. The alternative is a second HTML parser in a
/// tree that has fought to keep one markdown parser, for a check whose
/// worst failure mode is a missing advisory. The `=` must follow the attribute
/// name immediately and the name must be preceded by whitespace, so `data-src`,
/// `xlink:href` and `srcset` are all left alone.
pub fn url_attr_values(html: &str) -> Vec<String> {
    let owned = without_templates(html);
    let html = owned.as_str();
    let mut out = Vec::new();
    for attr in URL_ATTRS {
        let mut rest = html;
        while let Some(pos) = rest.find(attr) {
            let (before, after) = rest.split_at(pos);
            rest = &after[attr.len()..];
            let preceded_by_space = before
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace());
            if !preceded_by_space {
                continue;
            }
            let quote = match rest.chars().next() {
                Some(q @ ('"' | '\'')) => q,
                _ => continue,
            };
            rest = &rest[1..];
            let Some(end) = rest.find(quote) else { break };
            out.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    out
}

/// The `url_attr_values` of `html` this module judges, once each: the
/// root-relative ones, which is what a seal remembers per page. A theme is
/// linked by `<style>@import url("…")`, so each `@import` statement counts
/// too (in page text its quotes are escaped, so prose never matches).
pub(crate) fn root_relative_urls(html: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut urls = url_attr_values(html);
    for statement in html.split("@import").skip(1) {
        let statement = statement.split(';').next().unwrap_or_default();
        urls.extend(crate::build::render::css_import_urls(&format!("@import{statement};")));
    }
    urls.retain(|href| candidate_keys(href).is_some() && seen.insert(href.clone()));
    urls
}

/// Answer 2 of the module docs: a passthrough root's files reach the stage
/// without necessarily reaching the manifest, so disk gets the last word.
/// Routed through [`ServedPath`] rather than a bare `join` so a candidate that
/// is not a legal served path cannot address anything outside `stage_dir`.
fn present_in_stage(stage_dir: &Path, key: &str) -> bool {
    ServedPath::from_source(key)
        .is_ok_and(|sp| crate::build::io_utils::output_present(&sp.to_disk(stage_dir)))
}

/// Whether a root-relative `href` names nothing this build wrote: not in
/// `satisfied`, not in `stage_dir`. A reference that is not root-relative is not dead.
pub fn is_dead(href: &str, satisfied: &HashSet<&str>, stage_dir: &Path) -> bool {
    let Some(keys) = candidate_keys(href) else { return false };
    !keys.iter().any(|k| satisfied.contains(k.as_str()) || present_in_stage(stage_dir, k))
}

/// Root-relative references in `page`'s HTML that nothing in `sealed` or
/// `stage_dir` satisfies. Deduplicated: 36 copies of one broken href on one page
/// is one thing to fix, and printing it 36 times buries the other 35 problems.
pub fn dead_links_in_page(
    page: &str,
    hrefs: &[String],
    satisfied: &HashSet<&str>,
    stage_dir: &Path,
) -> Vec<DeadLink> {
    let mut seen = HashSet::new();
    let mut dead = Vec::new();
    for href in hrefs {
        if is_dead(href, satisfied, stage_dir) && seen.insert(href) {
            dead.push(DeadLink { page: page.to_string(), href: href.clone() });
        }
    }
    dead
}

/// Audit every HTML page the manifest names, from the links the shipped-reference
/// scan took from each page's ship source.
///
/// The page list comes from the manifest, not a directory walk: those keys are
/// exactly what this build shipped, so nothing left over from an earlier
/// generation is scanned. A page the scan did not read (gone between write and
/// scan, such as a redirect stub) has no entry and is read from its ship
/// source; one unreadable there yields no links, never an invented broken one.
/// Pages are audited in parallel; `collect` keeps them in sorted order.
pub fn audit(stage_dir: &Path, sealed: &SealedManifest, page_links: &PageLinks) -> Vec<DeadLink> {
    use rayon::prelude::*;
    let files = sealed.files();
    let satisfied: HashSet<&str> = files.keys().map(String::as_str).collect();
    let mut pages: Vec<&&str> = satisfied.iter().filter(|k| k.ends_with(".html")).collect();
    pages.sort();
    pages
        .par_iter()
        .flat_map_iter(|page| {
            // A page that entered the manifest after the scan (a redirect
            // stub) has no memo; read it from its ship source so every page is
            // audited every seal.
            let read;
            let hrefs = match page_links.get(**page) {
                Some(hrefs) => hrefs,
                None => {
                    read = unscanned_page_links(stage_dir, sealed, page);
                    &read
                }
            };
            dead_links_in_page(page, hrefs, &satisfied, stage_dir)
        })
        .collect()
}

/// Root-relative references of a page the seal's scan did not see, read from
/// where `ship_phase` will read it. An unreadable page yields none.
fn unscanned_page_links(stage_dir: &Path, sealed: &SealedManifest, page: &str) -> Vec<String> {
    use crate::build::ship::{resolve_ship_source, ShipRead};
    let html = match resolve_ship_source(page, &stage_dir.join(page), sealed, None) {
        ShipRead::Held(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        ShipRead::Blob(path) | ShipRead::Path(path) => std::fs::read_to_string(path).unwrap_or_default(),
    };
    root_relative_urls(&html)
}

/// How many dead links the summary line quotes by name before falling back to
/// "and N more" — enough to start a grep, not enough to recreate the flood
/// this module used to produce.
const SUMMARY_EXAMPLES: usize = 3;

/// How many dead links the printed list names before "and N more". The summary
/// stays one log line so a log bundle is not flooded; this list is terminal-only
/// output, so it can afford enough lines to act on.
const LIST_CAP: usize = 20;

/// The one-line WARN summary for `dead`, or `None` when there's nothing to
/// report. Split out from `audit_and_report` so the wording is testable
/// without capturing the global `log` sink.
fn summary_line(dead: &[DeadLink]) -> Option<String> {
    if dead.is_empty() {
        return None;
    }
    let examples: Vec<String> = dead
        .iter()
        .take(SUMMARY_EXAMPLES)
        .map(|link| format!("'{}' in '{}'", shown(link), link.page))
        .collect();
    let remainder = dead.len() - examples.len();
    let suffix = if remainder > 0 {
        format!(", and {remainder} more")
    } else {
        String::new()
    };
    Some(format!(
        "Dead links: {} root-relative reference(s) this build wrote no page or asset for ({}{})",
        dead.len(),
        examples.join(", "),
        suffix,
    ))
}

/// The href as the matcher read it, with entities decoded: `&#39;` printed raw
/// would send the author grepping for text their source does not contain.
fn shown(link: &DeadLink) -> String {
    moss_core::html_entities::decode(&link.href)
}

/// One line per dead link (`'<href>' in '<page>'`), at most [`LIST_CAP`], then
/// "and N more". Empty when there is nothing to list.
fn list_lines(dead: &[DeadLink]) -> Vec<String> {
    let mut lines: Vec<String> = dead
        .iter()
        .take(LIST_CAP)
        .map(|link| format!("  '{}' in '{}'", shown(link), link.page))
        .collect();
    if dead.len() > LIST_CAP {
        lines.push(format!("  and {} more", dead.len() - LIST_CAP));
    }
    lines
}

/// Print [`list_lines`] with `cli_eprintln!`: unlike `cli_warn!` it leaves the
/// `--strict` problem count alone, and unlike `log::warn!` it never enters a
/// log bundle.
fn print_list(dead: &[DeadLink]) {
    for line in list_lines(dead) {
        crate::cli_eprintln!("{line}");
    }
}

/// Run the audit and say what it found. The entry point the seal tail calls.
///
/// One `log::warn!` per BUILD, not per link (2026-09-16): a site with one
/// stale namespace produces one dead href repeated on every page that linked
/// it, and at 100+ occurrences that flood pushed real errors out of the "RECENT
/// ERRORS" window a Send Logs bundle keeps (100 most recent warn/error
/// signatures) — a user's bundle held nothing but `link_audit` lines. The
/// per-link detail moves to `log::debug!`, which the headless logger still
/// captures for anyone re-running with verbose logging; only the warn-level
/// signature is what a bundle's summary competes over. The terminal also gets
/// the links themselves (see [`print_list`]), since an author told "32 dead
/// links" could not act on a count and three examples.
///
/// Returns the full list (still advisory) so the caller can additionally
/// scope it down to this build's own unfulfilled promises — see
/// [`dead_links_among_promises`].
pub fn audit_and_report(stage_dir: &Path, sealed: &SealedManifest, page_links: &PageLinks) -> Vec<DeadLink> {
    let dead = audit(stage_dir, sealed, page_links);
    // `log_note!`, not `log_warn_problem!` — see the module docs on why this
    // stays out of the `--strict` count.
    if let Some(line) = summary_line(&dead) {
        crate::build::cli_output::log_note!("{line}");
        print_list(&dead);
    }
    for link in &dead {
        log::debug!(
            "Dead link: '{}' in '{}' — this build wrote no page or asset there",
            link.href,
            link.page
        );
    }
    dead
}

/// Of `dead`, the ones a key in `promised` would resolve — this build's own
/// still-pending promise (a video, or its poster, the render phase already
/// referenced but whose encode has not landed) rather than a pre-existing
/// broken link. `promised` is `AssetRegistry::pending_keys()` plus, for each
/// pending video, its derived poster key (posters are never registry-tracked
/// — see `DeliveryKind::registry_tracked` in `build/media/video.rs`).
///
/// This is the one subset the publish gate refuses on (`deploy::
/// refuse_publish`); everything else `audit` finds stays advisory-only,
/// exactly as the module docs describe — a stale link to a deleted page, an
/// external host, a deliberately unbuilt draft, or an optional variant the
/// site never emits all resolve to no promise and pass through untouched.
pub fn dead_links_among_promises(dead: &[DeadLink], promised: &HashSet<String>) -> Vec<DeadLink> {
    dead.iter()
        .filter(|link| {
            candidate_keys(&link.href).is_some_and(|keys| keys.iter().any(|k| promised.contains(k)))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "link_audit_tests.rs"]
mod tests;
