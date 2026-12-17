//! Source rows that can be expressed by a native grid without changing their links.
use super::{attr, contains_ci, Handlers, Html, Selector};
use htmd::{HtmlToMarkdown, HtmlToMarkdownBuilder};

/// Semplice sets the large-screen widths on the columns of each named row.
/// A partial row can depend on offsets, which a ratio alone cannot express.
fn column_ratios(html: &str) -> std::collections::HashMap<String, Vec<u8>> {
    let mut rows = std::collections::HashMap::new();
    if !contains_ci(html, "<smp-row") { return rows; }
    let doc = Html::parse_fragment(html);
    for row in doc.select(&Selector::parse("smp-row[id]").expect("static selector")) {
        let widths: Option<Vec<_>> = row.child_elements().map(|cell| {
            if cell.value().name() != "smp-column" { return None; }
            cell.value().attr("data-xl-width")?.parse::<u8>().ok().filter(|w| *w > 0)
        }).collect();
        let Some(widths) = widths else { continue };
        if (2..=moss_core::ast::shortcode_extract::MAX_GRID_COLUMNS as usize).contains(&widths.len())
            && widths.iter().copied().map(u16::from).sum::<u16>() == 12 {
            rows.insert(attr(row.value(), "id").to_string(), widths);
        }
    }
    rows
}

pub(super) fn builder(html: &str) -> HtmlToMarkdownBuilder {
    let rows = column_ratios(html);
    let builder = HtmlToMarkdown::builder();
    if rows.is_empty() { return builder; }
    builder
        .add_handler(vec!["smp-row"], move |handlers: &dyn Handlers, el: htmd::Element| {
            let widths = el.attrs.iter().find(|a| &*a.name.local == "id").and_then(|a| rows.get(a.value.trim()));
            let Some(widths) = widths else { return handlers.fallback(el) };
            let cells: Vec<_> = el.node.children.borrow().iter()
                .filter_map(|node| handlers.handle(node))
                .map(|cell| cell.content.trim().to_string()).filter(|cell| !cell.is_empty()).collect();
            // A leading link can turn a column into a preview card and trigger a fetch.
            let unsafe_cell = |cell: &String| cell.starts_with('[') || cell.lines().any(|line| {
                let text = line.trim();
                text == "+++" || text.starts_with(":::")
            });
            if cells.len() != widths.len() || cells.iter().any(unsafe_cell) {
                return Some(format!("\n\n{}\n\n", cells.join("\n\n")).into());
            }
            let ratio = widths.iter().map(u8::to_string).collect::<Vec<_>>().join(":");
            Some(format!("\n\n:::grid {} {ratio}\n{}\n:::\n\n", widths.len(), cells.join("\n+++\n")).into())
        })
}
