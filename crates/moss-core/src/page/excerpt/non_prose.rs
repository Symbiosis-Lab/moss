//! What the excerpt must not read as prose, asked of the parser.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// A bullet is drawn, never text; a number (`1986.`) is something the page says.
#[derive(Clone, Copy)]
pub(super) enum ItemMarker {
    Bullet,
    Number,
}

/// The excerpt's parser-derived view of `markdown`: which source lines are
/// not prose at all, and where every footnote *marker* sits.
pub(super) struct NonProseView {
    /// 0-based indices of lines the excerpt must skip entirely: code blocks
    /// and the HOISTED (doc-order-first) definition of each footnote label.
    pub(super) skip_lines: HashSet<usize>,
    /// The first text line of each list item.
    pub(super) items: HashMap<usize, ItemMarker>,
    /// Markers whose text the page shows without them: each bullet, each task
    /// checkbox, and the `[^label]:` of each REPEAT footnote definition.
    markers: Vec<Range<usize>>,
    /// Every `[^label]` reference as (line, span, label). Whether the page
    /// shows it as a superscript number depends on the index; see
    /// [`NonProseView::redact`].
    pub(super) references: Vec<(usize, Range<usize>, String)>,
}

impl NonProseView {
    /// `markdown` with the spans the page never renders as prose text blanked
    /// out: every one of its `markers`, and each reference whose label `indexed`
    /// owns. A token whose label the index does not own renders literally,
    /// the way `render_marker` is gated. Newlines are preserved, so line
    /// indices agree with `skip_lines`; span bounds are parser offsets, so
    /// they land on char boundaries.
    pub(super) fn redact(&self, markdown: &str, indexed: impl Fn(&str) -> bool) -> String {
        let references = self
            .references
            .iter()
            .filter(|(_, _, label)| indexed(label))
            .map(|(_, span, _)| span);
        let mut cut = vec![false; markdown.len()];
        for span in self.markers.iter().chain(references) {
            for flag in &mut cut[span.start.min(markdown.len())..span.end.min(markdown.len())] {
                *flag = true;
            }
        }
        let mut redacted = String::with_capacity(markdown.len());
        for (i, ch) in markdown.char_indices() {
            if ch == '\n' || !cut[i] {
                redacted.push(ch);
            }
        }
        redacted
    }
}

/// Build the excerpt's [`NonProseView`], asking pulldown for byte ranges
/// because no line predicate can decide any of these questions. A footnote
/// definition can be nested in a blockquote, a callout or a list item
/// (`> [^a]: note` — which the renderer hoists out of the body), and a line
/// that LOOKS like one can sit inside a code block (`    [^a]: sample` —
/// which the renderer leaves as code). Two earlier versions of this skip
/// used a line test and were wrong in both directions.
///
/// Code blocks are skipped because the line walk already intends to skip
/// them: it drops the fence lines but used to collect everything between
/// them, so a page opening with a code sample published that sample as its
/// `<meta name="description">`.
///
/// Only the doc-order-FIRST definition of a label is skipped — the one the
/// renderer hoists (`footnotes::is_hoisted` decides by that same
/// first-in-doc-order identity). A REPEAT definition renders its body in
/// place, so its lines stay prose; only its `[^label]:` marker
/// (which the page never shows) is redacted, span-exact from the parser:
/// the marker runs from the definition's start to its first child's start.
///
/// References are redacted here — at their parser-reported spans — rather
/// than string-matched later, so a `[^a]` inside a code span or (on a
/// math-ON site) inside `$…$` survives exactly when the page displays it.
pub(super) fn non_prose_view(markdown: &str, math: bool) -> NonProseView {
    use pulldown_cmark::{Event, Tag};

    // Byte offset at which each line starts, so a range maps to line indices.
    let mut line_starts: Vec<usize> = vec![0];
    line_starts.extend(markdown.match_indices('\n').map(|(i, _)| i + 1));
    let line_of = |offset: usize| match line_starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };

    let mut skip_lines = HashSet::new();
    let mut markers: Vec<Range<usize>> = Vec::new();
    let mut items = HashMap::new();
    let mut references = Vec::new();
    let mut seen_definitions: HashSet<String> = HashSet::new();

    // The SAME math the page parses with — see `extract_description`.
    let options = crate::ast::parser_options(math);
    let mut events = crate::ast::pulldown(markdown, options)
        .into_offset_iter()
        .peekable();
    // Where a container's marker stops: at its first child, or at its end when
    // it is empty (the next event closes it).
    // allow:math-events-ignored — reads one event's OFFSET; no payload is consumed.
    let content_start = |range: &Range<usize>, next: Option<&(Event, Range<usize>)>| match next {
        Some((Event::End(_), _)) | None => range.end,
        Some((_, child)) => child.start.clamp(range.start, range.end),
    };
    while let Some((event, range)) = events.next() {
        // allow:math-events-ignored — routes on event KIND to mark lines and
        // spans; the excerpt's text is the SOURCE, so an equation's bytes stay.
        match event {
            Event::Start(Tag::Item) => {
                let content_start = content_start(&range, events.peek());
                let number = markdown.as_bytes().get(range.start).is_some_and(u8::is_ascii_digit);
                let marker = if number { ItemMarker::Number } else { ItemMarker::Bullet };
                items.insert(line_of(content_start), marker);
                if !number {
                    markers.push(range.start..content_start);
                }
            }
            Event::TaskListMarker(_) => markers.push(range),
            Event::Start(Tag::CodeBlock(_)) => {
                // `range.end` is exclusive and typically points at the
                // newline that ends the block, so step back one byte
                // before mapping it.
                let last = line_of(range.end.saturating_sub(1).max(range.start));
                for l in line_of(range.start)..=last {
                    skip_lines.insert(l);
                }
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                if seen_definitions.insert(label.to_string()) {
                    // Doc-order-first: hoisted to the endnotes, so none of
                    // its lines are body prose. (A definition nested INSIDE
                    // this range is a first sighting of its own label and
                    // gets marked on its own event; ranges overlapping is
                    // idempotent.)
                    let last = line_of(range.end.saturating_sub(1).max(range.start));
                    for l in line_of(range.start)..=last {
                        skip_lines.insert(l);
                    }
                } else {
                    // Repeat: the body renders in place, the marker does
                    // not. The marker is everything before the first child
                    // event; an empty repeat renders nothing at all.
                    let content_start = content_start(&range, events.peek());
                    markers.push(range.start..content_start);
                }
            }
            Event::FootnoteReference(label) => {
                references.push((line_of(range.start), range, label.to_string()));
            }
            _ => {}
        }
    }

    NonProseView {
        skip_lines,
        items,
        markers,
        references,
    }
}
