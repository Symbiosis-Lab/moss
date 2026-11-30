//! The named places in a page that the build and plugins fill (slots), and
//! which source file fills each.
//!
//! moss's HTML templates contain named insertion points (slots) where the
//! build pipeline injects per-feature content (the email subscribe form,
//! analytics scripts, footer attribution, etc.). Slot names are referenced
//! both internally (via `slots.merge(..., name)` keys) and externally (via
//! the public `slot:` frontmatter field on author markdown files).
//!
//! [`Slot::ALL`] is the only list of them; `is_authorable()` separates the
//! two surfaces it covers, and [`Slot::position`] carries the prose
//! `moss describe` prints.
//!
//! 1. **Frontmatter-targetable slots**: the names a markdown author may
//!    write in a `slot:` field, gated by `Slot::is_authorable()`.
//! 2. **Plugin-emit / template-marker slots**: every `<!-- slot:NAME -->`
//!    marker the template emits, the rest of which only native code and
//!    plugins fill.
//!
//! ## Public contract surface
//!
//! The `slot:` frontmatter value space is exactly the set of
//! `Slot::as_str()` outputs for variants where `is_authorable()` returns
//! true. Adding new variants is a minor-version contract addition; renaming
//! or removing one (or flipping a slot's authorability) is a breaking change.

use crate::page::site_page::SitePage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Last position before `</head>`. Used for stylesheets, scripts, meta.
    /// Producers: native code (analytics, beacon) and plugins. NOT
    /// author-targetable via frontmatter — head injection is a security
    /// boundary.
    HeadEnd,
    /// The single author-targetable footer slot. Filled by `footer.md` (or
    /// any file with `slot: footer-left` frontmatter); leads the footer
    /// chrome above the auto-generated link list.
    ///
    /// Naming note: the variant is `Footer` (one slot, no left/right pair),
    /// but `as_str()` returns `"footer-left"` to preserve the existing
    /// `slot: footer-left` frontmatter contract. The pre-verbatim era
    /// (commit 6e47a8024) had a `.footer-left` / `.footer-right` flex pair;
    /// the right half was retired (replaced by inline `:::subscribe`), and
    /// the left half survived as the only author-targetable footer slot.
    /// A future minor may deprecate `"footer-left"` in favor of `"footer"`
    /// with a migration cycle; that's not in this commit.
    Footer,
    /// Trailing footer position, after the auto-generated link list.
    /// Producers: native moss code (auto-injected subscribe form on
    /// moss-hosted sites without `footer.md`) and plugins via the enhance
    /// hook. Multiple producers compose by `slots.merge` priority.
    ///
    /// NOT author-targetable — markdown authors compose footer content
    /// via `footer.md` (which fills `Slot::Footer`) instead.
    FooterEnd,
    /// Inside `<article>`, after the title/date row. Article metadata — the
    /// review colophon, the book block. Article-only.
    AfterTitle,
    /// Inside `<article>`, before `</article>`. Article addenda. Article-only.
    /// An author fills it for a folder with a `slot:` partial, unlike the
    /// footer, whose scope is a language tree.
    BeforeArticleEnd,
    /// Between `</article>` and `</main>` — comments and reactions, which are
    /// *not* part of the article. Both content templates carry this marker, so
    /// it reaches folder-index and `layout: page` pages too; the other
    /// three article-area markers are article-only.
    AfterArticle,
    /// Before `</body>`. Scripts.
    BodyEnd,
}

impl Slot {
    /// Every slot moss emits a `<!-- slot:NAME -->` marker for, **in template
    /// order** — head, article, footer, body.
    ///
    /// The order is load-bearing for `inject_slots`, which walks this list to
    /// find and replace markers; it is the order the old `SLOT_NAMES` const
    /// used, preserved exactly.
    pub const ALL: [Slot; 7] = [
        Slot::HeadEnd,
        Slot::AfterTitle,
        Slot::BeforeArticleEnd,
        Slot::AfterArticle,
        Slot::Footer,
        Slot::FooterEnd,
        Slot::BodyEnd,
    ];

    /// Where this slot sits in the page, in the words `moss describe` prints.
    ///
    /// Part of the published contract surface, not a code comment: the strings
    /// land in `moss describe --json`.
    pub fn position(&self) -> &'static str {
        match self {
            Slot::HeadEnd => "Before </head> — for stylesheets, scripts, and meta tags.",
            Slot::AfterTitle => "Inside <article>, after the title/date row — for article metadata (e.g. book block, review colophon).",
            Slot::BeforeArticleEnd => "Inside <article>, before </article> — filled by a partial with slot: before-article-end, for the articles of its folder and the folders beneath it, and by plugins for article addenda.",
            Slot::AfterArticle => "Between </article> and </main> — for comments, reactions (NOT part of the article).",
            Slot::Footer => "Inside footer, leading position — filled by footer.md or any file with slot: footer-left frontmatter.",
            Slot::FooterEnd => "Inside footer, trailing position — for the auto-injected subscribe form and plugin widgets.",
            Slot::BodyEnd => "Before </body> — for scripts that must run after DOM is ready.",
        }
    }

    /// Stable string identifier. Used as the `slots.merge` key AND as the
    /// recognized frontmatter `slot:` value where applicable.
    ///
    /// Keep stable: changing one of these strings is a breaking change to
    /// the frontmatter / plugin-manifest contract.
    pub fn as_str(&self) -> &'static str {
        match self {
            Slot::HeadEnd => "head-end",
            // Variant is `Footer` but the string remains `footer-left` for
            // backward compatibility. See variant doc-comment for context.
            Slot::Footer => "footer-left",
            Slot::FooterEnd => "footer-end",
            Slot::AfterTitle => "after-title",
            Slot::BeforeArticleEnd => "before-article-end",
            Slot::AfterArticle => "after-article",
            Slot::BodyEnd => "body-end",
        }
    }

    /// Whether markdown authors may target this slot via the `slot:`
    /// frontmatter field.
    ///
    /// `true` only for slots whose injection is content-safe and whose
    /// position in the page makes sense as an author-composed unit. Head
    /// and trailing-widget slots are reserved for plugin and native
    /// producers (sanitization boundaries / native-injection contracts).
    ///
    /// Scope: this is the **frontmatter** gate only. Plugin emits go
    /// through the build's enhance hook with a separate trust model and
    /// legitimately target `head-end` / `footer-end`; do NOT use
    /// `is_authorable` to gate plugin enhance-hook output.
    pub fn is_authorable(&self) -> bool {
        match self {
            Slot::Footer | Slot::BeforeArticleEnd => true,
            Slot::HeadEnd
            | Slot::FooterEnd
            | Slot::AfterTitle
            | Slot::AfterArticle
            | Slot::BodyEnd => false,
        }
    }

    /// The names an author may write in `slot:`, for the warning that lists them.
    pub fn authorable_names() -> String {
        Slot::ALL.into_iter().filter(Slot::is_authorable).map(|slot| slot.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// Parse a string into a Slot, or `None` if unrecognized.
    ///
    /// `from_str` recognizes every variant for round-trip purposes. A `slot:`
    /// field is also gated on `is_authorable()` (see [`slot_sources`]); the
    /// head and trailing-widget slots parse here but are rejected there.
    pub fn from_str(s: &str) -> Option<Slot> {
        Slot::ALL.into_iter().find(|slot| slot.as_str() == s)
    }
}

/// What a source file's rendered body is for, decided once from its path and
/// frontmatter and read at every step that treats a fill unlike a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceRole {
    /// Parsed and resolvable, but never a page: a reserved file (`footer.md`,
    /// the welcome email) or a `partial: true` source.
    pub slot_only: bool,
    /// The slot its body is injected into: the one its `slot:` names, else the
    /// footer for a reserved file. The welcome email is drawn as a footer is.
    pub fills: Option<Slot>,
}

impl SourceRole {
    pub fn of(rel_path: &str, partial: bool, slot: Option<&str>) -> Self {
        let reserved = crate::source_edit::policy::is_excluded_from_pages(rel_path);
        let declared = slot.and_then(Slot::from_str).filter(Slot::is_authorable);
        Self { slot_only: reserved || partial, fills: declared.or(reserved.then_some(Slot::Footer)) }
    }

    /// Its body lands on every page at every depth, so its links are
    /// root-absolute and its headings carry no permalink marks.
    pub fn injects_into_every_page(self) -> bool {
        self.fills.is_some()
    }

    pub fn fills_footer(self) -> bool {
        self.fills == Some(Slot::Footer)
    }

    /// A footer that ends in a `:::hero` closes the page with it.
    pub fn closes_page(self, doc: &crate::ast::Document) -> bool {
        self.fills_footer() && super::footer::ends_in_hero(doc)
    }

    /// The role of the copy a page that also fills a slot injects there: a
    /// fill, drawn as a slot-only file is, without the page's title. `None`
    /// for any other file.
    pub fn fill_of_page(self) -> Option<Self> {
        (!self.slot_only && self.injects_into_every_page()).then_some(Self { slot_only: true, ..self })
    }

    /// Shape the body of a file that is injected beside other pages' own
    /// headings: its headings carry no id and none is a top-level `<h1>`, and
    /// in a footer each one starts a column. A `partial: true` file that
    /// targets no slot is left alone.
    pub fn prepare_fill(self, doc: &mut crate::ast::Document, closes_page: bool) {
        if !(self.slot_only && self.injects_into_every_page()) {
            return;
        }
        crate::ast::clear_heading_ids(doc);
        crate::ast::parser::demote_level_one_headings(doc);
        if self.fills_footer() {
            super::footer::section_footer_blocks(doc, closes_page);
        }
    }
}

/// The page that fills each language-tree-scoped slot, by `(language tree,
/// slot)`, `""` for the site's own tree, and what the choice passed over.
pub struct SlotSources<'a, P> {
    pub chosen: std::collections::HashMap<(String, Slot), &'a P>,
    /// A page whose `slot:` names no slot an author may fill, with the name.
    pub unknown: Vec<(&'a P, &'a str)>,
    /// A frontmatter source that replaced another source: `(slot, tree, kept, replaced)`.
    pub replaced: Vec<(Slot, String, &'a P, &'a P)>,
}

/// Which page fills each slot an author fills per language tree: a page's
/// `slot:` beats the reserved `footer.md` of the same tree. Among sources of
/// one kind the last in `pages`' order wins, so pass the build's walk order.
/// `before-article-end` is scoped by folder, not tree, and is left out.
pub fn slot_sources<P: SitePage>(pages: &[P]) -> SlotSources<'_, P> {
    let mut out = SlotSources { chosen: Default::default(), unknown: Vec::new(), replaced: Vec::new() };
    let mut by_frontmatter = std::collections::HashSet::new();
    for page in pages {
        let (tree, within_tree) = crate::source_edit::policy::language_tree_split(page.source_path().unwrap_or(""));
        let key = |slot| (tree.clone().unwrap_or_default(), slot);
        let declared = page.slot().and_then(|name| match Slot::from_str(name).filter(Slot::is_authorable) {
            Some(Slot::BeforeArticleEnd) => None,
            Some(slot) => Some(slot),
            None => {
                out.unknown.push((page, name));
                None
            }
        });
        if let Some(slot) = declared {
            let key = key(slot);
            if let Some(earlier) = out.chosen.insert(key.clone(), page) {
                out.replaced.push((slot, key.0.clone(), page, earlier));
            }
            by_frontmatter.insert(key);
        } else if crate::source_edit::policy::slot_from_filename(within_tree).is_some() {
            let key = key(Slot::Footer);
            if !by_frontmatter.contains(&key) {
                out.chosen.insert(key, page);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slot_round_trip() {
        for slot in Slot::ALL {
            assert_eq!(Slot::from_str(slot.as_str()), Some(slot));
        }
    }

    #[test]
    fn test_slot_unknown_returns_none() {
        assert_eq!(Slot::from_str("footer-center"), None);
        assert_eq!(Slot::from_str("sidebar-left"), None);
        assert_eq!(Slot::from_str(""), None);
    }

    #[test]
    fn test_footer_right_no_longer_recognized() {
        // Removed 2026-05-06 — had been dead since 2026-04-30 verbatim-footer
        // refactor. Author writing `slot: footer-right` now triggers the
        // unknown-slot warning in collect_footer_slots_by_language.
        assert_eq!(Slot::from_str("footer-right"), None);
    }

    #[test]
    fn only_the_footer_and_the_article_end_are_authorable() {
        // A change here is a public-API contract change.
        assert_eq!(Slot::authorable_names(), "before-article-end, footer-left");
    }

    #[test]
    fn all_lists_every_marker_in_template_order() {
        // `inject_slots` walks ALL, and `moss describe` prints it. Both used to
        // read their own copy of this list.
        assert_eq!(
            Slot::ALL.map(|s| s.as_str()),
            [
                "head-end",
                "after-title",
                "before-article-end",
                "after-article",
                "footer-left",
                "footer-end",
                "body-end",
            ]
        );
    }

    #[test]
    fn test_footer_slot_string_preserves_legacy_name() {
        // Variant rename (2026-05-06) was Rust-internal only — the public
        // string remains `footer-left` so existing frontmatter and plugin
        // manifests continue to work. If this test starts failing, the
        // string was changed — that's a breaking-change contract bump and
        // needs a migration plan, not just a test edit.
        assert_eq!(Slot::Footer.as_str(), "footer-left");
    }
}
