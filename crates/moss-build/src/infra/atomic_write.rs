//! The one way moss replaces a file, in app data or a person's page, without
//! ever leaving a half-written one behind.
//!
//! Write to a temp file in the destination's own directory, then rename. The
//! rename is atomic on every filesystem moss runs on, so a reader either sees
//! the whole old file or the whole new one — never a truncated middle. That
//! matters most for files whose partial read is a security answer rather than
//! a nuisance, such as the registry kill list.
//!
//! **The temp name is unique per write, and that is the part worth stating.**
//! A fixed `<name>.tmp` lets two concurrent writers rename each other's
//! half-written bytes into place. For the registry that overlap is routine
//! rather than exotic — refresh fires on app launch and again on catalog open.
//!
//! The temp file is flushed with `sync_all` before the rename, so a crash
//! cannot commit the rename ahead of the bytes it names. The parent directory
//! is not flushed, so a crash can still lose the rename entirely — the
//! previous file survives intact, which is why that is acceptable and a torn
//! one would not be.
//!
//! Temp-then-rename rather than a plain `fs::write` for a second reason: a
//! write opens the destination `O_TRUNC`, which fails `EDEADLK` against a file
//! the sync client has evicted, while a rename **over** an evicted file
//! succeeds. So "simplify this back to `fs::write`" is a change that
//! breaks on a cloud-synced folder and nowhere else.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Replace `path` with `contents`, creating its parent directory if needed.
///
/// The temp file is a sibling of `path`, never in a system temp dir: a rename
/// is only atomic within one filesystem, and `/tmp` is routinely a different
/// one from app data.
pub fn write_atomic(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    write_with_permissions(path, contents, false)
}

/// Atomic replacement whose temporary and final file are owner-only on Unix.
pub fn write_private_atomic(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    write_with_permissions(path, contents, true)
}

fn write_with_permissions(path: &Path, contents: impl AsRef<[u8]>, private: bool) -> Result<(), String> {
    use std::io::Write;
    replace_with(path, private, |f, tmp| f.write_all(contents.as_ref()).map_err(|e| format!("failed to write {}: {e}", tmp.display())))
}

/// [`write_atomic`] with the bytes written by `fill`. When `fill` fails,
/// `path` keeps what it held.
pub fn write_atomic_with<T>(path: &Path, fill: impl FnOnce(&mut std::fs::File) -> Result<T, String>) -> Result<T, String> {
    replace_with(path, false, |f, _| fill(f))
}

fn replace_with<T>(path: &Path, private: bool, fill: impl FnOnce(&mut std::fs::File, &Path) -> Result<T, String>) -> Result<T, String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{} has no usable file name", path.display()))?;
    // No `.tmp` suffix: a caller can live inside a synced vault folder now,
    // and iCloud Drive excludes `.tmp`-suffixed files from sync — fileproviderd
    // may remove or interfere with them before the rename lands (see
    // `build::cache::ObjectStore::store_file`, which hit this first).
    let tmp = parent.join(format!(
        ".{name}.pending.{}.{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));

    // The bytes are flushed to the device BEFORE the rename. Without that, a
    // crash between the two can commit the rename ahead of the data and leave
    // a zero-length or torn file where an intact old one used to be — which is
    // the failure the rename was chosen to prevent. `state.toml` is the case
    // that pays for it: it holds deploy state nothing regenerates.
    let filled = {
        // allow:raw_write writes a sibling temp file then renames, so a dataless destination is replaced, never truncated; callers are app-data and vault state, never .moss/build.nosync/
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = options.open(&tmp)
            .map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
        let filled = fill(&mut f, &tmp)
            .and_then(|filled| f.sync_all().map(|()| filled).map_err(|e| format!("failed to flush {}: {e}", tmp.display())));
        if filled.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        filled?
    };
    std::fs::rename(&tmp, path).map(|()| filled).map_err(|e| {
        // A failed rename leaves the temp file orphaned; nothing else will
        // ever look at it, so remove it rather than accumulating one per
        // failure.
        let _ = std::fs::remove_file(&tmp);
        format!("failed to replace {}: {e}", path.display())
    })
}

/// Whether this disk has no way to move a file into place without replacing
/// one. Disks also answer `EINVAL`, which has no `ErrorKind` of its own.
fn cannot_place_here(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    if matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL | libc::ENOSYS)) {
        return true;
    }
    matches!(e.kind(), std::io::ErrorKind::Unsupported | std::io::ErrorKind::PermissionDenied)
}

/// Make `path` with everything `fill` writes, or leave nothing there. Never
/// replaces a file: one already at `path` is an `AlreadyExists` error. On a disk
/// that cannot move a file into place, a crash can leave a partial one.
pub fn create_complete(path: &Path, fill: impl Fn(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    create_with(path, fill, |temp, path| temp.persist_noclobber(path).map(|_| ()).map_err(|e| e.error))
}

fn create_with(
    path: &Path,
    fill: impl Fn(&mut std::fs::File) -> std::io::Result<()>,
    place: impl FnOnce(tempfile::NamedTempFile, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    let mut temp = builder.tempfile_in(path.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?;
    fill(temp.as_file_mut())?;
    match place(temp, path) {
        Err(e) if cannot_place_here(&e) => {
            // allow:raw_write a new file: create_new refuses to touch one that is there
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            fill(&mut file).inspect_err(|_| { let _ = std::fs::remove_file(path); })
        }
        placed => placed,
    }
}

/// Replace a person's existing page with `bytes`, so a reader (a build, the
/// preview, a sync client) sees the whole old page or the whole new one.
///
/// The new file takes the page's mode and, on macOS, its ACL, extended
/// attributes (Finder tags, quarantine) and creation date; its modification
/// time is new, as an edit's should be. A symlink or a page with a second hard
/// link is rewritten in place instead, because a rename would cut the link, and
/// so is a page the rename cannot replace whole (its metadata will not carry,
/// its folder is read-only); that path can still be read half-written.
pub fn replace_page(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    // A rename needs only the folder's permission, so a page its owner made
    // read-only would be replaced; it refuses, as a write to it would.
    may_write(path, &meta).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    let renamed = !is_linked(&meta)
        && replace_with(path, false, |f, tmp| {
            use std::io::Write;
            f.write_all(bytes).map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
            carry_metadata(path, &meta, f).map_err(|e| e.to_string())
        })
        .is_ok();
    if renamed { Ok(()) } else { rewrite_in_place(path, bytes) }
}

/// Asked of the permissions alone, not by opening the page: an open can fail
/// against a page the sync client has evicted.
fn may_write(path: &Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let _ = meta;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
        match unsafe { libc::access(c_path.as_ptr(), libc::W_OK) } {
            0 => Ok(()),
            _ => Err(std::io::Error::last_os_error()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        match meta.permissions().readonly() {
            true => Err(std::io::ErrorKind::PermissionDenied.into()),
            false => Ok(()),
        }
    }
}

fn is_linked(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.file_type().is_symlink() || meta.nlink() > 1
    }
    #[cfg(not(unix))]
    meta.file_type().is_symlink()
}

/// Copies onto `to` what a person's page carries besides its bytes, except the
/// modification time.
fn carry_metadata(from: &Path, meta: &std::fs::Metadata, to: &std::fs::File) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        // ACL and xattrs only: COPYFILE_STAT would also copy the old mtime,
        // and an unchanged mtime hides the edit from every mtime-keyed cache.
        let source = std::fs::File::open(from)?;
        let flags = libc::COPYFILE_ACL | libc::COPYFILE_XATTR;
        if unsafe { libc::fcopyfile(source.as_raw_fd(), to.as_raw_fd(), std::ptr::null_mut(), flags) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let born = meta.created()?.duration_since(std::time::UNIX_EPOCH).map_err(std::io::Error::other)?;
        let mut crtime = libc::timespec { tv_sec: born.as_secs() as libc::time_t, tv_nsec: born.subsec_nanos() as libc::c_long };
        let mut attrs = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: libc::ATTR_CMN_CRTIME,
            volattr: 0,
            dirattr: 0,
            fileattr: 0,
            forkattr: 0,
        };
        let set = unsafe {
            libc::fsetattrlist(to.as_raw_fd(), (&raw mut attrs).cast(), (&raw mut crtime).cast(), std::mem::size_of::<libc::timespec>(), 0)
        };
        if set < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = from;
    to.set_permissions(meta.permissions())
}

/// The page rewritten through one handle, keeping its inode and links. A
/// failed write (a full disk after the truncate) puts the old bytes back, so
/// the next read is not a torn page taken for an outside edit.
fn rewrite_in_place(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::{Read, Seek, Write};
    fn rewrite(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
        file.set_len(0)?;
        file.rewind()?;
        file.write_all(bytes)
    }
    let fail = |e: std::io::Error| format!("failed to write {}: {e}", path.display());
    // allow:raw_write a person's linked page, rewritten in place so the link holds; never build output
    let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path).map_err(fail)?;
    let mut before = Vec::new();
    file.read_to_end(&mut before).map_err(fail)?;
    rewrite(&mut file, bytes).map_err(|e| {
        let _ = rewrite(&mut file, &before);
        fail(e)
    })
}

/// [`write_atomic`] for a value serialized as pretty JSON — what every current
/// caller actually wants.
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| format!("failed to serialize {}: {e}", path.display()))?;
    write_atomic(path, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_a_file_and_creates_its_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("thing.json");

        write_atomic(&path, "first").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");

        write_atomic(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    }

    #[test]
    fn a_disk_that_cannot_place_a_file_still_gets_one_and_keeps_what_is_there() {
        use std::io::{Error, ErrorKind, Write};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.md");
        let refuse = |_: tempfile::NamedTempFile, _: &Path| Err(if cfg!(unix) { Error::from_raw_os_error(libc::ENOTSUP) } else { ErrorKind::Unsupported.into() });
        create_with(&path, |f| f.write_all(b"first"), refuse).unwrap();
        assert_eq!(create_with(&path, |f| f.write_all(b"second"), refuse).unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(create_complete(&path, |f| f.write_all(b"second")).unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn leaves_no_temp_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        write_atomic(&dir.path().join("a.json"), "x").unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n != "a.json")
            .collect();
        assert!(leftovers.is_empty(), "temp files left behind: {leftovers:?}");
    }

    #[test]
    fn concurrent_writers_do_not_share_a_temp_name() {
        // The race the four hand-rolled copies had: with a fixed `<name>.tmp`,
        // two writers rename each other's half-written bytes into place. Each
        // write must land whole, whichever wins.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("contended.json");
        let long_a = "a".repeat(200_000);
        let long_b = "b".repeat(200_000);

        let path = &path;
        std::thread::scope(|s| {
            for contents in [&long_a, &long_b] {
                s.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(path, contents).unwrap();
                    }
                });
            }
        });

        let final_contents = std::fs::read_to_string(&path).unwrap();
        assert!(
            final_contents == long_a || final_contents == long_b,
            "a write was torn: {} bytes, starts with {:?}",
            final_contents.len(),
            &final_contents[..1]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_replaced_page_keeps_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("note.md");
        std::fs::write(&page, "old").unwrap();
        std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o640)).unwrap();
        let inode = inode(&page);
        replace_page(&page, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "new");
        assert_ne!(inode, self::inode(&page), "replaced by a rename, not rewritten in place");
        assert_eq!(std::fs::metadata(&page).unwrap().permissions().mode() & 0o7777, 0o640);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_replaced_page_keeps_its_extended_attributes_and_creation_date() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("note.md");
        std::fs::write(&page, "old").unwrap();
        let c_page = std::ffi::CString::new(page.to_str().unwrap()).unwrap();
        let (name, value) = (c"com.example.tag", b"Red");
        assert_eq!(unsafe { libc::setxattr(c_page.as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0, 0) }, 0);
        let born = std::fs::metadata(&page).unwrap().created().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        replace_page(&page, b"new").unwrap();

        assert_eq!(std::fs::read_to_string(&page).unwrap(), "new");
        let mut read = [0u8; 8];
        let len = unsafe { libc::getxattr(c_page.as_ptr(), name.as_ptr(), read.as_mut_ptr().cast(), read.len(), 0, 0) };
        assert_eq!(usize::try_from(len).ok().map(|n| &read[..n]), Some(&value[..]), "the xattr was dropped");
        assert_eq!(std::fs::metadata(&page).unwrap().created().unwrap(), born, "the creation date was not carried");
        assert!(std::fs::metadata(&page).unwrap().modified().unwrap() > born, "the modification time must be the edit's");
    }

    #[cfg(unix)]
    #[test]
    fn a_page_with_a_second_hard_link_is_rewritten_in_place_and_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("note.md");
        let twin = dir.path().join("twin.md");
        std::fs::write(&page, "old").unwrap();
        // allow:hard_link a page the user linked themselves is the case under test
        std::fs::hard_link(&page, &twin).unwrap();
        replace_page(&page, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&twin).unwrap(), "new", "the link was cut");
        assert_eq!(inode(&page), inode(&twin));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_page_stays_a_symlink_and_its_target_changes() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.md");
        let page = dir.path().join("note.md");
        std::fs::write(&target, "old").unwrap();
        std::os::unix::fs::symlink(&target, &page).unwrap();
        replace_page(&page, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&page).unwrap().file_type().is_symlink(), "the symlink was replaced by a file");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_page_refuses_the_replace_and_keeps_its_text() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("note.md");
        std::fs::write(&page, "old").unwrap();
        std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(replace_page(&page, b"new").is_err());
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "old");
    }

    #[cfg(unix)]
    fn inode(path: &Path) -> u64 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).unwrap().ino()
    }

    #[test]
    fn writes_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.json");
        write_json_atomic(&path, &serde_json::json!({"a": 1})).unwrap();
        let back: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back["a"], 1);
    }
}
