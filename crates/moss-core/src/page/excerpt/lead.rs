//! How one paragraph reads at the head of a page's excerpt.

pub(super) enum Lead {
    /// A row of links and separators (`[About](#about) · [Cast](#cast)`):
    /// navigation, not something the page says. Never read.
    Nav,
    /// No finished sentence. `linked` when it carries a link or a bare URL,
    /// like a `Recording:` label and the video it introduces.
    Fragment { linked: bool },
    /// Enough words to summarise with, but no full stop: an author list, a
    /// line of credits. It can open an excerpt, never pass over one.
    RunOn,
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
    let text = if linked { outside.trim() } else { stripped };
    if finishes_a_sentence(text) {
        Lead::Sentence
    } else if text.chars().count() >= FRAGMENT_LEAD_CHARS {
        Lead::RunOn
    } else {
        Lead::Fragment { linked }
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

/// Whether `text` carries a finished sentence anywhere, not merely ends on
/// one: `Welcome to my vault! Check out:` trails a colon but has already said
/// something, and `He wrote, "Come home."` needs no special case for its
/// closing quote.
///
/// Below [`FRAGMENT_LEAD_CHARS`], text without one is a fragment: a letter's
/// `Dear Friends & Family,`, a dateline, a name. Taken verbatim it would be a
/// true and useless description, so the excerpt joins it to what follows or
/// passes over it.
///
/// Deliberately *under*-detecting. A full stop inside an abbreviation counts,
/// so `Dear Dr. Smith,` and the dateline `Aug. 2, 2026` read as sentences: a
/// stubby description rather than a wrong one, where buying it back costs a
/// list of honorifics in every language moss publishes. The caller carries
/// the other half of the guard: a bare `Contents:` is a fragment, and only
/// its "don't read on into a list" rule keeps the bullets out.
fn finishes_a_sentence(text: &str) -> bool {
    // ASCII stops, then the CJK full-width ones and the ellipsis.
    text.contains(['.', '!', '?', '。', '！', '？', '…'])
}
