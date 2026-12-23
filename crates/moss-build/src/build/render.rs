//! Page rendering. Split into submodules as part of an earlier codebase restructure.

pub mod preflight;
mod source_evidence;
pub use source_evidence::{DraftLinkOccurrence, ReferenceOccurrence, PublishPreflightProjection, SourceRevision, SourceSpan};
pub mod config;
pub mod blocking;
mod page_chrome;
pub(crate) use page_chrome::css_import_urls;
pub(crate) use page_chrome::{asks_for_pictures, layer_import, site_title};
pub mod build_shared;
pub mod credits;
pub mod empty_home;
pub mod html;
pub mod incremental;
pub mod lang_roots;
pub mod uid_dedup;
pub mod drive_copies;

// Enumerated re-exports for symbols with external callers.

// From blocking — main generation entry point + site config
pub use blocking::generate_blocking_content;
pub use blocking::generate_blocking_content_for_build;
pub use blocking::SiteConfig;
pub use crate::build::incremental_gates::IncrementalGates;

// From config — the page/site comments-preference ladder, which the comments
// section in features and a publish's uid stamp also ask.
pub(crate) use config::shows_comments;

// From html — renders one page outside a build, for tests
#[cfg(test)]
pub use html::generate_html;

// From preflight — called by build.rs to surface compile-time warnings
pub(crate) use preflight::check_misplaced_theme_files;
pub(crate) use preflight::check_mixed_multilingual_structure;
pub use preflight::is_ignored_root_theme_file;

// resolve_path_with_overrides is defined in page_map; render.rs re-exports it for direct callers.
pub(crate) use crate::build::scan::page_map::resolve_path_with_overrides;
pub(crate) mod grid_cells;
