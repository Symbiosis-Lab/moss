//! THE write primitive for moss's regenerable output tree (`.moss/build.nosync/**`).
//!
//! The rule this module upholds:
//! **under `.moss/build.nosync/`, a dataless destination is absent.** Nothing here
//! reads the destination's bytes, waits for them, or asks the cloud provider
//! for them — the file is regenerable by definition and moss already holds the
//! replacement in memory.
//!
//! That is not an optimization, it is the correctness rule. `std::fs::write`
//! opens with `O_WRONLY|O_CREAT|O_TRUNC`, and `O_TRUNC` *requires*
//! materialization: against a cloud-evicted (`SF_DATALESS`) destination, under
//! the process-wide fail-fast policy (`platform::macos::iopolicy`), it returns
//! `EDEADLK` — "Resource deadlock avoided (os error 11)". Every raw `fs::write`
//! landing in the output tree therefore failed the whole build whenever iCloud
//! had evicted moss's own output.
//!
//! So every write here is **temp + `rename(2)`**. `rename` does not touch data
//! extents, so it cannot materialize and cannot `EDEADLK`; it is also atomic
//! within a directory, which matters because the preview server serves
//! `.moss/build.nosync/staging/` live while the build writes into it. A concurrent
//! reader sees the old file or the new one, never a torn one.
//!
//! One exception: [`Landing::New`] creates a file straight under its final
//! name. Its exclusive create never opens a file that is there, so it cannot
//! materialize one either, but a reader could see it half written and a cut-off
//! write leaves it short. It is only for a folder nothing reads until every
//! file in it is whole.
//!
//! The temp suffix is `.pending.<uuid>`, not `.tmp` — iCloud Drive excludes
//! `.tmp` from sync, which is the wrong signal for a file about to become a
//! real output. Same convention as `emit/math_png.rs` and `og_card.rs`.
//!
//! This module owns atomic site-output writes. There is no per-build
//! path-claim registry: a concurrent build racing the shared staging tree
//! between seal and ship is covered by content-addressed manifest entries.
//! `output_write_invariant_test` keeps raw writes out of `src/build/` unless
//! they carry an `// allow:raw_write <reason>` marker.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A temp sibling of `path` in the same directory, so the `rename` stays within
/// one filesystem (a cross-device rename is `EXDEV`, not a silent copy).
fn pending_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    #[cfg(test)]
    pending_names::note(path);
    path.with_file_name(format!("{name}.pending.{}", uuid::Uuid::new_v4()))
}

fn ensure_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        create_output_dir_all(parent)?;
    }
    Ok(())
}

/// `create_dir_all` for the output tree. The tree lives under the platform
/// cache directory, which no cloud provider manages, so a directory there is
/// never dataless.
pub fn create_output_dir_all(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

/// Read a transform record's text. The one read step of a record, so a test can
/// make it fail the way a provider or a file system does ([`fault::fail_reads`]).
pub(crate) fn read_record_file(path: &Path) -> io::Result<String> {
    #[cfg(test)]
    if let Some(e) = fault::read_failure(path) {
        return Err(e);
    }
    fs::read_to_string(path)
}

/// The outputs that went through a temporary name, whichever thread wrote them.
#[cfg(test)]
pub(crate) mod pending_names {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static NAMED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub(super) fn note(path: &Path) {
        NAMED.lock().unwrap().push(path.to_path_buf());
    }

    pub(crate) fn under(dir: &Path) -> Vec<PathBuf> {
        NAMED.lock().unwrap().iter().filter(|path| path.starts_with(dir)).cloned().collect()
    }
}

#[cfg(test)]
pub(crate) mod fault {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static FAILING_READS: RefCell<Option<(PathBuf, i32, u32)>> = const { RefCell::new(None) };
    }

    /// On this thread, make the next `times` record reads of `path` fail with the
    /// operating-system error `errno`.
    pub(crate) fn fail_reads(path: &Path, errno: i32, times: u32) {
        FAILING_READS.with(|f| *f.borrow_mut() = Some((path.to_path_buf(), errno, times)));
    }

    pub(super) fn read_failure(path: &Path) -> Option<std::io::Error> {
        FAILING_READS.with(|f| {
            let mut f = f.borrow_mut();
            let (target, errno, left) = f.as_mut()?;
            (path == target && *left > 0).then(|| {
                *left -= 1;
                std::io::Error::from_raw_os_error(*errno)
            })
        })
    }
}

/// Finish an output write: `rename` the already-populated `tmp` over `path`,
/// removing `tmp` if that fails so a failed build leaves no `.pending.*` litter
/// behind.
fn commit(tmp: &Path, path: &Path) -> io::Result<()> {
    match fs::rename(tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(tmp);
            Err(e)
        }
    }
}

/// Write `bytes` to `path` in the output tree, atomically and without ever
/// materializing the destination.
///
/// Creates parent directories as needed. Replaces whatever is at `path` —
/// including a cloud-evicted placeholder, a hardlink into the CAS, or a
/// symlink — with a fresh independent inode.
pub fn write_output(path: &Path, bytes: &[u8]) -> io::Result<()> {
    ensure_parent(path)?;
    let tmp = pending_sibling(path);
    match fs::write(&tmp, bytes) {  // allow:raw_write the temp is freshly minted by this call — never dataless
        Ok(()) => commit(&tmp, path),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Append telemetry without truncating a destination; evicted output starts fresh.
pub(crate) fn append_output(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    ensure_parent(path)?;
    if crate::build::icloud::is_evicted(path) {
        return write_output(path, bytes);
    }
    fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(bytes)
}

/// Copy `src` onto `dst` in the output tree, atomically and without ever
/// materializing `dst`.
///
/// The copy lands in a temp sibling first, so `fs::copy`'s `O_TRUNC` open never
/// sees the real destination. On APFS `fs::copy` still becomes a COW reflink
/// (`fclonefileat(2)`) into the temp, so this keeps the near-zero disk cost the
/// iCloud hardlink rule depends on — and, because the
/// result is a fresh inode, it subsumes `ship::unlink_if_hardlinked_to` on the
/// paths that use it.
///
/// Note `src` is still *read*: this defends against an evicted **destination**,
/// not an evicted source.
pub fn copy_output(src: &Path, dst: &Path) -> io::Result<()> {
    commit(&copy_to_temp(src, dst)?, dst)
}

/// [`copy_output`] for a `dst` that must not be replaced: `AlreadyExists`,
/// decided by the rename itself, when a file is there by then.
pub fn copy_output_new(src: &Path, dst: &Path) -> io::Result<()> {
    let tmp = copy_to_temp(src, dst)?;
    crate::platform::rename_exclusive(&tmp, dst).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn copy_to_temp(src: &Path, dst: &Path) -> io::Result<PathBuf> {
    ensure_parent(dst)?;
    let tmp = pending_sibling(dst);
    match fs::copy(src, &tmp) {  // allow:raw_write the temp is freshly minted by this call — never dataless
        Ok(_) => Ok(tmp),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// How an output file gets its name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Through a temporary sibling and a rename, over whatever is there.
    Replace,
    /// Straight under its final name, for about two thirds of the time. Only
    /// where nothing reads the folder until every file is whole and a write
    /// that is cut off is known afterwards: it leaves a short file. A name
    /// already taken lands as [`Self::Replace`].
    New,
}

impl Landing {
    /// [`write_output`], landed this way.
    pub(crate) fn write(self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        self.land(|| create_new_output(path)?.write_all(bytes), || write_output(path, bytes))
    }

    /// [`copy_output`], landed this way.
    pub(crate) fn copy(self, src: &Path, dst: &Path) -> io::Result<()> {
        self.land(|| copy_to_new(src, dst), || copy_output(src, dst))
    }

    /// [`replace_with_symlink`], landed this way.
    #[cfg(unix)]
    pub(crate) fn symlink(self, target: &Path, dest: &Path) -> io::Result<()> {
        self.land(|| std::os::unix::fs::symlink(target, dest), || replace_with_symlink(target, dest))
    }

    fn land(self, new: impl FnOnce() -> io::Result<()>, replace: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if self == Self::New {
            match new() {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                landed => return landed,
            }
        }
        replace()
    }
}

fn create_new_output(path: &Path) -> io::Result<fs::File> {
    ensure_parent(path)?;
    // allow:raw_write a new file: create_new refuses to touch one that is there
    fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// `fs::copy` to a `dst` that must not exist. `fs::copy` itself would truncate
/// a file that is there.
fn copy_to_new(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        ensure_parent(dst)?;
        match clone_path(src, dst, 0) {
            // Off APFS, or across volumes: copied below.
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {}
            cloned => return cloned,
        }
    }
    let mut from = fs::File::open(src)?;
    let mut to = create_new_output(dst)?;
    io::copy(&mut from, &mut to)?;
    to.set_permissions(from.metadata()?.permissions())
}

/// The pool for writing many small files. File creates and renames are
/// serialised by the kernel: on a 10k-page site a full pool finished no sooner
/// than two workers and spent twice their CPU contending for those locks. One
/// pool for every such pass, so that two at once stay at two writers.
pub(crate) static SMALL_FILES_POOL: std::sync::LazyLock<rayon::ThreadPool> = std::sync::LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .thread_name(|i| format!("moss-small-files-{i}"))
        .num_threads(rayon::current_num_threads().min(2))
        .build()
        .expect("moss-small-files pool")
});

/// [`clone_output_dir`] for a `dst` whose parent may be missing too.
pub(crate) fn clone_output_dir_new(src: &Path, dst: &Path) -> io::Result<()> {
    ensure_parent(dst)?;
    clone_output_dir(src, dst)
}

/// Whether [`clone_output_dir`] can ever succeed on this platform.
pub const CLONES_DIRS: bool = cfg!(target_os = "macos");

/// Clone the whole tree at `src` to `dst`, which must not exist, in one
/// copy-on-write `clonefile(2)`: every file in `dst` is an independent inode
/// sharing `src`'s extents, the same thing [`copy_output`] makes one file at a
/// time. `ENOTSUP` off APFS, and `Unsupported` off macOS, where no single call
/// clones a directory. Symlinks inside the tree are cloned as links.
#[cfg(target_os = "macos")]
pub fn clone_output_dir(src: &Path, dst: &Path) -> io::Result<()> {
    // `CLONE_NOFOLLOW` from <sys/clonefile.h>, which `libc` does not export.
    clone_path(src, dst, 0x0001)
}

/// One `clonefile(2)` of a file or a tree to a `dst` that must not exist.
#[cfg(target_os = "macos")]
fn clone_path(src: &Path, dst: &Path, flags: u32) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let src = std::ffi::CString::new(src.as_os_str().as_bytes())?;
    let dst = std::ffi::CString::new(dst.as_os_str().as_bytes())?;
    match unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), flags) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn clone_output_dir(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Writes `bytes` to `path` only if the current file content differs.
///
/// Returns `Ok(true)` if the file was written, `Ok(false)` if it was already
/// identical. The comparison read is best-effort by design: an unreadable
/// destination (missing, or dataless under the fail-fast policy) simply means
/// "different", and the write proceeds. There is nothing there to
/// preserve, so there is nothing to wait for.
pub fn write_output_if_changed(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    if let Ok(existing) = fs::read(path) {
        if existing == bytes {
            return Ok(false);
        }
    }
    write_output(path, bytes)?;
    Ok(true)
}

/// `remove_dir_all` for the output tree, with an absent directory as success.
///
/// The one door for removing a directory under `.moss/build.nosync/`, beside
/// [`create_output_dir_all`] for making one. Unlinking does not touch data
/// extents, so it cannot materialize a dataless child.
pub fn remove_output_dir_all(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// A scratch directory under `cache/tmp` that one encode run or image batch
/// owns, removed when the owner drops it. Runs used to share `cache/tmp`, and
/// each new video run wiped it on entry — taking the temps of an image batch,
/// or of the run it had just joined, mid-write.
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    /// `<tmp_root>/<name>-<uuid>`. A directory that cannot be made is logged;
    /// the writes into it then fail on their own and are reported there.
    pub fn new(tmp_root: &Path, name: &str) -> Self {
        let dir = tmp_root.join(format!("{name}-{}", uuid::Uuid::new_v4()));
        if let Err(e) = create_output_dir_all(&dir) {
            log::info!("[scratch] could not create {}: {}", dir.display(), e);
        }
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = remove_output_dir_all(&self.0);
    }
}

/// Remove every scratch directory under `tmp_root`: what a dead process left.
/// Only safe before anything in this process can be writing there.
pub fn clear_scratch(tmp_root: &Path) {
    if let Err(e) = remove_output_dir_all(tmp_root) {
        log::debug!("[scratch] could not clear {}: {}", tmp_root.display(), e);
    }
}

/// Put a symlink to `target` at `dest`, replacing a file or link already there
/// without a moment where `dest` is absent: the link is made at a pending
/// sibling and renamed over `dest`. A directory standing at `dest` fails the
/// rename and is left alone for the staging sweep.
#[cfg(unix)]
pub fn replace_with_symlink(target: &Path, dest: &Path) -> io::Result<()> {
    let pending = pending_sibling(dest);
    std::os::unix::fs::symlink(target, &pending)?;
    fs::rename(&pending, dest).inspect_err(|_| {
        let _ = fs::remove_file(&pending);
    })
}

/// What a presence check on regenerable output could actually learn.
///
/// `Absent` and `Evicted` are answers; `Unverified` is the absence of one. The
/// distinction is the whole point: under `.moss/build.nosync/` a dataless or 0-byte
/// output is regenerable and counts as gone, but an I/O error other
/// than a positive `NotFound` says nothing about whether the bytes are there.
/// On a cloud-managed build tree `EDEADLK`, `EACCES` and a `NotFound` with a
/// `.name.icloud` stub beside it are ordinary inputs, and a caller that reads
/// any of them as absence drops, strips or deletes a healthy output — one
/// presence pass that could read none of 822 entries dropped all 822.
/// Destructive callers match on this; only non-destructive ones may collapse
/// it to [`output_present`].
#[derive(Debug)]
pub enum Presence {
    Present,
    /// Positively gone: `NotFound` with no cloud placeholder standing in, or a
    /// non-file where a file output belongs.
    Absent,
    /// Stat succeeded and the output is a 0-byte stub or dataless.
    Evicted,
    /// The check itself failed, so nothing is known.
    Unverified(io::Error),
}

impl Presence {
    pub fn is_present(&self) -> bool {
        matches!(self, Presence::Present)
    }
}

/// Classify a failed stat or resolve of `path`.
fn probe_error(path: &Path, err: io::Error) -> Presence {
    if crate::build::icloud::is_definitely_absent(path, &err) {
        Presence::Absent
    } else {
        Presence::Unverified(err)
    }
}

/// Probe `path` itself, never through a final symlink: a link is present when
/// the link is (`120000:` manifest entries ship with `read_link`). Both the
/// regular-file test and `is_evicted` are false for a link, so a probe that
/// forgot this arm would unlink every preserved symlink.
pub fn probe_path(path: &Path) -> Presence {
    match fs::symlink_metadata(path) {
        Ok(meta) => probe_stat(path, &meta),
        Err(e) => probe_error(path, e),
    }
}

/// [`probe_path`] given `meta`, `path`'s own `symlink_metadata`.
fn probe_stat(path: &Path, meta: &fs::Metadata) -> Presence {
    if meta.file_type().is_symlink() {
        Presence::Present
    } else if !meta.is_file() {
        Presence::Absent
    } else if meta.len() == 0 || crate::build::icloud::is_evicted_stat(path, meta) {
        Presence::Evicted
    } else {
        Presence::Present
    }
}

/// [`Presence`] of the output a manifest entry with octal `mode` names at `path`.
///
/// A `120000:` entry is asked by the link. Any other entry is asked of the
/// object ship will actually read, through the link: a dangling symlink
/// standing where a file entry expects bytes would otherwise be called present
/// and then fail the copy in `ship_phase`.
pub fn probe_output(path: &Path, mode: &str) -> Presence {
    probe_output_stat(path, mode, fs::symlink_metadata(path))
}

/// [`probe_output`] given `stat`, `path`'s own `symlink_metadata`, for a
/// caller that already took it. One `lstat` answers unless the leaf is a link
/// a file entry reads through; only then is the path resolved. The `lstat`
/// itself already follows every ancestor.
pub fn probe_output_stat(path: &Path, mode: &str, stat: io::Result<fs::Metadata>) -> Presence {
    match stat {
        Ok(meta) if meta.file_type().is_symlink() && mode != crate::types::content::MODE_SYMLINK => {
            match fs::canonicalize(path) {
                Ok(real) => probe_path(&real),
                Err(e) => probe_error(path, e),
            }
        }
        Ok(meta) => probe_stat(path, &meta),
        Err(e) => probe_error(path, e),
    }
}

/// Is there an output at `path` that moss can ship without reading it back?
///
/// The read half of the "dataless is absent" rule, for callers whose "not
/// present" arm only produces a replacement through temp-and-rename and
/// removes nothing. A caller that drops, strips, fails or deletes on the
/// answer must use [`probe_output`] instead, because this collapses
/// `Unverified` into "not present".
pub fn output_present(path: &Path) -> bool {
    probe_path(path).is_present()
}

/// [`output_present`] for a path a manifest entry names, where `mode` is that
/// entry's octal mode. Same non-destructive restriction.
pub fn entry_output_present(path: &Path, mode: &str) -> bool {
    probe_output(path, mode).is_present()
}

#[cfg(test)]
#[path = "io_utils_tests.rs"]
mod tests;
