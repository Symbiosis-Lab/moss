//! Shortcode authoring catalog — the single source for "what shortcodes
//! exist, what attributes they take, and which of those name assets".
//!
//! Plainly: the editor's slash menu and fence autocomplete used to hand-copy
//! this knowledge in TypeScript (`SHORTCODE_CATALOG`, `ASSET_ATTR_BY_SHORTCODE`)
//! and the copies drifted. This table is generated into
//! the frontend editor's `shortcodes.generated.ts` by the `shortcode-catalog`
//! emitter in the desktop app's codegen binary, CI-diff-gated like
//! `bindings.ts` — so the fact lives in Rust, once.
//!
//! Presentation (labels, hints, translations) is NOT here, with one exception:
//! a one-line English `summary` for hosts with no strings of their own (an
//! editor plugin reading `moss describe`). Hosts that have their own i18n
//! overlay it.
//!
//! The `entry()` match is total over [`ShortcodeKind`] — adding a variant
//! fails compilation HERE until the catalog describes it.

use crate::ast::shortcode::ShortcodeKind;
use crate::resolve::ext_kind::ExtKind;

/// One attribute a shortcode accepts on its opening fence line.
#[derive(serde::Serialize, Clone, Copy)]
pub struct ShortcodeAttrSpec {
    /// Attribute name as written in `{name=…}`.
    pub name: &'static str,
    /// Non-empty when the attribute's VALUE names an asset file: editors
    /// scope asset search to these kinds. Empty for plain attrs
    /// (`per-line=`, `button=`, …).
    pub asset_kinds: &'static [ExtKind],
    /// True for a bare keyword inserted without `=` (`{scroll}`); false for
    /// an ordinary `key=value` attribute.
    pub flag: bool,
    /// The whole numbers a `key=value` attribute takes, when they are a short
    /// closed range (`per-line`: 1 to 6), so an editor can offer them as choices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<(u8, u8)>,
    /// The words a `key=value` attribute takes, when they are a closed set.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub values: &'static [&'static str],
    /// Flags sharing a group exclude each other: the parser keeps the last one
    /// written, so an editor sets one member by replacing any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<&'static str>,
}

impl ShortcodeAttrSpec {
    const fn value(name: &'static str) -> Self {
        Self { name, asset_kinds: &[], flag: false, range: None, values: &[], group: None }
    }
    const fn flag(name: &'static str) -> Self {
        Self { flag: true, ..Self::value(name) }
    }
    const fn asset(name: &'static str, asset_kinds: &'static [ExtKind]) -> Self {
        Self { asset_kinds, ..Self::value(name) }
    }
    const fn width(name: &'static str) -> Self {
        Self { group: Some("width"), ..Self::flag(name) }
    }
}

const WIDTHS: [ShortcodeAttrSpec; 3] =
    [ShortcodeAttrSpec::width("wide"), ShortcodeAttrSpec::width("page"), ShortcodeAttrSpec::width("screen")];
const PER_LINE: ShortcodeAttrSpec = ShortcodeAttrSpec { range: Some((1, 6)), ..ShortcodeAttrSpec::value("per-line") };

/// How a block reads the column count written first on its fence line (`:::grid 3`) or as
/// `per-line=`. `tests/fixtures/fence-counts.vectors.json` holds the lines and counts the
/// parser reads.
#[derive(serde::Serialize, Clone, Copy)]
pub struct CountSpec {
    /// A ratio (`1:2`) counts as its parts; otherwise only a whole number is a count.
    pub ratio: bool,
    /// Words that, written first, give the block its own layout and turn the count off.
    pub layout_words: &'static [&'static str],
}

const GRID_COUNT: CountSpec = CountSpec { ratio: true, layout_words: &[] };
const GALLERY_COUNT: CountSpec = CountSpec { ratio: false, layout_words: &["rows", "marquee"] };

const SUBSCRIBE: &[ShortcodeAttrSpec] = &[ShortcodeAttrSpec::value("button"), ShortcodeAttrSpec::value("placeholder")];
const GALLERY: &[ShortcodeAttrSpec] = &[PER_LINE, WIDTHS[0], WIDTHS[1], WIDTHS[2]];
const HERO: &[ShortcodeAttrSpec] = &[
    ShortcodeAttrSpec::asset("image", &[ExtKind::Image, ExtKind::Video]),
    // Width words are bare keywords (`{wide}`), never `wide=…`.
    WIDTHS[0],
    WIDTHS[1],
    WIDTHS[2],
    ShortcodeAttrSpec::value("alt"),
    ShortcodeAttrSpec::value("caption"),
    ShortcodeAttrSpec::value("header"),
    ShortcodeAttrSpec::value("mobile"),
    ShortcodeAttrSpec::value("align"),
    ShortcodeAttrSpec::value("panel"),
    ShortcodeAttrSpec::value("fade"),
    ShortcodeAttrSpec::value("max-height"),
    ShortcodeAttrSpec::value("dark"),
    ShortcodeAttrSpec::value("from"),
];
const GRID: &[ShortcodeAttrSpec] = &[
    PER_LINE,
    WIDTHS[0],
    WIDTHS[1],
    WIDTHS[2],
    ShortcodeAttrSpec::flag("scroll"),
    ShortcodeAttrSpec::flag("collage"),
    ShortcodeAttrSpec { values: &["equal"], ..ShortcodeAttrSpec::value("rows") },
    ShortcodeAttrSpec::value("label"),
];
const RECENT: &[ShortcodeAttrSpec] =
    &[ShortcodeAttrSpec::value("count"), ShortcodeAttrSpec::value("since"), ShortcodeAttrSpec::value("last")];
const FORM: &[ShortcodeAttrSpec] = &[ShortcodeAttrSpec::value("next"), ShortcodeAttrSpec::value("button")];

/// The full authoring contract for one shortcode.
pub struct ShortcodeCatalogEntry {
    pub kind: ShortcodeKind,
    /// Fence name (`:::name`), equal to `kind.name()`.
    pub name: &'static str,
    pub attrs: &'static [ShortcodeAttrSpec],
    /// The opening-line attribute that names this shortcode's asset, if any
    /// (`hero` → `image`). `gallery` is deliberately absent: its assets are
    /// markdown embeds in the BODY, which editors already see as embeds.
    pub asset_attr: Option<&'static str>,
    /// Canonical English insertion template, CM6 snippet syntax
    /// (`${n:placeholder}` tab stops). Hosts may localise placeholders;
    /// the structure here is the one insertion grammar.
    pub canonical_template: &'static str,
    /// Whether editors offer this shortcode to authors — every kind today..
    pub authorable: bool,
    /// What the block is, in a few English words, for a completion list.
    pub summary: &'static str,
    /// How the block reads a column count; `None` when it takes none.
    pub count: Option<CountSpec>,
}

/// The catalog, in [`ShortcodeKind::all`] order (stable, deterministic).
pub fn catalog() -> Vec<ShortcodeCatalogEntry> {
    ShortcodeKind::all().map(entry).collect()
}

fn entry(kind: ShortcodeKind) -> ShortcodeCatalogEntry {
    let (attrs, asset_attr, canonical_template): (
        &'static [ShortcodeAttrSpec],
        Option<&'static str>,
        &'static str,
    ) = match kind {
        ShortcodeKind::Subscribe => (SUBSCRIBE, None, "subscribe {button=\"${1:Subscribe}\"}\n:::"),
        ShortcodeKind::Buttons => (&[], None, "buttons\n[${1:Get started}](${2:/})\n:::"),
        ShortcodeKind::Gallery => (GALLERY, None, "gallery ${1:3}\n![](${2:photo.jpg})\n:::"),
        ShortcodeKind::Hero => (HERO, Some("image"), "hero\n![](${1:photo.jpg})\n# ${2:Title}\n${3:Subtitle}\n:::"),
        ShortcodeKind::Grid => (GRID, None, "grid ${1:2}\n${2:cell one}\n+++\n${3:cell two}\n:::"),
        ShortcodeKind::Recent => (RECENT, None, "recent {count=${1:5}}\n${2:No posts yet.}\n:::"),
        ShortcodeKind::Form => (
            FORM,
            None,
            "form {#${1:request} next=${2:/thanks/}}\n- ${3:Your name} *\n- ${4:Email} * {type=email}\n:::",
        ),
    };
    ShortcodeCatalogEntry {
        kind,
        name: kind.name(),
        attrs,
        asset_attr,
        canonical_template,
        authorable: true,
        summary: summary(kind),
        count: match kind {
            ShortcodeKind::Grid => Some(GRID_COUNT),
            ShortcodeKind::Gallery => Some(GALLERY_COUNT),
            _ => None,
        },
    }
}

fn summary(kind: ShortcodeKind) -> &'static str {
    match kind {
        ShortcodeKind::Subscribe => "Email signup form",
        ShortcodeKind::Buttons => "Row of link buttons",
        ShortcodeKind::Gallery => "Photo grid",
        ShortcodeKind::Hero => "Full-width banner with image and text",
        ShortcodeKind::Grid => "Grid of text and images",
        ShortcodeKind::Recent => "List of recent posts",
        ShortcodeKind::Form => "Request form, one field per line",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_every_kind_exactly_once() {
        let cat = catalog();
        assert_eq!(cat.len(), ShortcodeKind::all().count());
        let names: std::collections::HashSet<_> = cat.iter().map(|e| e.name).collect();
        assert_eq!(names.len(), cat.len(), "duplicate fence names");
    }

    #[test]
    fn name_matches_serde_snake_case() {
        for e in catalog() {
            let serde_name = serde_json::to_string(&e.kind).expect("serialize");
            assert_eq!(serde_name, format!("\"{}\"", e.name));
        }
    }

    #[test]
    fn asset_attr_names_a_declared_asset_attr() {
        for e in catalog() {
            if let Some(attr) = e.asset_attr {
                let hit = e.attrs.iter().find(|a| a.name == attr);
                let hit = hit.unwrap_or_else(|| {
                    panic!("{}: asset_attr `{attr}` is not in attrs", e.name)
                });
                assert!(
                    !hit.asset_kinds.is_empty(),
                    "{}: asset_attr `{attr}` declares no asset kinds",
                    e.name
                );
            }
            // And the inverse: an opening-line attr with asset kinds must be
            // reachable — i.e. be THE asset_attr — or editors could never
            // search assets for it.
            for a in e.attrs.iter().filter(|a| !a.asset_kinds.is_empty()) {
                assert_eq!(
                    e.asset_attr,
                    Some(a.name),
                    "{}: attr `{}` carries asset kinds but is not the asset_attr",
                    e.name,
                    a.name
                );
            }
        }
    }

    #[test]
    fn template_opens_with_the_fence_name_and_closes_the_fence() {
        for e in catalog() {
            assert!(
                e.canonical_template.starts_with(e.name),
                "{}: template must start with the fence name (inserted after `:::`)",
                e.name
            );
            assert!(
                e.canonical_template.ends_with(":::"),
                "{}: template must close its fence",
                e.name
            );
        }
    }

    #[test]
    fn grid_and_gallery_templates_teach_the_positional_form() {
        // Docs lead with `:::grid 2` / `:::gallery 3`; the insertion snippet
        // should teach the same shape rather than the named `per-line=`
        // attribute, and must never regress to the deprecated `cols=`.
        for name in ["grid", "gallery"] {
            let e = catalog().into_iter().find(|e| e.name == name).expect("entry");
            assert!(
                !e.canonical_template.contains("cols=") && !e.canonical_template.contains("per-line="),
                "{name}: canonical template should teach the positional form, got {:?}",
                e.canonical_template
            );
        }
    }

    #[test]
    fn hero_template_writes_its_picture_as_an_embed_in_the_body() {
        let e = catalog().into_iter().find(|e| e.kind == ShortcodeKind::Hero).expect("hero entry");
        let doc = crate::ast::parser::parse(&format!(":::{}\n", template_with_wide(e.canonical_template).trim_start_matches(":::")));
        let hero = doc
            .blocks
            .iter()
            .find_map(|b| match b {
                crate::ast::Block::Shortcode(crate::ast::Shortcode::Hero(h)) => Some(h),
                _ => None,
            })
            .expect("the template parses as a hero");
        assert!(!e.canonical_template.contains("image="), "{:?}", e.canonical_template);
        assert!(hero.image.is_some(), "the template's body embed is the hero's picture");
        assert!(!hero.overlay_text.is_empty(), "the words stay the overlay");
    }

    #[test]
    fn grid_scroll_is_a_flag_attr_label_is_not() {
        let grid = catalog()
            .into_iter()
            .find(|e| e.kind == ShortcodeKind::Grid)
            .expect("grid entry");
        let scroll = grid.attrs.iter().find(|a| a.name == "scroll").expect("scroll attr");
        assert!(scroll.flag, "`scroll` inserts without `=`, editors need `flag: true`");
        let label = grid.attrs.iter().find(|a| a.name == "label").expect("label attr");
        assert!(!label.flag, "`label` takes a value; it is not a bare flag");
    }

    #[test]
    fn grid_and_gallery_name_the_column_count_attr_per_line() {
        // `cols` was renamed: "columns" is the wrong word under vertical
        // typesetting, where the grid's tracks run along the line rather
        // than down a column. `cols=` still parses (deprecated alias) but
        // is not the catalog's own name for the attribute any more.
        for kind in [ShortcodeKind::Grid, ShortcodeKind::Gallery] {
            let e = catalog().into_iter().find(|e| e.kind == kind).expect("entry");
            assert!(
                e.attrs.iter().any(|a| a.name == "per-line"),
                "{}: catalog should name the attr `per-line`",
                e.name
            );
            assert!(
                !e.attrs.iter().any(|a| a.name == "cols"),
                "{}: catalog should not advertise the deprecated `cols` name",
                e.name
            );
        }
    }

    #[test]
    fn hero_value_attrs_are_read_by_the_parser() {
        // Each listed `key=value` attribute must set something on the parsed
        // hero, so a name the parser ignores (or a typo) cannot be offered.
        use crate::ast::node::Block;
        use crate::ast::shortcode::Shortcode;
        let hero = catalog().into_iter().find(|e| e.kind == ShortcodeKind::Hero).expect("hero entry");
        for a in hero.attrs.iter().filter(|a| !a.flag && a.asset_kinds.is_empty()) {
            let value = if a.name == "max-height" { "500px" } else { "x" };
            let md = format!(":::hero {{image=a.jpg {}={value}}}\n# T\n:::\n", a.name);
            let doc = crate::ast::parser::parse(&md);
            let h = doc
                .blocks
                .iter()
                .find_map(|b| match b {
                    Block::Shortcode(Shortcode::Hero(h)) => Some(h),
                    _ => None,
                })
                .expect("hero block");
            let set = match a.name {
                "alt" => !h.image_alt.is_empty(),
                "caption" => !h.caption.is_empty(),
                "header" => h.header.is_some(),
                "mobile" => h.mobile.is_some(),
                "align" => h.align.is_some(),
                "panel" => h.panel.is_some(),
                "fade" => h.fade.is_some(),
                "max-height" => h.max_height.is_some(),
                "dark" => h.dark.is_some(),
                "from" => h.from.is_some(),
                _ => false,
            };
            assert!(set, "hero: `{}=x` sets nothing on the parsed hero", a.name);
        }
    }

    #[test]
    fn flags_are_exactly_the_attrs_the_parser_takes_bare() {
        // The attribute parser accepts a bare keyword only for the width words
        // and `scroll`; `wide=x` is stored as an ordinary pair and sets no
        // width. So an attr is a flag exactly when its bare form parses.
        for e in catalog() {
            for a in e.attrs {
                let bare = crate::ast::attrs::parse_attrs(&format!("{{{}}}", a.name)).is_ok();
                assert_eq!(bare, a.flag, "{}: `{}` has flag: {} but bare parse ok: {bare}", e.name, a.name, a.flag);
            }
        }
    }

    #[test]
    fn every_shortcode_leaves_no_block_syntax_behind() {
        for e in catalog() {
            let source = template_with_wide(e.canonical_template);
            let left = crate::ast::shortcode_extract::without_block_syntax(&source);
            for line in left.lines() {
                let t = line.trim();
                assert!(
                    !t.starts_with(":::") && t != "+++" && !t.contains("{wide") && !t.contains("{type="),
                    "{}: `{t}` is block syntax, left in {left:?}",
                    e.name
                );
            }
        }
    }

    /// The template as an author would type it, with `{wide}` in its
    /// attribute block and the snippet tab stops replaced by their text.
    fn template_with_wide(template: &str) -> String {
        let mut plain = String::new();
        let mut rest = template;
        while let Some(start) = rest.find("${") {
            plain.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let end = after.find('}').expect("closed tab stop");
            plain.push_str(after[..end].split_once(':').map_or("", |(_, text)| text));
            rest = &after[end + 1..];
        }
        plain.push_str(rest);
        let (first, tail) = plain.split_once('\n').unwrap_or((&plain, ""));
        let first = if first.contains('{') { first.replacen('{', "{wide ", 1) } else { format!("{first} {{wide}}") };
        format!(":::{first}\n{tail}\n")
    }

    #[test]
    fn width_readers_offer_exactly_the_parsers_width_words() {
        // A shortcode reads the width word when `{wide}` in its fence shows up
        // as `width: Some("wide")` on the parsed block; those must offer the
        // parser's width words, and the rest none.
        let mut expected: Vec<&str> = crate::ast::attrs::WIDTH_TOKENS
            .iter()
            .filter(|(word, value)| word == value && *word != "body")
            .map(|(word, _)| *word)
            .collect();
        expected.sort_unstable();
        let mut readers = Vec::new();
        for e in catalog() {
            let doc = crate::ast::parser::parse(&template_with_wide(e.canonical_template));
            let reads_width = format!("{:?}", doc.blocks).contains("width: Some(\"wide\")");
            if reads_width {
                readers.push(e.name);
            }
            let mut got: Vec<&str> = e
                .attrs
                .iter()
                .filter(|a| crate::ast::attrs::WIDTH_TOKENS.iter().any(|(w, _)| *w == a.name))
                .map(|a| a.name)
                .collect();
            got.sort_unstable();
            assert_eq!(got, if reads_width { expected.clone() } else { Vec::new() }, "{}: width words", e.name);
        }
        assert!(readers.contains(&"hero") && readers.contains(&"grid") && readers.contains(&"gallery"), "readers found: {readers:?}");
    }

    /// The parsed block a one-cell shortcode with `settings` in its braces
    /// builds, as text, so two settings can be compared by what they change.
    fn parsed_with(name: &str, settings: &str) -> String {
        let body = if name == "gallery" { "![](a.jpg)" } else { "a" };
        let doc = crate::ast::parser::parse(&format!(":::{name} {{{settings}}}\n{body}\n:::\n"));
        format!("{:?}", doc.blocks)
    }

    #[test]
    fn every_value_the_catalog_offers_changes_the_parsed_block() {
        // Editors offer `range`, `values` and grouped flags as one-press
        // choices, so each must parse and change the block it is offered on.
        for e in catalog() {
            let plain = parsed_with(e.name, "");
            for a in e.attrs {
                let mut written: Vec<String> = a.values.iter().map(|v| format!("{}={v}", a.name)).collect();
                if let Some((min, max)) = a.range {
                    // `1` is the default the parser falls back to, so compare
                    // each choice with the next instead of with the plain block.
                    let counts: Vec<String> = (min..=max).map(|n| parsed_with(e.name, &format!("{}={n}", a.name))).collect();
                    assert!(counts.windows(2).all(|w| w[0] != w[1]), "{}: some `{}` choices build the same block", e.name, a.name);
                }
                if a.group.is_some() {
                    written.push(a.name.to_string());
                }
                for w in written {
                    assert_ne!(parsed_with(e.name, &w), plain, "{}: `{{{w}}}` changes nothing", e.name);
                }
            }
        }
    }

    #[test]
    fn grid_lists_every_word_its_parser_reads() {
        // `collage` and `rows=equal` were documented and parsed but missing
        // here, so completion never offered them: any word that changes a
        // parsed grid must be in its catalog.
        let grid = catalog().into_iter().find(|e| e.kind == ShortcodeKind::Grid).expect("grid entry");
        let plain = parsed_with("grid", "");
        let candidates = ["per-line=2", "rows=equal", "label=x", "scroll", "collage", "accordion", "wide", "page", "screen"];
        for w in candidates {
            let name = w.split('=').next().unwrap_or(w);
            let read = parsed_with("grid", w) != plain;
            let listed = grid.attrs.iter().any(|a| a.name == name);
            assert_eq!(read, listed, "grid: `{{{w}}}` read by the parser: {read}, listed: {listed}");
        }
    }
}
