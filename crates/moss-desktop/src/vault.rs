//! The folder-on-disk domain: which folder is the vault, and what comes into it.
//!
//! Three residents today:
//!
//! * [`fs`] — **path admission**. IS this path allowed, and for WHOM. Two trust domains,
//!   deliberately two functions: `validate_entry_path` (first-party — containment only,
//!   `.moss/` included) and `PluginPath` (third-party — the sandbox, and the only type the
//!   plugin file commands accept). The split exists because one shared door would
//!   cage moss's own panels.
//! * [`paths`] — **vault-root identity**. WHICH folder is the vault root, and what it is
//!   CALLED. `VaultRoot` is the only constructible answer, and its `name` is derived once
//!   at construction and never re-parsed from a path downstream; guarded by
//!   `crates/moss-desktop/tests/it/root_identity_owner_test.rs`. The implementation lives in
//!   `moss_build::vault_root` — root identity is the compiler's
//!   input identity — and `paths.rs` here is a named re-export. The `.moss` layout is
//!   `moss_build::moss_paths`; callers spell it directly.
//! * [`import`] — bringing external content INTO the folder. Lives in `moss_build::vault`
//!   so the open binary can answer `moss import`; only one `#[tauri::command]` wrapper
//!   stays here, in `src/scrape.rs`.
//!
//! Sibling split worth keeping crisp: `fs.rs::validate_entry_path` answers "is this path
//! INSIDE the vault?"; `paths.rs` answers "WHICH vault, and what is it called?".

pub use moss_build::vault::{fs, import};
pub mod paths;

pub(crate) mod ghost_import;
pub(crate) mod ghost_browser;
pub(crate) mod request_forms;
