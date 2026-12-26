//! The page tree printed as plain markdown: the text of a page's markdown copy.
//!
//! Every kind of block, inline and shortcode has its own arm, and none may have
//! a catch-all: a new kind does not compile until someone says what its copy is.
//! Comments and raw HTML have no way through. What only the HTML page can do (a
//! form, a map, an author's own markup) becomes [`MarkdownHost::elsewhere`].
//!
//! The copy of a page of plain markdown, parsed again, gives the same tree.

use crate::ast::math_text::math_source_from_other;
use crate::ast::node::{Block, ColumnAlignment, Embedded, Inline};
use crate::ast::shortcode::{GalleryItem, HeroShortcode, RecentShortcode, Shortcode};
use crate::ast::url::Url;
use std::borrow::Cow;

/// What the printer asks whoever knows the whole site.
pub trait MarkdownHost {
    /// Where a link goes, or `None` when there is nothing there: its words stay.
    fn link(&self, url: &Url) -> Option<String>;
    /// Where a picture, film or file is.
    fn file(&self, href: &str) -> String;
    /// The markdown that stands for something only the HTML page can show.
    fn elsewhere(&self) -> String;
    /// A name for an embed the author gave none, as markdown; `None` keeps the
    /// embed's own label.
    fn embed_name(&self, _embed: &Embedded) -> Option<String> {
        None
    }
    /// The markdown of a listing's place in the page, when `html` is one.
    fn listing(&self, html: &str) -> Option<String>;
    /// The markdown of a `:::recent` block.
    fn recent(&self, recent: &RecentShortcode) -> String;
}

/// `blocks` as markdown, ending in one line break, or empty.
pub fn blocks_to_markdown(blocks: &[Block], host: &dyn MarkdownHost) -> String {
    let mut text = Printer { host }.blocks(blocks);
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// Plain text as one line of markdown that reads back as the same words.
pub fn text_to_markdown(text: &str) -> String {
    let text = one_line(text);
    escape(&text, Run::of(&text))
}

struct Printer<'a> {
    host: &'a dyn MarkdownHost,
}

impl Printer<'_> {
    fn blocks(&self, blocks: &[Block]) -> String {
        let mut parts: Vec<String> = Vec::new();
        // Two lists in a row with one marker would read back as one list.
        let mut other_marker = false;
        for (i, block) in blocks.iter().enumerate() {
            other_marker = match (i.checked_sub(1).and_then(|p| blocks.get(p)), block) {
                (Some(Block::List { ordered: a, .. }), Block::List { ordered: b, .. }) => a == b && !other_marker,
                _ => false,
            };
            let part = self.block(block, other_marker);
            // Several things in a row that only the page can show are one line.
            if !part.is_empty() && !(parts.last() == Some(&part) && part == self.host.elsewhere()) {
                parts.push(part);
            }
        }
        parts.join("\n\n")
    }

    fn block(&self, block: &Block, other_marker: bool) -> String {
        match block {
            Block::Heading { level, children, id: _, legacy_id: _, numbered_from: _, named_id: _, contents_end: _, contents_label: _ } => {
                let text = one_line(&self.inlines(children));
                // A closing run of `#` would be read as part of the marker.
                let text = match text.strip_suffix('#') {
                    Some(head) if !head.ends_with('\\') => format!("{head}\\#"),
                    _ => text,
                };
                format!("{} {text}", "#".repeat(usize::from(*level))).trim_end().to_string()
            }
            Block::Paragraph(children) => self.inlines(children).trim().to_string(),
            Block::Callout { kind, fold: _, title, unknown_kind: _, group: _, heading, children } => {
                let title = title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or_else(|| kind.default_title());
                let title = match heading {
                    Some(heading) => format!("{} {}", "#".repeat(usize::from(heading.level)), escape(title, Run::of(title))),
                    None => format!("**{}**", escape(title, Run::of(title))),
                };
                prefixed(&join(title, self.blocks(children)), "> ", "> ")
            }
            Block::BlockQuote(children) => prefixed(&self.blocks(children), "> ", "> "),
            Block::List { ordered, start, items, item_source_lines: _ } => {
                let first = start.unwrap_or(1);
                let items: Vec<String> = (first..)
                    .zip(items)
                    .map(|(number, item)| {
                        let marker = match (ordered, other_marker) {
                            (true, false) => format!("{number}. "),
                            (true, true) => format!("{number}) "),
                            (false, false) => "- ".to_string(),
                            (false, true) => "* ".to_string(),
                        };
                        prefixed(&self.item(item), &marker, &" ".repeat(marker.len()))
                    })
                    .collect();
                let loose = items.iter().any(|item| item.contains("\n\n"));
                items.join(if loose { "\n\n" } else { "\n" })
            }
            Block::CodeBlock { lang, value } => {
                let fence = "`".repeat(longest_run(value, '`').max(2) + 1);
                format!("{fence}{}\n{}\n{fence}", lang.as_deref().unwrap_or(""), value.strip_suffix('\n').unwrap_or(value))
            }
            Block::Table { header, rows, alignments, header_source_line: _, row_source_lines: _ } => {
                let row = |cells: &[Vec<Inline>]| -> String {
                    let cells: Vec<String> = cells.iter().map(|cell| self.cell(cell)).collect();
                    format!("| {} |", cells.join(" | "))
                };
                let rule: Vec<&str> = (0..header.len())
                    .map(|i| match alignments.get(i) {
                        Some(ColumnAlignment::Left) => ":--",
                        Some(ColumnAlignment::Center) => ":-:",
                        Some(ColumnAlignment::Right) => "--:",
                        Some(ColumnAlignment::None) | None => "---",
                    })
                    .collect();
                let mut lines = vec![row(header), format!("| {} |", rule.join(" | "))];
                lines.extend(rows.iter().map(|cells| row(cells)));
                lines.join("\n")
            }
            Block::DefinitionList(children) => {
                let mut out = String::new();
                for child in children {
                    let text = self.block(child, false);
                    // A term starts a new entry; its definitions follow it.
                    if !out.is_empty() {
                        out.push_str(if matches!(child, Block::DefinitionTitle(_)) || text.contains("\n\n") { "\n\n" } else { "\n" });
                    }
                    out.push_str(&text);
                }
                out
            }
            Block::DefinitionTitle(children) => one_line(&self.inlines(children)),
            Block::DefinitionDefinition(children) => prefixed(&self.blocks(children), ": ", "  "),
            Block::Shortcode(shortcode) => self.shortcode(shortcode),
            Block::ThematicBreak => "---".to_string(),
            Block::Figure { image, caption, width: _, align: _, class_names: _, display: _, italic_caption: _, link } => {
                let picture = match link.as_ref().and_then(|url| self.host.link(url)) {
                    Some(href) => format!("[{}]({})", self.inline(image, Run::default(), true), destination(&href)),
                    None => self.inline(image, Run::default(), true),
                };
                let alt = match image {
                    Inline::Image { alt, .. } => alt.as_str(),
                    _ => "",
                };
                self.with_caption(picture, alt, caption.as_deref().unwrap_or_default())
            }
            Block::LinkCard { url, children } => self.blocks(&linked_card(url, children)),
            Block::FootnoteDefinition { label, children } => {
                prefixed(&self.blocks(children), &format!("[^{label}]: "), "    ")
            }
            Block::Embed(embed) => self.embed(embed),
            // Marks for the HTML renderer; the copy draws neither.
            Block::SourceMark { .. } | Block::BlockId(_) => String::new(),
            Block::Other(html) => match self.host.listing(html) {
                Some(listing) => listing,
                None if shows_something(html) => self.host.elsewhere(),
                None => String::new(),
            },
        }
    }

    /// A list item: a list right under its first line stays tight.
    fn item(&self, blocks: &[Block]) -> String {
        match blocks {
            [Block::Paragraph(first), rest @ ..] if !rest.is_empty() && rest.iter().all(|b| matches!(b, Block::List { .. })) => {
                let first = self.inlines(first).trim().to_string();
                format!("{first}\n{}", self.blocks(rest))
            }
            _ => self.blocks(blocks),
        }
    }

    fn shortcode(&self, shortcode: &Shortcode) -> String {
        match shortcode {
            Shortcode::Buttons(buttons) => {
                let lines = buttons.items.iter().map(|item| {
                    let words = escape(&item.text, Run::of(&item.text));
                    match self.host.link(&item.url) {
                        Some(href) => format!("- [{words}]({})", destination(&href)),
                        None => format!("- {words}"),
                    }
                });
                lines.collect::<Vec<_>>().join("\n")
            }
            Shortcode::Gallery(gallery) => {
                let pictures: Vec<String> = gallery.items.iter().map(|item| self.gallery_item(item)).collect();
                join(pictures.join("\n\n"), self.caption_line(&gallery.caption))
            }
            Shortcode::Hero(hero) => self.hero(hero),
            Shortcode::Grid(grid) => {
                let cells: Vec<String> = grid.cells.iter().map(|cell| self.blocks(cell)).filter(|cell| !cell.is_empty()).collect();
                cells.join("\n\n")
            }
            Shortcode::Recent(recent) => self.host.recent(recent),
            Shortcode::Block(block) => join(self.blocks(&block.body), self.host.elsewhere()),
            Shortcode::Form(_) => self.host.elsewhere(),
        }
    }

    fn gallery_item(&self, item: &GalleryItem) -> String {
        let picture = self.picture(item.src.href(), &item.alt, item.title.as_deref());
        self.with_caption(picture, &item.alt, &item.caption)
    }

    fn hero(&self, hero: &HeroShortcode) -> String {
        let mut parts = Vec::new();
        // `image` is the first slide; `dark` is the same picture for a dark page.
        for (i, url) in hero.image.iter().chain(&hero.extra_images).enumerate() {
            let alt = if i == 0 { hero.image_alt.as_str() } else { "" };
            let caption = hero.slide_captions.get(i).map(Vec::as_slice).unwrap_or_default();
            parts.push(self.with_caption(self.picture(url.href(), alt, None), alt, caption));
        }
        parts.push(self.caption_line(&hero.caption));
        parts.push(self.blocks(&hero.overlay));
        parts.into_iter().fold(String::new(), join)
    }

    /// A picture with its caption under it, unless the caption is its alt text.
    fn with_caption(&self, picture: String, alt: &str, caption: &[Inline]) -> String {
        let same = crate::ast::plain_text::inlines_to_plain_text(caption).trim() == alt.trim();
        let line = if same { String::new() } else { self.caption_line(caption) };
        if line.is_empty() { picture } else { format!("{picture}\n{line}") }
    }

    fn caption_line(&self, caption: &[Inline]) -> String {
        let text = one_line(&self.inlines(caption));
        if text.is_empty() { text } else { format!("*{text}*") }
    }

    fn picture(&self, href: &str, alt: &str, title: Option<&str>) -> String {
        let words = crate::media::read_image_words(alt).caption;
        format!("![{}]({}{})", escape(&one_line(&words), Run::of(&words)), destination(&self.host.file(href)), quoted_title(title))
    }

    fn embed(&self, embed: &Embedded) -> String {
        let name = self.host.embed_name(embed).unwrap_or_else(|| {
            let label = one_line(&embed.label);
            escape(&label, Run::of(&label))
        });
        format!("[{name}]({})", destination(&self.host.file(&embed.href)))
    }

    /// A table cell: one line, its pipes escaped.
    fn cell(&self, inlines: &[Inline]) -> String {
        let mut out = String::new();
        let mut escaped = false;
        for c in one_line(&self.inlines(inlines)).chars() {
            if c == '|' && !escaped {
                out.push('\\');
            }
            escaped = c == '\\' && !escaped;
            out.push(c);
        }
        out
    }

    /// The inlines of one paragraph, heading, cell or caption.
    fn inlines(&self, inlines: &[Inline]) -> String {
        let mut words = String::new();
        collect_words(inlines, &mut words);
        self.inline_run(inlines, Run::of(&words), true)
    }

    fn inline_run(&self, inlines: &[Inline], run: Run, mut at_start: bool) -> String {
        let inlines = joined_text(inlines);
        let mut out = String::new();
        for (i, inline) in inlines.iter().enumerate() {
            let mut text = self.inline(inline, run, at_start);
            // `!` before a link would make it a picture.
            if text.ends_with('!') && matches!(inlines.get(i + 1).map(Cow::as_ref), Some(Inline::Link { .. } | Inline::Embed(_))) {
                text.insert(text.len() - 1, '\\');
            }
            // Two runs of one marker side by side would read as a longer one.
            if let Some(mark) = ["**", "*"].into_iter().find(|m| out.ends_with('*') && text.starts_with(m) && text.ends_with(m)) {
                if let Some(inner) = text.strip_prefix(mark).and_then(|t| t.strip_suffix(mark)) {
                    let mark = mark.replace('*', "_");
                    text = format!("{mark}{inner}{mark}");
                }
            }
            if !text.is_empty() {
                at_start = text.ends_with('\n');
            }
            out.push_str(&text);
        }
        out
    }

    fn inline(&self, inline: &Inline, run: Run, at_start: bool) -> String {
        match inline {
            Inline::Text(text) => {
                let mut out = String::new();
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        out.push('\n');
                    }
                    let line = escape(line, run);
                    out.push_str(&if i > 0 || at_start { escape_line_start(&line) } else { line });
                }
                out
            }
            Inline::Link { url, title, children, is_wikilink: _, has_pothole: _ } => {
                let words = self.inline_run(children, run, false);
                match self.host.link(url) {
                    Some(href) if words.trim().is_empty() => format!("<{href}>"),
                    Some(href) => format!("[{words}]({}{})", destination(&href), quoted_title(title.as_deref())),
                    None => words,
                }
            }
            Inline::Image { src, alt, title, is_wikilink: _, wikilink_pothole: _, size: _ } => self.picture(src.href(), alt, title.as_deref()),
            Inline::Emphasis(children) => wrapped("*", self.inline_run(children, run, false)),
            Inline::Strong(children) => wrapped("**", self.inline_run(children, run, false)),
            Inline::Strikethrough(children) => wrapped("~~", self.inline_run(children, run, false)),
            // No markdown outside moss and Obsidian has a highlight.
            Inline::Mark(children) => wrapped("**", self.inline_run(children, run, false)),
            Inline::Code(code) => {
                let ticks = "`".repeat(longest_run(code, '`') + 1);
                let pad = if code.starts_with('`') || code.ends_with('`') || (code.starts_with(' ') && code.ends_with(' ')) { " " } else { "" };
                format!("{ticks}{pad}{code}{pad}{ticks}")
            }
            Inline::LineBreak => "  \n".to_string(),
            Inline::FootnoteRef(label) => format!("[^{label}]"),
            Inline::TaskMarker(done) => if *done { "[x] " } else { "[ ] " }.to_string(),
            Inline::Embed(embed) => self.embed(embed),
            Inline::Other(html) => {
                if let Some(source) = math_source_from_other(html) {
                    source
                } else if is_line_break(html) {
                    "  \n".to_string()
                } else {
                    self.host.listing(html).unwrap_or_default()
                }
            }
        }
    }
}

/// A card's blocks with its link on the heading, else on its first paragraph or
/// picture: markdown has no link around several blocks.
fn linked_card(url: &Url, children: &[Block]) -> Vec<Block> {
    let mut blocks = children.to_vec();
    let at = blocks
        .iter()
        .position(|b| matches!(b, Block::Heading { .. }))
        .or_else(|| blocks.iter().position(|b| matches!(b, Block::Paragraph(_) | Block::Figure { .. })));
    match at.and_then(|at| blocks.get_mut(at)) {
        Some(Block::Heading { children, .. } | Block::Paragraph(children)) => {
            let words = std::mem::take(children);
            children.push(Inline::Link { url: url.clone(), title: None, children: words, is_wikilink: false, has_pothole: false });
        }
        Some(Block::Figure { link, .. }) => *link = Some(url.clone()),
        _ => {}
    }
    blocks
}

/// Which characters a run of text can pair up, so only those are escaped: one
/// `$` is a price, two can be an equation.
#[derive(Clone, Copy, Default)]
struct Run {
    dollars: bool,
    tildes: bool,
}

impl Run {
    fn of(text: &str) -> Self {
        let twice = |c: char| text.chars().filter(|x| *x == c).nth(1).is_some();
        Run { dollars: twice('$'), tildes: twice('~') }
    }
}

/// The parser splits text at every escape; what needs escaping shows only in
/// the whole of it (`1` and `. one` start a list together).
fn joined_text(inlines: &[Inline]) -> Vec<Cow<'_, Inline>> {
    let mut out: Vec<Cow<'_, Inline>> = Vec::new();
    for inline in inlines {
        match (out.last_mut(), inline) {
            (Some(last), Inline::Text(text)) if matches!(last.as_ref(), Inline::Text(_)) => {
                if let Inline::Text(before) = last.to_mut() {
                    before.push_str(text);
                }
            }
            _ => out.push(Cow::Borrowed(inline)),
        }
    }
    out
}

fn collect_words(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text) => out.push_str(text),
            Inline::Link { children, .. }
            | Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children)
            | Inline::Mark(children) => collect_words(children, out),
            Inline::Other(html) => out.push_str(&math_source_from_other(html).unwrap_or_default()),
            Inline::Image { .. }
            | Inline::Code(_)
            | Inline::LineBreak
            | Inline::FootnoteRef(_)
            | Inline::TaskMarker(_)
            | Inline::Embed(_) => {}
        }
    }
}

/// Escape what markdown would read as markup inside a line.
fn escape(text: &str, run: Run) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let after = chars.get(i + 1).copied();
        let between_words = before.is_some_and(char::is_alphanumeric) && after.is_some_and(char::is_alphanumeric);
        let spaced = before.is_some_and(char::is_whitespace) && after.is_some_and(char::is_whitespace);
        let special = match c {
            '\\' => after.is_none_or(|a| a.is_ascii_punctuation()),
            '`' | '[' | ']' => true,
            '*' => !spaced,
            '_' => !between_words && !spaced,
            '<' => after.is_none_or(|a| a.is_ascii_alphabetic() || matches!(a, '/' | '!' | '?')),
            '&' => after.is_some_and(|a| a == '#' || a.is_ascii_alphabetic()) && chars.iter().skip(i).take(34).any(|x| *x == ';'),
            '$' => run.dollars,
            '~' => run.tildes,
            '=' => before != Some('=') && after == Some('='),
            '%' => before != Some('%') && after == Some('%'),
            '{' => after.is_some_and(|a| matches!(a, '+' | '-' | '=' | '~' | '>')),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escape what markdown would read as a block at the start of a line.
fn escape_line_start(line: &str) -> String {
    let body = line.trim_start();
    let open = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
    let hashes = body.trim_start_matches('#');
    let digits = body.trim_start_matches(|c: char| c.is_ascii_digit());
    let rule = |c: char| !body.is_empty() && body.chars().all(|x| x == c || x == ' ');
    let escape_first = (hashes.len() < body.len() && open(hashes))
        || body.starts_with('>')
        || body.starts_with(":::")
        || body.starts_with('|')
        || ['-', '+', ':'].into_iter().any(|c| body.strip_prefix(c).is_some_and(open))
        || rule('-')
        || rule('=');
    if escape_first {
        return format!("\\{body}");
    }
    if digits.len() < body.len() && digits.strip_prefix(['.', ')']).is_some_and(open) {
        let number = body.strip_suffix(digits).unwrap_or_default();
        return format!("{number}\\{digits}");
    }
    // Four spaces would open a code block; fewer mean nothing.
    if line.len() - body.len() > 1 { body.to_string() } else { line.to_string() }
}

/// `text` inside `mark`, with the spaces at its ends left outside, where the
/// marks still open and close.
fn wrapped(mark: &str, text: String) -> String {
    let inner = text.trim();
    if inner.is_empty() {
        return text;
    }
    let lead = text.len() - text.trim_start().len();
    let tail = text.trim_end().len();
    format!("{}{mark}{inner}{mark}{}", text.get(..lead).unwrap_or_default(), text.get(tail..).unwrap_or_default())
}

/// A link's address, in angle brackets when it would not read as one.
fn destination(href: &str) -> String {
    if href.is_empty() || href.contains(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '<' | '>')) {
        let href = href.replace('\n', "").replace('<', "%3C").replace('>', "%3E");
        format!("<{href}>")
    } else {
        href.to_string()
    }
}

fn quoted_title(title: Option<&str>) -> String {
    match title.map(one_line).filter(|t| !t.is_empty()) {
        Some(title) => format!(" \"{}\"", title.replace('\\', "\\\\").replace('"', "\\\"")),
        None => String::new(),
    }
}

/// `first` before the first line, `rest` before the others; a blank line gets
/// only what keeps it in its container.
fn prefixed(text: &str, first: &str, rest: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .enumerate()
        .map(|(i, line)| {
            let prefix = if i == 0 { first } else { rest };
            if line.is_empty() { prefix.trim_end().to_string() } else { format!("{prefix}{line}") }
        })
        .collect();
    lines.join("\n")
}

fn join(first: String, second: String) -> String {
    match (first.is_empty(), second.is_empty()) {
        (true, _) => second,
        (_, true) => first,
        _ => format!("{first}\n\n{second}"),
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn longest_run(text: &str, of: char) -> usize {
    text.split(|c| c != of).map(str::len).max().unwrap_or(0)
}

fn is_line_break(html: &str) -> bool {
    let tag: String = html.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(tag.to_ascii_lowercase().as_str(), "<br>" | "<br/>")
}

/// Whether raw HTML shows a reader anything: words, or an element that draws
/// itself. A wrapper `<div>`, a comment, a style or a script does not.
fn shows_something(html: &str) -> bool {
    const DRAWN: [&str; 12] =
        ["<img", "<picture", "<video", "<audio", "<iframe", "<object", "<embed", "<svg", "<canvas", "<form", "<input", "<button"];
    let mut lower = html.to_ascii_lowercase();
    for (open, close) in [("<!--", "-->"), ("<style", "</style>"), ("<script", "</script>")] {
        while let Some((before, after)) = lower.split_once(open) {
            let rest = after.split_once(close).map_or("", |(_, rest)| rest);
            lower = format!("{before}{rest}");
        }
    }
    if DRAWN.iter().any(|tag| lower.contains(tag)) {
        return true;
    }
    let mut in_tag = false;
    lower.chars().any(|c| {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ => return !in_tag && !c.is_whitespace(),
        }
        false
    })
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;
