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
    if rows.is_empty() && !contains_ci(html, "hero-grid") { return builder; }
    builder
        .add_handler(vec!["div"], |handlers: &dyn Handlers, el: htmd::Element| {
            let class = el.attrs.iter().find(|a| &*a.name.local == "class").map_or("", |a| &*a.value);
            let has = |name| class.split_ascii_whitespace().any(|c| c == name);
            if !has("hero-grid") || has("is-hero-image-right") == has("is-hero-image-left") {
                return handlers.fallback(el);
            }
            let content = handlers.walk_children(el.node).content;
            let split = content.trim().split_once('\n').filter(|(image, words)| {
                super::super::emit::is_picture_line(image.trim()) && words.trim_start().starts_with("# ")
            });
            let Some((image, words)) = split else { return handlers.fallback(el) };
            let (first, second) = if has("is-hero-image-right") { (words, image) } else { (image, words) };
            let grid = format!(":::grid 2 {{page}}\n{}\n+++\n{}\n:::", first.trim(), second.trim());
            if !plain_grid(&grid, 2) { return handlers.fallback(el); }
            Some(format!("\n\n{grid}\n\n").into())
        })
        .add_handler(vec!["smp-row"], move |handlers: &dyn Handlers, el: htmd::Element| {
            let widths = el.attrs.iter().find(|a| &*a.name.local == "id").and_then(|a| rows.get(a.value.trim()));
            let Some(widths) = widths else { return handlers.fallback(el) };
            let cells: Vec<_> = el.node.children.borrow().iter()
                .filter_map(|node| handlers.handle(node))
                .map(|cell| cell.content.trim().to_string()).filter(|cell| !cell.is_empty()).collect();
            let ratio = widths.iter().map(u8::to_string).collect::<Vec<_>>().join(":");
            let grid = format!(":::grid {} {ratio}\n{}\n:::", widths.len(), cells.join("\n+++\n"));
            let body = if plain_grid(&grid, widths.len()) { grid } else { cells.join("\n\n") };
            Some(format!("\n\n{body}\n\n").into())
        })
}

// A link cell would replace the source text with a card and might fetch its target.
fn plain_grid(markdown: &str, expected: usize) -> bool {
    use moss_core::ast::{parse, Block, Shortcode};
    let doc = parse(markdown);
    let [Block::Shortcode(Shortcode::Grid(grid))] = doc.blocks.as_slice() else { return false };
    grid.cells.len() == expected && grid.cells.iter().all(|cell| {
        !cell.is_empty() && crate::build::render::grid_cells::link_cell(cell).is_none()
    })
}
