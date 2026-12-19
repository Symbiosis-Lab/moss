    use super::*;

    /// `moss://deploy?path=<relative>` fed a relative path straight into the build: only
    /// `%20` was decoded, `validate_folder_path` checks only `exists()`/`is_dir()` (both true
    /// for `.` against the process CWD), and every folder-name site then saw `None`.
    #[test]
    fn deep_link_path_is_resolved_not_just_percent_decoded() {
        let cwd = std::env::temp_dir().join(format!("moss_dl_{}", uuid::Uuid::new_v4()));
        let site = cwd.join("My Site");
        std::fs::create_dir_all(&site).unwrap();
        let root = extract_root_from_deep_link_in("moss://deploy?path=My%20Site", &cwd).unwrap();
        assert_eq!(root.name(), "My Site");
        assert!(root.path().is_absolute());
        let _ = std::fs::remove_dir_all(&cwd);
    }

    /// A percent-encoded CJK path (`潮汐` → `%E6%BD%AE%E6%B1%90`) decodes to the
    /// real folder name, not a literal `%E6…`. The old `%20`-only replace left
    /// every non-space escape untouched; this is why the decoder now matches the
    /// pasteboard `file://` path (`system::path_extractor`, `urlencoding::decode`).
    #[test]
    fn deep_link_percent_decodes_cjk_path() {
        let cwd = std::env::temp_dir().join(format!("moss_dl_cjk_{}", uuid::Uuid::new_v4()));
        let site = cwd.join("\u{6f6e}\u{6c50}");
        std::fs::create_dir_all(&site).unwrap();
        let root =
            extract_root_from_deep_link_in("moss://deploy?path=%E6%BD%AE%E6%B1%90", &cwd).unwrap();
        assert_eq!(root.name(), "\u{6f6e}\u{6c50}");
        assert!(root.path().is_absolute());
        let _ = std::fs::remove_dir_all(&cwd);
    }

    /// Absolute paths keep their spelling and non-deploy URLs are still rejected.
    #[test]
    fn deep_link_rejects_unrecognised_urls_and_keeps_absolute_paths() {
        let cwd = std::env::temp_dir();
        let simple = cwd.join("simple").join("path");
        assert_eq!(
            extract_root_from_deep_link_in(
                &format!("moss://deploy?path={}", simple.display()),
                &cwd
            )
            .unwrap()
            .as_str(),
            simple.to_str().unwrap()
        );
        let spaced = cwd.join("My Documents");
        assert_eq!(
            extract_root_from_deep_link_in(
                &format!(
                    "moss://deploy?path={}",
                    spaced.display().to_string().replace(' ', "%20")
                ),
                &cwd
            )
            .unwrap()
            .as_str(),
            spaced.to_str().unwrap()
        );
        assert!(extract_root_from_deep_link_in("https://example.com", &cwd).is_none());
        assert!(extract_root_from_deep_link_in("moss://invalid", &cwd).is_none());
        assert!(extract_root_from_deep_link_in("moss://deploy", &cwd).is_none());
    }

    /// A forwarded `moss edit <folder>` reaches `RunMode::Edit` for that
    /// folder — before this verb was handled it fell through to the bare-path scan
    /// below, which treats an unrecognized first argument as a candidate
    /// `moss://` URL or a path relative to THIS process's cwd, never as the
    /// `edit` verb itself. `preview` resolves the same argv to `RunMode::Preview`,
    /// and a missing path is `None` rather than a resolved mode.
    #[test]
    fn a_forwarded_edit_reaches_edit_mode() {
        use crate::startup::run_mode::RunMode;

        let cwd = std::env::temp_dir().join(format!("moss_dl_edit_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(cwd.join(".moss")).unwrap();
        let cwd_str = cwd.to_str().unwrap();

        let edit_args = vec!["moss".to_string(), "edit".to_string(), cwd_str.to_string()];
        match forwarded_mode(&edit_args, cwd_str) {
            Some(Ok(RunMode::Edit { folder_path, .. })) => {
                assert_eq!(folder_path, cwd_str);
            }
            other => panic!("expected Some(Ok(RunMode::Edit {{ .. }})), got {other:?}"),
        }

        let preview_args = vec!["moss".to_string(), "preview".to_string(), cwd_str.to_string()];
        assert!(matches!(forwarded_mode(&preview_args, cwd_str), Some(Ok(RunMode::Preview { .. }))));

        let no_path_args = vec!["moss".to_string(), "edit".to_string()];
        assert!(forwarded_mode(&no_path_args, cwd_str).is_none());

        let _ = std::fs::remove_dir_all(&cwd);
    }

#[test]
fn import_link_decodes_an_address_without_recognising_or_fetching_it() {
    assert_eq!(import_source_from_deep_link("moss://import?from=https%3A%2F%2Fwriter.example%2F%3Fpost%3D1"),
        Some("https://writer.example/?post=1".into()));
    for link in [
        "moss://import?from=file%3A%2F%2F%2Ftmp%2Fsecret",
        "moss://import?from=https%3A%2F%2Fperson%3Asecret%40writer.example",
        "moss://import?from=javascript%3Aalert(1)",
        "moss://import?from=https://writer.example&from=https://other.example",
        "moss://import/other?from=https://writer.example",
        "moss://person@import?from=https://writer.example",
        "moss://import?from=https://writer.example#ignored",
    ] { assert!(import_source_from_deep_link(link).is_none(), "{link}"); }
}

#[test]
fn a_dragged_link_is_admitted_by_the_same_rule_as_the_import_link() {
    assert_eq!(web_address(" https://writer.example/post\n"), Some("https://writer.example/post".into()));
    for text in ["writer.example", "file:///tmp/export.zip", "https://person:secret@writer.example", "mailto:a@b.example"] {
        assert!(web_address(text).is_none(), "{text}");
    }
}
