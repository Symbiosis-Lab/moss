//! Theme rules that style nothing: rules in `.moss/theme/**/*.css` whose
//! selectors match no element of any page in the last build.
//!
//! A theme rule keyed on a class the pages no longer carry fails silently: the
//! build succeeds and the page just looks different. This finds those by the
//! method UnCSS uses: strip what a static page cannot show (`:hover`,
//! `::before`), then run real selector matching against every built page. A
//! selector the matcher cannot parse, or one whose stripped form would be
//! wrong (a state inside `:not(…)`), counts as matching, so an unfamiliar
//! syntax is never reported as dead. A class moss's own site scripts add
//! (the open menu's `mobile-open`) and an ARIA state a script flips
//! (`aria-expanded`) are states too, stripped the same way.
//!
//! A script can add the class later (`classList.add("is-open")`). A rule that
//! matches nothing but names something a built script also mentions is
//! reported apart, as one that may apply once the script runs.
//!
//! A folder listing writes its markup only when it has entries, and `when:`
//! and drafts decide that on the day of the build. A rule that matches nothing
//! but whose every missing class is a listing class is reported apart too.
//!
//! A rule on a card part that also names where the card sits
//! (`.moss-grid .moss-card-title`) styles the cards of one route and misses
//! the same part drawn by another. Such a rule is reported with how many of
//! the part's elements it reaches.

use std::collections::BTreeSet;
use std::path::Path;

use scraper::{Html, Selector};

use crate::build::folder_embed::listing_markup::is_public_listing_name;
use moss_core::css::{compound_classes, compounds, ident_end, Compound, split_top_level, strip_comments, style_rules, syntax_chars};
use crate::cli::describe::css_query::mentions;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmatchedRule {
    /// Site-relative path of the stylesheet.
    pub path: String,
    pub line: usize,
    /// The rule's selector list as written.
    pub selector: String,
    /// Class, id and attribute names of the rule that a built script mentions.
    pub scripted: Vec<String>,
    /// Class names of the rule that a folder listing emits only when it has entries.
    pub listing: Vec<String>,
}

impl UnmatchedRule {
    /// No script or empty listing can explain the miss: the rule styles nothing.
    pub fn is_dead(&self) -> bool {
        self.scripted.is_empty() && self.listing.is_empty()
    }
}

/// A card rule that reaches some of the elements it styles but not all,
/// because it also names something outside the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialReach {
    pub path: String,
    pub line: usize,
    /// The one selector of the rule's list that falls short.
    pub selector: String,
    pub reached: usize,
    /// The elements the selector matches once what sits outside the card is dropped.
    pub carried: usize,
    /// Site-relative path of the first page with an element it misses.
    pub first_missed: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeRules {
    /// No built page to match against.
    NoBuild,
    Checked { pages: usize, unmatched: Vec<UnmatchedRule>, partial: Vec<PartialReach> },
}

/// At-rule blocks whose inner preludes are not selectors (a declaration
/// at-rule such as `@font-face` is one rule of its own, never a block).
pub(super) const NOT_SELECTOR_BLOCKS: &[&str] = &["keyframes"];

/// Pseudo-classes that depend on interaction or form state, which a built page
/// never has.
const STATE_PSEUDO_CLASSES: &[&str] = &[
    "active", "autofill", "checked", "default", "disabled", "enabled", "focus", "focus-visible", "focus-within",
    "fullscreen", "hover", "in-range", "indeterminate", "invalid", "link", "modal", "open", "out-of-range",
    "paused", "picture-in-picture", "placeholder-shown", "playing", "popover-open", "read-only", "read-write",
    "required", "optional", "target", "target-within", "user-invalid", "user-valid", "valid", "visited",
];

/// ARIA attributes a script flips as the reader interacts, so a built page
/// carries only their resting value. `aria-current` is not one: the build
/// writes it.
const STATE_ARIA: &[&str] = &["aria-checked", "aria-expanded", "aria-pressed", "aria-selected"];

/// Pseudo-elements CSS2 wrote with one colon.
const LEGACY_PSEUDO_ELEMENTS: &[&str] = &["before", "after", "first-line", "first-letter"];

/// A theme rule whose selectors have not matched any page read so far.
struct Pending {
    path: String,
    line: usize,
    selector: String,
    statics: Vec<Selector>,
    names: Vec<String>,
    /// Names inside the `:not(...)` groups that contain `:has(`.
    negated: Vec<String>,
}

/// A card rule's selector beside its form from the card inward, with the
/// counts so far.
struct Reach {
    found: PartialReach,
    full: Selector,
    from_card: Selector,
}

/// Check every theme stylesheet against the pages built into `site`.
pub fn check(sheets: &[(String, String)], site: &Path) -> ThemeRules {
    // moss keeps its site scripts under `_moss/`, which the page walk skips.
    let moss_scripts: Vec<String> = walkdir::WalkDir::new(site.join("_moss"))
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| matches!(e.path().extension().and_then(|x| x.to_str()), Some("js" | "mjs")))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .collect();
    let live_classes = classes_added(&moss_scripts);
    let mut pending: Vec<Pending> = Vec::new();
    let mut reach: Vec<Reach> = Vec::new();
    for (path, css) in sheets {
        for rule in style_rules(css) {
            let not_selectors = |c: &&str| NOT_SELECTOR_BLOCKS.iter().any(|b| c.to_ascii_lowercase().contains(b));
            if rule.conditions.iter().any(|c| not_selectors(c)) {
                continue;
            }
            let selector = strip_comments(&rule.prelude).split_whitespace().collect::<Vec<_>>().join(" ");
            let mut statics = Vec::new();
            let mut names_in = Vec::new();
            let mut negated = Vec::new();
            let mut unknown = false;
            let line = css[..rule.start].matches('\n').count() + 1;
            for one in split_top_level(&selector, ',') {
                let parse = |s: &str| live_form(s, &live_classes).and_then(|s| Selector::parse(&s).ok());
                let Some(full) = parse(one) else {
                    unknown = true;
                    continue;
                };
                if let Some(from_card) = from_card(one).as_deref().and_then(parse) {
                    let found = PartialReach { path: path.clone(), line, selector: one.to_string(), reached: 0, carried: 0, first_missed: String::new() };
                    reach.push(Reach { found, full: full.clone(), from_card });
                }
                statics.push(full);
                negated.extend(not_groups(one).into_iter().filter(|g| g.to_ascii_lowercase().contains(":has(")).flat_map(names));
                names_in.extend(names(&without_not(one)));
            }
            if unknown || statics.is_empty() {
                continue;
            }
            pending.push(Pending { path: path.clone(), line, selector, statics, names: names_in, negated });
        }
    }

    let inline_script = Selector::parse("script:not([src]):not([type]), script[type=module]:not([src]), script[type=\"text/javascript\"]:not([src])").expect("static selector");
    let mut pages = 0usize;
    let mut scripts: BTreeSet<String> = BTreeSet::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let every_element = Selector::parse("*").expect("static selector");
    for entry in site_files(site) {
        match entry.path().extension().and_then(|x| x.to_str()) {
            Some("html" | "htm") => {
                let Some(page) = built_page(&entry) else { continue };
                pages += 1;
                scripts.extend(page.select(&inline_script).map(|s| s.text().collect::<String>()));
                for el in page.select(&every_element) {
                    let el = el.value();
                    seen.extend(el.classes().map(|c| format!(".{c}")));
                    seen.extend(el.id().map(|i| format!("#{i}")));
                    seen.extend(el.attrs().map(|(k, _)| format!("[{k}")));
                }
                pending.retain(|rule| !rule.statics.iter().any(|s| page.select(s).next().is_some()));
                for r in &mut reach {
                    let (carried, reached) = (page.select(&r.from_card).count(), page.select(&r.full).count());
                    if reached < carried && r.found.first_missed.is_empty() {
                        r.found.first_missed = moss_core::slug::slashed(entry.path().strip_prefix(site).unwrap_or(entry.path()));
                    }
                    r.found.carried += carried;
                    r.found.reached += reached;
                }
            }
            Some("js" | "mjs") => scripts.extend(std::fs::read_to_string(entry.path())),
            _ => {}
        }
    }
    if pages == 0 {
        return ThemeRules::NoBuild;
    }
    scripts.extend(moss_scripts);

    let scripts = scripts.into_iter().collect::<Vec<_>>().join("\n");
    let unmatched = pending
        .into_iter()
        .map(|rule| {
            let mut scripted: Vec<String> = rule.names.iter().map(|n| &n[1..]).filter(|n| script_mentions(&scripts, n)).map(str::to_string).collect();
            scripted.sort();
            scripted.dedup();
            let mut missing: Vec<String> = rule.names.into_iter().filter(|n| !seen.contains(n)).collect();
            missing.sort();
            missing.dedup();
            let is_listing = |n: &String| is_public_listing_name(n.as_bytes()[0] as char, &n[1..]);
            // `:not(:has(...))` is how a rule styles an empty listing, so a listing name there means it applies on a day the listing is empty.
            let negated = rule.negated.iter().filter(|n| is_listing(n));
            let mut listing: Vec<String> = if missing.iter().all(is_listing) { missing.iter().chain(negated).map(|n| n[1..].to_string()).collect() } else { Vec::new() };
            listing.sort();
            listing.dedup();
            UnmatchedRule { path: rule.path, line: rule.line, selector: rule.selector, scripted, listing }
        })
        .collect();
    let partial = reach.into_iter().map(|r| r.found).filter(|f| 0 < f.reached && f.reached < f.carried).collect();
    ThemeRules::Checked { pages, unmatched, partial }
}

/// `selector` from its first compound that names a card class, when its
/// subject is a card or a card part and something outside the card precedes
/// it: `.moss-card .moss-card-title` for `.moss-grid .moss-card .moss-card-title`.
fn from_card(selector: &str) -> Option<String> {
    let selector = selector.trim();
    let parts = compounds(selector);
    let is_card = |part: &Compound| compound_classes(part.text).iter().any(|c| c == "moss-card" || c.starts_with("moss-card-"));
    let first = parts.iter().position(is_card)?;
    (is_card(parts.last()?) && first > 0).then(|| selector.get(parts[first].start..).unwrap_or_default().to_string())
}

/// Every file of a built site outside `_moss/`, where moss keeps its own assets.
pub(super) fn site_files(site: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    walkdir::WalkDir::new(site)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || e.file_name() != "_moss")
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
}

/// A built page, parsed, or `None` for another file or a redirect stub.
pub(super) fn built_page(entry: &walkdir::DirEntry) -> Option<Html> {
    static REDIRECT: std::sync::LazyLock<Selector> = std::sync::LazyLock::new(|| Selector::parse("meta[http-equiv=refresh i]").expect("static selector"));
    if !matches!(entry.path().extension().and_then(|x| x.to_str()), Some("html" | "htm")) {
        return None;
    }
    let page = Html::parse_document(&std::fs::read_to_string(entry.path()).ok()?);
    page.select(&REDIRECT).next().is_none().then_some(page)
}

/// The class names `scripts` pass as string literals to `classList.add` or
/// `classList.toggle`.
fn classes_added(scripts: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for js in scripts {
        for call in ["classList.add(", "classList.toggle("] {
            for (at, _) in js.match_indices(call) {
                let args = js.get(at + call.len()..).unwrap_or_default();
                let args = args.split(')').next().unwrap_or_default();
                for arg in args.split(',') {
                    let arg = arg.trim();
                    match arg.chars().next() {
                        Some(q @ ('"' | '\'')) if arg.len() > 1 && arg.ends_with(q) => {
                            out.insert(arg.get(1..arg.len() - 1).unwrap_or_default().to_string());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    out
}

/// Whether a script names `name`, counting `data-foo-bar` as `dataset.fooBar`.
fn script_mentions(scripts: &str, name: &str) -> bool {
    if mentions(scripts, name) {
        return true;
    }
    let Some(rest) = name.strip_prefix("data-") else { return false };
    let mut camel = String::new();
    let mut upper = false;
    for c in rest.chars() {
        if c == '-' {
            upper = true;
        } else if upper {
            camel.extend(c.to_uppercase());
            upper = false;
        } else {
            camel.push(c);
        }
    }
    !camel.is_empty() && mentions(scripts, &format!("dataset.{camel}"))
}

/// Where the identifier starting at `chars[from]` ends.
/// `selector` with its pseudo-elements and state pseudo-classes removed, so
/// it matches whatever element the rule could ever style. A compound left
/// empty becomes `*`. `None` when a state sits inside a functional
/// pseudo-class (`:not(:hover)`), whose stripped form would match differently.
pub(super) fn static_form(selector: &str) -> Option<String> {
    live_form(selector, &BTreeSet::new())
}

/// [`static_form`] that also removes `live_classes`, the classes moss's own
/// scripts add at runtime (the open phone menu's `mobile-open`).
fn live_form(selector: &str, live_classes: &BTreeSet<String>) -> Option<String> {
    let chars: Vec<char> = selector.chars().collect();
    let mut cut: Vec<(usize, usize)> = Vec::new();
    let mut nested_state = false;
    syntax_chars(&chars, |i, c, depth| {
        if c == '.' || c == '[' {
            let end = ident_end(&chars, i + 1);
            let name = chars[i + 1..end].iter().collect::<String>();
            let state = if c == '.' { live_classes.contains(&name) } else { STATE_ARIA.contains(&name.to_ascii_lowercase().as_str()) };
            if !state {
                return None;
            }
            if depth > 0 {
                nested_state = true;
            }
            let end = if c == '.' { end } else { attribute_end(&chars, end) };
            cut.push((i, end));
            return None;
        }
        if c != ':' {
            return None;
        }
        let double = chars.get(i + 1) == Some(&':');
        let name_from = i + if double { 2 } else { 1 };
        let mut end = ident_end(&chars, name_from);
        let name = chars[name_from..end].iter().collect::<String>().to_ascii_lowercase();
        if !(double || LEGACY_PSEUDO_ELEMENTS.contains(&name.as_str()) || STATE_PSEUDO_CLASSES.contains(&name.as_str())) {
            return None;
        }
        if depth > 0 {
            nested_state = true;
        }
        if chars.get(end) == Some(&'(') {
            let mut open = 0;
            while end < chars.len() {
                match chars[end] {
                    '(' => open += 1,
                    ')' => open -= 1,
                    _ => {}
                }
                end += 1;
                if open == 0 {
                    break;
                }
            }
        }
        cut.push((i, end));
        Some(end)
    });
    if nested_state {
        return None;
    }
    let mut out = String::new();
    let mut at = 0;
    for (from, to) in cut {
        out.extend(&chars[at..from]);
        let starts = out.is_empty() || out.ends_with(|c: char| c.is_whitespace() || ">+~".contains(c));
        let ends = to >= chars.len() || chars[to].is_whitespace() || ">+~".contains(chars[to]);
        if starts && ends {
            out.push('*');
        }
        at = to;
    }
    out.extend(&chars[at..]);
    Some(out.trim().to_string())
}

/// One past the `]` that closes the attribute selector whose name ends at `from`.
fn attribute_end(chars: &[char], from: usize) -> usize {
    let mut quote = None;
    let mut i = from;
    while i < chars.len() {
        match (quote, chars[i]) {
            (_, '\\') => i += 1,
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(chars[i]),
            (None, ']') => return i + 1,
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

/// Byte spans of the `:not(...)` groups of `selector`.
fn not_spans(selector: &str) -> Vec<(usize, usize)> {
    let lower = selector.to_ascii_lowercase();
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find(":not(") {
        let at = from + found;
        let mut open = 0;
        let mut end = selector.len();
        for (i, c) in selector[at..].char_indices() {
            match c {
                '(' => open += 1,
                ')' => {
                    open -= 1;
                    if open == 0 {
                        end = at + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        spans.push((at, end));
        from = end;
    }
    spans
}

/// The `:not(...)` groups of `selector`.
fn not_groups(selector: &str) -> Vec<&str> {
    not_spans(selector).into_iter().map(|(a, b)| &selector[a..b]).collect()
}

/// `selector` without its `:not(...)` groups, whose names no element needs.
fn without_not(selector: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (from, to) in not_spans(selector) {
        out.push_str(&selector[at..from]);
        at = to;
    }
    out.push_str(&selector[at..]);
    out
}

/// The class, id and attribute names a selector mentions, each led by its
/// kind: `.class`, `#id`, `[attribute`.
pub(super) fn names(selector: &str) -> Vec<String> {
    let chars: Vec<char> = selector.chars().collect();
    let mut out = Vec::new();
    syntax_chars(&chars, |i, c, _| {
        if !matches!(c, '.' | '#' | '[') {
            return None;
        }
        let end = ident_end(&chars, i + 1);
        if end > i + 1 {
            let name: String = chars[i + 1..end].iter().collect();
            out.push(if c == '[' { format!("[{}", name.to_ascii_lowercase()) } else { format!("{c}{name}") });
        }
        None
    });
    out
}

#[cfg(test)]
#[path = "theme_rules_tests.rs"]
mod tests;
