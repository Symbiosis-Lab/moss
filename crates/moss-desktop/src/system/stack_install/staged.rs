//! Staged install — which manifest the staged app came from.
//!
//! Deciding "installed" by the staged `.app` existing meant that once the app
//! was there, a newer pin the OnionPress plugin declared never reached
//! that machine. The app's own `Info.plist` cannot answer which pin staged it
//! — `CFBundleShortVersionString` is identical across `-moss.N` re-pins that
//! ship different tor images — so the manifest identity is written down at
//! stage time, read back beside `is_installed`, and compared against the
//! plugin's current stack declaration (`pin::declared_stack` — the installed
//! plugin's own manifest if admission allows it, else the one this build
//! bundles).
//!
//! The receipt type and the read/write/clear-adjacent primitives live in
//! `moss_build::plugins::install::registry_client::receipt` — shared with the
//! plugin install receipt.
//! This file keeps only what is specific to a staged stack: the file name,
//! and the status type the rest of `stack_install` reads.

use std::path::{Path, PathBuf};

use moss_build::plugins::contributions::stack::StackSource;
use moss_build::plugins::install::registry_client::receipt::{
    read_at, stale_against_pin, write_at, Receipt, STACK_RECEIPT,
};

use super::{is_installed, pin, StackContribution};

fn installed_stamp_path(stack_dir: &Path) -> PathBuf {
    stack_dir.join(STACK_RECEIPT)
}

/// Read the stamp back. Missing, torn or garbled all fold to `None`, which
/// [`stale_against_pin`] counts as stale — the safe direction, since
/// re-installing converges while trusting an unreadable stamp preserves the
/// unknown.
fn read_installed_stamp(stack_dir: &Path) -> Option<Receipt> {
    read_at(stack_dir, STACK_RECEIPT)
}

/// Forget the stamp before the bundle is touched: from here until a new stamp
/// lands, the app at the staged path is of uncertain vintage, and "no stamp"
/// is the reading that stays safe (stale → replaced) either way.
pub fn clear_installed_stamp(stack_dir: &Path) {
    let path = installed_stamp_path(stack_dir);
    if let Err(e) = std::fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            log::warn!("[stack-install] could not clear {}: {e}", path.display());
        }
    }
}

/// Record what was just staged. Failure is logged, not fatal: the install
/// itself succeeded, and a missing stamp only means the next ensure-ready
/// re-stages — which converges, at the price of a re-download.
pub fn write_installed_stamp(stack_dir: &Path, stamp: &Receipt) {
    if let Err(e) = write_at(stack_dir, STACK_RECEIPT, stamp) {
        log::error!("[stack-install] could not write installed stamp: {e}");
    }
}

/// Disk-side half of [`super::StackStatus`]: what is staged, which manifest
/// staged it, and whether this build's pin supersedes it — independent of
/// whether the receiver answers. `Default` is the nothing-staged value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StagedInstall {
    pub installed: bool,
    pub installed_version: Option<String>,
    pub update_available: bool,
}

/// Read the staged install off disk. `declared` is the plugin's stack
/// declaration, resolved once by the caller (see `pin::declared_stack`) —
/// `None` means no update is judged available, since there is no pin left to
/// compare against: `declared_stack` found no `contributes.stack` in either
/// the installed plugin (absent, refused by admission, or missing the field)
/// or the bundled one (typically because `dist/` was never built).
pub fn staged_install(stack_dir: &Path, declared: Option<&StackContribution>) -> StagedInstall {
    if !is_installed(stack_dir) {
        return StagedInstall::default();
    }
    let stamp = read_installed_stamp(stack_dir);
    let update_available = declared
        .and_then(|stack| pin::artifact_source(stack).map(|source| (stack, source)))
        .is_some_and(|(stack, source)| match source {
            StackSource::Download { sha256: Some(sha256), .. } => {
                stale_against_pin(stamp.as_ref(), &stack.version, sha256)
            }
            _ => false,
        });
    StagedInstall {
        installed: true,
        installed_version: stamp.map(|s| s.version),
        update_available,
    }
}

// The receipt round-trip, the stale-pin rule and the dot-prefixed file-name
// shape are exercised against `moss_build::plugins::install::registry_client::receipt`
// directly — see that crate's `receipt_tests.rs` — since `clear_installed_stamp` /
// `write_installed_stamp` are one-line wrappers over that crate's `write_at` /
// `read_at` and add no behavior of their own to re-test. `staged_tests.rs`
// covers what those don't: that `staged_install` consults the pin at all.
#[cfg(test)]
#[path = "staged_tests.rs"]
mod staged_tests;
