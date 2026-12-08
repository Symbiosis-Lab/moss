//! Copies of the shared store, `.moss/cache`, that a sync client makes when two
//! machines create it at once. Each full build takes into the store what only
//! a copy holds, and leaves the copy as it is: its files may be another
//! account's, and one that arrives later is taken at the next full build; an
//! edit's rebuild does not list the copy. A placeholder is not downloaded, and
//! blobs are checked when first read.

use std::path::{Path, PathBuf};

use crate::build::icloud::{is_dataless_dir, is_still_in_the_cloud};
use crate::build::io_utils::copy_output_new;
use crate::moss_paths::MossPaths;

/// Copy into the shared store the entries only a sync client's copy of it
/// holds. Idempotent; a failure leaves the build to run with whatever is there.
pub(crate) fn fold_store_copies(mp: &MossPaths) {
    for copy in renamed_aside_siblings(&mp.store_dir()) {
        for sub in ["objects", "transforms"] {
            take(&copy.join(sub), &mp.store_dir().join(sub));
        }
    }
}

/// Directories beside `root` named as a sync client names its copy of it.
fn renamed_aside_siblings(root: &Path) -> Vec<PathBuf> {
    let (Some(name), Some(parent)) = (root.file_name().and_then(|n| n.to_str()), root.parent()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.file_name().to_str().is_some_and(|c| crate::nested_roots::is_sync_copy_of(c, name)))
        .map(|e| e.path())
        .collect()
}

/// Copy every entry of a two-level fan-out that `to` lacks.
fn take(from: &Path, to: &Path) {
    let mut taken = 0usize;
    for p1 in read_dirs(from) {
        for p2 in read_dirs(&p1) {
            let Ok(files) = std::fs::read_dir(&p2) else { continue };
            for file in files.flatten() {
                let name = file.file_name();
                let Some(name_str) = name.to_str() else { continue };
                if name_str.contains(".pending.") || !file.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let dest = to
                    .join(p1.file_name().unwrap_or_default())
                    .join(p2.file_name().unwrap_or_default())
                    .join(&name);
                if dest.exists() || is_still_in_the_cloud(&dest) || is_still_in_the_cloud(&file.path()) {
                    continue;
                }
                taken += usize::from(copy_output_new(&file.path(), &dest).is_ok());
            }
        }
    }
    if taken > 0 {
        log::info!("[tree] took {taken} entries from {} into {}", from.display(), to.display());
    }
}

fn read_dirs(dir: &Path) -> Vec<PathBuf> {
    if is_dataless_dir(dir) {
        return Vec::new();
    }
    std::fs::read_dir(dir)
        .map(|it| it.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::cache::ObjectStore;

    fn blob(dir: &Path, bytes: &[u8]) -> String {
        ObjectStore::new(dir.to_path_buf()).store_bytes(bytes).expect("stored")
    }

    fn put_record(dir: &Path, oid: &str, text: &str) -> PathBuf {
        let shard = dir.join(&oid[..2]).join(&oid[2..4]);
        std::fs::create_dir_all(&shard).unwrap();
        let path = shard.join(format!("{oid}.json"));
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Every file under `dir` with its bytes.
    fn contents(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        let mut found = std::collections::BTreeMap::new();
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                if entry.path().is_dir() {
                    dirs.push(entry.path());
                } else {
                    found.insert(entry.path(), std::fs::read(entry.path()).unwrap());
                }
            }
        }
        found
    }

    #[test]
    fn what_only_a_copy_of_the_store_holds_is_taken_and_the_copy_stays_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let mp = MossPaths::new(tmp.path());
        let store = mp.store_dir();
        let kept = blob(&store.join("objects"), b"encoded here");
        let drive_copy = mp.root().join("cache 2");
        let dropbox_copy = mp.root().join("cache (Ana's conflicted copy 2026-09-29)");
        let only_in_drive_copy = blob(&drive_copy.join("objects"), b"encoded on the other machine");
        let only_in_dropbox_copy = blob(&dropbox_copy.join("objects"), b"encoded on a third machine");
        let both = "ab".repeat(32);
        let ours = put_record(&store.join("transforms"), &both, "ours");
        put_record(&drive_copy.join("transforms"), &both, "theirs");
        let theirs_only = "cd".repeat(32);
        put_record(&drive_copy.join("transforms"), &theirs_only, "theirs");
        let before = (contents(&drive_copy), contents(&dropbox_copy));

        for _ in 0..3 {
            fold_store_copies(&mp);
        }

        let objects = ObjectStore::new(mp.cache_objects());
        for oid in [&kept, &only_in_drive_copy, &only_in_dropbox_copy] {
            assert!(objects.blob_path(oid).exists(), "{oid} is in the store");
        }
        assert_eq!(std::fs::read_to_string(&ours).unwrap(), "ours", "a record the store has is kept");
        let taken = store.join("transforms").join(&theirs_only[..2]).join(&theirs_only[2..4]).join(format!("{theirs_only}.json"));
        assert_eq!(std::fs::read_to_string(taken).unwrap(), "theirs", "a record only the copy had joins the store");
        assert_eq!((contents(&drive_copy), contents(&dropbox_copy)), before);
    }

    #[test]
    fn an_entry_that_arrives_in_a_copy_later_is_taken_at_the_next_start() {
        let tmp = tempfile::tempdir().unwrap();
        let mp = MossPaths::new(tmp.path());
        let copy = mp.root().join("cache 2").join("objects");
        blob(&copy, b"there from the start");
        fold_store_copies(&mp);

        let late = blob(&copy, b"synced later");
        fold_store_copies(&mp);

        assert!(ObjectStore::new(mp.cache_objects()).blob_path(&late).exists());
    }

    /// A name `exists` does not see stands in for a record that syncs in after
    /// the look and before the copy is in place.
    #[cfg(unix)]
    #[test]
    fn a_name_the_look_missed_is_not_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let mp = MossPaths::new(tmp.path());
        let oid = "ab".repeat(32);
        put_record(&mp.root().join("cache 2").join("transforms"), &oid, "theirs");
        let shard = mp.store_dir().join("transforms").join("ab").join("ab");
        std::fs::create_dir_all(&shard).unwrap();
        let dest = shard.join(format!("{oid}.json"));
        std::os::unix::fs::symlink("arriving", &dest).unwrap();

        fold_store_copies(&mp);

        assert_eq!(std::fs::read_link(&dest).unwrap(), Path::new("arriving"));
        assert_eq!(std::fs::read_dir(&shard).unwrap().count(), 1, "no temp is left");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_copys_entry_still_in_the_cloud_is_taken_once_it_is_here() {
        let tmp = tempfile::tempdir().unwrap();
        let mp = MossPaths::new(tmp.path());
        let copy = mp.root().join("cache 2").join("objects");
        let oid = blob(&copy, b"still arriving");
        let here = ObjectStore::new(mp.cache_objects()).blob_path(&oid);
        let in_cloud = crate::build::icloud::pretend::evicted(&ObjectStore::new(copy).blob_path(&oid));

        fold_store_copies(&mp);
        assert!(!here.exists(), "not read while it is in the cloud");

        drop(in_cloud);
        fold_store_copies(&mp);
        assert!(here.exists());
    }
}
