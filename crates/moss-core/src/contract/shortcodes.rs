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
#[derive(serde::Serialize)]
pub struct ShortcodeAttrSpec {
    /// Attribute name as written in `{name=…}`.
    pub name: &'static str,
    /// Non-empty when the attribute's VALUE names an asset file: editors
    /// scope asset search to these kinds. Empty for plain attrs
    /// (`cols=`, `button=`, …).
    pub asset_kinds: &'static [ExtKind],
    /// True for a bare keyword inserted without `=` (`{scroll}`); false for
    /// an ordinary `key=value` attribute.
    pub flag: bool,
}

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
        ShortcodeKind::Subscribe => (
            &[
                ShortcodeAttrSpec { name: "button", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "placeholder", asset_kinds: &[], flag: false },
            ],
            None,
            "subscribe {button=\"${1:Subscribe}\"}\n:::",
        ),
        ShortcodeKind::Buttons => (
            &[],
            None,
            "buttons\n[${1:Get started}](${2:/})\n:::",
        ),
        ShortcodeKind::Gallery => (
            &[
                ShortcodeAttrSpec { name: "per-line", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "wide", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "page", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "screen", asset_kinds: &[], flag: true },
            ],
            None,
            "gallery ${1:3}\n![](${2:photo.jpg})\n:::",
        ),
        ShortcodeKind::Hero => (
            &[
                ShortcodeAttrSpec {
                    name: "image",
                    asset_kinds: &[ExtKind::Image, ExtKind::Video],
                    flag: false,
                },
                // Width words are bare keywords (`{wide}`), never `wide=…`.
                ShortcodeAttrSpec { name: "wide", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "page", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "screen", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "alt", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "caption", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "header", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "mobile", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "align", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "panel", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "fade", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "max-height", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "dark", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "from", asset_kinds: &[], flag: false },
            ],
            Some("image"),
            "hero {image=${1:photo.jpg}}\n# ${2:Title}\n${3:Subtitle}\n:::",
        ),
        ShortcodeKind::Grid => (
            &[
                ShortcodeAttrSpec { name: "per-line", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "wide", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "page", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "screen", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "scroll", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "summary", asset_kinds: &[], flag: true },
                ShortcodeAttrSpec { name: "label", asset_kinds: &[], flag: false },
            ],
            None,
            "grid ${1:2}\n${2:cell one}\n+++\n${3:cell two}\n:::",
        ),
        ShortcodeKind::Recent => (
            &[
                ShortcodeAttrSpec { name: "count", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "since", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "last", asset_kinds: &[], flag: false },
            ],
            None,
            "recent {count=${1:5}}\n${2:No posts yet.}\n:::",
        ),
        ShortcodeKind::Form => (
            &[
                ShortcodeAttrSpec { name: "next", asset_kinds: &[], flag: false },
                ShortcodeAttrSpec { name: "button", asset_kinds: &[], flag: false },
            ],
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
}
