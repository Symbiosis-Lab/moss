//! NSPasteboard `file://` decoding.
//!
//! OS-input decoding only: percent-decode a pasteboard URL into a filesystem path and hand
//! it to `vault::paths`, which owns the root decision. It belongs in `platform/pasteboard.rs`
//! once native code leaves `system/`; the root walk deliberately did NOT come
//! with it — it is `.moss`-layout policy consumed by CLI, deep-link, rename and build paths
//! that never touch a pasteboard.

use crate::vault::paths::{VaultPathError, VaultTarget};

/// Convert a `file://` URL to a filesystem path, percent-decoding `%20` etc.
///
/// # Examples
/// ```ignore
/// let path = file_url_to_path("file:///Users/test/My%20Documents").unwrap();
/// assert_eq!(path, "/Users/test/My Documents");
/// ```
pub fn file_url_to_path(file_url: &str) -> Result<String, VaultPathError> {
    // Strip the file:// prefix; anything else is not a file URL.
    let Some(path) = file_url.strip_prefix("file://") else {
        return Err(VaultPathError::InvalidUrl(file_url.to_string()));
    };

    // Use urlencoding to decode percent-encoded characters like %20
    match urlencoding::decode(path) {
        Ok(decoded) => Ok(decoded.to_string()),
        Err(_) => Err(VaultPathError::InvalidUrl(file_url.to_string())),
    }
}

/// Decode an NSPasteboard `file://` URL array into a vault root + optional target.
///
/// The extension/existence checks live once in [`VaultTarget::resolve`].
pub fn target_from_urls(file_urls: Vec<String>) -> Result<VaultTarget, VaultPathError> {
    let file_url = file_urls.first().ok_or(VaultPathError::EmptyPathList)?;
    let path_str = file_url_to_path(file_url)?;
    VaultTarget::resolve(std::path::Path::new(&path_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_url_to_path_conversion() {
        assert_eq!(
            file_url_to_path("file:///Users/test/folder"),
            Ok("/Users/test/folder".to_string())
        );
    }

    #[test]
    fn test_file_url_to_path_with_spaces() {
        assert_eq!(
            file_url_to_path("file:///Users/test/My%20Documents"),
            Ok("/Users/test/My Documents".to_string())
        );
    }

    #[test]
    fn test_file_url_to_path_rejects_non_file_scheme() {
        assert!(matches!(
            file_url_to_path("https://example.com/x"),
            Err(VaultPathError::InvalidUrl(_))
        ));
    }

    #[test]
    fn test_target_from_urls_empty_list() {
        assert_eq!(target_from_urls(vec![]), Err(VaultPathError::EmptyPathList));
    }

    #[test]
    fn test_target_from_urls_folder_and_md_file() {
        let test_dir = std::env::temp_dir().join(format!(
            "moss_pasteboard_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(test_dir.join(".moss")).unwrap();
        std::fs::create_dir_all(test_dir.join("posts")).unwrap();
        std::fs::write(test_dir.join("posts/article.md"), "# Test").unwrap();

        let folder = target_from_urls(vec![format!("file://{}", test_dir.display())]).unwrap();
        assert_eq!(folder.root.path(), test_dir.as_path());
        assert_eq!(folder.target_file, None);

        let file = target_from_urls(vec![format!(
            "file://{}",
            test_dir.join("posts/article.md").display()
        )])
        .unwrap();
        assert_eq!(file.root.path(), test_dir.as_path());
        assert_eq!(file.target_file.as_deref(), Some("posts/article.md"));

        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn test_target_from_urls_rejects_unsupported_file_type() {
        let test_dir = std::env::temp_dir().join(format!(
            "moss_pasteboard_txt_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(test_dir.join(".moss")).unwrap();
        std::fs::write(test_dir.join("test.txt"), "text content").unwrap();

        let result = target_from_urls(vec![format!(
            "file://{}",
            test_dir.join("test.txt").display()
        )]);
        assert_eq!(
            result,
            Err(VaultPathError::UnsupportedFileType(".txt".to_string()))
        );

        let _ = std::fs::remove_dir_all(&test_dir);
    }
}
