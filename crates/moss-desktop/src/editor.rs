//! Editor module — Tauri commands for the edit-mode action panel.
//!
//! These commands bridge the pure-Rust `moss_core` modules with the
//! Tauri frontend. All filesystem I/O happens here; `moss_core` never
//! touches the filesystem.

// Re-export shims: the editor backend lives in moss-build. The old
// `crate::editor::*` spellings stay valid for existing callers.
pub use moss_build::editor::{content, filesystem, frontmatter, resolve, source_asset, validation};

pub mod source_asset_protocol;
pub mod attachments;
pub mod commands;
pub(crate) mod engine_host;
pub mod panel;
pub mod terms;
