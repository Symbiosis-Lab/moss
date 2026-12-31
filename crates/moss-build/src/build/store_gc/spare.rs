//! The retired generation the next one is made from.
//!
//! Every edit would otherwise clone a whole generation and delete another. So
//! the generation retention removes is kept, one at a time, in a folder beside
//! `generations/`, and the next promotion renames it into place and writes
//! only what differs. No reader looks a generation up here: it left retention
//! and its own name before a byte of it changes, and every write into it
//! lands by rename, so a file someone still has open keeps its bytes.
//!
//! macOS only, as [`WholeGeneration`] records are: elsewhere every generation
//! is a full copy, and one more would cost its whole size.

use super::*;

/// The slot: a folder with the spare and its record. Beside `generations/`,
/// because every folder in there is read as a generation. Making it is what
/// settles two processes keeping one at once, and moving it takes both out.
fn slot(generations_dir: &Path) -> PathBuf {
    generations_dir.with_file_name("generations-spare")
}

fn spare_tree(generations_dir: &Path) -> PathBuf {
    slot(generations_dir).join("tree")
}

/// The [`WholeGeneration`] record of the spare.
fn spare_record(generations_dir: &Path) -> PathBuf {
    slot(generations_dir).join("whole.json")
}

/// The spare's record, when there is a spare and it is the folder recorded.
fn load(generations_dir: &Path) -> Option<WholeGeneration> {
    let dir = dir_identity(&spare_tree(generations_dir))?;
    WholeGeneration::read(&spare_record(generations_dir)).filter(|whole| whole.dir == dir)
}

/// The bytes of the spare, for the recorded store size.
pub(super) fn bytes(generations_dir: &Path) -> u64 {
    load(generations_dir).map_or(0, |whole| whole.bytes())
}

/// Keep the retired generation `id` at `path` as the spare, when its copy
/// finished. Asked under its write lock, `lock`. Whether the record is this
/// folder's is for [`load`] to tell, at every use: a crash in here leaves a
/// slot that does not load, which the next cleanup replaces.
pub(super) fn keep(generations_dir: &Path, id: &str, path: &Path, lock: &GenerationWriteLock) -> bool {
    let occupied = std::fs::symlink_metadata(slot(generations_dir)).is_ok();
    if !clones_trees(generations_dir) {
        // A folder moved here from a disk that clones brings its spare at full size.
        if occupied {
            discard(generations_dir);
        }
        return false;
    }
    if !lock.fresh()
        || occupied && !(replaces_spare(generations_dir, id, path) && discard(generations_dir))
        || std::fs::create_dir(slot(generations_dir)).is_err()
    {
        return false;
    }
    // allow:unlink the retired generation's record, kept beside the spare
    let kept = std::fs::rename(WholeGeneration::record_path(generations_dir, id), spare_record(generations_dir)).is_ok()
        // allow:unlink the retired generation, kept whole as the spare
        && std::fs::rename(path, spare_tree(generations_dir)).is_ok();
    if !kept {
        free_slot(generations_dir);
    }
    kept
}

/// Whether the retired generation `id` at `path` is the better spare: it can
/// be taken, and is newer than the one in the slot, or that one cannot be. The
/// retired one can be older: a deploy may have pinned it past its turn.
fn replaces_spare(generations_dir: &Path, id: &str, path: &Path) -> bool {
    let date = |tree: &Path| std::fs::symlink_metadata(tree).and_then(|meta| meta.modified()).ok();
    WholeGeneration::load(generations_dir, id).is_some_and(|whole| dir_identity(path) == Some(whole.dir))
        && (date(path) > date(&spare_tree(generations_dir)) || load(generations_dir).is_none())
}

/// Remove the slot once it holds no tree: with one in it, only the record goes
/// and the slot no longer loads.
fn free_slot(generations_dir: &Path) {
    // allow:unlink the record of a spare that was taken or never kept, and its emptied slot
    let _ = std::fs::remove_file(spare_record(generations_dir));
    let _ = std::fs::remove_dir(slot(generations_dir));
}

/// Move the slot to where the sweep removes trees, and delete it there when no
/// more may wait. Never deleted where it lies: a delete follows its tree
/// through a rename, so another process could take the spare and have its new
/// generation emptied. Whether the slot is free.
pub(super) fn discard(generations_dir: &Path) -> bool {
    let slot = slot(generations_dir);
    if std::fs::symlink_metadata(&slot).is_err() {
        return true;
    }
    match move_out(generations_dir, &slot) {
        Ok(Moved { room: true, .. }) => true,
        Ok(Moved { to, room: false }) => {
            // allow:unlink the old spare, already out of the slot
            if let Err(e) = crate::build::io_utils::remove_output_dir_all(&to) {
                log::info!("the old spare at {} is left to the sweep: {e}", to.display());
            }
            true
        }
        Err(e) => {
            log::info!("the spare generation stays at {}: {e}", slot.display());
            false
        }
    }
}

/// Whether writing what `spare` lacks beyond what `latest` lacks, and removing
/// what only `spare` has, costs less than cloning `latest`. A spare is as old
/// as retention allows, so after a site-wide change it can lack nearly every
/// page. One file written costs about what cloning 20 does; the 16 is the
/// fixed cost of the clone, and keeps a small site's spare.
fn worth_taking(files: &std::collections::HashMap<String, String>, spare: &WholeGeneration, latest: Option<&WholeGeneration>) -> bool {
    let Some(latest) = latest else { return true };
    let lacks = |whole: &WholeGeneration| files.iter().filter(|(rel, entry)| whole.entry_of(rel) != Some(entry.as_str())).count();
    let extra = spare.files.keys().filter(|rel| !files.contains_key(*rel)).count();
    lacks(spare) + extra <= lacks(latest) + files.len() / 20 + 16
}

impl GenerationWriteLock {
    /// Make this lock's generation directory `gen_dir` out of the spare, and
    /// return the spare's record as the base of the copy that follows. `files`
    /// is the new generation's manifest, `latest` what it would be cloned from
    /// instead. `None` leaves `gen_dir` as it was: a copy cut off earlier can
    /// have left files there, and then the rename fails. Only when another
    /// process swapped the spare during the rename is it there after `None`:
    /// its files are not vouched for, and the copy writes every one.
    pub fn take_spare(
        &self,
        gen_dir: &Path,
        files: &std::collections::HashMap<String, String>,
        latest: Option<&WholeGeneration>,
    ) -> Option<WholeGeneration> {
        let generations_dir = gen_dir.parent()?;
        // One turned down stays: cleanup puts the generation it retires in its place.
        let whole = load(generations_dir).filter(|spare| worth_taking(files, spare, latest))?;
        // allow:unlink the spare becomes the new generation, whole
        std::fs::rename(spare_tree(generations_dir), gen_dir).ok()?;
        free_slot(generations_dir);
        // Retention sorts by this date, and a rename keeps the old one.
        if let Err(e) = std::fs::File::open(gen_dir).and_then(|dir| dir.set_modified(std::time::SystemTime::now())) {
            log::info!("could not date {}: {e}", gen_dir.display());
        }
        dir_identity(gen_dir).is_some_and(|dir| dir == whole.dir).then_some(whole)
    }
}
