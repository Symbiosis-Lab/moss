//! Typed body AST.
//!
//! Companion to [`crate::frontmatter`] (typed frontmatter) and
//! [`crate::resolve`] (the upstream wikilink/embed resolver). This module
//! owns the parsed body of a markdown document as a closed enum tree and
//! the visitor + render-hooks machinery that walks it.
//!
//! Pipeline order: the upstream `resolve` phase has already rewritten the
//! markdown source so wikilinks `[[foo]]` are now standard markdown links
//! `[foo](moss-resolved:foo.md)`. From here:
//!
//! ```text
//!   markdown source (post-resolve)
//!         │
//!         ▼
//!     parser::parse  →  Document (typed AST with Url::Unresolved)
//!         │
//!         ▼  visit::visit_urls_mut(&mut doc, &resolver)
//!     Document with every Url in the Resolved state
//!         │
//!         ▼  render::render_document(&doc, &hooks)
//!     final HTML
//! ```
//!
//! Design principles:
//!
//! - The AST is data, not a hierarchy of objects. Pattern matching is the
//!   visitor framework.
//! - URL resolution is a typed state machine. The renderer accepts only
//!   `Url::Resolved`; emitting `Url::Unresolved` is a bug.
//! - moss-core stays pure Rust: zero I/O, zero async.

mod accordion;
pub mod attrs;
pub use shortcode_extract::cells;
pub mod dispatch_wikilink_embeds;
pub mod document;
pub mod editor_scan;
pub mod extract_form;
pub mod extract_hero;
pub mod footnotes;
pub mod grid_parts;
pub mod inline;
// The old paths of the two passes that moved into `inline`; drop these
// re-exports in the next breaking release of moss-core.
pub use inline::{line_breaks, tags};
pub mod link_card;
pub mod linked_embed;
pub mod hooks;
pub mod math_text;
pub mod node;
mod nesting;
pub mod parser;
mod picture_row;
pub mod plain_text;
pub mod query;
pub mod quote_source;
pub mod render;
pub mod resolve_urls;
pub mod shortcode;
pub mod shortcode_extract;
pub mod url;
pub mod visit;

pub use dispatch_wikilink_embeds::{dispatch_wikilink_embeds, WikilinkDispatchResult};
pub use document::{BlockMeta, Document};
pub use extract_hero::{extract_hero, is_comment, promote_wide_banner, HeroDrawnFrom, HeroExtraction};
pub use grid_parts::{card_parts, render_grid_parts, GridCellParts, GridParts};
pub use extract_form::{FieldKind, FormAction, FormField, FormShortcode, OtherBox};
pub use crate::heading::contents_rule::wants_contents_list;
pub use hooks::{DefaultHooks, HeadingAnchors, HookStrings, ImageAttrs, RenderHooks, RequestFormFn, SubscribeFormFn};
pub use node::{is_link_row, is_text_link_row, without_marks, Block, CalloutKind, Embedded, Fold, HeadingNumber, Inline};
pub use parser::{clear_heading_ids, parse, parse_with_config, parser_options, pulldown, BrokenLinks, unwrap_implicit_figures, ParseConfig};
pub use plain_text::{heading_text, inlines_to_plain_text, render_plain_text};
pub use query::{block_images, BlockImage, find_first_block_image, has_raw_style_block, has_viewable_picture_recursive, images_without_text, marked_media_at, image_word_warnings, MarkedMedia, MediaMarker};
pub use render::{render_block_with_meta, render_blocks, render_plugin_block, render_blocks_with_meta, render_document};
pub use resolve_urls::{classify_remaining_urls, classify_url, resolve_document, resolve_urls, transform_markdown_link, UrlResolution};
pub use shortcode::{
    BlockShortcode, ButtonItem, ButtonsShortcode, GalleryItem, GalleryShortcode, GridShortcode, HeroShortcode,
    RecentShortcode, Shortcode, ShortcodeKind, ShortcodeSource, SourceFragment,
};
pub use tags::extract_inline_tags;
pub use url::{ResolvedUrl, Url, UrlKind};
pub use visit::{visit_plugin_blocks_mut, for_each_child_sequence, forms_recursive, question_subscribes_recursive, has_callout_recursive, has_form_fields_recursive, has_diagram_recursive, has_code_recursive, is_diagram_lang, has_scroll_row_recursive, has_marquee_recursive, has_shortcode_recursive, visit_block_raw_html_mut, visit_blocks, visit_urls_mut};


#[cfg(test)]
mod passage_marks_tests;
