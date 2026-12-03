//! The SHA-256 that names a file drawn into a sharing card.

use crate::build::cloud_ledger::{InputEvidence, InputRole};
use crate::build::cloud_readiness::{probe_input, Found};
use crate::build::stat::{recording_clock, FileStat};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

struct Known {
    stat: FileStat,
    recorded_at: Option<u64>,
    digest: [u8; 32],
}

static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Known>>> = LazyLock::new(Default::default);

/// Reads the file only when this process has not, or its stat no longer vouches for what was read.
pub(crate) fn source_digest(path: &Path) -> std::io::Result<[u8; 32]> {
    let stat = FileStat::of(&std::fs::metadata(path)?);
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = known().get(path).filter(|k| k.stat.vouches_for(&stat, k.recorded_at)) {
        return Ok(found.digest);
    }
    let recorded_at = recording_clock();
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    let digest = hasher.finalize().into();
    known().insert(path.into(), Known { stat, recorded_at, digest });
    Ok(digest)
}

/// The bytes `digest` names, or why this read did not find them.
pub(super) fn named_bytes(path: &Path, digest: &[u8; 32], evidence: &InputEvidence, role: InputRole) -> Result<Vec<u8>, String> {
    match probe_input(path) {
        Ok(Found::Bytes(bytes)) if Sha256::digest(&bytes)[..] == digest[..] => Ok(bytes),
        Ok(Found::Bytes(_)) => Err("it changed meanwhile".into()),
        Ok(Found::InCloud) => {
            evidence.require(path, role);
            evidence.pending(path);
            Err("it is still in the cloud".into())
        }
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::stat::FileStat;

    #[test]
    fn a_file_is_read_again_only_when_its_stat_moved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mark.svg");
        std::fs::write(&path, b"first").unwrap();
        let first = source_digest(&path).unwrap();
        known_digest(&path, [9; 32]);
        assert_eq!(source_digest(&path).unwrap(), [9; 32], "an unmoved stat must not read the file");
        FileStat::replace_by_rename_keeping_mtime(&path, b"other");
        let other = source_digest(&path).unwrap();
        assert_ne!(other, [9; 32], "a replaced file must be read");
        assert_ne!(other, first);
    }

    fn known_digest(path: &Path, digest: [u8; 32]) {
        KNOWN.lock().unwrap().get_mut(path).expect("recorded").digest = digest;
    }
}
