//! Bookmark data for a site folder (macOS; objc2/Foundation).
//!
//! A bookmark finds a folder again after it is renamed or moved, which a path
//! cannot. moss is not sandboxed, so the bookmark carries no security scope.
//! Cross-platform callers reach this through `crate::platform::make_bookmark`
//! and `crate::platform::resolve_bookmark`.

use std::path::{Path, PathBuf};

use objc2::runtime::Bool;
use objc2_foundation::{
    NSData, NSString, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions, NSURL,
};

use crate::platform::ResolvedBookmark;

pub fn make_bookmark(path: &Path) -> Option<Vec<u8>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
        NSURLBookmarkCreationOptions::empty(),
        None,
        None,
    )
    .ok()
    .map(|data| data.to_vec())
}

/// Never shows UI and never mounts a volume: an unmounted drive resolves to
/// `None`, and the caller decides what that means.
pub fn resolve_bookmark(data: &[u8]) -> Option<ResolvedBookmark> {
    let data = NSData::with_bytes(data);
    let mut stale = Bool::NO;
    // SAFETY: `stale` is a valid pointer for the duration of the call.
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &data,
            NSURLBookmarkResolutionOptions::WithoutUI
                | NSURLBookmarkResolutionOptions::WithoutMounting,
            None,
            &mut stale,
        )
    }
    .ok()?;
    Some(ResolvedBookmark {
        path: PathBuf::from(url.path()?.to_string()),
        stale: stale.as_bool(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_follows_a_renamed_folder() {
        let base = std::env::current_dir()
            .expect("current_dir")
            .join("target/test-tmp/bookmark");
        std::fs::create_dir_all(&base).expect("base");
        let tmp = tempfile::TempDir::new_in(&base).expect("tempdir");
        let before = tmp.path().join("blog");
        std::fs::create_dir(&before).expect("site");

        let data = make_bookmark(&before).expect("bookmark");
        let after = tmp.path().join("blog-moved");
        std::fs::rename(&before, &after).expect("rename");

        let resolved = resolve_bookmark(&data).expect("resolves");
        assert_eq!(
            resolved.path.canonicalize().unwrap(),
            after.canonicalize().unwrap()
        );
    }

    #[test]
    fn a_deleted_folder_does_not_resolve() {
        let base = std::env::current_dir()
            .expect("current_dir")
            .join("target/test-tmp/bookmark");
        std::fs::create_dir_all(&base).expect("base");
        let tmp = tempfile::TempDir::new_in(&base).expect("tempdir");
        let site = tmp.path().join("gone");
        std::fs::create_dir(&site).expect("site");
        let data = make_bookmark(&site).expect("bookmark");
        std::fs::remove_dir(&site).expect("remove");
        assert!(resolve_bookmark(&data).is_none());
    }
}
