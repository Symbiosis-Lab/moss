//! Parking the pending update's installer on disk between the background
//! pre-download and the user's click.
//!
//! The installer is ~38 MB and moss runs all day in the tray, so it
//! lives in the OS cache directory rather than on the heap: a user who never
//! presses the button pays a file, not a session-long allocation. What stays in
//! memory is the note saying where it is — and, crucially, what it must contain.
//!
//! **The note is what makes the file trustworthy.** `Update::install` hands
//! bytes straight to the platform installer: it compares no version and
//! re-verifies no signature (tauri-plugin-updater 2.10.1 `src/updater.rs:718`;
//! `verify_signature` runs only inside `download`). The spool is a plain file in
//! a directory any process running as the user can write, so moss re-establishes
//! on read-back everything it knew when the bytes were verified.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Filename of the parked installer. Fixed, not version-derived: one pending
/// update at a time, and `rename` over a fixed name replaces the previous one
/// atomically instead of accumulating a file per release.
const SPOOL_FILE: &str = "installer";

/// Sibling written first, then renamed over [`SPOOL_FILE`]. Derived from it so
/// the two cannot drift apart.
fn partial_path(dir: &Path) -> PathBuf {
    dir.join(format!("{SPOOL_FILE}.partial"))
}

/// A downloaded, signature-verified installer parked in the cache directory.
///
/// Three fields, each closing a different way the file could stop being the one
/// moss verified:
///
/// - `version` — the only thing standing between a stale cache and installing
///   the wrong app. A later check can replace the update handle while an earlier
///   release's installer is still parked; an unkeyed cache would then install
///   the OLD version while the UI reported the new one, leaving the user
///   re-offered the same update forever.
/// - `sha256` — the only thing standing between a parked file and an ATTACKER's
///   installer. The signature was checked over bytes moss held in memory, where
///   a same-user process cannot reach them; a file in `~/.cache` is writable by
///   any process running as the user. Without a content check, malware that
///   watches this directory could overwrite the file and moss would install it
///   and relaunch into it — on macOS with the user primed to grant the auth
///   prompt, because they just asked for an update. Re-hashing on read-back
///   makes the spool exactly as trustworthy as the in-memory `Vec` was, for the
///   ~50–100 ms it costs.
/// - `len` — a cheap pre-check for the download path, so a swept or truncated
///   file re-downloads without reading 38 MB to find out.
pub struct SpooledInstaller {
    version: String,
    path: PathBuf,
    len: u64,
    sha256: [u8; 32],
}

impl SpooledInstaller {
    /// The version this installer will actually install.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The installer's bytes, or `None` if what is on disk is not byte-for-byte
    /// the file moss verified. `None` means re-download — never install
    /// something else, and never install nothing while reporting success.
    pub fn read(&self) -> Option<Vec<u8>> {
        let bytes = std::fs::read(&self.path).ok()?;
        if bytes.len() as u64 != self.len {
            return None;
        }
        // Not a formality: this is the check that makes an attacker's file —
        // padded to the same length, sitting at a path they can write — fail
        // closed instead of reaching the platform installer.
        if Sha256::digest(&bytes).as_slice() != self.sha256 {
            log::warn!(
                "[Update] The parked installer does not match the bytes moss verified — refusing it"
            );
            return None;
        }
        Some(bytes)
    }

    /// Cheap pre-check for the download path: is a file of the right size still
    /// there? A miss re-downloads rather than failing the click. Content is
    /// checked in [`read`], at the point the bytes are actually used.
    fn is_intact(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|m| m.len() == self.len)
    }

    /// Remove the file this note points at. Used when the note is dropped, so a
    /// spool nobody can read does not sit in the cache until the next session.
    fn remove_file(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Write verified installer bytes into `dir` and return the note that points at
/// them.
///
/// Writes a sibling and renames, so a crash mid-write leaves a `.partial` that
/// the next startup sweeps — never a truncated `installer` that a later read
/// would take for the verified file.
///
/// Rejects empty input rather than parking a zero-length file: `len` and
/// `sha256` are both trivially satisfiable at length 0, so an empty spool would
/// pass every guard in [`SpooledInstaller::read`] and hand `install()` nothing.
/// Unreachable today (verification runs inside `download` before the bytes
/// return), which is exactly why it is worth making unreachable by construction.
pub fn spool_installer(
    dir: &Path,
    version: &str,
    bytes: &[u8],
) -> std::io::Result<SpooledInstaller> {
    if bytes.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "refusing to park an empty installer",
        ));
    }
    std::fs::create_dir_all(dir)?;
    let partial = partial_path(dir);
    std::fs::write(&partial, bytes)?;
    let path = dir.join(SPOOL_FILE);
    std::fs::rename(&partial, &path)?;
    Ok(SpooledInstaller {
        version: version.to_string(),
        path,
        len: bytes.len() as u64,
        sha256: Sha256::digest(bytes).into(),
    })
}

/// Discard a parked installer that cannot be used for `version` — wrong release,
/// or no longer on disk at the size we wrote — and report whether one remains.
///
/// Invalidation lives here, on the read path, rather than in `remember()`:
/// `remember` is a synchronous fn called from the check paths, and clearing the
/// slot there would mean awaiting (or blocking on) the async `installer` mutex
/// while a pre-download may be holding it for the whole 38 MB transfer.
///
/// Both discard paths delete the file, not just the note. Nothing else removes
/// one within a session, and `spool_installer` renames over it only if a
/// download actually happens — so a note dropped without a delete leaves bytes
/// in the cache that nobody owns and nothing will read.
pub fn invalidate_stale_installer(slot: &mut Option<SpooledInstaller>, version: &str) -> bool {
    let Some(spooled) = slot.as_ref() else {
        return false;
    };

    if spooled.version != version {
        log::info!("[Update] Discarding the parked installer for a superseded version");
        spooled.remove_file();
        *slot = None;
        return false;
    }

    if !spooled.is_intact() {
        log::info!("[Update] The parked installer is gone or altered — downloading it again");
        spooled.remove_file();
        *slot = None;
        return false;
    }

    true
}

/// The directory pre-downloaded installers are parked in: a moss-owned
/// subdirectory of the OS cache directory, which is the right home for bytes
/// moss can always re-fetch.
pub fn spool_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    app.path()
        .app_cache_dir()
        .map(|dir| dir.join("pending-update"))
        .map_err(|e| format!("no cache directory to hold the installer: {}", e))
}

/// Delete any installer left by an earlier session.
///
/// Runs at startup rather than after installing, because a successful install
/// ends with moss relaunching: there is no "after" in this process to clean up
/// from. Whatever the last session left — installed, failed, or never clicked —
/// is gone before this session parks anything.
///
/// **Called from `setup()`, before the auto-update preference is read.** It used
/// to sit inside the background check, which is skipped entirely when the
/// preference is `Never` — and a manual "Check now" parks an installer
/// regardless of that preference. So the configuration most likely to orphan a
/// file would be the one that never swept it. It must not run so soon after
/// launch that it races a manual check and the bytes it parks.
pub fn purge_spooled_installers(app: &tauri::AppHandle) {
    let Ok(dir) = spool_dir(app) else { return };
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => log::info!("[Update] Cleared an installer left by a previous session"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("[Update] Could not clear {}: {}", dir.display(), e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The attack the content hash exists for: the spool is a plain file any
    /// process running as the user can write, and `Update::install` re-verifies
    /// no signature. An attacker who pads their payload to the same length
    /// defeats every cheap check — so moss re-establishes on read-back what it
    /// knew when the signature was verified.
    #[test]
    fn an_installer_swapped_for_same_length_bytes_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let spooled = spool_installer(dir.path(), "1.0.0", &[0xAA; 64]).unwrap();

        // Same length, different content — `len` and `is_intact` both still pass.
        std::fs::write(dir.path().join(SPOOL_FILE), [0xBB; 64]).unwrap();
        assert!(spooled.is_intact(), "the cheap check cannot see this");

        assert_eq!(
            spooled.read(),
            None,
            "bytes that are not the ones moss verified must never reach install()"
        );
    }

    /// The complement: untouched bytes read back intact, so the click installs
    /// without re-downloading.
    #[test]
    fn an_untouched_installer_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let spooled = spool_installer(dir.path(), "1.0.0", &[0xAA; 64]).unwrap();
        assert_eq!(spooled.read(), Some(vec![0xAA; 64]));
    }

    /// A file that disappeared between the pre-download and the click — an OS
    /// cache sweep, or the user emptying caches — is a miss, so the click
    /// downloads it again rather than failing.
    #[test]
    fn an_installer_that_vanished_from_disk_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let mut slot = Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());
        std::fs::remove_file(dir.path().join(SPOOL_FILE)).unwrap();

        assert!(!invalidate_stale_installer(&mut slot, "1.0.0"));
        assert!(slot.is_none());
    }

    /// A truncated or grown file is a miss at the cheap check, before 38 MB is
    /// read to discover it.
    #[test]
    fn an_installer_that_changed_size_on_disk_is_a_miss() {
        let dir = tempfile::tempdir().unwrap();
        let mut slot = Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());
        std::fs::write(dir.path().join(SPOOL_FILE), [0xAA; 4]).unwrap();

        assert_eq!(slot.as_ref().and_then(|s| s.read()), None);
        assert!(!invalidate_stale_installer(&mut slot, "1.0.0"));
    }

    /// The regression version keying exists for: a second check finds a NEWER
    /// version while the first's installer is still parked. It must not survive
    /// as a cache hit — `Update::install` compares no version, so installing it
    /// would report the new version and run the old one. The file goes too.
    #[test]
    fn a_superseded_installer_is_a_miss_and_its_file_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let mut slot = Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());

        assert!(
            !invalidate_stale_installer(&mut slot, "1.1.0"),
            "1.0.0's installer must be a cache MISS for 1.1.0"
        );
        assert!(slot.is_none());
        assert!(
            !dir.path().join(SPOOL_FILE).exists(),
            "and its file must not be left behind for the rest of the session"
        );
    }

    /// Dropping the note for ANY reason deletes the file. Merely forgetting
    /// it on a size mismatch would leave bytes nobody owns in the cache until
    /// the next session.
    #[test]
    fn a_dropped_note_never_leaves_its_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let mut slot = Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());
        std::fs::write(dir.path().join(SPOOL_FILE), [0xAA; 4]).unwrap();

        assert!(!invalidate_stale_installer(&mut slot, "1.0.0"));
        assert!(
            !dir.path().join(SPOOL_FILE).exists(),
            "an unreadable spool must not outlive the note that pointed at it"
        );
    }

    /// The version still pending is a hit, so the click does not re-download
    /// 38 MB that is already on disk.
    #[test]
    fn a_matching_intact_installer_is_a_cache_hit() {
        let dir = tempfile::tempdir().unwrap();
        let mut slot = Some(spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap());
        assert!(invalidate_stale_installer(&mut slot, "1.0.0"));
        assert_eq!(slot.as_ref().and_then(|s| s.read()), Some(vec![0xAA; 8]));
    }

    /// Parking a second installer replaces the first rather than accumulating
    /// one file per release checked during the session — and leaves no
    /// `.partial` behind.
    #[test]
    fn parking_an_installer_replaces_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        spool_installer(dir.path(), "1.0.0", &[0xAA; 8]).unwrap();
        let second = spool_installer(dir.path(), "1.1.0", &[0xBB; 4]).unwrap();

        assert_eq!(second.read(), Some(vec![0xBB; 4]));
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "exactly one installer, and no leftover .partial"
        );
    }

    /// An empty installer would satisfy both the length and the hash check, so
    /// it is refused at the point it would be parked instead.
    #[test]
    fn an_empty_installer_is_never_parked() {
        let dir = tempfile::tempdir().unwrap();
        assert!(spool_installer(dir.path(), "1.0.0", &[]).is_err());
        assert!(!dir.path().join(SPOOL_FILE).exists());
    }

    #[test]
    fn invalidate_stale_installer_reports_empty_slot_as_a_miss() {
        let mut slot: Option<SpooledInstaller> = None;
        assert!(!invalidate_stale_installer(&mut slot, "1.0.0"));
    }
}
