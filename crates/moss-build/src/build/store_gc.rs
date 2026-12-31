//! Retention and garbage collection for the local build store (`.moss/build.nosync/`),
//! and the generation-directory bookkeeping both share: the write lock, and
//! what a directory holds against its manifest.
//!
//! **Pure I/O, no `tauri`, no app-side singletons** — every entry point takes
//! plain paths and plain data, so this module stays in `crates/moss-build`
//! (which owns cache/CAS and lifecycle by charter, and is CI-asserted
//! tauri-free). Same discipline as `io_utils`, and the reason
//! the config knob is read by `build::site_config` and passed *in* rather than
//! looked up here: `config.toml` has one reader by charter.
//!
//! Two collectors live here, with different shapes and different payoffs:
//!
//! - **Generations** — [`gc_old_generations`] keeps the newest `n` generation
//!   directories plus an explicit root set. On a copy-on-write filesystem the
//!   retained ones are nearly free (`ship` materializes via `fs::copy`, which
//!   reflinks); on ext4 they cost their full byte size, which is why
//!   [`effective_keep_generations`] clamps `n` when the probe says there is no
//!   reflink. See [`supports_cow`].
//!
//! - **This computer's content-addressed store** — `cache::gc` is a correct mark-and-sweep
//!   that used to have no automatic caller at all: the only entry point
//!   was the `run_cache_gc` Tauri command, which nothing in the app's UI ever
//!   invoked. Measured on a real site: 10,143 objects on disk against 923
//!   referenced — ~0.5 GB of genuinely unreachable blobs, growing forever.
//!   [`maybe_gc_cache`] supplies the missing trigger, modelled on git's
//!   `gc.auto`.
//!
//! ## Why the cache trigger needs a watermark
//!
//! A bare "more than N objects" threshold either never fires on a small site or
//! fires on *every* build of a large one, because the reachable set of a big
//! site legitimately exceeds any fixed N. git solves this by recording how many
//! loose objects survived the last collection and re-collecting only when the
//! store has grown substantially past that. [`GcWatermark`] is that record, so
//! the store settles: after a sweep the watermark IS the reachable set, and the
//! next sweep waits until the store has roughly doubled.
//!
//! ## Invariants
//!
//! - **GC must never run concurrently with a build.** `cache::gc` assumes a
//!   quiescent cache; sweeping while a build is about to reference a blob would
//!   delete it. Callers hold the per-folder `stage_write_lock`.
//! - **The retention floor is 2, not 1 or 0.** `build/pipeline.rs` serves the
//!   previous generation for zero-flicker preview while `staging/` is rewritten,
//!   and `current` must never dangle during materialize.
//! - **Roots are enumerated, never inferred.** Every generation some other
//!   subsystem may open must appear in the set passed to [`gc_old_generations`].
//!   The non-obvious one is `last_deployed_generation_id` — see
//!   [`gc_roots`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::cache;

mod spare;

/// Generation directories retained by default.
///
/// **2 is the floor, not the default.** One generation is impossible: the
/// preview serves the previous generation while `staging/` is rewritten, so
/// live-plus-one is structurally required. The third buys the case where you
/// roll back and discover the previous generation was also bad — cheap on a COW
/// filesystem, and the only reason to keep more than the floor.
///
/// It is deliberately NOT larger. moss is a client that owns the source and has
/// git; deep history of a *derived* tree is not moss's job, and only the newest
/// generation is ever read (a full reader inventory found this resolves
/// `current_ptr()`, with one exception — see [`gc_roots`]). The prior value was
/// 5, a hardcoded literal with no knob, matching Capistrano's `keep_releases`
/// default — but Capistrano retains on the *server*, where the source is absent
/// and rollback is the only recovery. Borrow the knob, reject the default.
pub const KEEP_GENERATIONS_DEFAULT: usize = 3;

/// Hard floor for generation retention — see [`KEEP_GENERATIONS_DEFAULT`].
///
/// A user who writes `keep_generations = 0` still gets 2. Below this, `current`
/// dangles mid-materialize and the preview flickers.
pub const KEEP_GENERATIONS_FLOOR: usize = 2;

/// Object count below which the cache is never swept automatically.
///
/// A first sweep on a store this small would free a trivial amount and cost a
/// full directory walk. Roughly git's `gc.auto` order of magnitude.
const CACHE_GC_MIN_OBJECTS: usize = 2_048;

/// Growth headroom over the post-sweep watermark before sweeping again:
/// `trigger = watermark * FACTOR + SLACK`. The additive slack keeps a site whose
/// reachable set is tiny from re-sweeping on every build.
const CACHE_GC_GROWTH_FACTOR: usize = 2;
const CACHE_GC_GROWTH_SLACK: usize = 512;

// ---------------------------------------------------------------------------
// Generation retention
// ---------------------------------------------------------------------------

/// Resolve how many generations to keep, honouring the config knob, the floor,
/// and the copy-on-write probe.
///
/// `configured` is `[build].keep_generations` as read by
/// `build::site_config::get_build_keep_generations`, or `None` when unset.
///
/// The COW clamp is the whole point of the probe: retaining generations is
/// cheap only when `fs::copy` reflinks. On ext4 — no reflink, silent full byte
/// copy — a 340 MB site pays ~1 GB for three generations where an APFS user
/// pays ~340 MB plus deltas, and `du` reports the same number on both, so the
/// difference is indistinguishable from normal operation until the disk fills.
pub fn effective_keep_generations(configured: Option<usize>, build_dir: &Path) -> usize {
    let n = configured.unwrap_or(KEEP_GENERATIONS_DEFAULT).max(KEEP_GENERATIONS_FLOOR);
    if n > KEEP_GENERATIONS_FLOOR && !supports_cow(build_dir) {
        log::info!(
            "generation retention: {} → {} — {} has no copy-on-write support, \
             so each retained generation costs its full size on disk",
            n,
            KEEP_GENERATIONS_FLOOR,
            build_dir.display()
        );
        return KEEP_GENERATIONS_FLOOR;
    }
    n
}

/// Assemble the GC root set.
///
/// Enumerated, never inferred. Three roots today:
///
/// 1. `current_gen_id` — the generation just materialized and pointed at.
/// 2. `pinned` — any generation an in-flight deploy is reading, so a GC storm
///    from several fast rebuilds cannot `remove_dir_all` the directory an upload
///    is streaming from.
/// 3. `last_deployed` — `last_deployed_generation_id` from `.moss/state.toml`.
///    This is the non-obvious one, and the reason this is a
///    correctness fix rather than a cleanup: `email/commands.rs`'s
///    publish-before-send gate resolves that id and checks the math PNGs exist
///    inside it. Once that generation aged past the retention window it was
///    deleted and the gate silently failed closed with "Publish the site first"
///    — for a site that *had* been published. It is the only reader in the
///    codebase that opens a non-current generation, and it was unprotected.
///    It also gates lowering retention at all: dropping 5 → 3 without this makes
///    the failure strictly more likely.
pub fn gc_roots(
    current_gen_id: &str,
    pinned: &HashSet<String>,
    last_deployed: Option<&str>,
) -> HashSet<String> {
    let mut roots = HashSet::new();
    roots.insert(current_gen_id.to_string());
    roots.extend(pinned.iter().cloned());
    if let Some(d) = last_deployed {
        roots.insert(d.to_string());
    }
    roots
}

/// Lock file for `generations_dir.join(gen_id)`, kept beside the directory
/// rather than inside it: the directory is what deploy walks and serves.
fn write_lock_path(generations_dir: &Path, gen_id: &str) -> PathBuf {
    generations_dir.join(format!(".{gen_id}.writing"))
}

/// An exclusive flock on a generation's `.<id>.writing` file. Moss has no
/// other cross-process lock on the build store, and a CLI build may run
/// beside the app on the same folder, so every writer and every removal of a
/// generation directory goes through this lock.
///
/// A writer takes it before creating the directory and calls
/// [`Self::finish`] only after its copy is complete and promoted. Dropping
/// it without finishing (a failed copy), or the process exiting mid-copy,
/// releases the lock but leaves the file, which is how GC recognises the
/// directory as abandoned. GC takes the same lock before removing any
/// directory, so a writer that re-derives an old id waits for the removal
/// to finish instead of copying into a directory being deleted.
pub struct GenerationWriteLock {
    /// The open lock file; `same_file::Handle` so identity can be checked
    /// against the path on every platform.
    handle: same_file::Handle,
    path: PathBuf,
    /// This lock created its file, so no earlier copy of this id was left
    /// unfinished. False when a file was found left behind.
    fresh: bool,
}

/// The outcome of [`GenerationWriteLock::take`].
enum Take {
    /// Locked, on the file currently at the path.
    Locked(GenerationWriteLock),
    /// Another handle holds the lock.
    Busy,
    /// The file exists but this filesystem cannot lock at all; the lock is
    /// `fresh` when this call created it.
    Unlockable(GenerationWriteLock),
}

impl GenerationWriteLock {
    pub(crate) fn try_acquire(generations_dir: &Path, gen_id: &str) -> std::io::Result<Option<Self>> {
        match Self::take(generations_dir, gen_id, false)? {
            Take::Locked(lock) => Ok(Some(lock)),
            Take::Busy => Ok(None),
            Take::Unlockable(lock) => {
                if lock.fresh() {
                    lock.finish();
                }
                Err(std::io::Error::other("generation identities require a lock"))
            }
        }
    }

    /// Take `gen_id`'s write lock for a copy, waiting while anyone else holds
    /// it. If the filesystem cannot lock at all, the file is still created
    /// and the copy proceeds: GC keeps a directory whose lock file it did not
    /// create. Any other lock failure is returned, failing the copy
    /// before it starts and leaving `current` where it was.
    pub fn acquire(generations_dir: &Path, gen_id: &str) -> std::io::Result<Self> {
        crate::build::io_utils::create_output_dir_all(generations_dir)?;
        match Self::take(generations_dir, gen_id, true)? {
            Take::Locked(lock) | Take::Unlockable(lock) => Ok(lock),
            Take::Busy => Err(std::io::Error::other("generation lock reported busy on a blocking lock")),
        }
    }

    /// Open (creating if needed) and lock `gen_id`'s lock file, then check
    /// that the file locked is still the one at the path: a holder that
    /// finished may have unlinked it between our open and our lock, and a
    /// lock on an unlinked file protects nothing, so retry on a fresh one.
    fn take(generations_dir: &Path, gen_id: &str, wait: bool) -> std::io::Result<Take> {
        let path = write_lock_path(generations_dir, gen_id);
        loop {
            // allow:raw_write an empty lock file, never truncated or written
            let mut open = std::fs::OpenOptions::new();
            open.read(true).write(true);
            let (file, created) = match open.clone().create_new(true).open(&path) {
                Ok(file) => (file, true),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match open.open(&path) {
                    Ok(file) => (file, false),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                },
                Err(e) => return Err(e),
            };
            let handle = same_file::Handle::from_file(file)?;
            let attempt = || if wait { handle.as_file().lock() } else { handle.as_file().try_lock().map_err(std::io::Error::from) };
            #[cfg(test)]
            let attempt = || crate::infra::folder_lock::injected_lock_error().map_or_else(attempt, Err);
            let locked = loop {
                match attempt() {
                    // A signal cut a blocking lock short: nothing is held yet.
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    result => break result,
                }
            };
            match locked {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(Take::Busy),
                Err(e) if wait && !crate::infra::folder_lock::cannot_lock_here(&e) => return Err(e),
                Err(e) => {
                    log::info!("generation {gen_id}: cannot lock {}: {e}", path.display());
                    return Ok(Take::Unlockable(Self { handle, path, fresh: created }));
                }
            }
            if same_file::Handle::from_path(&path).is_ok_and(|at_path| at_path == handle) {
                return Ok(Take::Locked(Self { handle, path, fresh: created }));
            }
        }
    }

    /// Whether no copy of this generation was cut off before this lock was
    /// taken: an existing directory is then one a copy finished (or one
    /// that predates the lock), never one a copy abandoned.
    pub fn fresh(&self) -> bool {
        self.fresh
    }

    /// Whether `gen_dir` already holds the generation whose manifest entries
    /// are `files`, so that promoting it needs no copy. A save that changes
    /// nothing, or an edit and its undo, re-derives a generation that is
    /// already on disk — often the one `current` serves — and copying it
    /// again rewrites every file in it for nothing.
    ///
    /// The id is a hash of every entry's path and content hash, so a directory
    /// named for it was copied from the same entries. It holds them all when
    /// no copy of it was cut off or shipped bytes that drifted from the
    /// manifest (either leaves the lock file behind, so [`Self::fresh`] is
    /// false) and every entry is present. A first copy writes straight to the
    /// final names, so a cut-off one can leave a short file under one: only
    /// the lock file it leaves tells. The presence check also lets a generation that
    /// shipped without an evicted `_moss/math/` PNG pick it up on a later seal.
    /// Asked under this lock, so no GC can remove the directory between this
    /// answer and the promotion.
    pub fn holds(&self, gen_dir: &Path, files: &std::collections::HashMap<String, String>) -> bool {
        self.fresh && dir_holds(gen_dir, files, cfg!(windows))
    }

    /// Seed this lock's generation directory `gen_dir`, still absent, with a
    /// copy-on-write clone of `base`, a finished generation beside it, so the
    /// copy that follows writes only the entries the two do not share. One
    /// `clonefile(2)` replaces one copy per file, which on a site of a few
    /// thousand outputs is most of what sealing a one-page edit costs.
    ///
    /// The base's lock must be free and its lock file one this call made, so
    /// no copy of it is running or was cut off or drifted, and it must still be the directory `base` recorded, not one
    /// another process removed and made again under the same id. Its lock is
    /// taken without waiting and held across the check and the clone, so no GC
    /// removes it meanwhile. Returns whether `gen_dir` now holds the clone; a
    /// failed clone may leave part of one, which [`prune_to_manifest`] and a
    /// full copy then put right.
    pub fn seed_from(&self, gen_dir: &Path, base: &WholeGeneration) -> bool {
        let Some(generations_dir) = gen_dir.parent() else { return false };
        let base_dir = generations_dir.join(&base.id);
        if base_dir == gen_dir || std::fs::symlink_metadata(gen_dir).is_ok() {
            return false;
        }
        let lock = match Self::take(generations_dir, &base.id, false) {
            Ok(Take::Locked(lock)) if lock.fresh() => lock,
            // Left behind, a file this call made would mark the base abandoned.
            Ok(Take::Unlockable(lock)) if lock.fresh() => {
                lock.finish();
                return false;
            }
            _ => return false,
        };
        let cloned = dir_identity(&base_dir).is_some_and(|dir| dir == base.dir)
            && crate::build::io_utils::clone_output_dir(&base_dir, gen_dir)
                .inspect_err(|e| log::debug!("generation {}: not cloned into {}: {e}", base.id, gen_dir.display()))
                .is_ok();
        lock.finish();
        cloned
    }

    /// Done with the generation: remove the lock file while still holding
    /// it, then release. For a writer this marks the copy complete.
    pub fn finish(self) {
        let Self { handle, path, .. } = self;
        // allow:unlink this generation's own lock file, while its lock is held
        if let Err(e) = std::fs::remove_file(&path) {
            log::info!("failed to remove {}: {e}", path.display());
        }
        drop(handle);
    }
}

/// Every entry of `files` is present in `gen_dir`. Never, when
/// `copies_link_targets` and any entry is a symlink: Windows ships a symlink's
/// target bytes, but its manifest entry hashes only the target path, so an
/// edit inside a linked folder leaves the id unchanged.
fn dir_holds(gen_dir: &Path, files: &std::collections::HashMap<String, String>, copies_link_targets: bool) -> bool {
    gen_dir.is_dir()
        && files.iter().all(|(rel_path, entry)| {
            let (mode, _) = crate::types::content::parse_entry(entry);
            !(copies_link_targets && mode == crate::types::content::MODE_SYMLINK)
                && crate::build::io_utils::entry_output_present(&gen_dir.join(rel_path), mode)
        })
}

/// A generation as it was when a copy of it finished: what a later copy may be
/// seeded from. Nothing stops another process, or a person, from changing a
/// generation's files after that, so its directory's identity and each file's
/// size and mtime are kept, and a seed that no longer matches is not trusted.
///
/// Saved beside the generation ([`WholeGeneration::save`]) so a later process,
/// such as the next one-shot `moss build`, seeds from it too, under the same
/// checks. The trade is the one a long-lived process already makes, over days
/// instead of one process: `still_holds` compares size and mtime only, since a
/// clone has a new inode and ctime, and the directory is moss's own
/// `build.nosync`.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct WholeGeneration {
    /// [`WHOLE_RECORD_VERSION`] when saved; any other is not read.
    version: u32,
    id: String,
    dir: DirIdentity,
    files: std::collections::HashMap<String, Finished>,
}

/// The shape of a saved [`WholeGeneration`].
const WHOLE_RECORD_VERSION: u32 = 1;

/// One file of a [`WholeGeneration`]: its manifest entry, and its file's stat
/// (a `SystemTime` keeps its nanoseconds through serde).
#[derive(serde::Serialize, serde::Deserialize)]
struct Finished {
    entry: String,
    size: u64,
    mtime: Option<std::time::SystemTime>,
}

impl WholeGeneration {
    /// Record every file of `gen_id`, a whole generation at `gen_dir` whose
    /// manifest entries are `files`, from its stat in `stats` or, where `stats`
    /// has none, a fresh one. An entry with no file — the `_moss/math/`
    /// exemption — is left out, so it is never taken as held. `None` where the
    /// directory has no identity to check, so no copy is seeded from it.
    pub fn record(
        gen_dir: &Path,
        gen_id: &str,
        files: &std::collections::HashMap<String, String>,
        stats: &GenerationStats,
    ) -> Option<Self> {
        let files = files
            .iter()
            .filter_map(|(rel, entry)| {
                let fresh;
                let meta = match stats.get(rel) {
                    Some(meta) => meta,
                    None => {
                        fresh = std::fs::symlink_metadata(gen_dir.join(rel)).ok()?;
                        &fresh
                    }
                };
                Some((rel.clone(), Finished { entry: entry.clone(), size: meta.len(), mtime: meta.modified().ok() }))
            })
            .collect();
        Some(Self { version: WHOLE_RECORD_VERSION, id: gen_id.to_string(), dir: dir_identity(gen_dir)?, files })
    }

    /// The bytes of every file it holds, as the build finished them.
    fn bytes(&self) -> u64 {
        self.files.values().map(|finished| finished.size).sum()
    }

    /// The generation this record is of.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The manifest entry `rel_path` was finished as.
    pub(crate) fn entry_of(&self, rel_path: &str) -> Option<&str> {
        self.files.get(rel_path).map(|finished| finished.entry.as_str())
    }

    /// Where the record of generation `id` is kept, beside it.
    pub fn record_path(generations_dir: &Path, id: &str) -> PathBuf {
        generations_dir.join(format!(".{id}.whole.json"))
    }

    /// Keep this record beside its generation. A failed write only costs the
    /// next process its seed.
    pub fn save(&self, generations_dir: &Path) {
        let path = Self::record_path(generations_dir, &self.id);
        // Not flushed: a record is only a hint `still_holds` re-checks, so a torn one costs a full copy.
        let written = serde_json::to_vec(self)
            .map_err(|e| e.to_string())
            .and_then(|json| crate::build::io_utils::write_output(&path, &json).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::info!("generation {}: record not kept at {}: {e}", self.id, path.display());
        }
    }

    /// The record [`WholeGeneration::save`] kept for generation `id`. Missing,
    /// unreadable or of another version reads as none: the copy is then full.
    pub fn load(generations_dir: &Path, id: &str) -> Option<Self> {
        Self::read(&Self::record_path(generations_dir, id)).filter(|whole| whole.id == id)
    }

    fn read(path: &Path) -> Option<Self> {
        let whole = serde_json::from_slice::<Self>(&std::fs::read(path).ok()?).ok()?;
        (whole.version == WHOLE_RECORD_VERSION).then_some(whole)
    }

    /// Whether `path`, the seeded copy of `rel_path`, still holds `entry`'s
    /// bytes: this generation finished `rel_path` as `entry`, and the file is
    /// present with the size and mtime it had then (a clone keeps both). An
    /// edit since, or a dataless or evicted file, is shipped again. Presence is
    /// the one predicate every generation check asks, given the stat in
    /// `stats` (the walk of [`prune_to_manifest`], which no write has
    /// outdated for this entry); every ancestor of `path` is a real directory,
    /// because that walk removes any link that is not itself an entry.
    pub fn still_holds(&self, rel_path: &str, entry: &str, path: &Path, stats: &GenerationStats) -> bool {
        let (Some(finished), Some(meta)) = (self.files.get(rel_path), stats.get(rel_path)) else { return false };
        finished.entry == entry
            && meta.len() == finished.size
            && meta.modified().ok() == finished.mtime
            && crate::build::io_utils::probe_output_stat(
                path,
                crate::types::content::parse_entry(entry).0,
                Ok(meta.clone()),
            )
            .is_present()
    }
}

/// A directory's device and inode: a directory removed and made again under
/// the same name has a different one, unless it was made from the spare. The
/// sizes and mtimes a record keeps cover that case.
#[derive(PartialEq, serde::Serialize, serde::Deserialize)]
struct DirIdentity {
    device: u64,
    inode: u64,
}

/// `None` off unix, where nothing is seeded.
#[cfg(unix)]
fn dir_identity(dir: &Path) -> Option<DirIdentity> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(dir).ok().map(|meta| DirIdentity { device: meta.dev(), inode: meta.ino() })
}

#[cfg(not(unix))]
fn dir_identity(_dir: &Path) -> Option<DirIdentity> {
    None
}

/// Remove from `gen_dir` every file and link `files` does not name, and every
/// directory that leaves empty, so a promoted generation holds exactly its
/// manifest. A seeded directory holds its base's outputs, and a copy cut off
/// after seeding leaves them for the next copy of the same id.
///
/// Returns the stat of every entry that stays, taken as it was left: one
/// `lstat` per directory entry serves this walk, [`WholeGeneration::still_holds`]
/// and [`WholeGeneration::record`]. An entry written afterwards must be taken
/// out of the table, for its size can change.
pub fn prune_to_manifest(
    gen_dir: &Path,
    files: &std::collections::HashMap<String, String>,
) -> std::io::Result<GenerationStats> {
    let mut stats = GenerationStats::new();
    prune_dir(gen_dir, "", files, &mut stats)?;
    Ok(stats)
}

/// The stat of each entry of a generation, by manifest path; live for one seal
/// and never saved.
/// Taken and read under one `GenerationWriteLock`: the walk, `still_holds` and
/// the record all run before `materialize_and_promote` releases it.
pub type GenerationStats = std::collections::HashMap<String, std::fs::Metadata>;

/// [`prune_to_manifest`] below `dir`, whose manifest path is `rel`. Returns
/// whether `dir` is empty afterwards.
fn prune_dir(
    dir: &Path,
    rel: &str,
    files: &std::collections::HashMap<String, String>,
    stats: &mut GenerationStats,
) -> std::io::Result<bool> {
    let mut empty = true;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let child = match rel {
            "" => name.to_string_lossy().into_owned(),
            _ => format!("{rel}/{}", name.to_string_lossy()),
        };
        let meta = entry.metadata()?;
        if meta.is_dir() {
            if !prune_dir(&entry.path(), &child, files, stats)? {
                empty = false;
            } else {
                // allow:unlink a generation directory emptied of outputs its manifest does not name
                std::fs::remove_dir(entry.path())?;
            }
        } else if files.contains_key(&child) {
            empty = false;
            stats.insert(child, meta);
        } else {
            // allow:unlink an output this generation's manifest does not name, before promote
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(empty)
}

#[cfg(test)]
thread_local! {
    /// Test-only: called by [`gc_old_generations`] just before it removes a
    /// directory, with that directory's lock held.
    pub(crate) static BEFORE_GENERATION_REMOVAL: std::cell::RefCell<Option<Box<dyn FnMut(&Path)>>> =
        const { std::cell::RefCell::new(None) };
}

/// List the generation-directory names present under `generations_dir`.
pub fn list_generations(generations_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(generations_dir) else {
        return Vec::new();
    };
    rd.filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .collect()
}

/// Remove old generation directories, keeping the `n` most-recently-modified
/// plus everything in `roots`, and plus whatever `current_marker` names on
/// disk when the directory is about to go (another process may have promoted
/// it after `roots` was computed).
///
/// Every removal happens under the directory's [`GenerationWriteLock`]. A
/// directory whose lock is held, or cannot be checked, is kept. A directory
/// whose lock file was left behind by a copy that failed or was cut off is
/// removed even inside the `n`, unless it is a root: it would otherwise take
/// a retention slot from a real generation. A directory with no lock file is
/// finished or predates the lock, and gets ordinary retention; treating it
/// as abandoned could delete a copy an older moss binary is still running.
///
/// One removed generation is kept for the next promotion to be made from (see
/// `spare`).
///
/// Errors are logged but non-fatal: the caller logs them as warnings so a GC
/// failure never invalidates a build that already succeeded.
///
/// *Known imprecision:* "the `n` most recent" means recency of the last copy,
/// not of the last promotion. A rebuild that re-derives an old id promotes the
/// directory already on disk without copying it (`ship::materialize_and_promote`),
/// so its mtime stays that of its first copy. Harmless: it is a root while
/// current, and past that its retention only buys a rollback.
pub fn gc_old_generations(
    generations_dir: &Path,
    current_marker: &Path,
    roots: &HashSet<String>,
    n: usize,
) -> std::io::Result<()> {
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(generations_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let mtime = e.metadata().ok()?.modified().ok()?;
            Some((mtime, e.path()))
        })
        .collect();

    // Sort newest first.
    entries.sort_by(|a, b| b.0.cmp(&a.0));

    let mut removed: Vec<String> = Vec::new();
    for (idx, (_, path)) in entries.iter().enumerate() {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if roots.contains(name) {
            continue; // pinned: current, in-flight deploy, or last-deployed
        }
        let retained = idx < n;
        if retained && std::fs::symlink_metadata(write_lock_path(generations_dir, name)).is_err() {
            continue; // finished and within retention: nothing to lock
        }
        let lock = match GenerationWriteLock::take(generations_dir, name, false) {
            // Its copy finished between the check above and the lock.
            Ok(Take::Locked(lock) | Take::Unlockable(lock)) if retained && lock.fresh() => {
                lock.finish();
                continue;
            }
            Ok(Take::Locked(lock)) => lock,
            // No lock file was there, so the copy was sealed.
            // A writer starting this id now races the removal; accepted.
            Ok(Take::Unlockable(lock)) if lock.fresh() => lock,
            Ok(Take::Busy | Take::Unlockable(_)) | Err(_) => continue, // copying, or cannot tell
        };
        // Under the lock no copy of this id is running and none can start.
        match std::fs::read_to_string(current_marker) {
            Ok(current) if current.trim() == name => {
                lock.finish(); // promoted, so complete: drop any stale lock file
                continue;
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => continue, // cannot tell what is current: keep
        }
        #[cfg(test)]
        BEFORE_GENERATION_REMOVAL.with(|hook| {
            if let Some(hook) = hook.borrow_mut().as_mut() {
                hook(path);
            }
        });
        let taken = if spare::keep(generations_dir, name, path, &lock) {
            Ok(" (kept as the spare)")
        } else {
            take_out(generations_dir, path).map(|renamed| if renamed { "" } else { " (in place)" })
        };
        match taken {
            Ok(how) => {
                for receipt in [
                    crate::build::manifest::preview_originals::receipt_path(generations_dir, name),
                    crate::build::manifest::publish_view::receipt_path(generations_dir, name),
                    crate::build::manifest::publish_view::articles_path(generations_dir, name),
                    crate::build::manifest::publish_view::service_path(generations_dir, name),
                    WholeGeneration::record_path(generations_dir, name),
                    crate::infra::folder_lock::promotion_record_path(generations_dir, name),
                ] {
                    // allow:unlink the records kept beside this removed generation, outside staging
                    let _ = std::fs::remove_file(receipt);
                }
                lock.finish();
                removed.push(format!("{name}{how}"));
            }
            // Dropped without finishing: the lock file stays, so the next GC
            // retries this half-removed directory as abandoned.
            Err(e) => log::info!("generation GC: failed to remove {:?}: {}", path, e),
        }
    }
    if !removed.is_empty() {
        let mut kept: Vec<&str> = roots.iter().map(String::as_str).collect();
        kept.sort_unstable();
        log::info!("generation GC: removed [{}], kept roots [{}]", removed.join(", "), kept.join(", "));
    }
    Ok(())
}

/// Where [`gc_old_generations`] moves the generations it dooms, for a sweep
/// to remove off the build's path. Beside `generations/`, so the move is a
/// rename on one volume.
pub(crate) fn gone_dir(generations_dir: &Path) -> PathBuf {
    generations_dir.with_file_name("generations-gone")
}

/// Whether a whole generation beside `generations_dir` shares its bytes with
/// the one it was cloned from, so keeping one more costs little disk.
fn clones_trees(generations_dir: &Path) -> bool {
    crate::build::io_utils::CLONES_DIRS && supports_cow(generations_dir)
}

/// Whether one more tree may wait for the sweep. Two may where trees are
/// clones: a site-wide change leaves three that no later build can use, one of
/// them the spare for a while, and a one-shot build exits before its sweep is
/// done. Elsewhere each costs its full size, so one may. An error where the
/// place they wait in is not a folder that can be listed: nothing moves there.
fn has_room(generations_dir: &Path) -> std::io::Result<bool> {
    room_in(&gone_dir(generations_dir), || clones_trees(generations_dir))
}

fn room_in(gone: &Path, clones: impl FnOnce() -> bool) -> std::io::Result<bool> {
    match gone.symlink_metadata() {
        Ok(meta) if !meta.is_dir() => Err(std::io::Error::other("the place for it is not a folder")),
        Ok(_) => Ok(match std::fs::read_dir(gone)?.take(2).count() {
            0 => true,
            1 => clones(),
            _ => false,
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// Where [`move_out`] put a tree, and whether there was room for it to wait.
struct Moved {
    to: PathBuf,
    room: bool,
}

/// Move the tree at `path`, which nothing names, to where the sweep removes it.
fn move_out(generations_dir: &Path, path: &Path) -> std::io::Result<Moved> {
    let room = has_room(generations_dir)?;
    let gone = gone_dir(generations_dir);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("generation");
    let to = gone.join(format!("{name}.{}", uuid::Uuid::new_v4().simple()));
    crate::build::io_utils::create_output_dir_all(&gone)?;
    // allow:unlink an old or abandoned generation that is neither current,
    // pinned by a deploy, nor being indexed, or the spare
    std::fs::rename(path, &to)?;
    Ok(Moved { to, room })
}

/// Take a doomed generation out of `generations/`, under its write lock:
/// renamed for the sweep while there is room, else removed in place, as also
/// when the rename fails (an open handle on Windows). Whether it was renamed.
fn take_out(generations_dir: &Path, path: &Path) -> std::io::Result<bool> {
    if has_room(generations_dir).unwrap_or(false) && move_out(generations_dir, path).is_ok() {
        return Ok(true);
    }
    // allow:unlink the same generation, removed in place
    crate::build::io_utils::remove_output_dir_all(path).map(|()| false)
}

/// Files [`remove_tree_paced`] unlinks between pauses. Each unlink is an
/// event the file-system indexers (`fseventsd`, Spotlight) process.
const SWEEP_BATCH: usize = 2048;
const SWEEP_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

/// Remove the tree at `root`, pausing between batches of files. Another
/// remover may work on the same tree at once, so a path already gone counts
/// as removed. Never follows a symlink.
pub(crate) fn remove_tree_paced(root: &Path) -> std::io::Result<()> {
    match root.symlink_metadata() {
        // allow:unlink only the retired store link outside staging, never its target
        Ok(meta) if meta.is_symlink() => crate::build::io_utils::remove_output_dir_all(root),
        Ok(_) => remove_paced(root, &mut 0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_paced(dir: &Path, removed: &mut usize) -> std::io::Result<()> {
    let gone = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            remove_paced(&path, removed)?;
            continue;
        }
        // allow:unlink a file of a tree already taken out of the build output
        gone(std::fs::remove_file(&path))?;
        *removed += 1;
        if removed.is_multiple_of(SWEEP_BATCH) {
            std::thread::sleep(SWEEP_PAUSE);
        }
    }
    // allow:unlink the emptied directory of that tree
    gone(std::fs::remove_dir(dir))
}

/// [`remove_tree_paced`] on a background thread at background priority,
/// unless this process is already removing `root`. The tree is its own
/// progress record: a sweep cut off by the process exiting resumes on the next.
pub(crate) fn sweep_in_background(root: PathBuf) {
    static SWEEPING: std::sync::LazyLock<std::sync::Mutex<HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);
    let sweeping = || SWEEPING.lock().unwrap_or_else(|e| e.into_inner());
    if root.symlink_metadata().is_err() || !sweeping().insert(root.clone()) {
        return;
    }
    let key = root.clone();
    let spawned = std::thread::Builder::new().name("moss-tree-sweep".into()).spawn(move || {
        #[cfg(target_os = "macos")]
        crate::infra::qos::set_background();
        if let Err(e) = remove_tree_paced(&root) {
            log::info!("could not remove {}: {e}", root.display());
        }
        sweeping().remove(&root);
    });
    if spawned.is_err() {
        sweeping().remove(&key);
    }
}

/// A store's recorded size, beside its generations.
const STORE_SIZE: &str = "size.json";

#[derive(serde::Serialize, serde::Deserialize)]
struct StoreSize {
    bytes: u64,
}

/// Record what the store at `build_dir` holds, for the store budget: the
/// generations' bytes as their records say, and staging as one more copy of
/// the current generation, which it mirrors. Never walks the disk. Facts and
/// the object cache are not counted, since their total is not kept anywhere;
/// a generation without a record counts as nothing.
pub fn record_store_size(build_dir: &Path) {
    let generations = build_dir.join("generations");
    let current = std::fs::read_to_string(build_dir.join("current.generation")).unwrap_or_default();
    let mut bytes = 0;
    for id in list_generations(&generations) {
        let held = WholeGeneration::load(&generations, &id).map_or(0, |whole| whole.bytes());
        bytes += if id == current.trim() { 2 * held } else { held };
    }
    bytes += spare::bytes(&generations);
    if let Err(e) = crate::infra::atomic_write::write_json_atomic(&build_dir.join(STORE_SIZE), &StoreSize { bytes }) {
        log::info!("store size not recorded: {e}");
    }
}

/// The size [`record_store_size`] last wrote for the store at `build_dir`; none for a store sealed before it did.
pub fn recorded_store_size(build_dir: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(build_dir.join(STORE_SIZE)).ok()?;
    serde_json::from_str::<StoreSize>(&text).ok().map(|size| size.bytes)
}

/// Remove every generation of the store at `build_dir` but the current one,
/// the last-deployed one and any a deploy or the preview has open. A store
/// with no current generation is left whole.
pub fn trim_to_current(build_dir: &Path, last_deployed: Option<&str>) -> std::io::Result<()> {
    let marker = build_dir.join("current.generation");
    let current = std::fs::read_to_string(&marker)?;
    let roots = gc_roots(current.trim(), &HashSet::new(), last_deployed);
    let generations = build_dir.join("generations");
    gc_old_generations(&generations, &marker, &roots, 0)?;
    spare::discard(&generations);
    // A trim runs because the store is over budget or the disk is short, so
    // what it took out is gone before it returns.
    remove_tree_paced(&gone_dir(&generations))?;
    record_store_size(build_dir);
    Ok(())
}

// ---------------------------------------------------------------------------
// Cache GC trigger (git's `gc.auto`)
// ---------------------------------------------------------------------------

/// How many objects survived the last automatic sweep.
///
/// Persisted next to the cache so the trigger is stable across app restarts. A
/// missing or corrupt file reads as "never swept", which is the safe direction —
/// the worst case is one extra sweep.
#[derive(serde::Serialize, serde::Deserialize, Debug, Default)]
struct GcWatermark {
    /// An older moss's `objects_after_gc` counted the synced store too; a
    /// watermark with only that reads as "never swept".
    local_objects_after_gc: usize,
}

fn load_watermark(path: &Path) -> Option<usize> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<GcWatermark>(&raw)
        .ok()
        .map(|w| w.local_objects_after_gc)
}

fn save_watermark(path: &Path, local_objects_after_gc: usize) {
    let Ok(json) = serde_json::to_string(&GcWatermark { local_objects_after_gc }) else {
        return;
    };
    // `.moss/build.nosync/**` is regenerable output, so this goes through io_utils:
    // a cloud-evicted destination is *absent*, not something to materialize.
    // A raw `fs::write` here would `EDEADLK` the build.
    if let Err(e) = super::io_utils::write_output(path, json.as_bytes()) {
        log::info!("cache GC: failed to record watermark: {}", e);
    }
}

/// Count blobs in one sharded object store root.
///
/// The store is one fanout level deep (`objects/ab/cdef…`), so this walks the
/// fanout directories rather than recursing arbitrarily.
fn count_objects(objects_dir: &Path) -> usize {
    let Ok(fanout) = std::fs::read_dir(objects_dir) else {
        return 0;
    };
    fanout
        .filter_map(|e| e.ok())
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                std::fs::read_dir(&p).map(|d| d.count()).unwrap_or(0)
            } else {
                1
            }
        })
        .sum()
}

/// Decide whether the store has grown enough to be worth sweeping.
///
/// Split out as a pure function so the policy is testable without a filesystem —
/// the settling behaviour described in the module header is the thing worth
/// pinning, and it is entirely arithmetic.
fn should_gc_cache(objects_on_disk: usize, watermark: Option<usize>) -> bool {
    if objects_on_disk < CACHE_GC_MIN_OBJECTS {
        return false;
    }
    match watermark {
        None => true,
        Some(w) => objects_on_disk > w * CACHE_GC_GROWTH_FACTOR + CACHE_GC_GROWTH_SLACK,
    }
}

/// Run `cache::gc` if this computer's object store has grown past its watermark and no
/// build or detached encode of the folder is writing it.
///
/// Returns the result when a sweep ran, `None` when the threshold was not met
/// or a writer holds a lease. A skipped sweep is never waited for: the next
/// seal tries again.
///
/// Blocking — walks and unlinks. Async callers wrap it in `spawn_blocking`.
pub fn maybe_gc_cache(mp: &crate::moss_paths::MossPaths) -> Option<cache::GcResult> {
    let watermark = mp.gc_watermark();
    let before = count_objects(&mp.cache_local_objects());
    if !should_gc_cache(before, load_watermark(&watermark)) {
        return None;
    }
    let token = match crate::build::lifecycle::try_begin_cache_gc(mp) {
        Ok(token) => token,
        Err((builds, encodes)) => {
            log::info!("cache GC skipped: {} build and {} encode lease(s) open", builds, encodes);
            return None;
        }
    };

    let result = match cache::gc(mp, &token) {
        Ok(result) => result,
        Err(input) => {
            log::info!("cache GC aborted: {} — nothing deleted", input);
            return None;
        }
    };
    let after = before.saturating_sub(result.objects_removed);
    save_watermark(&watermark, after);
    log::info!(
        "cache GC: {} → {} objects ({} removed, {} transforms, {} bytes freed)",
        before,
        after,
        result.objects_removed,
        result.transforms_removed,
        result.bytes_freed
    );
    Some(result)
}

// ---------------------------------------------------------------------------
// Copy-on-write probe
// ---------------------------------------------------------------------------

/// Does `dir`'s filesystem support reflink copies?
///
/// `ship::materialize_and_promote` copies a whole generation with `fs::copy`,
/// which the kernel turns into a reflink on APFS and on Btrfs/XFS — an
/// independent inode at near-zero disk cost. **ext4 has no reflink and silently
/// does a full byte copy.** Nothing in moss detected, asserted, logged, or fell
/// back, and `du` reports the same number either way, so the difference was
/// invisible until the disk filled.
///
/// Hardlinking is not the fallback — it is banned in the output tree because
/// iCloud "optimize storage" zeroes by inode, turning every hardlinked copy into
/// a 0-byte stub at once. The only lever is retaining fewer generations, which is
/// what [`effective_keep_generations`] does with this answer.
///
/// Probes by attempting the clone rather than matching a filesystem name, so a
/// filesystem moss has never heard of still gets the right answer. A probe that
/// cannot run at all reports "supported": that preserves the behaviour moss
/// shipped with, and a false positive costs disk rather than correctness.
pub fn supports_cow(dir: &Path) -> bool {
    probe_cow(dir).unwrap_or(true)
}

#[cfg(target_os = "linux")]
fn probe_cow(dir: &Path) -> Option<bool> {
    use std::os::unix::io::AsRawFd;

    crate::build::io_utils::create_output_dir_all(dir).ok()?;
    let src = dir.join(".moss-cow-probe-src");
    let dst = dir.join(".moss-cow-probe-dst");
    // allow:raw_write probe scratch, not an output artifact — deleted below
    std::fs::write(&src, b"moss copy-on-write probe").ok()?;
    let src_f = std::fs::File::open(&src).ok()?;
    // allow:raw_write probe scratch, not an output artifact — deleted below
    let dst_f = std::fs::File::create(&dst).ok()?;
    // FICLONE clones src's extents into dst; fails with EOPNOTSUPP (EINVAL on
    // some stacks) when the filesystem has no reflink.
    let rc = unsafe { libc::ioctl(dst_f.as_raw_fd(), libc::FICLONE, src_f.as_raw_fd()) };
    drop(src_f);
    drop(dst_f);
    // allow:unlink probe files this call created
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&dst);
    Some(rc == 0)
}

#[cfg(target_os = "macos")]
fn probe_cow(dir: &Path) -> Option<bool> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    crate::build::io_utils::create_output_dir_all(dir).ok()?;
    let c = CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let name: Vec<u8> = st
        .f_fstypename
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as u8)
        .collect();
    // APFS is the only Apple filesystem `fclonefileat` works on; an HFS+
    // external drive pays the full byte copy exactly like ext4.
    Some(name.eq_ignore_ascii_case(b"apfs"))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn probe_cow(_dir: &Path) -> Option<bool> {
    // Windows: `std::fs::copy` uses `CopyFileEx`, which does not block-clone
    // even on ReFS. Anything else: unknown, and an unknown filesystem is far
    // more likely to lack reflink than to have it.
    Some(false)
}

#[cfg(test)]
#[path = "store_gc/store_gc_tests.rs"]
mod tests;
