//! Renames the app itself performed, remembered until a rebuild has seen them.
//!
//! When the app renames or moves a page it already knows the old and new
//! names. The watcher's own pairing of the two filesystem events is fragile
//! (the OS may not deliver one paired event, and the worker drops the pairs
//! of coalesced requests), so the app records its renames here and every
//! watch rebuild passes them to the engine with its own pairs.
//!
//! A pair stays recorded until a `FileChanged` the engine sends for the
//! folder names it in `source_renames`: the engine drops a pair whose new
//! page it has not built yet, so a rebuild that scanned the disk just before
//! the rename leaves it for the next one. Keys are source-relative and
//! `/`-separated, the form of the manifest's `source_to_output` keys.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::build::ports::reporter::{BuildReporter, CloudSync};
use crate::build::progress::PipelineEvent;
use crate::build::ProgressSink;

/// Pairs kept per folder; the oldest are dropped first. One folder move
/// announces a pair per page, so the cap has to hold a large folder; past it
/// the oldest pairs are dropped and those pages fall back to the watcher's own
/// pairing.
const MAX_PAIRS_PER_FOLDER: usize = 4096;

type Pairs = VecDeque<(String, String)>;

fn record() -> &'static Mutex<HashMap<PathBuf, Pairs>> {
    static RECORD: OnceLock<Mutex<HashMap<PathBuf, Pairs>>> = OnceLock::new();
    RECORD.get_or_init(Default::default)
}

fn key(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

pub(crate) fn announce_renames(folder: &Path, pairs: Vec<(String, String)>) {
    let mut all = record().lock().unwrap();
    let held = all.entry(key(folder)).or_default();
    held.extend(pairs);
    while held.len() > MAX_PAIRS_PER_FOLDER {
        held.pop_front();
    }
}

pub(crate) fn forget_renames(folder: &Path, pairs: &[(String, String)]) {
    let mut all = record().lock().unwrap();
    if let Some(held) = all.get_mut(&key(folder)) {
        held.retain(|p| !pairs.contains(p));
    }
}

/// Drop everything recorded for `folder`, where its other per-folder state goes.
pub(crate) fn forget_folder(folder: &Path) {
    record().lock().unwrap().remove(&key(folder));
}

/// `own` plus the announced pairs it does not already carry. The record is
/// left as it is: only the engine's `FileChanged` says which pairs it used.
pub(crate) fn with_held(folder: &Path, own: &[(String, String)]) -> Vec<(String, String)> {
    let mut pairs = own.to_vec();
    if let Some(held) = record().lock().unwrap().get(&key(folder)) {
        pairs.extend(held.iter().filter(|p| !own.contains(p)).cloned());
    }
    pairs
}

/// `inner`, except that a `FileChanged` first forgets the announced pairs of
/// `folder` it names in `source_renames`.
pub(crate) fn forgetting(folder: &Path, inner: ProgressSink) -> ProgressSink {
    std::sync::Arc::new(Forgetting { folder: folder.to_path_buf(), inner })
}

struct Forgetting {
    folder: PathBuf,
    inner: ProgressSink,
}

/// Forwards every `BuildReporter` method; a method added to the trait must be
/// forwarded here, since its default body would otherwise drop it silently.
impl BuildReporter for Forgetting {
    fn report(&self, event: &PipelineEvent) {
        if let PipelineEvent::FileChanged(changed) = event {
            if let Some(used) = &changed.source_renames {
                forget_renames(&self.folder, used);
            }
        }
        self.inner.report(event);
    }
    fn stage_ready(&self, site_path: &Path) {
        self.inner.stage_ready(site_path);
    }
    fn cloud_sync(&self, status: &CloudSync<'_>) {
        self.inner.cloud_sync(status);
    }
    fn download_progress(&self, binary: &str, bytes: u64, total: Option<u64>) {
        self.inner.download_progress(binary, bytes, total);
    }
    fn shell_listening(&self) -> bool {
        self.inner.shell_listening()
    }
    fn wants_tier1(&self) -> bool {
        self.inner.wants_tier1()
    }
    fn is_terminal(&self) -> bool {
        self.inner.is_terminal()
    }
}

#[cfg(test)]
#[path = "announced_tests.rs"]
mod tests;
