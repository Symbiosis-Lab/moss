//! Acquiring the OnionPress DMG — split out of `stack_install.rs`
//! itself only to keep that file under its ratchet line budget; nothing here
//! is a new module boundary, and every item stays `pub(super)`.

use std::path::{Path, PathBuf};

use moss_build::plugins::contributions::stack::StackContribution;
use moss_build::system::stack_exec;
use moss_build::system::stack_exec::layout::stacks_root;

use crate::system::detached_registry::{DetachedScope, DetachedStepDetail};

use super::{is_placeholder_sha256, pin, InstalledStamp, Origin, BAND_DOWNLOAD_END, LOCAL_DMG_ENV};

/// Where a DMG came from — decides whether install cleanup may delete it.
pub(super) enum DmgSource {
    /// `MOSS_ONIONPRESS_LOCAL_DMG` override: the user's file, never deleted.
    Local(PathBuf),
    /// Downloaded into moss's cache: deleted once the install fully succeeds,
    /// and deliberately KEPT when a later stage fails so the retry is instant.
    Cached(PathBuf),
}

impl DmgSource {
    pub(super) fn path(&self) -> &Path {
        match self {
            DmgSource::Local(p) | DmgSource::Cached(p) => p,
        }
    }

    /// Drop the cached artifact now that it has been staged successfully.
    pub(super) fn release(&self) {
        if let DmgSource::Cached(p) = self {
            let _ = std::fs::remove_file(p);
        }
    }

    /// The bytes to stage, regardless of which arm produced them — only
    /// `release()` cares about the `Local`/`Cached` distinction, and
    /// `stack_exec::stage` never sees it.
    pub(super) fn as_artifact(&self) -> stack_exec::Artifact {
        stack_exec::Artifact::File(self.path().to_path_buf())
    }
}

/// Acquire the DMG as a file: local dev override, else a resumable, verified,
/// cached download through [`moss_build::system::stack_exec::obtain`].
/// Reports 0.0..`BAND_DOWNLOAD_END` of the overall install bar, the byte
/// counts riding along as a "downloading" step detail.
///
/// The [`InstalledStamp`] rides home with the file so the stamp records the
/// identity the bytes were actually verified against, by construction — not a
/// second manifest read that merely happens to agree today.
///
/// Supersedes `obtain_dmg`: the executor owns the cache, prune
/// and hash-verification logic now, so this keeps only what the executor has
/// no shape for — the `LOCAL_DMG_ENV` dev override, which names a raw file
/// with no declaration behind it at all. `declared` is threaded through
/// unread here in that arm — it is `pin::declared_stack`'s single resolution
/// for this entry point, never re-read mid-pipeline (`pin.rs`'s own doc
/// comment on `pin::declared_stack`) — and consulted only once the local
/// override is ruled out.
pub(super) fn obtain_stack_artifact(
    scope: &DetachedScope,
    stack_dir: &Path,
    declared: Option<&StackContribution>,
) -> Result<(DmgSource, InstalledStamp), String> {
    if let Some(local) = std::env::var_os(LOCAL_DMG_ENV) {
        let path = PathBuf::from(&local);
        if !path.is_file() {
            return Err(format!(
                "{LOCAL_DMG_ENV} set but not a file: {}",
                path.display()
            ));
        }
        log::info!("[stack-install] using local DMG {}", path.display());
        scope.set_progress(BAND_DOWNLOAD_END);
        // No manifest applies; `Local` exempts this install from the pin
        // comparison for as long as it is staged.
        let stamp = InstalledStamp::at_bringup("local".to_string(), String::new(), Origin::Local);
        return Ok((DmgSource::Local(path), stamp));
    }

    let stack = declared.ok_or_else(|| "the OnionPress plugin declares no stack".to_string())?;
    // `pin::download_source`'s own missing-sha256 refusal is a separate
    // boundary from the executor's `MissingHash` — it is the one that holds
    // for `pin.rs`'s own callers even though the executor refuses the same
    // thing again on its own path once `obtain` below resolves the source
    // Each of the three refusal layers is kept on purpose.
    let (_url, sha256) = pin::download_source(stack)?;
    if is_placeholder_sha256(&sha256) {
        return Err(format!(
            "the OnionPress plugin declares a placeholder sha256 — set {LOCAL_DMG_ENV} to a \
             local .dmg for testing, or wait for the fork release to pin the hash"
        ));
    }
    // The DMG is ~167 MB across a restricted, flaky link, so the transfer is
    // RESUMABLE and cached rather than one in-memory shot — `stack_exec::obtain`
    // carries that through `large_download::fetch_verified` unchanged.
    let cache_dir = stacks_root()?.join(".cache");
    log::info!(
        "[stack-install] acquiring OnionPress {} via the stack executor",
        stack.version
    );
    // Before the first byte: DNS, TLS and proxy negotiation on a restricted
    // link can take a long while, and the byte callback below has nothing to
    // say until data flows.
    scope.set_progress_detailed(0.0, Some(DetachedStepDetail::bare("connecting")));
    // The progress callback can't borrow `scope`; capture an owned sink.
    let sink = scope.detail_sink();
    let progress = move |done: u64, total: Option<u64>| {
        if let Some(total) = total {
            if total > 0 {
                let frac = (done as f64 / total as f64) as f32 * BAND_DOWNLOAD_END;
                sink(
                    frac,
                    Some(DetachedStepDetail {
                        bytes_done: Some(done as f64),
                        bytes_total: Some(total as f64),
                        ..DetachedStepDetail::bare("downloading")
                    }),
                );
            }
        }
    };
    let home = stack_exec::StackHome { root: stack_dir, stack };
    let artifact = stack_exec::obtain(&home, &cache_dir, Some(&progress))
        .inspect_err(|e| log::error!("[stack-install] download failed: {e}"))
        .map_err(|e| e.to_string())?;
    scope.set_progress(BAND_DOWNLOAD_END);
    let path = match artifact {
        stack_exec::Artifact::File(path) => path,
        // Onionpress's declaration always carries a `Download` source; a
        // `Path` source would mean nothing was fetched at all, which the DMG
        // pipeline below has no bundle to stage.
        stack_exec::Artifact::AlreadyPresent => {
            return Err(format!(
                "stack '{}' declares a Path source; there is no DMG to stage",
                stack.id
            ))
        }
    };
    // Threaded straight from what was just verified, not re-derived from a
    // second read of `stack` — the version and hash a stamp records must be
    // the ones the bytes were actually checked against.
    let stamp = InstalledStamp::at_bringup(stack.version.clone(), sha256, Origin::Pinned);
    Ok((DmgSource::Cached(path), stamp))
}
