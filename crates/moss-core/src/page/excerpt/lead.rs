//! How one paragraph reads at the head of a page's excerpt.

pub(super) enum Lead {
    /// A row of links and separators (`[About](#about) · [Cast](#cast)`):
    /// navigation, not something the page says. Never read.
    Nav,
    /// No finished sentence. `linked` when it carries a link or a bare URL,
    /// like a `Recording:` label and the video it introduces.
    Fragment { linked: bool },
    Sentence,
}

/// Reads `paragraph` (pre-strip) and its stripped text. A paragraph linking
/// to a URL is judged by the words outside its links, so a URL's dots never
/// make a label line read as a sentence.
pub(super) fn classify(paragraph: &str, stripped: &str, math: bool) -> Lead {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let unresolved: crate::ast::BrokenLinks = |link| Some((link.reference.to_string().into(), "".into()));
    let parser = Parser::new_with_broken_link_callback(paragraph, crate::ast::parser_options(math), Some(unresolved));
    let (mut depth, mut links, mut urls) = (0usize, 0usize, 0usize);
    let (mut outside, mut says_something) = (String::new(), false);
    for event in parser {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                depth += 1;
                links += 1;
                urls += usize::from(dest_url.contains("://"));
            }
            Event::Start(Tag::Image { .. }) => {
                depth += 1;
                links += 1;
            }
            Event::End(TagEnd::Link | TagEnd::Image) => depth -= 1,
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) if depth == 0 => {
                says_something |= t.chars().any(char::is_alphanumeric);
                for word in t.split_whitespace() {
                    match word.contains("://") {
                        true => urls += 1,
                        false => {
                            outside.push_str(word);
                            outside.push(' ');
                        }
                    }
                }
            }
            // An equation outside a link is something the page says.
            Event::InlineMath(_) | Event::DisplayMath(_) if depth == 0 => says_something = true,
            _ => {}
        }
    }
    if links > 0 && !says_something {
        return Lead::Nav;
    }
    let linked = urls > 0;
    match reads_as_fragment(if linked { outside.trim() } else { stripped }) {
        true => Lead::Fragment { linked },
        false => Lead::Sentence,
    }
}

/// Whether `paragraph` (pre-strip, so its markers survive) is a list rather
/// than prose.
pub(super) fn starts_a_list(paragraph: &str) -> bool {
    let text = paragraph.trim_start();
    ["- ", "* ", "+ "].iter().any(|m| text.starts_with(m))
        || text
            .split_once(['.', ')'])
            .is_some_and(|(head, rest)| {
                !head.is_empty()
                    && head.chars().all(|c| c.is_ascii_digit())
                    && rest.starts_with(' ')
            })
}

/// Longest an opening that doesn't end like a sentence may be before the
/// excerpt accepts it anyway. Past this there is enough text to summarise
/// with, whatever its punctuation.
const FRAGMENT_LEAD_CHARS: usize = 60;

/// Whether `excerpt` is still only a fragment — an opening that says nothing
/// on its own and should be joined to the paragraph after it.
///
/// A letter opens `Dear Friends & Family,` on its own line, a report opens
/// with a dateline, a recipe opens with its ingredients. Each is a paragraph
/// by the blank-line rule above, so taking "the first paragraph" verbatim
/// published `Dear Friends,` as a page's description and as its card summary
/// in a folder listing — true to the source and useless to a reader.
///
/// A fragment is text carrying no finished sentence *anywhere*, not merely
/// text that fails to end on one: `Welcome to my vault! Check out:` trails a
/// colon but has already said something, and reading on would append the link
/// list it introduces. Testing for the presence of a sentence rather than its
/// position keeps the widening to openings that are genuinely empty of
/// meaning, and treats a closing quote or bracket (`He wrote, "Come home."`)
/// correctly without special-casing it.
///
/// Length bounds the reach independently: at [`FRAGMENT_LEAD_CHARS`] there is
/// enough text to summarise with however it is punctuated, so an opening that
/// runs on without a full stop still stops the walk rather than swallowing the
/// paragraph after it.
///
/// Deliberately *under*-detecting. A full stop inside an abbreviation reads as
/// a finished sentence here, so `Dear Dr. Smith,` and the dateline `Aug. 2,
/// 2026` get no widening at all. That is the old behaviour — a stubby
/// description rather than a wrong one — and buying the rest back costs a
/// list of honorifics that would then need maintaining in every language moss
/// publishes. The caller carries the other half of the guard: presence of a
/// sentence is what stops `Welcome to my vault!`, but a bare `Contents:` is
/// still a fragment, and only the caller's "don't read on into a list" rule
/// keeps its bullets out of the description.
fn reads_as_fragment(excerpt: &str) -> bool {
    if excerpt.chars().count() >= FRAGMENT_LEAD_CHARS {
        return false;
    }
    // ASCII stops, then the CJK full-width ones and the ellipsis.
    !excerpt.contains(['.', '!', '?', '。', '！', '？', '…'])
}
