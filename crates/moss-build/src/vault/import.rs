//! Importing external content into the vault.
//!
//! One conventions engine instead of per-builder adapters. The
//! scrape pipeline enters through [`engine::extract_with_evidence`] via
//! [`scrape::converter::extract_article_with_snapshot`].
//!
//! Layout: `state_json` parses bootstrap-state JSON globals; `infer` walks a
//! builder's component tree into `blocks` (the normalized content IR) driven
//! by a row from `dialects`; `geometry` recovers reading order on canvas
//! layouts; `media` holds media-URL conventions; `emit` renders blocks to
//! markdown. `strikingly` and `readymag` hold those builders' detection +
//! page selection around the shared machinery.

pub mod blocks;
pub mod dialects;
pub(crate) mod douban;
pub mod emit;
pub mod engine;
pub mod geometry;
pub(crate) mod earlier_stub;
pub(crate) mod ghost;
pub use ghost::waiting_readers;
pub(crate) mod items;
pub mod source;
pub use tokio_util::sync::CancellationToken;
pub use source::{import_source, import_source_in, recognise_source, ImportOptions, ImportResult, ImportSession, RecognisedSource, SourceKind, SubscriberHandoff};
pub mod infer;
pub mod media;
pub(crate) mod page;
pub mod readymag;
pub mod scrape;
pub mod script_vars;
pub mod state_json;
pub mod strikingly;
pub(crate) mod table;
pub use table::TableColumns;
pub mod widgets;
pub(crate) mod wordpress;
