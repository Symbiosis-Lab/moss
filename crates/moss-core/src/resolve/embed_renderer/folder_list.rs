//! Folder-listing embed: ![[/folder/|limit:N,sort:axis]]
//!
//! Pure-Rust path parsing + marker emission. The actual children
//! lookup + sort + HTML render happens in moss-build (which has I/O).

use crate::media::{extract_placement_from_alias, AlignSide, Placement};
use crate::resolve::embed_renderer::Sizing;
use crate::sort::SortAxis;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderEmbedParams {
    /// Internal, never typed by an author: the card grid's covers all load
    /// lazily. Set when the page's one eager image is elsewhere on the page.
    /// The pothole grammar has no key for it, so `![[/|lazy_cards]]` is a
    /// caption, not this flag.
    pub lazy_cards: bool,
    pub limit: Option<usize>,
    pub sort: Option<SortAxis>,
    pub style: Option<String>,   // one of `CARD_STYLE_IDS`
    pub depth: Option<String>,   // "direct" | "all"
    pub group: Option<String>,   // "year" | "none" | "upcoming"
    /// Listing filter: "only" keeps pages that have a cover. Applied after
    /// flattening (`depth:all`) and before `limit`, so a capped listing
    /// counts the limit off the covered set rather than the full set.
    pub covers: Option<String>,
    /// Listing filter: "past" or "upcoming" keeps only the pages whose event
    /// has ended, or has not. A page with no start or date is past; one
    /// whose start is empty or unreadable is in neither.
    pub when: Option<String>,
    /// Listing filter: each `where:<field>=<value>`; a page is kept when it matches all.
    pub wheres: Vec<crate::page::listing::Where>,
    /// `by:<field>`: split each row of `style:bars` by that field's values.
    pub by: Option<String>,
    /// `count:<kind>`: each row of `style:bars` counts the group's term in that kind.
    pub count: Option<String>,
    /// How many of a page's own pictures a `style:summary` row draws as a
    /// strip, in place of its one cover: [`MIN_PICTURES`] to [`MAX_PICTURES`].
    pub pictures: Option<usize>,
    /// `motion:marquee`: the strip of `pictures:N` slides sideways in a loop.
    pub marquee: bool,
    /// `repeat:none`: leave out the pages a listing earlier on the same page
    /// already shows, before `limit` counts.
    pub skip_repeats: bool,
    /// `dates:none`: the cards keep their order but show no date.
    pub no_dates: bool,
    /// Raw sizing token (e.g. `"80%"`, `"800x600"`). Parsed to a `Sizing`
    /// at render time and applied ONLY to the static-index iframe branch
    /// (the card-grid listing branch ignores it). Stored raw so the
    /// pothole→marker→render round-trip stays a plain string.
    pub size: Option<String>,
    /// `more:<target>` — a wikilink-or-plain-name reference to the page the
    /// truncated "More →" link should point at, resolved in moss-build
    /// against `all_docs` the same way `children_more` frontmatter is
    /// (moss-core has no document set to resolve against). Lets a body
    /// embed (`![[/|more:Archive]]`) name a target the way `children_more`
    /// frontmatter already can; `synthesize_children_marker` sets this
    /// field from `children_more` too, so both sources share one field.
    pub more: Option<String>,
    /// Internal: this is the root homepage's own depth=all self-listing, so scope it
    /// to the default language tree — on a multilingual site (gated at render time by
    /// `ProjectStructure.has_language_trees`) drop docs under a language-prefix folder
    /// (`en/`, …), leaving only the default tree. Set by `synthesize_children_marker`
    /// for homepage default-mode; not user-facing. Co-set with `exclude_nav` (same
    /// condition) but kept separate as a distinct concern.
    pub scope_default_tree: bool,
    /// Internal: exclude folder pages that act as top-level nav items.
    /// Set by synthesize_children_marker for homepage default-mode; not user-facing.
    pub exclude_nav: bool,
    /// How wide the listing is and which way it floats — the same vocabulary
    /// every other embed kind reads, written in its own pipe segment
    /// (`![[/journal/|wide]]`). Distinct from [`Self::size`], which is the
    /// static-index iframe's own dimension token and predates this.
    pub placement: Placement,
    /// Caption for the listing, rendered as a `<figcaption>` on the figure
    /// that wraps it. Any segment that is neither a keyed param nor
    /// placement.
    pub caption: Option<String>,
    /// Keys in the keyed grammar that moss does not know. They are ignored
    /// for the listing and carried in the marker so the build can warn.
    pub unknown_keys: Vec<String>,
}

/// Read a whole folder-embed pothole: keyed params, placement and caption,
/// in any order and any number of `|` segments.
///
/// A segment goes to the keyed grammar when it carries a `:`, is a bare
/// sizing token, or is entirely `key=value` pairs — `sort:date` and
/// `sort=date` mean the same thing. Otherwise it is placement if it reads as
/// placement, and the caption if it does not.
///
/// Splitting on `|` FIRST is the fix: the whole text after the first pipe
/// used to go to the comma grammar intact, so `style:grid|wide|A caption`
/// set `style` to the string `"grid|wide|A caption"`.
pub fn classify_folder_segments(raw: &str) -> FolderEmbedParams {
    let mut out = FolderEmbedParams::default();
    let mut caption: Vec<String> = Vec::new();
    for segment in raw.split('|') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_keyed_segment(trimmed) {
            merge_keyed_params(&mut out, trimmed);
            continue;
        }
        let (placement, rest) = extract_placement_from_alias(trimmed);
        if !placement.is_empty() {
            out.placement.fill_from(placement);
            if !rest.trim().is_empty() {
                caption.push(rest);
            }
            continue;
        }
        caption.push(segment.to_string());
    }
    if !caption.is_empty() {
        out.caption = Some(caption.join("|").trim().to_string());
    }
    out
}

/// The fewest and the most pictures one listing row draws as a strip; one
/// picture is the row's ordinary cover.
pub const MIN_PICTURES: usize = 2;
pub const MAX_PICTURES: usize = 12;

/// A `pictures:` / `children_pictures:` value: a whole number from
/// [`MIN_PICTURES`] to [`MAX_PICTURES`]. The one reader of that range, for the
/// embed option, the marker and the frontmatter key.
pub fn picture_count(raw: &str) -> Result<usize, String> {
    match raw.trim().parse::<usize>() {
        Ok(n) if (MIN_PICTURES..=MAX_PICTURES).contains(&n) => Ok(n),
        _ => Err(format!("`{}` is not a number from {MIN_PICTURES} to {MAX_PICTURES}", raw.trim())),
    }
}

/// Recognized keys for the keyed (`key:value` / `key=value`) grammar.
pub const KNOWN_KEYS: &[&str] = &["limit", "sort", "style", "depth", "group", "covers", "when", "where", "by", "count", "pictures", "motion", "more", "size", "repeat", "dates"];

/// A segment is keyed when it has at least one known key.
/// Unknown keys beside a known one are ignored and reported.
fn is_keyed_segment(segment: &str) -> bool {
    is_size_token(segment) || has_known_key(segment, KNOWN_KEYS)
}

/// Whether a pothole segment names at least one of `known` keys, which makes
/// it options rather than a caption. Shared with the data-file embed.
pub(crate) fn has_known_key(segment: &str, known: &[&str]) -> bool {
    let tokens: Vec<&str> = segment
        .split([',', ' '])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }
    let mut has_known_key = false;
    for t in &tokens {
        match t.split_once([':', '=']) {
            Some((k, _)) if known.contains(&k.trim()) => has_known_key = true,
            Some(_) => {} // unknown key: the segment stays keyed, the key is reported
            None => {} // colon-less bare token — tolerated
        }
    }
    has_known_key
}

/// Parse pipe-encoded params from the portion after `|`.
///
/// Format: `key:value,key:value` (e.g. `limit:5,sort:date`).
/// Unknown keys are silently ignored.
pub fn parse_params(raw: &str) -> FolderEmbedParams {
    let mut out = FolderEmbedParams::default();
    merge_keyed_params(&mut out, raw);
    out
}

/// Fold one comma-separated run of `key:value` / `key=value` pairs into
/// `out`. Shared by the comma grammar and the per-segment classifier so the
/// two spellings cannot drift.
fn merge_keyed_params(out: &mut FolderEmbedParams, raw: &str) {
    for tok in raw.split(',') {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        let split = tok.split_once(':').or_else(|| tok.split_once('='));
        if let Some((k, v)) = split {
            match k.trim() {
                "limit" => out.limit = v.trim().parse().ok(),
                "sort" => {
                    out.sort = SortAxis::named(v.trim());
                }
                "style" => out.style = Some(v.trim().to_string()),
                "depth" => out.depth = Some(v.trim().to_string()),
                "group" => out.group = Some(v.trim().to_string()),
                "covers" => out.covers = Some(v.trim().to_string()),
                "when" => out.when = Some(v.trim().to_string()).filter(|w| matches!(w.as_str(), "past" | "upcoming")),
                "where" => match crate::page::listing::Where::parse(v) {
                    Some(filter) => out.wheres.push(filter),
                    None => out.unknown_keys.push(format!("where:{}", v.trim())),
                },
                "by" => out.by = Some(v.trim().to_string()).filter(|f| !f.is_empty()),
                "count" => out.count = Some(v.trim().to_string()).filter(|k| !k.is_empty()),
                "pictures" => match picture_count(v) {
                    Ok(n) => out.pictures = Some(n),
                    // Reported with the unknown keys: the value, not the key, is what moss cannot use.
                    Err(_) => out.unknown_keys.push(format!("pictures:{}", v.trim())),
                },
                "motion" => match v.trim() {
                    "marquee" => out.marquee = true,
                    other => out.unknown_keys.push(format!("motion:{other}")),
                },
                "repeat" => match v.trim() {
                    "none" => out.skip_repeats = true,
                    other => out.unknown_keys.push(format!("repeat:{other}")),
                },
                "dates" => match v.trim() {
                    "none" => out.no_dates = true,
                    other => out.unknown_keys.push(format!("dates:{other}")),
                },
                "more" => {
                    let v = v.trim();
                    if !v.is_empty() {
                        out.more = Some(v.to_string());
                    }
                }
                other => out.unknown_keys.push(other.to_string()),
            }
        } else if is_size_token(tok) {
            // A bare token that is unambiguously a sizing hint (ends in `%`,
            // `px`, `vh`, or is `<dim>x<dim>`) — but NOT a bare integer, which
            // stays a no-op bare flag so it never shadows `limit:N`. This is
            // the only place size enters the pothole grammar; all the keyed
            // params above carry a `:` and never reach this branch.
            out.size = Some(tok.to_string());
        }
        // unknown bare flags (e.g. a bare "more" with no `:target`) silently ignored
    }
}

/// Whether a bare pothole token is unambiguously a sizing hint.
///
/// True only when the token is NOT an all-ASCII-digit integer AND
/// `Sizing::parse` accepts it. The digit guard is what keeps a bare `5`
/// (which `Sizing::parse` would read as `5px`) from being mistaken for a
/// size — bare integers stay no-op flags, leaving `limit:N` the sole way
/// to set a limit.
fn is_size_token(tok: &str) -> bool {
    if tok.is_empty() {
        return false;
    }
    let all_digits = tok.bytes().all(|b| b.is_ascii_digit());
    !all_digits && Sizing::parse(tok).is_some()
}

/// Marker prefix for folder-list embeds emitted by moss-core.
/// moss-build's marker resolver reads everything between the prefix
/// and the terminator as `path=...|from=...|limit=N|more=target|sort=axis`. The
/// `path` is the user-written target (which may carry a leading `/`); `from` is
/// the source markdown file path, used for resolving relative paths against the
/// current document's location.
pub const MARKER_FOLDER_LIST: &str = "<!--MOSS_MARKER_FOLDER_LIST:";
pub const MARKER_END: &str = "-->";
/// The bare marker token that makes a card grid load every cover lazily; see
/// [`FolderEmbedParams::lazy_cards`].
pub const LAZY_CARDS_TOKEN: &str = "lazy_cards";


/// Mark every folder-list marker in `html` as lazy-carded, in place of the
/// marker text only. Used by the page planner, which owns the one eager slot.
pub fn mark_cards_lazy(html: &str) -> String {
    with_marker_token(html, LAZY_CARDS_TOKEN)
}

pub(crate) fn with_marker_token(html: &str, token: &str) -> String {
    let token = format!("|{token}");
    let mut out = String::with_capacity(html.len() + 16);
    let mut rest = html;
    while let Some(start) = rest.find(MARKER_FOLDER_LIST) {
        let (before, after) = rest.split_at(start);
        let Some(end) = after.find(MARKER_END) else { break };
        let (marker, tail) = after.split_at(end);
        out.push_str(before);
        out.push_str(marker);
        if !marker.contains(&token) {
            out.push_str(&token);
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// `text` without its folder-list markers: for prose that quotes a block's
/// source (a description), where a listing has no words to offer.
pub fn strip_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(MARKER_FOLDER_LIST) {
        let (before, after) = rest.split_at(start);
        out.push_str(before);
        let Some(end) = after.find(MARKER_END) else { return out };
        rest = after.split_at(end + MARKER_END.len()).1;
    }
    out.push_str(rest);
    out
}

/// Percent-encode the characters that would otherwise end a marker field or
/// the marker itself.
///
/// `|` and `=` separate fields and keys; `,` separates the comma grammar;
/// `<` and `>` are encoded because a value containing `-->` would truncate
/// the HTML comment the marker lives in, dropping everything after it. `%`
/// goes first so decoding is unambiguous.
pub fn marker_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '|' => out.push_str("%7C"),
            '=' => out.push_str("%3D"),
            ',' => out.push_str("%2C"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            _ => out.push(ch),
        }
    }
    out
}

/// Inverse of [`marker_encode`]. An unrecognised or truncated `%` escape is
/// left as written rather than dropped.
pub fn marker_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(byte as char);
                i += 3;
                continue;
            }
        }
        // `i` indexes a byte; push the whole char starting here.
        let ch = value.get(i..).and_then(|s| s.chars().next()).unwrap_or('%');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// The listing marker for a folder embed `inner` (the content of `![[…]]`,
/// `folder/|options`), or `None` unless its target names a folder, ending in
/// `/`. A web address that ends in `/` is a frame, not a folder. One lowering
/// for an embed in a body and for a hero's `from=`.
pub fn listing_marker(inner: &str, source_path: &str) -> Option<String> {
    let (target, _) = crate::resolve::embeds::split_embed_target(inner);
    if !target.ends_with('/') || crate::resolve::ext_kind::is_web_address(target) {
        return None;
    }
    let options = inner.split_once('|').map_or("", |(_, options)| options);
    let params = classify_folder_segments(options);
    let marker = emit_marker(target, source_path, &params);
    // A line holding only a comment is a block of raw HTML; text around the
    // marker keeps a lone number a paragraph, as it is inside a sentence.
    Some(if crate::page::listing_style::draws_block(params.style.as_deref()) { marker } else { format!("<span class=\"moss-count\">{marker}</span>") })
}

/// The `key=value|…` body of a marker, without its delimiters.
pub fn marker_body(marker: &str) -> Option<&str> {
    marker.strip_prefix(MARKER_FOLDER_LIST)?.strip_suffix(MARKER_END)
}

pub fn emit_marker(path: &str, from: &str, params: &FolderEmbedParams) -> String {
    let mut parts = vec![format!("path={}", path), format!("from={}", from)];
    if let Some(ref s) = params.style {
        parts.push(format!("style={}", s));
    }
    if let Some(ref d) = params.depth {
        parts.push(format!("depth={}", d));
    }
    if let Some(ref g) = params.group {
        parts.push(format!("group={}", marker_encode(g)));
    }
    if let Some(ref c) = params.covers {
        parts.push(format!("covers={}", c));
    }
    if let Some(ref w) = params.when {
        parts.push(format!("when={}", w));
    }
    for filter in &params.wheres {
        parts.push(format!("where={}", marker_encode(&format!("{}={}", filter.field, filter.value))));
    }
    if let Some(ref by) = params.by {
        parts.push(format!("by={}", marker_encode(by)));
    }
    if let Some(ref kind) = params.count {
        parts.push(format!("count={}", marker_encode(kind)));
    }
    if let Some(n) = params.pictures {
        parts.push(format!("pictures={}", n));
    }
    if params.marquee {
        parts.push("motion=marquee".to_string());
    }
    if params.skip_repeats {
        parts.push("repeat=none".to_string());
    }
    if params.no_dates {
        parts.push("dates=none".to_string());
    }
    if let Some(ref m) = params.more {
        parts.push(format!("more={}", marker_encode(m)));
    }
    if let Some(w) = params.placement.width {
        parts.push(format!("width={}", w));
    }
    if let Some(a) = params.placement.align {
        parts.push(format!(
            "align={}",
            match a {
                AlignSide::Left => "left",
                AlignSide::Right => "right",
            }
        ));
    }
    // `pct`, not `size`: `size=` is already taken by the static-index
    // iframe's own dimension token, which means something else.
    if let Some(ref pct) = params.placement.size {
        parts.push(format!("pct={}", pct));
    }
    if let Some(ref c) = params.caption {
        parts.push(format!("caption={}", marker_encode(c)));
    }
    if let Some(ref sz) = params.size {
        parts.push(format!("size={}", sz));
    }
    if let Some(n) = params.limit {
        parts.push(format!("limit={}", n));
    }
    if !params.unknown_keys.is_empty() {
        parts.push(format!("unknown={}", marker_encode(&params.unknown_keys.join(","))));
    }
    if params.lazy_cards {
        parts.push(LAZY_CARDS_TOKEN.to_string());
    }
    if params.scope_default_tree {
        parts.push("scope_default_tree".to_string());
    }
    if params.exclude_nav {
        parts.push("exclude_nav".to_string());
    }
    if let Some(s) = params.sort {
        parts.push(format!(
            "sort={}",
            match s {
                SortAxis::Date => "date",
                SortAxis::DateAsc => "date-asc",
                SortAxis::Order => "order",
                SortAxis::Title => "title",
            }
        ));
    }
    format!("{}{}{}", MARKER_FOLDER_LIST, parts.join("|"), MARKER_END)
}

#[cfg(test)]
#[path = "folder_list_tests.rs"]
mod tests;
