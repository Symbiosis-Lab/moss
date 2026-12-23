//! Re-export shim: vault-root identity lives in `moss_build::vault_root`.
//! Root identity is the compiler's input identity, so its owner is
//! `crates/moss-build`. App-side call sites keep spelling
//! `crate::vault::paths::*`.

pub use moss_build::vault_root::{
    resolve_input, resolve_input_in, RootKind, VaultPathError, VaultRoot, VaultTarget,
    NO_PROJECT_OPEN,
};
