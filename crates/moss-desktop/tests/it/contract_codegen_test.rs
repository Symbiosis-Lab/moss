//! The `tokens_root_block_is_up_to_date` test has been REMOVED.
//!
//! Previously this CI gate verified the site.css :root block matched the codegen
//! output. Token definitions out of site.css entirely — they are
//! now generated at build time from tokens.json in blocking.rs and prepended to
//! site.css before minification. site.css no longer contains a :root token block.
//!
//! The replacement CI guard is `token_emit_test.rs`, which asserts:
//! 1. site.css source defines no :root-level --moss-* token values.
//! 2. A smoke build emits a stylesheet containing the generated token layer.
//!
//! `token_totality_test.rs` checks that every token in tokens.json appears in the
//! emitted stylesheet.
