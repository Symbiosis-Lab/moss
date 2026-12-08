//! Contract entries for numbers and bars counted from a listing's pages.

use super::{ComponentEntry, DataAttr, Status};

const SEGMENT: DataAttr = DataAttr {
    name: "data-segment",
    values: &["1", "2", "3", "4", "5", "6", "7"],
    default: "",
    description: "Which value of `by:` a bar segment, or its key entry, stands for, counting from the first; it picks `--moss-bar-fill-<n>`. A segment for pages with no value has none.",
};

const VALUE: DataAttr = DataAttr {
    name: "data-value",
    values: &[],
    default: "",
    description: "The slug of the `by:` value a segment or key entry stands for, so a site can colour one value by name.",
};

pub(super) const ENTRIES: &[ComponentEntry] = &[
    ComponentEntry {
        class: "moss-count",
        kind: "standalone",
        parent: "",
        data_attrs: &[],
        example_html: r#"<span class="moss-count">12</span>"#,
        example_markdown: r#"![[programmes/|style:count,where:status=open]]"#,
        status: Status::Emerging,
        since: "1",
        description: "A number drawn inside a sentence by `style:count`: how many pages the listing holds, after `where:`. Rebuilt whenever one of those pages changes.",
    },
    ComponentEntry {
        class: "moss-bars",
        kind: "container",
        parent: "",
        data_attrs: &[],
        example_html: r#"<ul class="moss-bars"><li><a href="/regions/berlin/"><span class="moss-bar-label">Berlin</span><svg class="moss-bar" viewBox="0 0 5 1" preserveAspectRatio="none" role="img" aria-label="Berlin: 5"><rect x="0" width="5" height="1"/></svg><span class="moss-bar-count">5</span></a></li></ul>"#,
        example_markdown: r#"![[regions/|style:bars,by:status]]"#,
        status: Status::Emerging,
        since: "1",
        description: "Bars drawn by `style:bars`: one row per group of the listing's pages (a term of a kind, or a subfolder), each a link to the group with its label, a bar as long as its count and the count. `by:` splits each bar into a segment per value of that field, and `count:<kind>` counts each group's namesake term in that kind.",
    },
    ComponentEntry {
        class: "moss-bar-label",
        kind: "instance",
        parent: "moss-bars",
        data_attrs: &[],
        example_html: r#"<span class="moss-bar-label">Berlin</span>"#,
        example_markdown: "",
        status: Status::Emerging,
        since: "1",
        description: "The group's name at the start of a bar row.",
    },
    ComponentEntry {
        class: "moss-bar",
        kind: "instance",
        parent: "moss-bars",
        data_attrs: &[SEGMENT, VALUE],
        example_html: r#"<svg class="moss-bar" viewBox="0 0 5 1" preserveAspectRatio="none" role="img" aria-label="Berlin: 5"><rect x="0" width="2" height="1" data-segment="1" data-value="funded"/><rect x="2" width="3" height="1" data-segment="2" data-value="waiting"/></svg>"#,
        example_markdown: "",
        status: Status::Emerging,
        since: "1",
        description: "One bar: an inline SVG scaled to the largest row, a `rect` per segment. The data attributes are on its `rect`s.",
    },
    ComponentEntry {
        class: "moss-bar-count",
        kind: "instance",
        parent: "moss-bars",
        data_attrs: &[],
        example_html: r#"<span class="moss-bar-count">5</span>"#,
        example_markdown: "",
        status: Status::Emerging,
        since: "1",
        description: "The row's count at its end; with `by:`, \"{n} of {total}\": the first value's count, then the row's.",
    },
    ComponentEntry {
        class: "moss-bars-key",
        kind: "standalone",
        parent: "",
        data_attrs: &[SEGMENT, VALUE],
        example_html: r#"<p class="moss-bars-key"><span data-segment="1" data-value="funded">funded</span><span data-segment="2" data-value="waiting">waiting</span></p>"#,
        example_markdown: "",
        status: Status::Emerging,
        since: "1",
        description: "The key under bars split `by:` a field, the element right after `.moss-bars` (not inside it): one entry per value, in segment order, its swatch in that segment's colour. The data attributes are on its `span`s.",
    },
];
