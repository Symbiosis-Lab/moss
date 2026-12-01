//! Theme rules that style a block by where it sits among the page's blocks.
//!
//! A block's look should follow what it is (its element, a moss class, the
//! container its author put it in), so that moving a section keeps every
//! block looking the same. A rule that reads a block's position
//! (`:first-of-type`, `+`, `:has(+ …)`) or places it by a grid line number
//! breaks that when the block is a child of the page body (`article.container`
//! or `footer.container`). Order inside one block, such as a list's last row,
//! moves with the block and is fine.
//!
//! One exception: a rule that sets only the seam between two blocks (the
//! space and the line between them, `seam-properties.txt`) may read a
//! neighbour, as `p + p { margin-top: … }` does.
//!
//! The build warns on the cases the selector alone settles ([`Hit::certain`]);
//! `moss doctor --surface` matches the rest against built pages.

use std::sync::LazyLock;

use super::{split_top_level, syntax_chars, StyleRule};

/// The seam properties, one per line of `seam-properties.txt`, which the
/// reorder render gate reads too.
pub(crate) static SEAM_PROPERTIES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    include_str!("seam-properties.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
});

/// The padding that sits against a seam, with the border properties of the
/// same side: padding there is a seam only when the rule also removes that border.
const PADDED_SIDES: &[(&[&str], &[&str])] = &[
    (&["padding-block-start", "padding-top"], &["border-block-start", "border-block-start-width", "border-block-start-style", "border-top", "border-top-width", "border-top-style"]),
    (&["padding-block-end", "padding-bottom"], &["border-block-end", "border-block-end-width", "border-block-end-style", "border-bottom", "border-bottom-width", "border-bottom-style"]),
];

/// Whether a rule's declarations set only the seam between two blocks: the
/// margins and borders of `seam-properties.txt`, and padding on a side whose
/// border the same rule sets to 0 or none. The all-sides `padding` is never seam.
pub(crate) fn sets_only_seam(declarations: &[(String, String)]) -> bool {
    let removes = |names: &[&str]| declarations.iter().any(|(p, v)| names.contains(&p.as_str()) && v.split_whitespace().any(|w| matches!(w, "0" | "0px" | "none")));
    declarations.iter().all(|(p, _)| {
        SEAM_PROPERTIES.contains(&p.as_str()) || PADDED_SIDES.iter().any(|(padding, border)| padding.contains(&p.as_str()) && removes(border))
    })
}

/// Pseudo-classes that read an element's position among its siblings.
const POSITION: &[&str] = &[
    "first-child", "last-child", "only-child", "nth-child", "nth-last-child",
    "first-of-type", "last-of-type", "only-of-type", "nth-of-type", "nth-last-of-type",
];

/// Functional pseudo-classes whose argument is a selector about the element itself.
const SELF_FUNCTIONS: &[&str] = &["is", "where", "not", "matches", "any", "-webkit-any"];

/// One compound of a complex selector and the combinator before it: `' '`,
/// `'>'`, `'+'` or `'~'`, and `None` for a leading compound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Compound<'s> {
    pub combinator: Option<char>,
    pub text: &'s str,
}

/// `selector` split into its compounds, outside parentheses, brackets and quotes.
// Every slice is taken at a char index from `char_indices`.
#[allow(clippy::string_slice)]
pub(crate) fn compounds(selector: &str) -> Vec<Compound<'_>> {
    let indices: Vec<(usize, char)> = selector.char_indices().collect();
    let chars: Vec<char> = indices.iter().map(|(_, c)| *c).collect();
    let mut out = Vec::new();
    let (mut start, mut combinator) = (None::<usize>, None::<char>);
    fn close<'s>(selector: &'s str, out: &mut Vec<Compound<'s>>, start: &mut Option<usize>, combinator: &mut Option<char>, end: usize) {
        if let Some(from) = start.take() {
            out.push(Compound { combinator: combinator.take(), text: selector[from..end].trim() });
        }
    }
    syntax_chars(&chars, |i, c, depth| {
        let at = indices[i].0;
        if depth == 0 && (c.is_whitespace() || matches!(c, '>' | '+' | '~')) {
            let had = start.is_some() || !out.is_empty();
            close(selector, &mut out, &mut start, &mut combinator, at);
            if matches!(c, '>' | '+' | '~') {
                combinator = Some(c);
            } else if had && combinator.is_none() {
                combinator = Some(' ');
            }
        } else if start.is_none() {
            start = Some(at);
        }
        None
    });
    close(selector, &mut out, &mut start, &mut combinator, selector.len());
    out
}

/// The element a compound names, lowercased, or `""` for none (`.x`, `*`).
pub(crate) fn element_of(compound: &str) -> String {
    compound.chars().take_while(|c| c.is_alphanumeric() || *c == '-').collect::<String>().to_ascii_lowercase()
}

/// Whose position a construct reads, from the compound's own element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The element's own place among its siblings: a body block when its parent
    /// is the page body.
    Itself,
    /// The places of its children: body blocks when it is the page body.
    Children,
}

/// One selector of a rule that styles by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hit {
    /// The one selector, as the rule's selector list holds it.
    pub selector: String,
    /// How many compounds of it lead up to the one whose position is read.
    pub compounds: usize,
    pub reach: Reach,
    /// The selector alone shows a body block's position is read: the build
    /// warns on these.
    pub certain: bool,
}

impl Hit {
    /// The selector up to the compound whose position is read.
    pub(crate) fn prefix(&self) -> String {
        compounds(&self.selector).iter().take(self.compounds).enumerate().map(|(i, c)| match c.combinator {
            Some(' ') | None if i == 0 => c.text.to_string(),
            Some(' ') | None => format!(" {}", c.text),
            Some(comb) => format!(" {comb} {}", c.text),
        }).collect()
    }
}

/// A warning for each selector the selector alone shows reads a body block's
/// position, the certain subset of what `moss doctor --surface` reports.
pub(crate) fn lint(stripped: &str, warnings: &mut Vec<String>) {
    for hit in super::style_rules(stripped).iter().flat_map(hits).filter(|h| h.certain) {
        warnings.push(format!(
            "theme selector `{}` styles a block by its place among the page's blocks, so moving content changes its look; key it on what the block is, or put the blocks in a :::grid",
            hit.selector
        ));
    }
}

/// The selectors of `rule` that style a block by its position, or none when the
/// rule sets only seam properties.
pub(crate) fn hits(rule: &StyleRule<'_>) -> Vec<Hit> {
    let declarations = rule.declarations();
    let placed = declarations.iter().any(|(p, v)| places_by_number(p, v));
    if !placed && sets_only_seam(&declarations) {
        return Vec::new();
    }
    split_top_level(&rule.prelude, ',')
        .into_iter()
        .filter_map(|selector| {
            let parts = compounds(selector);
            let found = parts.iter().enumerate().find_map(|(k, c)| {
                let sibling = matches!(c.combinator, Some('+' | '~')).then_some(Reach::Itself);
                sibling.or_else(|| reads_position(c.text)).map(|reach| (k, reach))
            });
            let found = found.or_else(|| placed.then(|| Some((parts.len().checked_sub(1)?, Reach::Itself))).flatten())?;
            let (k, reach) = found;
            let certain = match reach {
                Reach::Children => is_body(parts[k].text),
                Reach::Itself => parent_of(&parts, k).is_some_and(|p| is_body(parts[p].text)),
            };
            Some(Hit { selector: selector.to_string(), compounds: k + 1, reach, certain })
        })
        .collect()
}

/// The compound naming the parent of compound `k`'s element, when a child
/// combinator says so: `article > p + h2` gives `article` for `h2`.
fn parent_of(parts: &[Compound<'_>], mut k: usize) -> Option<usize> {
    while k > 0 && matches!(parts[k].combinator, Some('+' | '~')) {
        k -= 1;
    }
    (k > 0 && parts[k].combinator == Some('>')).then(|| k - 1)
}

/// Whether a compound names the page body: any `article`, or `footer.container`.
fn is_body(compound: &str) -> bool {
    match element_of(compound).as_str() {
        "article" => true,
        "footer" => super::count_complete_class(compound, ".container") > 0,
        _ => false,
    }
}

/// Whether a compound reads a position, and whose: a position pseudo-class,
/// also inside `:is()` and its kin, or a `:has()` that reads its element's
/// siblings or children.
// Every slice is taken at a char index from `char_indices`.
#[allow(clippy::string_slice)]
fn reads_position(compound: &str) -> Option<Reach> {
    let indices: Vec<(usize, char)> = compound.char_indices().collect();
    let chars: Vec<char> = indices.iter().map(|(_, c)| *c).collect();
    let mut found: Option<Reach> = None;
    syntax_chars(&chars, |i, c, depth| {
        if c != ':' || depth != 0 || found == Some(Reach::Itself) {
            return None;
        }
        let name_from = i + 1 + usize::from(chars.get(i + 1) == Some(&':'));
        let name_end = (name_from..chars.len()).find(|&j| !(chars[j].is_alphanumeric() || chars[j] == '-')).unwrap_or(chars.len());
        let name = chars[name_from..name_end].iter().collect::<String>().to_ascii_lowercase();
        let reach = if POSITION.contains(&name.as_str()) {
            Some(Reach::Itself)
        } else if chars.get(name_end) == Some(&'(') && (name == "has" || SELF_FUNCTIONS.contains(&name.as_str())) {
            let close = argument_end(&chars, name_end);
            let arg = &compound[indices[name_end].0 + 1..indices.get(close).map_or(compound.len(), |x| x.0)];
            let each = split_top_level(arg, ',').into_iter().filter_map(|one| if name == "has" { has_reach(one) } else { self_reach(one) });
            each.min_by_key(|r| *r != Reach::Itself)
        } else {
            None
        };
        found = match (found, reach) {
            (Some(Reach::Itself), _) | (_, Some(Reach::Itself)) => Some(Reach::Itself),
            (a, b) => a.or(b),
        };
        None
    });
    found
}

/// Index of the `)` closing the parenthesis at `open`, or the end.
fn argument_end(chars: &[char], open: usize) -> usize {
    let mut depth = 0;
    for (j, c) in chars.iter().enumerate().skip(open) {
        depth += i32::from(*c == '(') - i32::from(*c == ')');
        if depth == 0 {
            return j;
        }
    }
    chars.len()
}

/// Inside `:is()`: any position read anywhere is about the element itself,
/// save a `:has()` on its last compound, which keeps its own reach.
fn self_reach(selector: &str) -> Option<Reach> {
    let parts = compounds(selector);
    let last = parts.len().checked_sub(1)?;
    parts.iter().enumerate().find_map(|(k, c)| {
        if matches!(c.combinator, Some('+' | '~')) {
            return Some(Reach::Itself);
        }
        reads_position(c.text).map(|r| if k == last { r } else { Reach::Itself })
    })
}

/// Inside `:has()`: `+ x` and `~ x` read the element's siblings; a run of
/// children (`> x`, `> x + y`, or a descendant `x`) read with a position reads
/// its children. Deeper relations are order inside one child.
fn has_reach(relative: &str) -> Option<Reach> {
    let parts = compounds(relative);
    let first = parts.first()?;
    if matches!(first.combinator, Some('+' | '~')) {
        return Some(Reach::Itself);
    }
    let run = 1 + parts.iter().skip(1).take_while(|c| matches!(c.combinator, Some('+' | '~'))).count();
    let positioned = run > 1 || parts.iter().take(run).any(|c| reads_position(c.text).is_some());
    positioned.then_some(Reach::Children)
}

/// Whether a declaration places its element by a grid line number or an
/// `order` other than 0. `1 / -1` (the full row) and `span N` do not.
fn places_by_number(property: &str, value: &str) -> bool {
    match property {
        "order" => value.trim().parse::<i32>().is_ok_and(|n| n != 0),
        "grid-row" | "grid-column" | "grid-area" | "grid-row-start" | "grid-row-end" | "grid-column-start" | "grid-column-end" => {
            if value.split_whitespace().collect::<String>() == "1/-1" {
                return false;
            }
            let words: Vec<&str> = value.split(|c: char| c.is_whitespace() || c == '/').filter(|w| !w.is_empty()).collect();
            words.iter().enumerate().any(|(i, w)| w.parse::<i32>().is_ok() && (i == 0 || !words[i - 1].eq_ignore_ascii_case("span")))
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
