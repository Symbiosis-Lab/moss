//! Resident cached blobs. A cloud placeholder is treated as a
//! cache miss; preview work can regenerate the bytes without waiting for it.

use super::{HashIndex, ObjectStore};
use crate::build::stat::{FileStat, recording_clock};
use std::fs;
use std::path::{Path, PathBuf};

// Bounds a store that lives as long as the process. A store built with
// `remembering_verified` serves one pass and is dropped, so it holds every blob
// the pass asks about: clearing it mid-pass would save a fraction of the pass.
pub(crate) const MAX_VERIFIED_BLOBS: usize = 4096;

#[cfg(test)]
thread_local! {
    pub(crate) static HASH_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl ObjectStore {
    /// Whether the store already holds an OID, locally or in the shared cloud
    /// cache. This is a presence query and never requests a download.
    pub fn holds(&self, oid: &str) -> bool {
        if !valid_oid(oid) { return false; }
        self.resident_local_blob(oid).is_some() || {
            let p = self.blob_path(oid);
            crate::build::io_utils::output_present(&p) || crate::build::icloud::is_still_in_the_cloud(&p)
        }
    }

    /// A cached blob usable now, after checking that its bytes match its name.
    /// A cloud-only shared blob is a miss
    /// for this build. The local CAS holds outputs regenerated this run even
    /// when the shared cache refuses a write.
    pub fn ready_blob(&self, oid: &str) -> Option<PathBuf> {
        if !valid_oid(oid) { return None; }
        let mut candidates: Vec<PathBuf> = [self.local_blob_path(oid), Some(self.blob_path(oid))].into_iter().flatten().collect();
        // The copy a check already verified goes first, so a blob still where it was costs one stat.
        candidates.sort_by_key(|path| !self.verified_at(path, oid));
        candidates.into_iter().find(|path| self.holds_verified(path, oid))
    }

    /// Whether the store holds `oid` with its own bytes here, or in the cloud.
    pub(crate) fn holds_intact(&self, oid: &str) -> bool {
        valid_oid(oid) && (self.ready_blob(oid).is_some() || Self::cloud_holds(&self.blob_path(oid)))
    }

    /// Whether the store has a file for `oid` that does not give its bytes back.
    pub(crate) fn is_unreadable(&self, oid: &str) -> bool {
        // No empty blob is ever ready, an empty file's own included.
        valid_oid(oid) && oid != Self::oid_of(b"") && self.blob_path(oid).is_file() && !self.holds_intact(oid)
    }

    /// Whether `path` holds `oid`'s bytes now. A blob verified earlier, by this
    /// store or by the pass it remembers, is taken by its stat; any other is
    /// hashed. One whose bytes are not its name is left: it may be the only copy
    /// of a published version, or another computer's. Storing the bytes again
    /// writes over it.
    pub(super) fn holds_verified(&self, path: &Path, oid: &str) -> bool {
        use crate::build::io_utils::Presence;
        // One lstat answers residency, eviction and the stat the index is keyed by:
        // a blob is written by temp-and-rename, never as a link.
        let Ok(metadata) = fs::symlink_metadata(path) else { return false };
        match crate::build::io_utils::probe_output_stat(path, crate::types::content::MODE_FILE, Ok(metadata.clone())) {
            Presence::Present if !metadata.file_type().is_symlink() => {}
            // In the cloud is a miss; an empty file that is here is damage, noted below.
            Presence::Evicted if metadata.len() != 0 => return false,
            _ => {
                log::info!("[CAS] unusable blob {} at {}, treating as missing", oid, path.display());
                return false;
            }
        }
        let before = FileStat::of(&metadata);
        let key = path.to_string_lossy().into_owned();
        let mut index = self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if index.lookup(&key, &before) == Some(oid) {
            return true;
        }
        if let Some(previous) = self.remembered.as_deref().map(|r| &r.index).filter(|previous| previous.lookup(&key, &before) == Some(oid)) {
            index.carry_forward(previous, &key);
            return true;
        }
        drop(index);
        let recorded_at = recording_clock();
        match Self::hash_file_once(path) {
            Ok(hash) if hash == oid => {
                let unchanged = fs::metadata(path).ok().is_some_and(|after| FileStat::of(&after) == before);
                if !unchanged { return false; }
                self.remember_verified(key, &before, hash, recorded_at);
                true
            },
            Ok(hash) => {
                log::info!("[CAS] blob {} hashes to {} — treating as missing", oid, hash);
                false
            }
            Err(e) => {
                log::debug!("[CAS] cannot read blob {}: {}", oid, e);
                false
            }
        }
    }

    /// Store a copy of the file at `source`, whose bytes the caller hashed as
    /// `oid`. The copy is hashed again before it enters the store, so the next
    /// pass takes it as verified.
    pub(crate) fn store_hashed_file(&self, source: &Path, oid: &str) -> Result<String, String> {
        self.store_routed(oid, |store| {
            if store.holds_verified(&store.blob_path(oid), oid) {
                return Ok(());
            }
            let recorded_at = recording_clock();
            store.store_file_in_base(source, oid)?;
            store.note_verified(&store.blob_path(oid), oid, recorded_at);
            Ok(())
        })
    }

    /// Note `path`, whose bytes the caller hashed as `oid` since `recorded_at`, as verified.
    fn note_verified(&self, path: &Path, oid: &str, recorded_at: Option<u64>) {
        if let Ok(metadata) = fs::symlink_metadata(path) {
            self.remember_verified(path.to_string_lossy().into_owned(), &FileStat::of(&metadata), oid.to_string(), recorded_at);
        }
    }

    fn remember_verified(&self, key: String, stat: &FileStat, oid: String, recorded_at: Option<u64>) {
        let mut index = self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.remembered.is_none() && index.entries.len() >= MAX_VERIFIED_BLOBS && !index.entries.contains_key(&key) {
            index.entries.clear();
        }
        index.update_read_at(key, stat, oid, recorded_at);
    }

    /// Whether this store, or the pass it remembers, verified `path` as `oid`.
    fn verified_at(&self, path: &Path, oid: &str) -> bool {
        let key = path.to_string_lossy();
        let names = |index: &HashIndex| index.entries.get(key.as_ref()).is_some_and(|entry| entry.content_hash == oid);
        names(&self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
            || self.remembered.as_deref().is_some_and(|remembered| names(&remembered.index))
    }

    /// This store for one pass, answering a blob check from what an earlier
    /// pass saved to `path` with [`save_verified`](Self::save_verified) while
    /// the blob's stat still vouches for it. A blob whose stat moved is hashed.
    pub(crate) fn remembering_verified(mut self, path: &Path) -> Self {
        self.remembered = Some(std::sync::Arc::new(Remembered { index: HashIndex::load(path), path: path.to_path_buf() }));
        self
    }

    /// Save what this store verified, and nothing else: an entry for a blob no
    /// check asked about since the last save drops out, so the file holds one
    /// pass's blobs. A concurrent process's save can replace it; that costs the
    /// next build a re-hash, never a wrong answer.
    pub(crate) fn save_verified(&self) -> Result<(), String> {
        self.save_verified_keeping(|_| false)
    }

    /// [`save_verified`](Self::save_verified) for a pass that checks only some
    /// of the blobs, such as a video run over the videos that changed: what an
    /// earlier save holds for a blob this pass did not check stays while the
    /// blob's file exists.
    pub(crate) fn save_verified_keeping_unchecked(&self) -> Result<(), String> {
        if self.verified_nothing_new() {
            return Ok(());
        }
        self.save_verified_keeping(|key| Path::new(key).exists())
    }

    /// Whether every answer this pass holds came unchanged from what it remembered,
    /// so a build that changed nothing writes nothing.
    fn verified_nothing_new(&self) -> bool {
        let Some(remembered) = self.remembered.as_deref() else { return false };
        let index = self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        index.entries.iter().all(|(key, entry)| remembered.index.entries.get(key) == Some(entry))
    }

    fn save_verified_keeping(&self, keep: impl Fn(&str) -> bool) -> Result<(), String> {
        let Some(remembered) = self.remembered.as_deref() else {
            return Err("this store remembers no verified-blob index".into());
        };
        let index = self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        index.save_pruned(&remembered.path, keep)
    }
}

pub(crate) struct Remembered {
    index: HashIndex,
    path: std::path::PathBuf,
}

fn valid_oid(oid: &str) -> bool {
    oid.len() == 64 && oid.bytes().all(|byte| byte.is_ascii_hexdigit())
}
