//! Reading a stylesheet without a CSS parser: comments, strings, rules and
//! selector lists sliced out of the source, and which moss decorations a
//! theme takes over.

use std::borrow::Cow;

/// A moss default painted where a theme's own rule for its element does not
/// reach: a pseudo-element, a descendant or a state. It ships only while the
/// theme leaves that element alone, so a theme that styles the element owns
/// all of it. A default on the element's own box (a blockquote's rule, a
/// code span's ground) is not one: a theme rule overrides it property by
/// property.
pub struct Decoration {
    pub name: &'static str,
    /// A tag (`hr`) or one class (`.moss-card`), matched by [`styles_subject`].
    pub subject: &'static str,
    pub source: &'static str,
}

pub const DIVIDER: Decoration = Decoration { name: "divider", subject: "hr", source: include_str!("css/divider.css") };
pub const CARD_DECORATION: Decoration = Decoration { name: "card-decoration", subject: ".moss-card", source: include_str!("css/card-decoration.css") };

pub const DECORATIONS: &[Decoration] = &[DIVIDER, CARD_DECORATION];

/// The [`DECORATIONS`] a theme takes over, one bit per row. The default takes
/// none, so every decoration ships.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ThemeTakes(u8);

const _: () = assert!(DECORATIONS.len() <= u8::BITS as usize, "ThemeTakes holds one bit per decoration");

impl ThemeTakes {
    /// For a stylesheet that carries no decoration.
    pub const ALL: Self = Self(u8::MAX);

    pub fn of(theme_css: Option<&str>) -> Self {
        let Some(css) = theme_css else { return Self::default() };
        Self(DECORATIONS.iter().enumerate().filter(|(_, d)| styles_subject(css, d.subject)).fold(0, |bits, (i, _)| bits | 1 << i))
    }

    /// Whether `decoration` still ships.
    pub fn keeps(self, decoration: &Decoration) -> bool {
        DECORATIONS.iter().position(|d| d.name == decoration.name).is_some_and(|i| self.0 & 1 << i == 0)
    }
}

/// The preview's stylesheet: moss's core, each decoration the theme leaves to
/// it, then the theme.
pub fn page_css(core: &str, theme_css: &str) -> String {
    let takes = ThemeTakes::of(Some(theme_css));
    let mut css = core.to_string();
    for d in DECORATIONS.iter().filter(|d| takes.keeps(d)) {
        css.push('\n');
        css.push_str(d.source);
    }
    css.push('\n');
    css.push_str(theme_css);
    css
}

/// Whether some rule of `css` styles `subject`, a tag or one class: the last
/// compound of one of its selectors names it, as `hr::before`,
/// `article > hr:has(+ h2)` and `.moss-cards[data-layout=list] .moss-card:hover`
/// do. `.moss-card-title` and `.x:has(.moss-card)` name other subjects.
pub fn styles_subject(css: &str, subject: &str) -> bool {
    let stripped = strip_comments(css);
    style_rules(&stripped)
        .iter()
        .flat_map(|rule| split_top_level(&rule.prelude, ','))
        .any(|selector| {
            // The last compound names the element the selector styles.
            compounds(selector.trim()).last().is_some_and(|last| compound_names(last.text, subject))
        })
}

/// One compound of a complex selector and the combinator before it: `' '`,
/// `'>'`, `'+'` or `'~'`, and `None` for a leading compound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compound<'s> {
    pub combinator: Option<char>,
    pub text: &'s str,
    /// Byte offset of `text` in the selector.
    pub start: usize,
}

/// `selector` split into its compounds, outside parentheses, brackets and quotes.
// Every slice is taken at a char index from `char_indices`.
#[allow(clippy::string_slice)]
pub fn compounds(selector: &str) -> Vec<Compound<'_>> {
    let indices: Vec<(usize, char)> = selector.char_indices().collect();
    let chars: Vec<char> = indices.iter().map(|(_, c)| *c).collect();
    let mut out = Vec::new();
    let (mut start, mut combinator) = (None::<usize>, None::<char>);
    fn close<'s>(selector: &'s str, out: &mut Vec<Compound<'s>>, start: &mut Option<usize>, combinator: &mut Option<char>, end: usize) {
        if let Some(from) = start.take() {
            out.push(Compound { combinator: combinator.take(), text: selector[from..end].trim(), start: from });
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

/// Whether the compound selector `compound` names `subject`: its type, or a
/// class outside any parentheses.
fn compound_names(compound: &str, subject: &str) -> bool {
    match subject.strip_prefix('.') {
        Some(class) => compound_classes(compound).iter().any(|c| c == class),
        None => ident_at(&compound.chars().collect::<Vec<_>>(), 0).eq_ignore_ascii_case(subject),
    }
}

/// The classes a compound selector names outside any parentheses or brackets:
/// `moss-card` in `.moss-card:has(.moss-card-cover)`.
pub fn compound_classes(compound: &str) -> Vec<String> {
    let chars: Vec<char> = compound.chars().collect();
    let mut classes = Vec::new();
    syntax_chars(&chars, |i, c, depth| {
        if depth == 0 && c == '.' {
            classes.push(ident_at(&chars, i + 1));
        }
        None
    });
    classes
}

fn ident_at(chars: &[char], from: usize) -> String {
    chars.get(from..ident_end(chars, from)).unwrap_or_default().iter().collect()
}

/// Where the identifier starting at `from` ends.
pub fn ident_end(chars: &[char], from: usize) -> usize {
    from + chars.get(from..).unwrap_or_default().iter().take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).count()
}

/// Strip `/* ... */` block comments from CSS. CSS has no `//` line comments.
pub fn strip_comments(css: &str) -> String {
    let b = css.as_bytes();
    let (mut out, mut copied, mut i) = (String::with_capacity(css.len()), 0, 0);
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                out.push_str(css.get(copied..i).unwrap_or_default());
                i = comment_end(b, i);
                copied = i;
            }
            q @ (b'"' | b'\'') => i = (string_end(b, i, q) + 1).min(b.len()),
            _ => i += 1,
        }
    }
    out.push_str(css.get(copied..).unwrap_or_default());
    out
}

/// One past the `*/` closing the comment that opens at `start`, or the end.
/// Every CSS reader here steps over comments and quoted strings with this and
/// [`string_end`], so a `/*` inside a string (`url("a/*b")`) opens no comment.
pub fn comment_end(b: &[u8], start: usize) -> usize {
    b[start + 2..].windows(2).position(|w| w == b"*/").map_or(b.len(), |p| start + 2 + p + 2)
}

/// Index of the quote closing the string that opens at `start`, or the end.
pub fn string_end(b: &[u8], start: usize, quote: u8) -> usize {
    let mut j = start + 1;
    while j < b.len() && b[j] != quote {
        j += if b[j] == b'\\' { 2 } else { 1 };
    }
    j.min(b.len())
}

/// A declaration block's `property: value` pairs, split on `;` outside
/// parentheses and quotes (`url(data:…;…)` stays one value). A property is
/// lowercased unless it is a custom one; `!important` is dropped.
pub fn declarations(block: &str) -> Vec<(String, String)> {
    declarations_with_priority(block).map(|(name, value, _)| (name, value)).collect()
}

/// Like [`declarations`], retaining whether each declaration has priority.
pub fn declarations_with_priority(block: &str) -> impl Iterator<Item = (String, String, bool)> + '_ {
    split_top_level(block, ';')
        .into_iter()
        .filter_map(|d| d.split_once(':'))
        .map(|(p, v)| {
            let p = p.trim();
            let p = if p.starts_with("--") { p.to_string() } else { p.to_ascii_lowercase() };
            let v = v.trim();
            let value = v.trim_end_matches("!important");
            (p, value.trim().to_string(), value != v)
        })
}

/// One style rule of a stylesheet, with the context needed to reproduce its effect.
/// A rule nested inside another is yielded on its own, after its parent.
pub struct StyleRule<'a> {
    /// The `@media`/`@supports`/`@layer` conditions the rule sits inside,
    /// outermost first. Without these a copied rule silently applies at every
    /// width — the single most common way a theme override goes wrong.
    pub conditions: Vec<&'a str>,
    /// The comment block immediately above the rule, if any.
    pub comment: Option<&'a str>,
    /// The selector list, trimmed. A nested rule's reads each `&`, or the
    /// parent it implies, as `:is(<parent>)`.
    pub prelude: Cow<'a, str>,
    /// Selector list plus declaration block, verbatim, nested rules included.
    pub rule: &'a str,
    /// Byte offset of the selector list in the sheet.
    pub start: usize,
    /// Whether the rule sits inside another style rule, whose `rule` holds it.
    pub nested: bool,
}

/// At-rules whose block holds declarations, not rules: each is one rule, its
/// at-keyword the prelude.
const DECLARATION_AT_RULES: &[&str] = &["@font-face", "@page", "@property", "@counter-style", "@font-palette-values"];

fn is_declaration_at_rule(prelude: &str) -> bool {
    let keyword = prelude.split(|c: char| c.is_whitespace() || c == '{').next().unwrap_or_default();
    DECLARATION_AT_RULES.iter().any(|k| keyword.eq_ignore_ascii_case(k))
}

/// Calls `visit(i, c, depth)` for each char of `chars` outside quotes and
/// escapes, where `depth` counts the parentheses and brackets open before it.
/// A `Some(next)` from `visit` resumes the walk at `next`.
pub fn syntax_chars(chars: &[char], mut visit: impl FnMut(usize, char, i32) -> Option<usize>) {
    let (mut i, mut depth, mut quote) = (0usize, 0i32, None::<char>);
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, c) => {
                let at = depth;
                match c {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
                if let Some(next) = visit(i, c, at) {
                    i = next;
                    continue;
                }
            }
        }
        i += 1;
    }
}

/// `list` split on `sep` outside parentheses, brackets and quotes, each part
/// trimmed and empty ones dropped: a selector list on `,`, a declaration block
/// on `;`, a font stack on `,`.
pub fn split_top_level(list: &str, sep: char) -> Vec<&str> {
    let chars: Vec<(usize, char)> = list.char_indices().collect();
    let plain: Vec<char> = chars.iter().map(|(_, c)| *c).collect();
    let mut cuts = Vec::new();
    syntax_chars(&plain, |i, c, depth| {
        if c == sep && depth == 0 {
            cuts.push(chars[i].0);
        }
        None
    });
    let mut out = Vec::new();
    let mut from = 0;
    for cut in cuts {
        out.push(list.get(from..cut).unwrap_or_default().trim());
        from = cut + sep.len_utf8();
    }
    out.push(list.get(from..).unwrap_or_default().trim());
    out.retain(|s| !s.is_empty());
    out
}

impl StyleRule<'_> {
    /// The rule's declarations (see [`declarations`]).
    pub fn declarations(&self) -> Vec<(String, String)> {
        declarations(&self.declaration_block())
    }

    /// The rule's own block, excluding nested rules and preserving priorities.
    pub fn declaration_block(&self) -> String {
        let block = self.rule.split_once('{').map_or("", |(_, block)| block);
        without_nested_rules(block.strip_suffix('}').unwrap_or(block))
    }
}

/// A declaration block with every nested rule (its prelude and its block) cut out.
// Every slice is taken at an ASCII delimiter or at the end, so at a char boundary.
#[allow(clippy::string_slice)]
fn without_nested_rules(block: &str) -> String {
    let b = block.as_bytes();
    let (mut out, mut copied, mut statement, mut i) = (String::new(), 0, 0, 0);
    while i < b.len() {
        i = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => comment_end(b, i),
            q @ (b'"' | b'\'') => string_end(b, i, q) + 1,
            b';' => {
                statement = i + 1;
                i + 1
            }
            b'{' => {
                out.push_str(&block[copied..statement]);
                let end = block_end(b, i + 1);
                (copied, statement) = (end, end);
                end
            }
            _ => i + 1,
        }
        .min(b.len());
    }
    out.push_str(&block[copied..]);
    out
}

/// One past the `}` that closes a block whose body starts at `from`, or the end.
fn block_end(b: &[u8], from: usize) -> usize {
    let (mut depth, mut i) = (1, from);
    while i < b.len() && depth > 0 {
        i = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => comment_end(b, i),
            q @ (b'"' | b'\'') => string_end(b, i, q) + 1,
            c => {
                depth += i32::from(c == b'{') - i32::from(c == b'}');
                i + 1
            }
        };
    }
    i.min(b.len())
}

/// A nested rule's selector list against its parent's: each `&` is the
/// parent, and a selector without one sits under it.
fn resolve_nesting<'a>(prelude: &'a str, parent: &str) -> Cow<'a, str> {
    let parent = format!(":is({parent})");
    let each: Vec<String> = split_top_level(prelude, ',')
        .into_iter()
        .map(|one| if one.contains('&') { one.replace('&', &parent) } else { format!("{parent} {one}") })
        .collect();
    Cow::Owned(each.join(", "))
}

/// Every style rule of a stylesheet, nested ones included, with the at-rule
/// conditions around it, sliced from the source rather than parsed, so its
/// comments survive.
// Every slice is taken at an ASCII delimiter or at the end, never inside a
// multi-byte character, so none can panic.
#[allow(clippy::string_slice)]
pub fn style_rules<'a>(css: &'a str) -> Vec<StyleRule<'a>> {
    let mut out: Vec<StyleRule<'a>> = Vec::new();
    let bytes = css.as_bytes();
    // Open blocks, innermost last: each at-rule's prelude (`@media (max-width:
    // 32rem)`), and the rule in `out` whose span closes with the block.
    let mut open: Vec<(Option<&'a str>, Option<usize>)> = Vec::new();
    // Start of the current prelude — selector list or at-rule header.
    let mut prelude_start = 0usize;
    // End of the last comment block seen at the current position, and its span.
    let mut pending_comment: Option<&'a str> = None;
    let mut i = 0usize;

    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let start = i;
                i = comment_end(bytes, i);
                // Only a comment sitting alone above a rule is context for it.
                // One trailing a declaration (`.a { … } /* note */`) belongs to
                // the line it is on, and hoisting it above the next rule would
                // put unrelated prose in front of half the output. The tell is
                // a newline between the previous `}` and the comment.
                // A comment inside a selector list stays where it is.
                let gap = &css[prelude_start..start];
                if gap.trim().is_empty() {
                    pending_comment = (prelude_start == 0 || gap.contains('\n')).then(|| css[start..i].trim_end());
                    prelude_start = i;
                }
            }
            b'{' => {
                let prelude = css[prelude_start..i].trim();
                let rule_start = prelude_start + (css[prelude_start..].len() - css[prelude_start..].trim_start().len());
                let conditions: Vec<&'a str> = open.iter().filter_map(|(at, _)| *at).collect();
                // The innermost style rule: a rule inside it is nested, and an
                // at-rule inside it holds declarations for it.
                let parent = open.iter().rev().find_map(|(_, slot)| *slot).map(|slot| out[slot].prelude.to_string());
                let at_rule = prelude.starts_with('@') && !is_declaration_at_rule(prelude);
                let (at, own) = match (&parent, at_rule) {
                    (None, true) => (Some(prelude), None),
                    (Some(parent), true) => (Some(prelude), Some(Cow::Owned(parent.clone()))),
                    (Some(parent), false) => (None, Some(resolve_nesting(prelude, parent))),
                    (None, false) => (None, Some(Cow::Borrowed(prelude))),
                };
                let slot = own.map(|prelude| {
                    let conditions = conditions.iter().copied().chain(at).collect();
                    out.push(StyleRule { conditions, comment: pending_comment, prelude, rule: "", start: rule_start, nested: parent.is_some() });
                    out.len() - 1
                });
                open.push((at, slot));
                i += 1;
                prelude_start = i;
                pending_comment = None;
            }
            b'}' => {
                i += 1;
                if let Some((_, Some(slot))) = open.pop() {
                    out[slot].rule = css[out[slot].start..i].trim();
                }
                prelude_start = i;
                pending_comment = None;
            }
            q @ (b'"' | b'\'') => i = (string_end(bytes, i, q) + 1).min(bytes.len()),
            b';' => {
                // A statement (`@import`, `@layer a, b;`) or a declaration.
                i += 1;
                prelude_start = i;
                pending_comment = None;
            }
            _ => i += 1,
        }
    }
    // A block the sheet never closes runs to its end.
    for (_, slot) in open {
        if let Some(slot) = slot {
            out[slot].rule = css[out[slot].start..].trim();
        }
    }
    out
}

#[cfg(test)]
#[path = "css/tests.rs"]
mod tests;
