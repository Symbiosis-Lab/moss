//! Whether the updater can replace this moss where it runs.
//!
//! On macOS it renames the running bundle into the temporary folder and the new
//! one into its place. A rename never leaves its volume, so a moss opened from
//! a disk image or an external disk cannot be replaced; nor can one macOS runs
//! from a translocated copy, which refuses every rename.

use std::path::Path;

/// Why the moss at `exe` can never be replaced where it is, for the log.
/// `None` for a place the updater can write, one it asks an administrator's
/// password for, and a build that is not a bundle.
#[cfg(unix)]
pub(super) fn cannot_update(exe: &Path) -> Option<&'static str> {
    use crate::platform::services_cache::{bundle_root_of, is_translocated};
    use std::os::unix::fs::MetadataExt;

    if is_translocated(exe) {
        return Some("macOS runs moss from a translocated copy");
    }
    let volume = |path: &Path| path.metadata().ok().map(|meta| meta.dev());
    let (bundle, temp) = (volume(&bundle_root_of(exe)?)?, volume(&std::env::temp_dir())?);
    (bundle != temp).then_some("moss runs from a disk image or another disk")
}

#[cfg(not(unix))]
pub(super) fn cannot_update(_exe: &Path) -> Option<&'static str> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_translocated_moss_cannot_update() {
        let exe = "/private/var/folders/ab/cd/T/AppTranslocation/6D1A0E5C-0000-0000-0000-000000000000/d/moss.app/Contents/MacOS/moss";
        assert_eq!(cannot_update(Path::new(exe)), Some("macOS runs moss from a translocated copy"));
    }

    /// Safari is on a system volume apart from the one apps and temporary files
    /// share, as an app on a disk image is.
    #[test]
    fn a_moss_on_another_volume_cannot_update() {
        let exe = Path::new("/System/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari");
        assert_eq!(cannot_update(exe), Some("moss runs from a disk image or another disk"));
    }

    /// The rename is the updater's own first step.
    #[test]
    fn a_moss_in_an_ordinary_folder_updates() {
        let (dir, aside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let bundle = dir.path().join("moss.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        assert_eq!(cannot_update(&bundle.join("Contents/MacOS/moss")), None);
        assert!(std::fs::rename(&bundle, aside.path().join("current_app")).is_ok());
    }
}
