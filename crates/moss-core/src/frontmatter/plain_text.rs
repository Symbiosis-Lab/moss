//! A stranger's markdown, written again from what a plain page may hold.
//!
//! The text is parsed as CommonMark and only the parts named here are written
//! back. Every ASCII sign that could begin some other syntax becomes a character
//! reference, so a syntax this module has never heard of stays text as well.
use crate::frontmatter::{body, frontmatter_map};
use pulldown_cmark::{Event, Options, Tag, TagEnd};
use serde_yaml::{Mapping, Value};
use std::collections::HashMap;
use std::fmt::Write;
use std::iter::Peekable;

/// The addresses on the web a stranger may link to, in a page as in a comment.
pub const WEB_SCHEMES: [&str; 2] = ["http", "https"];

/// What such a link says about itself: the site doesn't vouch for where it leads.
pub const LINK_REL: &str = "nofollow ugc noopener";
pub const LINK_REL_ATTR: &str = r#" rel="nofollow ugc noopener""#;

/// A rendered plain page, its links saying [`LINK_REL`].
pub fn with_link_rel(html: &str) -> String {
    html.replace(r#" target="_blank" rel="noopener""#, &format!(r#" target="_blank"{LINK_REL_ATTR}"#))
}

/// Elements nested deeper than this lose their mark-up and keep their text, so no
/// file can run this module, or a parser that reads the page next, out of stack.
const MAX_DEPTH: usize = 16;

/// `content` as a plain page: a header with the few fields such a page has, and
/// a body of text, links and pictures. `has_picture` says whether the site
/// publishes a picture under the address the page gives it.
///
/// A visitor writes a sentence and a link, and no header: the only link on a page
/// is where its card leads, as if `external_url` said so, and is left out of the
/// text when it says nothing more than its address. A `guest` page takes nothing
/// from its header and shows a picture's markup as text; its title is its file's name.
/// Whatever HTML the text holds is shown as typed.
pub fn clean(content: &str, guest: bool, has_picture: &dyn Fn(&str) -> bool) -> String {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    let fields = if guest { HashMap::new() } else { frontmatter_map(&content) };
    let text = without_rules(body(&content));
    let (mut written, links) = written(&text, guest, false, has_picture);
    let mut outlet = fields.get("external_url").and_then(Value::as_str).and_then(web_address);
    if let (None, [link]) = (&outlet, &links[..]) {
        outlet = Some(link.address.clone());
        if link.bare { written = self::written(&text, guest, true, has_picture).0; }
    }
    format!("---\n{}---\n\n{written}\n", header(&fields, outlet, has_picture))
}

/// A link of the page to the web.
struct Link {
    address: String,
    /// Whether its text is only the address.
    bare: bool,
}

fn written(body: &str, guest: bool, omit_bare: bool, has_picture: &dyn Fn(&str) -> bool) -> (String, Vec<Link>) {
    let mut writer = Writer { has_picture, guest, omit_bare, in_link: false, links: Vec::new() };
    let text = writer.blocks(&mut merged(body).into_iter().peekable());
    (text, writer.links)
}

/// `body` without the lines of only dashes or equals signs, which under a line of
/// text would make it a heading.
fn without_rules(body: &str) -> String {
    let rule = |line: &str| { let line = line.trim(); line.len() > 1 && line.chars().all(|c| matches!(c, '-' | '=')) };
    body.lines().map(|line| if rule(line) { "" } else { line }).collect::<Vec<_>>().join("\n")
}

fn header(fields: &HashMap<String, Value>, outlet: Option<String>, has_picture: &dyn Fn(&str) -> bool) -> String {
    let mut kept = Mapping::new();
    let mut keep = |key: &str, value: Option<Value>| {
        if let Some(value) = value { kept.insert(key.into(), value); }
    };
    let text = |key: &str| fields.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty());
    let number = fields.get("title").filter(|t| t.is_number()).and_then(|t| serde_yaml::to_string(t).ok());
    keep("title", text("title").or(number.as_deref()).map(|title| plain_title(title.trim()).into()));
    keep("cover", text("cover").and_then(|at| picture_address(at, has_picture)).map(Into::into));
    keep("external_url", outlet.map(Into::into));
    for key in ["order", "weight"] {
        keep(key, fields.get(key).filter(|v| v.is_i64()).cloned());
    }
    keep("draft", fields.get("draft").filter(|v| v.is_bool()).cloned());
    if kept.is_empty() { String::new() } else { serde_yaml::to_string(&kept).unwrap_or_default() }
}

/// A title is shown as it is written, with no character references, so the
/// brackets of a `[[link]]` are parted instead.
fn plain_title(title: &str) -> String {
    let mut out = String::new();
    for c in shown(title).chars() {
        if matches!(c, '[' | ']') && out.ends_with(c) { out.push(' '); }
        out.push(c);
    }
    out
}

/// `text` without what cannot be seen: control and direction characters, and a
/// tab or a line end as a space.
fn shown(text: &str) -> String {
    crate::untrusted_text::stripped(&text.replace(['\n', '\t'], " "))
}

/// `address` when a stranger's link may lead there: a page on the web. The
/// characters markdown or moss could read as more than an address are encoded.
pub fn web_address(address: &str) -> Option<String> {
    let address = address.trim();
    let scheme = address.split_once("://").map(|(scheme, _)| scheme.to_ascii_lowercase())?;
    (WEB_SCHEMES.contains(&scheme.as_str()) && address.len() > scheme.len() + 3).then(|| encoded(address))
}

fn encoded(address: &str) -> String {
    let address = crate::untrusted_text::stripped(address);
    let mut out = String::new();
    let mut rest = address.chars();
    while let Some(c) = rest.next() {
        // A `%` that encodes nothing, or a doubled sign, could pair up with
        // another one further down and take the text between them along.
        let bare_percent = c == '%' && rest.clone().take(2).filter(char::is_ascii_hexdigit).count() < 2;
        if bare_percent || c.is_whitespace() || (c == '=' && out.ends_with('='))
            || matches!(c, '<' | '>' | '[' | ']' | '{' | '}' | '\\' | '|' | '"' | '\'' | '`' | '^' | '$') {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() { let _ = write!(out, "%{byte:02X}"); }
        } else {
            out.push(c);
        }
    }
    out
}

/// `address` when it is a picture the site publishes itself.
fn picture_address(address: &str, has_picture: &dyn Fn(&str) -> bool) -> Option<String> {
    let path = address.trim();
    let inside = !path.starts_with('/') && !path.contains(['\\', ':', '?', '#', '[', ']', '{', '}', '|', '<', '>', '"', '`'])
        && path.split('/').all(|part| !part.is_empty() && !part.starts_with('.'));
    (inside && has_picture(path)).then(|| path.to_string())
}

fn encoded_path(path: &str) -> String {
    crate::resolve::fuzzy_path::percent_encode_path_segments(path)
        .replace('!', "%21").replace('$', "%24").replace('&', "%26").replace('=', "%3D")
}

/// The parser's events with each run of text in one piece, so an address is
/// seen whole, HTML as text and without the elements nested deeper than
/// [`MAX_DEPTH`].
fn merged(body: &str) -> Vec<Event<'static>> {
    let mut out: Vec<Event<'static>> = Vec::new();
    let mut html = String::new();
    // Whether each element that is open is kept.
    let mut open: Vec<bool> = Vec::new();
    for event in crate::ast::pulldown(body, Options::ENABLE_STRIKETHROUGH) {
        // allow:math-events-ignored: `merged` parses without maths, so `$` is text.
        match event {
            Event::Start(Tag::HtmlBlock) => html.clear(),
            Event::Html(part) => html.push_str(&part),
            Event::End(TagEnd::HtmlBlock) => {
                let lines: Vec<&str> = html.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
                if !lines.is_empty() {
                    out.push(Event::Start(Tag::Paragraph));
                    for (at, line) in lines.into_iter().enumerate() {
                        if at > 0 { out.push(Event::SoftBreak); }
                        out.push(Event::Text(line.to_string().into()));
                    }
                    out.push(Event::End(TagEnd::Paragraph));
                }
            }
            Event::Start(tag) => {
                let parent = open.last().copied().unwrap_or(true);
                let kept = parent && (open.len() < MAX_DEPTH || matches!(tag, Tag::Item));
                open.push(kept);
                out.push(if kept { Event::Start(tag.into_static()) } else { Event::SoftBreak });
            }
            Event::End(tag) => {
                if open.pop().unwrap_or(false) { out.push(Event::End(tag)); }
            }
            // allow:math-events-ignored: as above.
            Event::Text(text) | Event::InlineHtml(text) => match out.last_mut() {
                Some(Event::Text(before)) => *before = format!("{before}{text}").into(),
                _ => out.push(Event::Text(text.into_string().into())),
            },
            other => out.push(other.into_static()),
        }
    }
    out
}

struct Writer<'a> {
    has_picture: &'a dyn Fn(&str) -> bool,
    /// Pictures are not shown: their markup is text.
    guest: bool,
    /// A link that says only its address is left out of the text.
    omit_bare: bool,
    /// An address in the text of a link is not a link of its own.
    in_link: bool,
    links: Vec<Link>,
}

type Events = Peekable<std::vec::IntoIter<Event<'static>>>;

impl Writer<'_> {
    /// The blocks up to the end of the one they are in, an empty line between each two.
    fn blocks(&mut self, events: &mut Events) -> String {
        let mut blocks: Vec<String> = Vec::new();
        // Whether the last block is a list with numbers, and its mark the second one.
        let mut list: Option<(bool, bool)> = None;
        while let Some(event) = events.peek() {
            let mut this_list = None;
            // allow:math-events-ignored: `merged` parses without maths, so `$` is text.
            let block = match event {
                Event::End(_) => { events.next(); break; }
                Event::Start(Tag::List(start)) => {
                    let start = *start;
                    events.next();
                    // Two lists in a row with one mark would be read as one.
                    let second = list == Some((start.is_some(), false));
                    this_list = Some((start.is_some(), second));
                    self.list(start, second, events)
                }
                Event::Start(tag) if is_block(tag) => {
                    let tag = tag.clone();
                    events.next();
                    self.block(tag, events)
                }
                Event::Rule => { events.next(); "* * *".into() }
                // The text of a tight list item has no paragraph around it.
                _ => self.inlines(events, false),
            };
            if !block.trim().is_empty() {
                blocks.push(block);
                list = this_list;
            }
        }
        blocks.join("\n\n")
    }

    fn block(&mut self, tag: Tag<'static>, events: &mut Events) -> String {
        match tag {
            Tag::Heading { level, .. } => {
                let text = self.inlines(events, true);
                events.next();
                if text.trim().is_empty() { String::new() } else { format!("{} {}", "#".repeat(level as usize), text.trim()) }
            }
            Tag::CodeBlock(_) => code_block(events),
            Tag::BlockQuote(_) => {
                let quote = self.blocks(events);
                // A callout is read from the text a quote opens with, references decoded.
                let quote = quote.strip_prefix("&#91;&#33;").map_or_else(|| quote.clone(), |rest| format!("&#91; &#33;{rest}"));
                prefixed(&quote, "> ", "> ")
            }
            _ => {
                let text = self.inlines(events, false);
                events.next();
                text
            }
        }
    }

    fn list(&mut self, mut number: Option<u64>, second: bool, events: &mut Events) -> String {
        let mut items = Vec::new();
        while let Some(Event::Start(Tag::Item)) = events.next() {
            let inner = self.blocks(events);
            let mark = match (number, second) {
                (None, false) => "- ".to_string(),
                // Not `*`, which before a `* * *` would be one more star of it.
                (None, true) => "+ ".to_string(),
                (Some(n), false) => format!("{n}. "),
                (Some(n), true) => format!("{n}) "),
            };
            number = number.map(|n| (n + 1).min(999_999_999));
            items.push(if inner.is_empty() { mark.trim_end().to_string() } else { prefixed(&inner, &mark, &" ".repeat(mark.len())) });
        }
        let loose = items.iter().any(|item| item.contains("\n\n"));
        items.join(if loose { "\n\n" } else { "\n" })
    }

    /// The text up to the end of its block, which is left for the caller.
    fn inlines(&mut self, events: &mut Events, one_line: bool) -> String {
        let mut out = String::new();
        while let Some(event) = events.peek() {
            if matches!(event, Event::End(tag) if is_block_end(tag)) || matches!(event, Event::Rule)
                || matches!(event, Event::Start(tag) if is_block(tag)) { break; }
            let Some(event) = events.next() else { break };
            self.inline(event, events, one_line, &mut out);
        }
        // A link left out takes its line with it, so no break stands twice or ends the text. Elsewhere
        // an empty line cannot occur inside one run, and a typed backslash is a reference already.
        let out = if self.omit_bare { out.replace("\\\n\\\n", "\\\n").replace("\n\n", "\n") } else { out };
        let out = out.trim();
        out.strip_suffix('\\').unwrap_or(out).trim_end().to_string()
    }

    fn inline(&mut self, event: Event<'static>, events: &mut Events, one_line: bool, out: &mut String) {
        // allow:math-events-ignored: `merged` parses without maths, so `$` is text.
        match event {
            Event::Text(text) if self.in_link => push_escaped(&text, out),
            Event::Text(text) => self.text(&text, out),
            Event::Code(code) => push_code(&code, out),
            Event::SoftBreak | Event::HardBreak if one_line => out.push(' '),
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push_str("\\\n"),
            Event::Start(Tag::Emphasis) => self.marked("*", events, one_line, out),
            Event::Start(Tag::Strong) => self.marked("**", events, one_line, out),
            Event::Start(Tag::Strikethrough) => self.marked("~~", events, one_line, out),
            Event::Start(Tag::Link { dest_url, .. }) => {
                self.in_link = true;
                let text = self.span(events, one_line);
                self.in_link = false;
                match web_address(&dest_url) {
                    Some(address) => {
                        let text = if text.trim().is_empty() { escaped(&dest_url) } else { text };
                        self.link(&text, address, text == escaped(&dest_url), out);
                    }
                    None if self.guest => {
                        push_escaped("[", out);
                        out.push_str(&text);
                        push_escaped(&format!("]({dest_url})"), out);
                    }
                    None => out.push_str(&text),
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                let alt = alt_text(events);
                let path = crate::resolve::fuzzy_path::percent_decode_path(&dest_url);
                if self.guest {
                    push_escaped(&format!("![{alt}]({dest_url})"), out);
                } else if let Some(path) = picture_address(&path, self.has_picture) {
                    let _ = write!(out, "![{}](<{}>)", escaped(&alt.replace('|', " ")), encoded_path(&path));
                } else if let Some(address) = web_address(&dest_url).filter(|_| !self.in_link) {
                    let text = if alt.trim().is_empty() { escaped(&dest_url) } else { escaped(&alt) };
                    self.link(&text, address, text == escaped(&dest_url), out);
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, text: &str, address: String, bare: bool, out: &mut String) {
        if !(self.omit_bare && bare) { let _ = write!(out, "[{text}](<{}>)", address.replace('&', "&amp;")); }
        self.links.push(Link { address, bare });
    }

    /// Text, with a web address written out in it as a link.
    fn text(&mut self, text: &str, out: &mut String) {
        let mut rest = text;
        while let Some(at) = [rest.find("https://"), rest.find("http://")].into_iter().flatten().min() {
            let (before, from) = rest.split_at(at);
            let end = from.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"')).unwrap_or(from.len());
            let (address, _) = from.split_at(end);
            let address = address.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
            let address = if address.contains('(') { address } else { address.trim_end_matches(')') };
            push_escaped(before, out);
            match web_address(address) {
                Some(to) => self.link(&escaped(address), to, true, out),
                None => push_escaped(address, out),
            }
            rest = from.strip_prefix(address).unwrap_or("");
        }
        push_escaped(rest, out);
    }

    fn marked(&mut self, mark: &str, events: &mut Events, one_line: bool, out: &mut String) {
        let text = self.span(events, one_line);
        let _ = if text.trim().is_empty() { write!(out, "{text}") } else { write!(out, "{mark}{text}{mark}") };
    }

    /// The text up to the end of the inline element it is in.
    fn span(&mut self, events: &mut Events, one_line: bool) -> String {
        let mut out = String::new();
        while let Some(event) = events.next() {
            if matches!(event, Event::End(_)) { break; }
            self.inline(event, events, one_line, &mut out);
        }
        out
    }
}

fn is_block(tag: &Tag) -> bool {
    matches!(tag, Tag::Paragraph | Tag::Heading { .. } | Tag::BlockQuote(_) | Tag::CodeBlock(_) | Tag::List(_) | Tag::Item)
}

fn is_block_end(tag: &TagEnd) -> bool {
    matches!(tag, TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::BlockQuote(_) | TagEnd::CodeBlock | TagEnd::List(_) | TagEnd::Item)
}

fn prefixed(text: &str, first: &str, rest: &str) -> String {
    let lines = text.lines().enumerate().map(|(i, line)| format!("{}{line}", if i == 0 { first } else { rest }).trim_end().to_string());
    lines.collect::<Vec<_>>().join("\n")
}

/// A code block without its language, which could start a diagram or a plugin.
fn code_block(events: &mut Events) -> String {
    let mut code = String::new();
    for event in events.by_ref() {
        // allow:math-events-ignored: `merged` parses without maths, so `$` is text.
        match event {
            Event::End(_) => break,
            Event::Text(text) => code.push_str(&text),
            _ => {}
        }
    }
    let lines: Vec<String> = code.lines().map(|line| crate::untrusted_text::stripped(&line.replace('\t', "    "))).collect();
    let code = lines.join("\n");
    let fence = "`".repeat(longest_run(&code).max(2) + 1);
    format!("{fence}\n{code}\n{fence}")
}

fn longest_run(code: &str) -> usize {
    code.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

fn push_code(code: &str, out: &mut String) {
    let code = shown(code);
    if code.trim().is_empty() { return; }
    let mark = "`".repeat(longest_run(&code) + 1);
    let pad = if code.starts_with(['`', ' ']) || code.ends_with(['`', ' ']) { " " } else { "" };
    let _ = write!(out, "{mark}{pad}{code}{pad}{mark}");
}

fn alt_text(events: &mut Events) -> String {
    let (mut alt, mut depth) = (String::new(), 0);
    for event in events.by_ref() {
        // allow:math-events-ignored: `merged` parses without maths, so `$` is text.
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) if depth == 0 => break,
            Event::End(_) => depth -= 1,
            Event::Text(text) | Event::Code(text) => alt.push_str(&text),
            Event::SoftBreak | Event::HardBreak => alt.push(' '),
            _ => {}
        }
    }
    alt
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    push_escaped(text, &mut out);
    out
}

/// `text` with every sign that could start something as a character reference.
/// `.`, `)` and `-` are left where they only are punctuation: not after the
/// digits that open a line, and not where a line or a run of dashes begins.
fn push_escaped(text: &str, out: &mut String) {
    for c in shown(text).chars() {
        let keep = match c {
            '.' | ')' => !opens_line(out, |b| b.is_ascii_digit() || b == b' '),
            '-' => !out.ends_with(['-', ';']) && !opens_line(out, |b| b == b' '),
            ' ' | ',' | '"' | '\'' | '/' | '(' | '?' | ';' => true,
            c => !c.is_ascii() || c.is_ascii_alphanumeric(),
        };
        if keep { out.push(c) } else { let _ = write!(out, "&#{};", c as u32); }
    }
}

/// Whether the line `out` ends in holds nothing but what `only` takes so far. A
/// list's number has at most nine digits, so a longer line has begun with text.
fn opens_line(out: &str, only: impl Fn(u8) -> bool) -> bool {
    let mut line = out.bytes().rev().take(12).take_while(|b| *b != b'\n');
    let seen = line.by_ref().take_while(|b| only(*b)).count();
    seen < 12 && out.bytes().rev().nth(seen).is_none_or(|b| b == b'\n')
}

#[cfg(test)]
#[path = "plain_text_tests.rs"]
mod tests;
