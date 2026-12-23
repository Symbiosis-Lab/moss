//! The infra members the build tree and the plugin runtime reach: the
//! app-advisory display vocabulary, the atomic file writers, the surgical
//! `config.toml` editor the plugin uninstaller uses, the app-data directory
//! resolved without an `AppHandle`, the generic warn-at-most-once-per-key
//! gate shared by every "don't repeat this log line every rebuild" site,
//! the per-user moss home directory, the cross-process folder build lock,
//! the stores this computer keeps per site folder,
//! the calling thread's QoS class on macOS, the collector for per-version
//! machine stores,
//! plus a path alias so the moved tree's `crate::infra::moss_paths::…`
//! spellings keep resolving to the layout owner at [`crate::moss_paths`].
//! The rest of the app's `infra` family (state, the config migrations
//! runner, app_config) stays app-side.
pub mod app_advisory;
pub mod app_data;
pub mod atomic_write;
pub(crate) mod disposable;
pub(crate) mod edit_distance;
pub mod folder_lock;
pub mod folder_store;
pub mod home;
pub mod liveness;
pub mod packs;
#[cfg(target_os = "macos")]
pub(crate) mod qos;
pub mod toml_rewrite;
pub(crate) mod warn_once;

pub use crate::moss_paths;
