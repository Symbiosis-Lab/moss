use crate::moss_paths::MossPaths;
use super::*;
use crate::build::scan::classify::the_build_reads;
use crate::build::load_previous_hashes;
use crate::build::stat::{RACY_WRITE_EPSILON_SECS, ZERO_NANOS_TRUST_AGE_SECS};

/// Feature 4: File Watching - File Filtering
/// Tests which files should trigger recompilation: every file the build reads
#[test]
fn test_file_watching_the_build_reads() {
    // Markdown files that should trigger recompilation
    assert!(
        the_build_reads("content/about.md"),
        "Should watch markdown files"
    );
    assert!(
        the_build_reads("posts/article.markdown"),
        "Should watch .markdown files"
    );

    // Documents the build converts or copies trigger recompilation too
    assert!(
        the_build_reads("posts/article.pages"),
        "Should watch Pages files"
    );
    assert!(
        the_build_reads("documents/report.docx"),
        "Should watch Word documents"
    );

    // Asset files ARE now watched (images, CSS, JS, fonts, etc.)
    assert!(
        the_build_reads("images/photo.jpg"),
        "Should watch image files"
    );
    assert!(
        the_build_reads("assets/logo.png"),
        "Should watch PNG images"
    );
    assert!(
        the_build_reads("styles/custom.svg"),
        "Should watch SVG files"
    );

    // Source HTML is build input and must trigger a rebuild. Generated HTML is
    // ignored at the .moss path boundary, not by pretending HTML is never input.
    assert!(
        the_build_reads("index.html"),
        "Should watch source-authored HTML files"
    );
    assert!(
        !path_is_watchable(
            std::path::Path::new("/vault"),
            std::path::Path::new("/vault/.moss/build/current/index.html")
        ),
        "Should ignore generated HTML at the .moss boundary"
    );
    assert!(
        !path_is_watchable(
            std::path::Path::new("/vault"),
            std::path::Path::new("/vault/.moss/build.nosync/current/index.html")
        ),
        "Should ignore generated HTML at the build.nosync boundary"
    );
    // Note: node_modules filtering happens at gitignore level, not in the_build_reads
    // The function only checks file extensions, not directory paths
    assert!(
        the_build_reads("node_modules/package/file.js"),
        "JS files are watched (gitignore handles node_modules filtering)"
    );
    // Dot-dir filtering lives in `path_is_watchable`, not here: judged by file
    // type alone, extension-less `config` reads as a directory name.
    assert!(
        !path_is_watchable(std::path::Path::new("/vault"), std::path::Path::new("/vault/.git/config")),
        "Should ignore git files"
    );
    assert!(
        !the_build_reads(".DS_Store"),
        "Should ignore system files"
    );
    assert!(
        !the_build_reads("thumbs.db"),
        "Should ignore Windows thumbnails"
    );

    // Files without recognized extensions
    // Note: Root-level paths without extensions are treated as directories (permissive for custom structures)
    assert!(
        the_build_reads("README"),
        "Root-level paths without extensions are treated as potential directories"
    );
    assert!(
        the_build_reads("config.txt"),
        "The asset copy publishes any other file"
    );
}

/// Feature 4b: Directory Watching - Directory Filtering
/// Tests which directories should trigger recompilation
#[test]
fn test_file_watching_should_watch_directory() {
    // Content directories that should trigger recompilation
    assert!(
        the_build_reads("content/"),
        "Should watch content directories"
    );
    assert!(the_build_reads("posts/"), "Should watch posts directory");
    assert!(
        the_build_reads("journal/"),
        "Should watch journal directory"
    );
    assert!(the_build_reads("blog/"), "Should watch blog directory");
    assert!(
        the_build_reads("articles/"),
        "Should watch articles directory"
    );
    assert!(the_build_reads("docs/"), "Should watch docs directory");
    assert!(the_build_reads("pages/"), "Should watch pages directory");
    assert!(
        the_build_reads("images/"),
        "Should watch images directory"
    );
    assert!(
        the_build_reads("assets/"),
        "Should watch assets directory"
    );
    assert!(the_build_reads("media/"), "Should watch media directory");

    // Root-level directories (permissive approach)
    assert!(
        the_build_reads("mycontent"),
        "Should watch root-level directories"
    );
    assert!(
        the_build_reads("writings"),
        "Should watch root-level directories"
    );

    // Nested content directories
    assert!(
        the_build_reads("/Users/user/site/posts/"),
        "Should watch nested posts directory"
    );
    assert!(
        the_build_reads("/Users/user/site/content/blog/"),
        "Should watch nested content directories"
    );

    // Other excluded folders are the gitignore matcher's question, not this one
    assert!(
        the_build_reads("node_modules/"),
        "the gitignore matcher filters it"
    );
    assert!(
        the_build_reads(".git/"),
        "the gitignore matcher filters it"
    );

    // moss's own namespace is not a build input; its inputs go through should_watch_moss_file
    assert!(!the_build_reads(".moss/"), ".moss/ is moss's namespace");
    assert!(
        !the_build_reads(".moss/build.nosync/current/"),
        "build output is never an input"
    );

    assert!(
        the_build_reads("deeply/nested/path/unknown/"),
        "Nested directories pass; depth filtering happens elsewhere"
    );
}

/// Feature 4d: Asset File Watching
/// Tests that asset files (images, CSS, JS, etc.) trigger recompilation
#[test]
fn test_should_watch_asset_files() {
    // Image files
    assert!(
        the_build_reads("images/photo.jpg"),
        "Should watch JPEG images"
    );
    assert!(
        the_build_reads("images/photo.jpeg"),
        "Should watch JPEG images"
    );
    assert!(
        the_build_reads("assets/logo.png"),
        "Should watch PNG images"
    );
    assert!(
        the_build_reads("images/icon.gif"),
        "Should watch GIF images"
    );
    assert!(
        the_build_reads("images/graphic.svg"),
        "Should watch SVG images"
    );
    assert!(
        the_build_reads("images/photo.webp"),
        "Should watch WebP images"
    );
    assert!(
        the_build_reads("images/icon.ico"),
        "Should watch ICO files"
    );

    // CSS files
    assert!(the_build_reads("css/style.css"), "Should watch CSS files");

    // JavaScript files
    assert!(
        the_build_reads("js/script.js"),
        "Should watch JavaScript files"
    );

    // Font files
    assert!(
        the_build_reads("fonts/roboto.woff"),
        "Should watch WOFF fonts"
    );
    assert!(
        the_build_reads("fonts/roboto.woff2"),
        "Should watch WOFF2 fonts"
    );
    assert!(
        the_build_reads("fonts/roboto.ttf"),
        "Should watch TTF fonts"
    );
    assert!(
        the_build_reads("fonts/roboto.otf"),
        "Should watch OTF fonts"
    );
    assert!(
        the_build_reads("fonts/roboto.eot"),
        "Should watch EOT fonts"
    );

    // Video and audio files
    assert!(
        the_build_reads("media/video.mp4"),
        "Should watch MP4 videos"
    );
    assert!(
        the_build_reads("media/video.webm"),
        "Should watch WebM videos"
    );
    assert!(
        the_build_reads("media/audio.mp3"),
        "Should watch MP3 audio"
    );
    assert!(
        the_build_reads("media/audio.ogg"),
        "Should watch OGG audio"
    );
    assert!(
        the_build_reads("media/audio.wav"),
        "Should watch WAV audio"
    );

    // PDF files
    assert!(
        the_build_reads("documents/paper.pdf"),
        "Should watch PDF files"
    );

    // Case insensitivity
    assert!(
        the_build_reads("images/PHOTO.JPG"),
        "Should watch files with uppercase extensions"
    );
    assert!(
        the_build_reads("images/Photo.PNG"),
        "Should watch files with mixed-case extensions"
    );
}

/// Feature 4c: Directory Rename Scenarios
/// Tests rename events with directories
#[test]
fn test_directory_rename_scenarios() {
    // Test that directory paths without extensions are detected as directories
    let test_cases = vec![
        ("journal", true, "Root directory without slash"),
        ("posts/", true, "Directory with trailing slash"),
        ("content/subfolder", true, "Nested directory path"),
        ("/Users/user/site/blog", true, "Absolute directory path"),
        ("file.md", false, "File with extension"),
        (
            "README",
            true,
            "File without extension - treated as directory",
        ),
    ];

    for (path, expected_is_dir, description) in test_cases {
        let is_directory = path.ends_with('/') || !path.contains('.');
        assert_eq!(
            is_directory, expected_is_dir,
            "Failed for case: {}",
            description
        );
    }
}

/// Feature 7: File Event Processing Logic
/// Tests that different event types are processed correctly
#[test]
fn test_file_event_classification() {
    use notify::event::{CreateKind, ModifyKind, RemoveKind};
    use notify::EventKind;

    // Test that Modify events are classified correctly
    let modify_event = EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Any));
    match modify_event {
        EventKind::Modify(ModifyKind::Name(_)) => panic!("Should not be a name modify"),
        EventKind::Modify(_) => {} // Expected path
        _ => panic!("Should be a modify event"),
    }

    // Test that Create events are classified correctly
    let create_event = EventKind::Create(CreateKind::File);
    match create_event {
        EventKind::Create(_) => {} // Expected
        _ => panic!("Should be a create event"),
    }

    // Test that Remove events are classified correctly
    let remove_event = EventKind::Remove(RemoveKind::File);
    match remove_event {
        EventKind::Remove(_) => {} // Expected
        _ => panic!("Should be a remove event"),
    }

    // Test that Rename events (ModifyKind::Name) are classified correctly
    let rename_event = EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Both));
    match rename_event {
        EventKind::Modify(ModifyKind::Name(_)) => {} // Expected path for renames
        _ => panic!("Should be a name modify event"),
    }
}

/// Helper: evaluate the production classifier with a single file path so
/// existing tests stay focused on event-kind filtering.
fn should_recompile(kind: notify::EventKind) -> bool {
    let paths = vec![PathBuf::from("/some/file.md")];
    // is_dir returns false → file path → exercises the file-side branches.
    super::should_recompile_for_event_with(kind, &paths, |_| false)
}

/// WriteTime and Any metadata events trigger rebuilds (atomic saves on iCloud).
/// Other metadata events (permissions, ownership, etc.) are still filtered.
#[test]
fn test_metadata_events_filtering() {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    // Metadata(Any) — may indicate content change via atomic save
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any))),
        "Modify(Metadata(Any)) should trigger a rebuild"
    );

    // Metadata(WriteTime) — common signal for atomic saves (write temp → rename)
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Metadata(
            MetadataKind::WriteTime
        ))),
        "Modify(Metadata(WriteTime)) should trigger a rebuild"
    );

    // Metadata(AccessTime) — noise, not a content change
    assert!(
        !should_recompile(EventKind::Modify(ModifyKind::Metadata(
            MetadataKind::AccessTime
        ))),
        "Modify(Metadata(AccessTime)) should not trigger a rebuild"
    );

    // Metadata(Permissions)
    assert!(
        !should_recompile(EventKind::Modify(ModifyKind::Metadata(
            MetadataKind::Permissions
        ))),
        "Modify(Metadata(Permissions)) should not trigger a rebuild"
    );

    // Metadata(Ownership)
    assert!(
        !should_recompile(EventKind::Modify(ModifyKind::Metadata(
            MetadataKind::Ownership
        ))),
        "Modify(Metadata(Ownership)) should not trigger a rebuild"
    );

    // Metadata(Extended) — iCloud xattr sync noise
    assert!(
        !should_recompile(EventKind::Modify(ModifyKind::Metadata(
            MetadataKind::Extended
        ))),
        "Modify(Metadata(Extended)) should not trigger a rebuild"
    );

    // Metadata(Other) — catch-all for platform-specific metadata
    assert!(
        !should_recompile(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Other))),
        "Modify(Metadata(Other)) should not trigger a rebuild"
    );
}

/// `Metadata(Any)` on a directory is the iCloud materialization signal.
/// Suppress it so the rebuild-loop doesn't self-sustain. Folder structural
/// changes arrive via `Create`/`Remove`/`Modify(Name)`, not Metadata.
#[test]
fn test_metadata_any_on_directory_is_suppressed() {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    let kind = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any));
    let dir_path = vec![PathBuf::from("/some/my-website")];

    assert!(
        !super::should_recompile_for_event_with(kind, &dir_path, |_| true),
        "Metadata(Any) on a directory should not trigger a rebuild (iCloud noise)"
    );
}

/// `Metadata(Any)` on a regular file still triggers a rebuild — that's the
/// Obsidian atomic-save case the catch-all branch was added to handle.
#[test]
fn test_metadata_any_on_file_still_triggers() {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    let kind = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any));
    let file_path = vec![PathBuf::from("/some/note.md")];

    assert!(
        super::should_recompile_for_event_with(kind, &file_path, |_| false),
        "Metadata(Any) on a file should trigger a rebuild (atomic-save signal)"
    );
}

/// Mixed batch (one directory, one file) keeps the file's signal — at
/// least one path is a real content change candidate.
#[test]
fn test_metadata_any_mixed_batch_triggers() {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    let kind = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any));
    let paths = vec![
        PathBuf::from("/some/my-website"),
        PathBuf::from("/some/note.md"),
    ];

    assert!(
        super::should_recompile_for_event_with(kind, &paths, |p| {
            p.to_string_lossy().ends_with("my-website")
        }),
        "Metadata(Any) on mixed dir+file batch should trigger (file is real signal)"
    );
}

/// Empty path lists fall through as accept — preserves the prior behavior
/// before the directory check was added.
#[test]
fn test_metadata_any_empty_paths_triggers() {
    use notify::event::{MetadataKind, ModifyKind};
    use notify::EventKind;

    let kind = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any));
    let paths: Vec<PathBuf> = vec![];

    assert!(
        super::should_recompile_for_event_with(kind, &paths, |_| true),
        "Metadata(Any) with no paths should trigger (no signal to suppress on)"
    );
}

/// Directory check should NOT bypass create/remove/rename — those go
/// through different match arms and must keep firing for folders.
#[test]
fn test_directory_create_remove_rename_still_trigger() {
    use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
    use notify::EventKind;

    let dir_path = vec![PathBuf::from("/some/new-folder")];

    assert!(
        super::should_recompile_for_event_with(
            EventKind::Create(CreateKind::Folder),
            &dir_path,
            |_| true
        ),
        "Folder Create must still trigger"
    );
    assert!(
        super::should_recompile_for_event_with(
            EventKind::Remove(RemoveKind::Folder),
            &dir_path,
            |_| true
        ),
        "Folder Remove must still trigger"
    );
    assert!(
        super::should_recompile_for_event_with(
            EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
            &dir_path,
            |_| true
        ),
        "Folder Rename must still trigger"
    );
}

/// Data, Name, and Any modify events MUST still trigger rebuilds.
#[test]
fn test_data_name_any_modify_events_trigger_rebuild() {
    use notify::event::{DataChange, ModifyKind, RenameMode};
    use notify::EventKind;

    // Modify(Data(Any)) — actual file content change
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Data(DataChange::Any))),
        "Modify(Data(Any)) should trigger a rebuild"
    );

    // Modify(Data(Content))
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Data(DataChange::Content))),
        "Modify(Data(Content)) should trigger a rebuild"
    );

    // Modify(Name(Any)) — file rename
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Name(RenameMode::Any))),
        "Modify(Name(Any)) should trigger a rebuild"
    );

    // Modify(Name(Both)) — rename with both source and target
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Name(RenameMode::Both))),
        "Modify(Name(Both)) should trigger a rebuild"
    );

    // Modify(Any) — generic modify event
    assert!(
        should_recompile(EventKind::Modify(ModifyKind::Any)),
        "Modify(Any) should trigger a rebuild"
    );
}

/// Create and Remove events MUST still trigger rebuilds.
#[test]
fn test_create_and_remove_events_trigger_rebuild() {
    use notify::event::{CreateKind, RemoveKind};
    use notify::EventKind;

    // Create(File)
    assert!(
        should_recompile(EventKind::Create(CreateKind::File)),
        "Create(File) should trigger a rebuild"
    );

    // Create(Folder)
    assert!(
        should_recompile(EventKind::Create(CreateKind::Folder)),
        "Create(Folder) should trigger a rebuild"
    );

    // Create(Any)
    assert!(
        should_recompile(EventKind::Create(CreateKind::Any)),
        "Create(Any) should trigger a rebuild"
    );

    // Remove(File)
    assert!(
        should_recompile(EventKind::Remove(RemoveKind::File)),
        "Remove(File) should trigger a rebuild"
    );

    // Remove(Folder)
    assert!(
        should_recompile(EventKind::Remove(RemoveKind::Folder)),
        "Remove(Folder) should trigger a rebuild"
    );

    // Remove(Any)
    assert!(
        should_recompile(EventKind::Remove(RemoveKind::Any)),
        "Remove(Any) should trigger a rebuild"
    );

    // Access events should NOT trigger rebuilds
    assert!(
        !should_recompile(EventKind::Access(notify::event::AccessKind::Any)),
        "Access events should not trigger a rebuild"
    );

    // Other events should NOT trigger rebuilds
    assert!(
        !should_recompile(EventKind::Other),
        "Other events should not trigger a rebuild"
    );
}

/// `EventKind::Other` is dropped by `should_recompile_for_event` — which is
/// right, except when it carries the rescan flag. FSEvents sets that flag to
/// say "my buffer overflowed, I dropped events, go look for yourself," and a
/// mass cloud materialization is precisely the burst that overflows it. If
/// that flag were filtered along with the kind, every change in the dropped
/// window would be lost until the user happened to touch another file.
#[test]
fn a_rescan_flag_survives_the_filter_that_drops_its_event_kind() {
    use notify::event::Flag;

    let plain = DebouncedEvent::new(notify::Event::new(EventKind::Other), std::time::Instant::now());
    assert!(
        !watcher_lost_events(std::slice::from_ref(&plain)),
        "an ordinary event must not claim the watcher lost anything"
    );
    assert!(
        !should_recompile_for_event(EventKind::Other, &[]),
        "precondition: the kind alone is filtered out, so the flag is the only signal left"
    );

    let dropped = DebouncedEvent::new(
        notify::Event::new(EventKind::Other).set_flag(Flag::Rescan),
        std::time::Instant::now(),
    );
    assert!(
        watcher_lost_events(&[plain, dropped]),
        "one rescan-flagged event anywhere in the batch means the whole batch is untrustworthy"
    );
}

// ---------------------------------------------------------------
// compute_rebuild_event tests
// ---------------------------------------------------------------

#[test]
fn source_lines_move_without_changing_the_published_page() {
    use crate::build::{manifest::PendingManifest, served_path::ServedPath};
    let render = |previous, line| {
        let mut pending = PendingManifest::new(previous);
        let page = ServedPath::from_output("index.html").unwrap();
        let html = format!(r#"<p data-source-line="{line}">Same paragraph</p>"#);
        let hash = crate::build::ship::shipped_hash(page.as_str(), &pending.mount(), html.as_bytes());
        let staged = crate::build::cache::ObjectStore::oid_of(html.as_bytes());
        pending.register_unwritten_page(&page, html);
        pending.attach_final_bytes(&page, &hash, &staged, false);
        pending.hashes_clone()
    };
    let before = render(SiteHashes::new(), 4);
    let after = render(before.clone(), 9);
    assert!(after.get_changed_files(&before).is_empty());
    let event = compute_rebuild_event(&after, &before).unwrap();
    assert_eq!(event.changed_output_files.unwrap(), ["index.html"]);
    assert!(compute_rebuild_event(&render(after.clone(), 9), &after).is_none());
}

#[test]
fn a_raw_copy_replaces_page_coordinates_even_with_identical_public_bytes() {
    use crate::build::{manifest::{HashBucket, PendingManifest, StageBytes}, served_path::ServedPath};
    let key = "index.html";
    let page = ServedPath::from_output(key).unwrap();
    let bytes = b"<p>Same paragraph</p>";
    let hash = crate::build::assets::paths::compute_binary_hash(bytes);
    let mut pending = PendingManifest::new(SiteHashes::new());
    pending.register_unwritten_page(&page, r#"<p data-source-line="4">Same paragraph</p>"#.into());
    pending.attach_final_bytes(&page, &hash, "staged", false);
    let before = pending.hashes_clone();
    assert!(before.preview_pages.contains_key(key));

    let mut carry = PendingManifest::new(before.clone());
    carry.register_carried_page(&page, &before.files[key], StageBytes::Sealed);
    carry.attach_final_bytes(&page, &before.files[key], "staged", false);
    assert!(compute_rebuild_event(&carry.hashes_clone(), &before).is_none());

    let mut raw = PendingManifest::new(before.clone());
    raw.register(&page, bytes, HashBucket::Files);
    let after = raw.hashes_clone();
    assert_eq!(after.files, before.files);
    assert_eq!(compute_rebuild_event(&after, &before).unwrap().changed_output_files.unwrap(), [key]);

    carry.note_shown();
    carry.apply_message(key.into(), &hash, HashBucket::Files, None);
    let sealed = carry.seal();
    assert_eq!(changed_after_show(sealed.site_hashes_view(), &before, |k| sealed.landed_after_show(k), vec![]), [key]);
}

/// When a folder is renamed, the old output paths disappear (deleted)
/// and new output paths appear (new). The rebuild event must NOT be
/// suppressed and must include deleted_paths so the frontend can
/// redirect the preview away from the now-missing page.
#[test]
fn test_folder_rename_produces_event_with_deleted_paths() {
    let mut previous = SiteHashes::new();
    previous.insert("old-folder/post/index.html".into(), "hash_a".into());
    previous.insert("index.html".into(), "hash_b".into());

    let mut current = SiteHashes::new();
    current.insert("new-folder/post/index.html".into(), "hash_a".into());
    current.insert("index.html".into(), "hash_b".into());

    let result = compute_rebuild_event(&current, &previous);

    // Must not be suppressed
    assert!(
        result.is_some(),
        "Folder rename must not suppress the event"
    );
    let event = result.unwrap();

    // Must contain the deleted output path
    let deleted = event.deleted_paths.expect("deleted_paths must be set");
    assert!(
        deleted.contains(&"old-folder/post/index.html".to_string()),
        "deleted_paths must include the old folder page"
    );
}

/// When only file content changes (no structural changes), the event
/// should contain changed_output_files but no deleted_paths.
#[test]
fn test_content_change_only_produces_changed_output_files() {
    let mut previous = SiteHashes::new();
    previous.insert("blog/post/index.html".into(), "hash_old".into());

    let mut current = SiteHashes::new();
    current.insert("blog/post/index.html".into(), "hash_new".into());

    let result = compute_rebuild_event(&current, &previous);

    assert!(result.is_some(), "Content change must produce an event");
    let event = result.unwrap();

    let changed = event
        .changed_output_files
        .expect("changed_output_files must be set");
    assert!(changed.contains(&"blog/post/index.html".to_string()));

    // No structural changes
    assert!(event.deleted_paths.is_none() || event.deleted_paths.as_ref().unwrap().is_empty());
}

/// When nothing changes (same hashes, no plugins), the event should
/// be suppressed (None).
#[test]
fn test_no_changes_suppresses_event() {
    let mut previous = SiteHashes::new();
    previous.insert("index.html".into(), "hash_a".into());

    let mut current = SiteHashes::new();
    current.insert("index.html".into(), "hash_a".into());

    let result = compute_rebuild_event(&current, &previous);

    assert!(result.is_none(), "No changes should suppress the event");
}

/// A search re-index alone must NOT refresh the preview.
///
/// Pagefind shards are content-addressed, so re-indexing renames every file it
/// touches: 85 entries between two consecutive riverbend generations, all
/// create+delete, none of them a change to anything the open page renders.
/// Before the exclusion this flipped `has_changes` on its own, and the refresh
/// it forced is the one that flashes when the morph declines it.
#[test]
fn a_search_reindex_alone_suppresses_the_refresh() {
    let mut previous = SiteHashes::new();
    previous.insert("index.html".into(), "hash_a".into());
    previous.insert("_moss/pagefind/index/zh-hant_121c28e.pf_index".into(), "s1".into());
    previous.insert("_moss/pagefind/pagefind-entry.json".into(), "e1".into());

    let mut current = SiteHashes::new();
    current.insert("index.html".into(), "hash_a".into());
    // Same shard under a new content-addressed name, plus a rewritten entry.
    current.insert("_moss/pagefind/index/zh-hant_122bea1.pf_index".into(), "s2".into());
    current.insert("_moss/pagefind/pagefind-entry.json".into(), "e2".into());

    assert!(
        compute_rebuild_event(&current, &previous).is_none(),
        "shard churn is not a page change"
    );
}

/// The exclusion is scoped to the search mount, and does not swallow the page
/// change a build that ALSO re-indexed made.
#[test]
fn a_real_page_change_still_refreshes_across_a_reindex() {
    let mut previous = SiteHashes::new();
    previous.insert("blog/post/index.html".into(), "hash_old".into());
    previous.insert("_moss/pagefind/index/zh-hant_121c28e.pf_index".into(), "s1".into());

    let mut current = SiteHashes::new();
    current.insert("blog/post/index.html".into(), "hash_new".into());
    current.insert("_moss/pagefind/index/zh-hant_122bea1.pf_index".into(), "s2".into());

    let event = compute_rebuild_event(&current, &previous).expect("page change refreshes");
    let changed = event.changed_output_files.expect("changed_output_files must be set");
    assert_eq!(
        changed,
        vec!["blog/post/index.html".to_string()],
        "the payload names the page, not the shards"
    );
    assert!(
        event.deleted_paths.is_none(),
        "a retired shard is not a deleted page — deleted_paths drives preview redirect"
    );
}

/// A sibling of the mount is not the mount. `_moss/pagefinder/` and a page
/// literally named `_moss/pagefind` would both be swallowed by a bare
/// `starts_with`, which is why the predicate requires the separator.
#[test]
fn the_search_exclusion_stops_at_a_path_boundary() {
    use crate::build::served_path::ServedPath;
    assert!(ServedPath::is_search_asset("_moss/pagefind/pagefind.js"));
    assert!(!ServedPath::is_search_asset("_moss/pagefinder/x.js"));
    assert!(!ServedPath::is_search_asset("_moss/pagefind"));
    assert!(!ServedPath::is_search_asset("blog/_moss/pagefind/x"));
}

/// When a new page is added (exists in current but not previous),
/// the event should not be suppressed — the homepage listing may
/// have changed.
#[test]
fn test_new_page_produces_event() {
    let mut previous = SiteHashes::new();
    previous.insert("index.html".into(), "hash_a".into());

    let mut current = SiteHashes::new();
    current.insert("index.html".into(), "hash_a_updated".into());
    current.insert("new-post/index.html".into(), "hash_b".into());

    let result = compute_rebuild_event(&current, &previous);

    assert!(result.is_some(), "New page must not suppress the event");
}

/// .moss/ allowlist: only user-editable files trigger rebuilds.
#[test]
fn test_should_watch_moss_file() {
    // Allowed files
    assert!(should_watch_moss_file("config.toml"));
    assert!(should_watch_moss_file("theme/style.css"));
    assert!(should_watch_moss_file("theme/script.js"));
    assert!(should_watch_moss_file("assets/logo.png"));
    assert!(should_watch_moss_file("assets\\logo.png")); // Windows
    // A hand edit to the gazetteer must rebuild the preview, same as config.toml.
    assert!(should_watch_moss_file("places.toml"));

    // Legacy root paths are NO LONGER accepted (migration removed)
    assert!(!should_watch_moss_file("style.css"));
    assert!(!should_watch_moss_file("script.js"));

    // Auto-managed paths must NOT trigger rebuilds
    assert!(!should_watch_moss_file("site/index.html"));
    assert!(!should_watch_moss_file("cache/videos/thumb.jpg"));
    assert!(!should_watch_moss_file("manifest.json"));

    // data/ is moss-written state (drafts auto-save every ~2s while composing;
    // deploy rewrites deployed-article-map.json). Only data/social/ is watched.
    assert!(!should_watch_moss_file("data/email/drafts/posts/hello.md"));
    assert!(!should_watch_moss_file("data/email/drafts/hello.md"));
    assert!(!should_watch_moss_file(
        "data\\email\\drafts\\posts\\hello.md"
    )); // Windows
    assert!(!should_watch_moss_file("data/email/something-else.json"));
    assert!(!should_watch_moss_file("data/subscribers.json"));
}

#[test]
fn watcher_covers_social_data_so_comment_sync_triggers_refresh() {
    // Auto-refresh contract (design §4): background sync writes
    // .moss/data/social/comment.json only when content changed; the watcher
    // must pick that up. The only-on-change guard in process_comments is
    // what prevents a rebuild loop — do not loosen either side.
    assert!(should_watch_moss_file("data/social/comment.json"));
    assert!(should_watch_moss_file("data/social/matters.json"));
}

/// Regression (B3): a deploy writes the deployed-article-map snapshot, which
/// used to wake moss's OWN watcher — every publish logged
/// `Rebuild triggered by: ["deployed-article-map.json"]` and burned a rebuild.
/// Every real inhabitant of `.moss/data/` except `social/` is moss-written
/// state, so the rule is an explicit allowlist, not allow-all-except-drafts.
#[test]
fn moss_written_data_state_must_not_trigger_rebuild() {
    // Where the snapshot lives now — the write that caused B3.
    assert!(!should_watch_moss_file("deploy/deployed-article-map.json"));
    // …and where an un-migrated project's copy still sits.
    assert!(!should_watch_moss_file("data/deployed-article-map.json"));
    assert!(!should_watch_moss_file("data/events.jsonl"));
    assert!(!should_watch_moss_file("data/events-cursor.json"));
    assert!(!should_watch_moss_file("data/redirects.json"));
    assert!(!should_watch_moss_file("data/email/subscribers.csv"));
    // iCloud conflict copies pile up in the same dir (~8MB observed).
    assert!(!should_watch_moss_file("data/deployed-article-map 2.json"));
    assert!(!should_watch_moss_file("data\\deployed-article-map.json")); // Windows
}

/// Regression: .moss/config.toml must trigger rebuild, so a service
/// toggle (email subscriptions, analytics) written there recompiles.
#[test]
fn test_moss_config_toml_triggers_rebuild() {
    assert!(
        should_watch_moss_file("config.toml"),
        "should_watch_moss_file allows config.toml"
    );

    // The combined check (as used in handle_file_event) must accept it.
    // This mirrors the logic in handle_file_event after the fix.
    let path = "/Users/user/site/.moss/config.toml";
    let accepted = if path.contains("/.moss/") {
        let after_moss = path.split("/.moss/").last().unwrap_or("");
        should_watch_moss_file(after_moss)
    } else {
        the_build_reads(path)
    };
    assert!(
        accepted,
        ".moss/config.toml must trigger rebuild (service toggles)"
    );
}

// -----------------------------------------------------------------------
// Content-hash gate tests (source_metadata_matches, path_to_relative_key,
// should_rebuild_for_paths, evaluate_gate).
// -----------------------------------------------------------------------

use crate::build::types::SourceMetadata;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

fn gate_write_file(dir: &std::path::Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    let mut f = fs::File::create(&p).unwrap();
    f.write_all(bytes).unwrap();
    p
}

fn gate_mtime_secs(p: &std::path::Path) -> u64 {
    fs::metadata(p)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn gate_mtime_nanos(p: &std::path::Path) -> u32 {
    fs::metadata(p)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos()
}

fn gate_sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

#[test]
fn source_matches_fast_path_when_size_and_mtime_equal() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"hello");
    let meta = SourceMetadata {
        // Deliberately NOT the file's hash: with size + full-precision mtime
        // matching, the fast path must return Unchanged without reading the
        // bytes at all — a hash comparison here would say Changed.
        hash: "fast-path-must-not-hash".into(),
        stat: FileStat { size: 5, mtime: gate_mtime_secs(&p), mtime_nanos: Some(gate_mtime_nanos(&p)), ..FileStat::whole_second(0, 0) },
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Unchanged);
}

#[test]
fn source_unchanged_when_size_matches_but_mtime_differs_and_content_identical() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"hello");
    let wrong_mtime = gate_mtime_secs(&p).wrapping_add(1);
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"),
        stat: FileStat::whole_second(5, wrong_mtime),
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Unchanged);
}

#[test]
fn source_changed_when_size_differs_short_circuits() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"hello world");
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"),
        stat: FileStat::whole_second(5, gate_mtime_secs(&p)),
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Changed);
}

#[test]
fn source_changed_when_content_differs_despite_mtime() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let wrong_mtime = gate_mtime_secs(&p).wrapping_add(1);
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"),
        stat: FileStat::whole_second(5, wrong_mtime),
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Changed);
}

#[test]
fn source_changed_when_same_size_write_lands_in_recorded_mtime_second() {
    // The whole-second fast path cannot distinguish "the file we hashed" from
    // "a same-size rewrite in the same second" (e.g. undo restoring different
    // bytes of identical length). A manifest that carries only second
    // precision must NOT suppress on (size, secs) alone — it must hash.
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"), // recorded bytes differ, same size
        stat: FileStat::whole_second(5, gate_mtime_secs(&p)),
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Changed);
}

#[test]
fn source_unknown_when_file_missing() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("nope.md");
    let meta = SourceMetadata {
        hash: "x".into(),
        stat: FileStat::whole_second(0, 0),
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Unknown);
}

/// The forged-mtime hole (rsync -t, touch -r): userland can preserve size,
/// mtime and even nanoseconds, but not ctime. A ctime disagreement must
/// demote the fast path to the hash tier — where the changed bytes are seen.
#[test]
#[cfg(unix)] // ctime and inode are absent off unix, so no demotion can fire
fn a_ctime_disagreement_demotes_the_fast_path_to_the_hash_tier() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"), // recorded bytes differ, same size
        stat: FileStat { size: 5, mtime: gate_mtime_secs(&p), mtime_nanos: Some(gate_mtime_nanos(&p)), ctime: Some(i64::MIN), ..FileStat::whole_second(0, 0) },
    };
    assert_eq!(
        source_metadata_matches(&meta, &p),
        SourceCheck::Changed,
        "size+mtime agree but ctime does not — must hash, and the hash differs"
    );
}

/// Replace-via-rename (atomic save) changes the inode even when size and
/// mtime are preserved; same demotion rule as ctime.
#[test]
#[cfg(unix)] // ctime and inode are absent off unix, so no demotion can fire
fn an_inode_disagreement_demotes_the_fast_path_to_the_hash_tier() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"),
        stat: FileStat { size: 5, mtime: gate_mtime_secs(&p), mtime_nanos: Some(gate_mtime_nanos(&p)), inode: Some(u64::MAX), ..FileStat::whole_second(0, 0) },
    };
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Changed);
}

/// An AGREEING identity must not cost the fast path: with the file's real
/// ctime and inode recorded, size+mtime agreement still suppresses without
/// reading a byte (the recorded hash is deliberately wrong to prove it).
#[test]
fn an_agreeing_identity_keeps_the_fast_path() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"hello");
    let stat = crate::build::stat::FileStat::of(&std::fs::metadata(&p).unwrap());
    let meta = SourceMetadata::from_stat("fast-path-must-not-hash".into(), stat);
    assert_eq!(source_metadata_matches(&meta, &p), SourceCheck::Unchanged);
}

/// git's racily-clean rule: an entry whose mtime falls within one
/// timestamp-granularity epsilon of the manifest's capture time could have
/// been rewritten after hashing without moving its mtime. Suspect entries
/// lose the fast path (and here the hash tier sees the changed bytes); a
/// comfortably-older entry keeps it.
#[test]
fn a_racy_mtime_is_hashed_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"), // same size, different bytes
        stat: FileStat { size: 5, mtime: gate_mtime_secs(&p), mtime_nanos: Some(gate_mtime_nanos(&p)), ..FileStat::whole_second(0, 0) },
    };
    // Captured in the same instant the file was written: suspect → hash tier.
    let racy_capture = Some(gate_mtime_secs(&p));
    assert_eq!(
        source_metadata_matches_at(&meta, &p, racy_capture),
        SourceCheck::Changed
    );
    // Captured long after the write: the fast path stands (wrong hash never read).
    let settled_capture = Some(gate_mtime_secs(&p) + RACY_WRITE_EPSILON_SECS + 10);
    assert_eq!(
        source_metadata_matches_at(&meta, &p, settled_capture),
        SourceCheck::Unchanged
    );
}

/// A coarse-timestamp filesystem (exFAT/FAT, older SMB/NFS, some FUSE mounts)
/// reports a sub-second mtime but always rounds it to zero — `Some(0)`, not
/// `None` — so a same-size rewrite landing in the same recorded second can
/// read identically to the file that was hashed. The admission gate must not
/// suppress a rebuild on `0 == 0` alone: it has to fall through to the hash
/// tier, which sees the changed bytes.
#[test]
fn a_same_tick_same_size_rewrite_on_a_coarse_stat_is_not_suppressed() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"hello");

    // Same-size rewrite, in place (preserves the inode) — the racy-write case
    // this whole gate exists for.
    fs::write(&p, b"world").unwrap();

    // Simulate the coarse filesystem: force the CURRENT read to carry an
    // exact-zero sub-second mtime, at the same whole second the (also
    // zero-nanos) baseline recorded. A real coarse filesystem gives both
    // writes this reading regardless of when either one actually landed.
    let secs = gate_mtime_secs(&p);
    fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(UNIX_EPOCH + std::time::Duration::new(secs, 0))
        .unwrap();
    let md = fs::metadata(&p).unwrap();
    let current = FileStat::of(&md);

    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"hello"), // the ORIGINAL bytes' hash
        // Identity agrees, leaving only the coarse mtime guard to catch the rewrite.
        stat: FileStat { size: 5, mtime: secs, mtime_nanos: Some(0), ..current },
    };

    assert_eq!(
        source_metadata_verdict(&meta, &md, &p, None),
        SourceVerdict::Changed,
        "size, whole-second mtime and identity all agree, but both sub-second \
         readings are an unproven exact zero — must hash, and the hash differs"
    );
}

/// The sweep's side of the git racy rule for an exact-zero sub-second mtime (a
/// ZIP extraction, `rsync -a`): a stamp older than the manifest's capture by more
/// than the skew margin is proof — the fast path answers without reading a byte (the
/// recorded hash is deliberately wrong to show it) — while one inside the margin
/// still goes to the hash tier, which sees the rewrite.
#[test]
fn a_zero_subsecond_mtime_fast_paths_only_when_older_than_the_capture_by_more_than_the_margin() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"world");
    let secs = gate_mtime_secs(&p) - 3 * ZERO_NANOS_TRUST_AGE_SECS;
    fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(UNIX_EPOCH + std::time::Duration::new(secs, 0))
        .unwrap();
    let md = fs::metadata(&p).unwrap();
    let stat = crate::build::stat::FileStat::of(&md);
    assert_eq!((stat.mtime, stat.mtime_nanos), (secs, Some(0)));
    // Not these bytes' hash: only the fast path says Unchanged.
    let meta = SourceMetadata::from_stat(gate_sha256_hex(b"hello"), stat);

    assert_eq!(
        source_metadata_verdict(&meta, &md, &p, Some(secs + ZERO_NANOS_TRUST_AGE_SECS + 1)),
        SourceVerdict::Unchanged { refreshed: None },
    );
    assert_eq!(
        source_metadata_verdict(&meta, &md, &p, Some(secs + ZERO_NANOS_TRUST_AGE_SECS)),
        SourceVerdict::Changed,
        "inside the margin: hash, and the hash differs"
    );
}

/// The absorb-once rule for provider re-materialization: an evict + identical
/// re-download rewrites ctime/inode, so the fast path is demoted and the hash
/// tier runs — ONCE. The verdict hands back the fresh stat record; with it
/// written into the baseline, the next look fast-paths again.
#[test]
fn a_hash_confirmed_match_hands_back_the_fresh_identity() {
    let dir = tempfile::tempdir().unwrap();
    let p = gate_write_file(dir.path(), "a.md", b"same bytes");
    let md = fs::metadata(&p).unwrap();
    let current = FileStat::of(&md);

    // Baseline: right hash and size, but a stat identity from a previous life.
    let meta = SourceMetadata {
        hash: gate_sha256_hex(b"same bytes"),
        stat: FileStat {
            mtime_nanos: Some(0),
            ctime: current.ctime.map(|c| c - 999),
            inode: current.inode.map(|i| i + 1),
            ..FileStat::whole_second(md.len(), 1_000)
        },
    };

    match source_metadata_verdict(&meta, &md, &p, None) {
        SourceVerdict::Unchanged { refreshed: Some(fresh) } => {
            assert_eq!(fresh.hash, meta.hash, "bytes did not change; hash carries over");
            assert_eq!(fresh.stat.ctime, current.ctime, "identity is the CURRENT one");
            assert_eq!(fresh.stat.inode, current.inode);
            // And the refreshed record fast-paths: same verdict, no refresh owed.
            assert_eq!(
                source_metadata_verdict(&fresh, &md, &p, None),
                SourceVerdict::Unchanged { refreshed: None },
                "the hash cost was absorbed by the write-back"
            );
        }
        other => panic!("expected hash-confirmed match with refresh, got {other:?}"),
    }
}

#[test]
fn path_to_relative_key_strips_folder_and_normalizes_slashes() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("posts");
    fs::create_dir_all(&sub).unwrap();
    let p = gate_write_file(&sub, "a.md", b"x");
    let rel = path_to_relative_key(dir.path(), &p).expect("some");
    assert_eq!(rel, "posts/a.md");
}

/// A watch key matches the scan's: composed, whatever the disk spells.
#[test]
fn path_to_relative_key_composes_a_decomposed_name() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("cafe\u{301}");
    fs::create_dir_all(&sub).unwrap();
    let p = gate_write_file(&sub, "a.md", b"x");
    assert_eq!(path_to_relative_key(dir.path(), &p).as_deref(), Some("caf\u{e9}/a.md"));
}

#[cfg(unix)]
#[test]
fn path_to_relative_key_names_a_missing_file_in_a_folder_reached_through_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir_all(&real).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(path_to_relative_key(&link, &link.join("gone.md")).as_deref(), Some("gone.md"));
    // A renamed folder's old file paths: no part below the site exists any more.
    assert_eq!(path_to_relative_key(&link, &link.join("old/notes/page.md")).as_deref(), Some("old/notes/page.md"));
}

#[test]
fn path_to_relative_key_returns_none_for_path_outside_folder() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let p = gate_write_file(other.path(), "x.md", b"x");
    assert_eq!(path_to_relative_key(dir.path(), &p), None);
}

fn gate_write_manifest(folder: &std::path::Path, hashes: &crate::types::content::SiteHashes) {
    // load_previous_hashes reads from MossPaths::hashes(folder), which is
    // .moss/build.nosync/hashes.json. Mirror that layout in tests.
    let build = MossPaths::new(folder).build_dir();
    fs::create_dir_all(&build).unwrap();
    fs::write(
        build.join("hashes.json"),
        serde_json::to_string(hashes).unwrap(),
    )
    .unwrap();
}

#[test]
fn gate_suppresses_when_every_path_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p_a = gate_write_file(folder, "a.md", b"hello");
    let p_b = gate_write_file(folder, "b.md", b"world");

    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"hello"),
            stat: FileStat::whole_second(5, gate_mtime_secs(&p_a)),
        },
    );
    hashes.sources.insert(
        "b.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"world"),
            stat: FileStat::whole_second(5, gate_mtime_secs(&p_b)),
        },
    );
    gate_write_manifest(folder, &hashes);

    let paths = vec![p_a, p_b];
    assert!(!should_rebuild_for_paths(folder.to_str().unwrap(), &paths, None));
}

/// The build stats a page, reads it, and a same-size save lands in the same
/// mtime tick: the recorded stat matches the file while the bytes differ. The
/// manifest's capture clock marks that mtime racy, so the gate hashes.
#[test]
fn gate_hashes_a_save_in_the_same_mtime_tick_as_the_build_read() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"saved");
    let stat = FileStat::of(&fs::metadata(&p).unwrap());
    assert_ne!(stat.mtime_nanos, Some(0), "needs a sub-second mtime, or the stat tier never vouches");

    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.captured_at = crate::build::stat::recording_clock();
    hashes.sources.insert("a.md".into(), SourceMetadata { hash: gate_sha256_hex(b"older"), stat });

    assert!(should_rebuild_for_paths(folder.to_str().unwrap(), &[p], Some(&hashes)));
}

#[test]
fn gate_passes_when_any_path_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"hello changed");

    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"hello"),
            stat: FileStat::whole_second(5, 0),
        },
    );
    gate_write_manifest(folder, &hashes);

    assert!(should_rebuild_for_paths(folder.to_str().unwrap(), &[p], None));
}

#[test]
fn gate_passes_when_path_is_unknown_to_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "new.md", b"hi");
    gate_write_manifest(folder, &crate::types::content::SiteHashes::new());
    assert!(should_rebuild_for_paths(folder.to_str().unwrap(), &[p], None));
}

/// An unknown path that is definitely gone is unchanged, as a moved page's old
/// name is; one whose stat fails another way, here a path under a file, still
/// rebuilds.
#[test]
fn an_unknown_path_is_unchanged_only_when_definitely_absent() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    gate_write_file(&folder, "a.txt", b"a file");
    let (f, known) = (folder.to_str().unwrap(), crate::types::content::SiteHashes::new());
    assert!(!should_rebuild_for_paths(f, &[folder.join("gone.md")], Some(&known)));
    assert!(should_rebuild_for_paths(f, &[folder.join("a.txt/under-a-file.md")], Some(&known)));
}

#[test]
fn gate_passes_when_manifest_file_absent() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"hello");
    // No .moss/build.nosync/hashes.json at all.
    assert!(should_rebuild_for_paths(folder.to_str().unwrap(), &[p], None));
}

#[test]
fn gate_passes_when_path_is_outside_folder() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let p = gate_write_file(other.path(), "foreign.md", b"x");
    gate_write_manifest(dir.path(), &crate::types::content::SiteHashes::new());
    assert!(should_rebuild_for_paths(dir.path().to_str().unwrap(), &[p], None));
}

#[test]
fn gate_prefers_in_memory_baseline_over_stale_disk_manifest() {
    // Undo-during-seal-tail: hashes.json is persisted by a DETACHED seal task
    // minutes after the build renders, so mid-tail it still describes the
    // build BEFORE last. The user edits C0→C1 (build renders C1, stash holds
    // C1), then undoes back to C0 while the disk manifest still says C0.
    // Compared against the disk manifest the revert is `Unchanged` and is
    // suppressed forever; compared against the stash it is a real change.
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"hello"); // reverted bytes (C0)

    // Stale disk manifest: still matches the reverted bytes.
    let mut disk = crate::types::content::SiteHashes::new();
    disk.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"hello"),
            stat: FileStat::whole_second(5, 0),
        },
    );
    gate_write_manifest(folder, &disk);

    // In-memory stash: the last build rendered the edited content (C1).
    let mut stash = crate::types::content::SiteHashes::new();
    stash.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"HELLO"),
            stat: FileStat::whole_second(5, 0),
        },
    );

    // Disk-only baseline reproduces the stale suppression...
    assert!(!should_rebuild_for_paths(folder.to_str().unwrap(), &[p.clone()], None));
    // ...the stash baseline must see the revert and rebuild.
    assert!(should_rebuild_for_paths(folder.to_str().unwrap(), &[p], Some(&stash)));
}

#[test]
fn gate_reads_stash_not_disk_when_stash_present() {
    // The converse: when a stash exists, the gate must not silently fall back
    // to disk. No manifest on disk at all (which alone would fail open and
    // rebuild) — a suppression can only come from consulting the stash.
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"hello");

    let mut stash = crate::types::content::SiteHashes::new();
    stash.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"hello"),
            stat: FileStat::whole_second(5, 0),
        },
    );

    assert!(!should_rebuild_for_paths(folder.to_str().unwrap(), &[p], Some(&stash)));
}

// Pump-side gate (pump_gate) and Modify-only filter tests. The pump decides
// without file I/O; the hash tier (should_rebuild_for_paths, tested above)
// runs at the worker's admission over the paths the pump deferred.

use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::EventKind;

/// The two halves compose to the old behavior: the pump defers a Modify, and
/// the worker-side hash check suppresses it when the bytes match the manifest.
#[test]
fn a_deferred_modify_on_unchanged_bytes_is_suppressed_at_admission() {
    let _guard = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let p = gate_write_file(folder, "a.md", b"hello");
    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.sources.insert(
        "a.md".into(),
        SourceMetadata {
            hash: gate_sha256_hex(b"hello"),
            stat: FileStat::whole_second(5, gate_mtime_secs(&p)),
        },
    );
    gate_write_manifest(folder, &hashes);

    let verdict = pump_gate(
        EventKind::Modify(ModifyKind::Metadata(notify::event::MetadataKind::Any)),
        folder.to_str().unwrap(),
        std::slice::from_ref(&p),
    );
    assert_eq!(verdict, PumpGate::DeferHashCheck, "the pump must not run the hash check");
    assert!(
        !should_rebuild_for_paths(folder.to_str().unwrap(), &[p], None),
        "the deferred check suppresses the unchanged file"
    );
}

#[test]
fn pump_gate_proceeds_unconditionally_on_create_and_remove() {
    let _guard = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    // The hash gate can never vouch for a file the last build didn't see,
    // so neither kind defers to it.
    let create = pump_gate(
        EventKind::Create(CreateKind::File),
        folder.to_str().unwrap(),
        &[folder.join("new.md")],
    );
    assert_eq!(create, PumpGate::Proceed);
    let remove = pump_gate(
        EventKind::Remove(RemoveKind::File),
        folder.to_str().unwrap(),
        &[folder.join("gone.md")],
    );
    assert_eq!(remove, PumpGate::Proceed);
}

#[test]
fn pump_gate_does_not_hash_gate_background_passthrough_sources() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    for name in ["index.html", "app.js", "style.css", "clip.mp4"] {
        let verdict = pump_gate(
            EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)),
            folder.to_str().unwrap(),
            &[folder.join(name)],
        );
        assert_eq!(
            verdict,
            PumpGate::Proceed,
            "{name} is finalized after the synchronous source-hash stash"
        );
    }
}

fn image_record(path: &std::path::Path, bytes: &[u8]) -> crate::types::content::SiteHashes {
    let mut hashes = crate::types::content::SiteHashes::new();
    hashes.sources.insert(
        "cover.png".into(),
        SourceMetadata { hash: gate_sha256_hex(bytes), stat: FileStat::of(&std::fs::metadata(path).unwrap()) },
    );
    hashes
}

fn metadata_any() -> EventKind {
    EventKind::Modify(ModifyKind::Metadata(notify::event::MetadataKind::Any))
}

#[test]
fn a_metadata_only_change_on_an_image_defers_to_admission() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("cover.png");
    assert_eq!(pump_gate(metadata_any(), dir.path().to_str().unwrap(), &[image]), PumpGate::DeferHashCheck);
}

/// A sync provider setting flags on a file it has just synced moves ctime and
/// nothing else; the image's last build already has those bytes.
#[cfg(unix)]
#[test]
fn an_attribute_change_on_a_recorded_image_is_suppressed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let image = gate_write_file(dir.path(), "cover.png", b"png bytes");
    let hashes = image_record(&image, b"png bytes");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::set_permissions(&image, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(!should_rebuild_for_paths(dir.path().to_str().unwrap(), &[image], Some(&hashes)));
}

/// The record may describe the build before last, so equal bytes prove
/// nothing for an image: a replaced file builds even when its hash matches.
#[test]
fn a_replaced_image_builds_even_with_a_matching_hash() {
    let dir = tempfile::tempdir().unwrap();
    let image = gate_write_file(dir.path(), "cover.png", b"png bytes");
    let hashes = image_record(&image, b"png bytes");
    let temp = gate_write_file(dir.path(), "cover.tmp", b"png bytes");
    std::fs::rename(&temp, &image).unwrap();

    assert!(should_rebuild_for_paths(dir.path().to_str().unwrap(), &[image], Some(&hashes)));
}

#[test]
fn a_metadata_only_change_on_an_unrecorded_image_builds() {
    let dir = tempfile::tempdir().unwrap();
    let image = gate_write_file(dir.path(), "cover.png", b"png bytes");
    let hashes = crate::types::content::SiteHashes::new();

    assert!(should_rebuild_for_paths(dir.path().to_str().unwrap(), &[image], Some(&hashes)));
}

/// A root agent-instruction file is excluded from watch triggers regardless
/// of who wrote it — the author's own edit to it must not rebuild the site
/// any more than moss's own guidance sync would, were it still writing here.
#[test]
fn pump_gate_suppresses_a_root_agent_instruction_file() {
    let _guard = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    for name in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
        let p = gate_write_file(folder, name, b"# moss");
        // Create, not Modify: the first write of the file is a create, and the
        // hash gate deliberately never suppresses those.
        let verdict = pump_gate(EventKind::Create(CreateKind::File), folder.to_str().unwrap(), &[p]);
        assert_eq!(verdict, PumpGate::Suppress, "{name} must not rebuild");
    }
}

/// The suppression is root-only, matching `scan::classify::left_out_of_site`.
/// `posts/AGENTS.md` is an ordinary article and must rebuild like any other.
#[test]
fn pump_gate_still_rebuilds_for_a_nested_agents_md() {
    let _guard = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("posts")).unwrap();
    let p = gate_write_file(folder, "posts/AGENTS.md", b"# a real article");

    let verdict = pump_gate(EventKind::Create(CreateKind::File), folder.to_str().unwrap(), &[p]);
    assert_eq!(verdict, PumpGate::Proceed);
}

/// A rename carries both sides. Renaming the file into the site is a real
/// content change, so the all-paths test must not collapse it to Suppress —
/// it defers, and the missing from-side makes the hash check fail open.
#[test]
fn a_rename_of_an_agent_file_into_content_still_rebuilds() {
    let _guard = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let to = gate_write_file(folder, "about.md", b"# now a page");
    let paths = vec![folder.join("AGENTS.md"), to];

    let verdict = pump_gate(
        EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Both)),
        folder.to_str().unwrap(),
        &paths,
    );
    assert_eq!(verdict, PumpGate::DeferHashCheck);
    assert!(
        should_rebuild_for_paths(folder.to_str().unwrap(), &paths, None),
        "the deferred check must fail open on the vanished from-side"
    );
}

#[test]
fn should_gate_modify_event_is_modify_only() {
    assert!(should_gate_modify_event(EventKind::Modify(
        ModifyKind::Data(notify::event::DataChange::Content)
    )));
    assert!(should_gate_modify_event(EventKind::Modify(
        ModifyKind::Metadata(notify::event::MetadataKind::Any)
    )));
    assert!(!should_gate_modify_event(EventKind::Create(
        CreateKind::File
    )));
    assert!(!should_gate_modify_event(EventKind::Remove(
        RemoveKind::File
    )));
}

// ── build_rebuild_event_with_renames tests ─────────────────────────────
//
// The function takes the watcher's stitched rename pairs (see
// `extract_rename_pairs` and the `notify-debouncer-full` PATTERN 6
// citation) and resolves them through the manifest's source→output index.

/// moss uses pretty URLs by default: `posts/foo.md` outputs to
/// `posts/foo/index.html`. The fix's correctness depends on looking up
/// the right output path from the manifest. This test pins the pretty
/// URL case (the common case for non-index articles).
#[test]
fn build_rebuild_event_resolves_pretty_url_rename_to_output_pair() {
    let pairs = [(
        "blog/old-post.md".to_string(),
        "blog/new-post.md".to_string(),
    )];

    // Simulate the actual moss output: pretty URL form.
    let mut prev = SiteHashes::new();
    prev.insert("blog/old-post/index.html".into(), "hash_a".into());

    let mut new = SiteHashes::new();
    new.insert("blog/new-post/index.html".into(), "hash_b".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("event should emit for a resolved rename");

    // moved_output_paths is in OUTPUT domain (matches what extractPathFromUrl
    // normalizes the iframe URL to).
    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(renamed.len(), 1);
    assert_eq!(
        renamed[0],
        (
            "blog/old-post/index.html".to_string(),
            "blog/new-post/index.html".to_string()
        )
    );

    // The rename-old output is suppressed from deleted_paths so the
    // frontend's deletion-priority check doesn't shadow the rename.
    let deleted = event.deleted_paths.unwrap_or_default();
    assert!(
        !deleted.iter().any(|p| p == "blog/old-post/index.html"),
        "rename-old output must be suppressed from deleted_paths, got {:?}",
        deleted
    );
}

/// Root-level files (e.g., `home.md` → `welcome.md`) AND index files
/// (`index.md`, `readme.md`) emit the FLAT `.html` form. Both must work.
#[test]
fn build_rebuild_event_resolves_flat_html_rename_to_output_pair() {
    let pairs = [("home.md".to_string(), "welcome.md".to_string())];

    let mut prev = SiteHashes::new();
    prev.insert("home.html".into(), "hash_a".into());

    let mut new = SiteHashes::new();
    new.insert("welcome.html".into(), "hash_b".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(
        renamed[0],
        ("home.html".to_string(), "welcome.html".to_string())
    );

    let deleted = event.deleted_paths.unwrap_or_default();
    assert!(!deleted.iter().any(|p| p == "home.html"));
}

/// The rebuild event: with a fresh stash the edited page surfaces.
/// This is the primary contract test for the stale-hash race fix — it
/// covers the full chain (stash selection → diff → event) without needing
/// a tauri::AppHandle.
#[test]
fn rebuild_event_with_fresh_stash_emits_changed_page() {
    let mut prev = SiteHashes::new();
    prev.insert("research/index.html".into(), "old-hash".into());
    prev.source_to_output
        .insert("research.md".into(), "research/index.html".into());

    // Fresh in-memory hashes: the page was re-rendered this build.
    let mut stash = SiteHashes::new();
    stash.insert("research/index.html".into(), "new-hash".into());
    stash
        .source_to_output
        .insert("research.md".into(), "research/index.html".into());

    let event = build_rebuild_event_with_renames(&stash, &prev, &[])
        .expect("fresh stash with a changed page must emit a refresh event");
    assert_eq!(
        event.changed_output_files.as_deref(),
        Some(&["research/index.html".to_string()][..]),
        "changed page must be in changed_output_files"
    );
}

/// A rebuild that CREATED a new source-derived page must emit a
/// FileChangeEvent — even when the output-file hash diff is empty (the new
/// page's output was carried forward / already folded into the baseline, so
/// `compute_rebuild_event`'s `files`-set diff alone would suppress). Without
/// at least one emitted event, PreviewFollower's FileChanged retry never
/// fires and a brand-new empty page's preview never resolves off the 404.
///
/// This locks the guarantee provided by the source-domain `source_creates`
/// path in `build_rebuild_event_with_renames`: the new source key is present
/// in `new.source_to_output` but absent from `previous`, so the event is
/// emitted (carrying `source_creates`) regardless of the output-hash diff.
#[test]
fn rebuild_event_emits_for_new_page_even_with_no_output_hash_diff() {
    // Output files identical between builds (no `files`-set diff at all).
    let mut prev = SiteHashes::new();
    prev.insert("index.html".into(), "same-hash".into());
    prev.source_to_output
        .insert("index.md".into(), "index.html".into());

    let mut stash = SiteHashes::new();
    stash.insert("index.html".into(), "same-hash".into());
    stash
        .source_to_output
        .insert("index.md".into(), "index.html".into());
    // The brand-new empty page: a NEW source→output mapping, but its output
    // hash is not reflected as a `files`-set change this cycle.
    stash
        .source_to_output
        .insert("new-page.md".into(), "new-page/index.html".into());

    let event = build_rebuild_event_with_renames(&stash, &prev, &[])
        .expect("a newly-created page must emit an event so the retry gets a trigger");
    assert_eq!(
        event.source_creates.as_deref(),
        Some(&["new-page.md".to_string()][..]),
        "the new page must surface as a source create"
    );
}

/// The stash and the top-level listing describe what the screen shows. A
/// withheld render or a cancelled build (no render) never switched the
/// preview: stashing its hashes would make the next refresh diff against
/// output the user never saw, and recording its listing would make the sweep
/// skip the rebuild that shows an entry it took. A withheld render its tail
/// revealed is on screen, so its sealed view is the baseline.
#[test]
fn only_a_shown_build_replaces_the_stash_and_the_listing() {
    use crate::build::lifecycle::{adopt_server, show_render};
    use crate::build::stash_shown_build;
    let tmp = tempfile::tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let folder = tmp.path().to_str().unwrap();
    let _record = adopt_server(&mp, &crate::moss_paths::Served::test_cell(PathBuf::new()));
    let records = crate::system::build_records::records();
    let listing = |name: &str| Some(vec![PathBuf::from(format!("{folder}/{name}"))]);
    let shown = |records: &crate::system::build_records::BuildRecords| {
        (records.content_hashes(folder).map(|h| h.files.get("research/index.html").cloned()), records.scanned_listing(folder))
    };

    let first_render = show_render(&mp, true).0;
    stash_shown_build(folder, Some(&first_render), page_at("v1"), listing("first.md"));
    let first = shown(records);
    assert_eq!(first.1, Some(vec![PathBuf::from(format!("{folder}/first.md"))]));

    let withheld = show_render(&mp, false).0;
    stash_shown_build(folder, Some(&withheld), page_at("v2"), listing("withheld.md"));
    assert_eq!(shown(records), first, "a withheld build changes neither");
    stash_shown_build(folder, None, page_at("v2"), listing("cancelled.md"));
    assert_eq!(shown(records), first, "a cancelled build changes neither");

    assert!(withheld.reveal_if_latest());
    stash_shown_build(folder, Some(&withheld), page_at("v3"), None);
    assert_eq!(shown(records).0, Some(Some("100644:v3".to_string())), "a revealed render's sealed view is not the baseline");
    assert_eq!(shown(records).1, first.1, "a build whose listing failed keeps the last one");

    let newer = show_render(&mp, true).0;
    stash_shown_build(folder, Some(&newer), page_at("v4"), None);
    stash_shown_build(folder, Some(&withheld), page_at("v3"), None);
    assert_eq!(shown(records).0, Some(Some("100644:v4".to_string())), "an older tail replaced a newer shown render's baseline");
}



#[derive(Default)]
struct HeardChanges(std::sync::Mutex<Vec<crate::types::events::FileChangeEvent>>);

impl crate::build::ports::reporter::BuildReporter for HeardChanges {
    fn report(&self, event: &crate::build::progress::PipelineEvent) {
        if let crate::build::progress::PipelineEvent::FileChanged(e) = event {
            self.0.lock().unwrap().push(e.clone());
        }
    }
}

/// A save that renders identically still tells the editor its source moved,
/// but the preview reloads for output only, so the show says no reload.
#[test]
fn a_save_that_renders_identically_announces_its_source_and_no_reload() {
    let mut before = page_at("same");
    before.source_to_output.insert("research.md".into(), "research/index.html".into());
    before.sources.insert("research.md".into(), page_hash("v1"));
    let mut after = before.clone();
    after.sources.insert("research.md".into(), page_hash("v2"));
    let (plan, heard) = plan_with(Baseline::Shown(before));

    assert!(!plan.announce(&after, &SiteHashes::new(), |_| true, |_| false, 3, None), "no output changed: no reload");
    let heard = heard.0.lock().unwrap();
    assert_eq!(heard.len(), 1, "the editor still hears the source change");
    assert_eq!(heard[0].modified_paths.as_deref(), Some(&["research.md".to_string()][..]));
}

fn plan_with(baseline: Baseline) -> (RefreshPlan, std::sync::Arc<HeardChanges>) {
    let heard = std::sync::Arc::new(HeardChanges::default());
    let asked = RefreshRequest { rename_pairs: Vec::new(), events: heard.clone() };
    (RefreshPlan { baseline, asked }, heard)
}

fn page_at(hash: &str) -> SiteHashes {
    let mut hashes = SiteHashes::new();
    hashes.insert("research/index.html".into(), format!("100644:{hash}"));
    hashes
}

fn named(heard: &HeardChanges) -> Vec<Vec<String>> {
    heard.0.lock().unwrap().iter().map(|e| e.changed_output_files.clone().unwrap_or_default()).collect()
}

/// The plan's baseline is the stash of the render on screen, else the disk
/// while staging exists, else nothing.
#[test]
fn a_refresh_plan_takes_the_stash_else_the_disk_else_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().to_str().unwrap();
    let paths = crate::moss_paths::MossPaths::new(tmp.path());
    let asked = || RefreshRequest { rename_pairs: Vec::new(), events: crate::build::null_sink() };

    assert!(matches!(RefreshPlan::before_build(folder, &paths, asked()).baseline, Baseline::Gone));
    std::fs::create_dir_all(paths.staging_dir()).unwrap();
    assert!(matches!(RefreshPlan::before_build(folder, &paths, asked()).baseline, Baseline::Disk));
    crate::system::build_records::records().record_content_hashes(folder, page_at("v1"));
    std::fs::remove_dir_all(paths.staging_dir()).unwrap();
    match RefreshPlan::before_build(folder, &paths, asked()).baseline {
        Baseline::Shown(stash) => assert_eq!(stash.files.get("research/index.html").map(String::as_str), Some("100644:v1")),
        _ => panic!("a stash is the baseline even with staging gone"),
    }
}

/// The baseline is the stash, verbatim, even when `hashes.json` already holds
/// this rebuild's hashes (a detached seal landed during the build); with no
/// stash it is `hashes.json`; with staging removed by another process it is
/// nothing, so every file the rebuild writes back is new to the preview.
#[test]
fn the_show_event_diffs_against_the_stash_else_hashes_json_else_nothing() {
    let written = |_: &str| true;
    let (plan, heard) = plan_with(Baseline::Shown(page_at("v1")));
    assert!(plan.announce(&page_at("v2"), &page_at("v2"), written, |_| false, 1, None));
    assert_eq!(named(&heard), [["research/index.html"]], "the stash wins over a poisoned hashes.json");

    let (plan, heard) = plan_with(Baseline::Disk);
    assert!(!plan.announce(&page_at("v2"), &page_at("v2"), written, |_| false, 1, None), "nothing changed against hashes.json: no reload");
    assert!(plan.announce(&page_at("v2"), &page_at("v1"), written, |_| false, 2, None));
    assert_eq!(named(&heard), [["research/index.html"]], "without a stash, hashes.json is the baseline");

    let (plan, heard) = plan_with(Baseline::Gone);
    assert!(plan.announce(&page_at("v2"), &page_at("v2"), written, |_| false, 1, None));
    assert_eq!(named(&heard), [["research/index.html"]], "with staging gone, everything is new");
}

/// The show-time event names a changed key only if the render had written
/// its bytes when it was shown. A key the background writes later (here a
/// stylesheet) is left to the seal tail; with nothing servable left to say
/// and no source change, no event is sent.
#[test]
fn the_show_event_names_only_keys_whose_bytes_are_already_shown() {
    let mut before = page_at("v1");
    before.insert("notes/handout.css".into(), "100644:red".into());
    let mut after = page_at("v2");
    after.insert("notes/handout.css".into(), "100644:blue".into());
    let (plan, heard) = plan_with(Baseline::Shown(before));

    assert!(plan.announce(&after, &SiteHashes::new(), |key| key == "research/index.html", |_| false, 7, None));
    assert!(!plan.announce(&after, &SiteHashes::new(), |_| false, |_| false, 8, None), "a show that names nothing reloads nothing");

    let heard = heard.0.lock().unwrap();
    assert_eq!(heard.len(), 1, "the render that wrote nothing changed sends nothing: {heard:?}");
    assert_eq!(heard[0].changed_output_files.as_deref(), Some(&["research/index.html".to_string()][..]));
    assert_eq!(heard[0].render_seq, Some(7));
}

/// The seal tail names what changed since the last seal and since the show:
/// a page the render wrote and left alone after is left out, a file the
/// background wrote is named, a page the repair rewrote is named again, and
/// search shards never are. A first build leaves the image and video outputs
/// to `AssetsSettled`; a render the show did not announce names every change.
#[test]
fn the_tail_names_only_bytes_that_landed_after_the_show() {
    let mut last_seal = SiteHashes::new();
    for (key, hash) in [("note/index.html", "v1"), ("gallery/index.html", "g1"), ("notes/handout.css", "red"), ("_moss/pagefind/a.pf_index", "s1")] {
        last_seal.insert(key.into(), format!("100644:{hash}"));
    }
    let mut sealed = SiteHashes::new();
    for (key, hash) in [("note/index.html", "v2"), ("gallery/index.html", "g2"), ("notes/handout.css", "blue"), ("_moss/pagefind/b.pf_index", "s2")] {
        sealed.insert(key.into(), format!("100644:{hash}"));
    }
    let late = |key: &str| key == "notes/handout.css" || key.starts_with("_moss/pagefind/");
    let repaired = || vec!["gallery/index.html".to_string()];

    assert_eq!(changed_after_show(&sealed, &last_seal, late, repaired()), ["gallery/index.html", "notes/handout.css"]);
    assert_eq!(changed_after_show(&sealed, &last_seal, |_| true, repaired()), ["gallery/index.html", "note/index.html", "notes/handout.css"]);

    for key in ["photo.w800.webp", "clip.mp4"] {
        sealed.insert(key.into(), "100644:m1".into());
    }
    sealed.image_outputs.insert("photo.w800.webp".into());
    sealed.video_outputs.insert("clip.mp4".into());
    let late = |key: &str| late(key) || key.starts_with("photo") || key.starts_with("clip");
    assert_eq!(changed_after_show(&sealed, &SiteHashes::new(), late, repaired()), ["gallery/index.html", "notes/handout.css"]);
    assert_eq!(changed_after_show(&sealed, &last_seal, late, repaired()), ["clip.mp4", "gallery/index.html", "notes/handout.css", "photo.w800.webp"]);
}

/// In-memory carry-forward deletion. With the stale-hash-race fix the
/// rebuild event is computed from the build's IN-MEMORY hashes, where a
/// deleted page's OUTPUT still lingers in `files` (PendingManifest carries
/// the previous manifest forward; the mark-and-sweep prune only happens at
/// `seal`). So `get_deleted_files` (a `files`-set diff) cannot see the
/// deletion. The authoritative signal is `source_to_output`: it is cleared
/// and re-populated per build, so a page that was NOT rendered this build
/// is absent from `new.source_to_output` while present in `prev`. That
/// source-domain deletion must be mapped to its OUTPUT path and surfaced in
/// `deleted_paths` so the preview redirects home. Pre-fix this returned no
/// `deleted_paths` (it only set the source-domain `source_deletes`).
#[test]
fn build_rebuild_event_maps_source_to_output_deletion_to_deleted_paths() {
    let mut prev = SiteHashes::new();
    prev.insert("posts/gone/index.html".into(), "h1".into());
    prev.source_to_output
        .insert("posts/gone.md".into(), "posts/gone/index.html".into());
    // A surviving page (carried forward + still rendered this build).
    prev.insert("index.html".into(), "home1".into());
    prev.source_to_output
        .insert("index.md".into(), "index.html".into());

    let mut new = SiteHashes::new();
    // Carry-forward: the deleted page's output still lingers in `files`...
    new.insert("posts/gone/index.html".into(), "h1".into());
    new.insert("index.html".into(), "home1".into());
    // ...but its source is absent from this build's source_to_output.
    new.source_to_output
        .insert("index.md".into(), "index.html".into());

    let pairs: [(String, String); 0] = [];
    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("a page deletion must emit a rebuild event");
    let deleted = event
        .deleted_paths
        .expect("deleted_paths populated for a removed page");
    assert!(
        deleted.iter().any(|p| p == "posts/gone/index.html"),
        "deleted page output must be in deleted_paths, got {deleted:?}"
    );
}

/// Regression lock for the stale-hash race. With the build's FRESH
/// (in-memory) hashes, an edited page surfaces in `changed_output_files`
/// (→ refresh). With a STALE snapshot equal to the previous manifest —
/// exactly what re-reading the not-yet-persisted `hashes.json` returned —
/// the diff is empty and no event fires. The rebuild diffs its in-memory
/// hashes, so the former case is what happens; this pins both ends.
#[test]
fn build_rebuild_event_reflects_fresh_hashes_not_stale_snapshot() {
    let mut prev = SiteHashes::new();
    prev.insert("research/index.html".into(), "old".into());
    prev.source_to_output
        .insert("research.md".into(), "research/index.html".into());

    // Fresh (in-memory) hashes: the edited page re-rendered to a new hash.
    let mut fresh = SiteHashes::new();
    fresh.insert("research/index.html".into(), "new".into());
    fresh
        .source_to_output
        .insert("research.md".into(), "research/index.html".into());

    let pairs: [(String, String); 0] = [];
    let event = build_rebuild_event_with_renames(&fresh, &prev, &pairs)
        .expect("fresh hashes with a changed page must emit a refresh");
    assert_eq!(
        event.changed_output_files.as_deref(),
        Some(&["research/index.html".to_string()][..]),
        "changed page must be in changed_output_files"
    );

    // Stale snapshot == prev (what the racy disk re-read returned): nothing.
    let stale = prev.clone();
    assert!(
        build_rebuild_event_with_renames(&stale, &prev, &pairs).is_none(),
        "a stale snapshot equal to prev must produce no event (the bug being fixed)"
    );
}

/// Source-stable slug change: the user removes frontmatter `title:` from
/// `works/article.md`. The source filename is unchanged but the output URL
/// moves (title-derived slug → filename-derived slug). Without pairing,
/// the old output ends up in `deleted_paths` and the frontend's deletion-
/// priority check redirects the preview to home, dragging the editor and
/// file tree along via the preview→editor sync. Pairing it as a rename
/// lets the frontend take the `update-url` branch.
#[test]
fn build_rebuild_event_pairs_source_stable_slug_change_as_rename() {
    // No FS rename — slug change comes entirely from the manifest diff.
    let pairs: [(String, String); 0] = [];

    let mut prev = SiteHashes::new();
    prev.insert("works/article-slug/index.html".into(), "hash_a".into());
    prev.source_to_output
        .insert("works/article.md".into(), "works/article-slug/index.html".into());

    let mut new = SiteHashes::new();
    new.insert("works/article/index.html".into(), "hash_b".into());
    new.source_to_output
        .insert("works/article.md".into(), "works/article/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("event emits for slug change");

    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(
        renamed,
        vec![(
            "works/article-slug/index.html".to_string(),
            "works/article/index.html".to_string(),
        )]
    );

    // Old output suppressed from deleted_paths. Since it was the only
    // deletion, the whole field collapses to None — exercises the
    // `if deleted.is_empty() { e.deleted_paths = None }` branch.
    assert!(
        event.deleted_paths.is_none(),
        "deleted_paths must clear to None when slug-change old output is the only entry, got {:?}",
        event.deleted_paths
    );
}

/// FS rename + source-stable slug change in the same rebuild. The watcher
/// stitches (foo.md, bar.md); a third source (article.md) has its title
/// removed in the same cycle. Both pairs must land in `moved_output_paths`,
/// neither duplicated, neither shadowing the other's old output in
/// `deleted_paths`.
#[test]
fn build_rebuild_event_combines_fs_rename_with_slug_change() {
    let pairs = [("blog/foo.md".to_string(), "blog/bar.md".to_string())];

    let mut prev = SiteHashes::new();
    prev.insert("blog/foo/index.html".into(), "hash_foo".into());
    prev.insert("works/article-slug/index.html".into(), "hash_slug".into());
    prev.source_to_output
        .insert("blog/foo.md".into(), "blog/foo/index.html".into());
    prev.source_to_output
        .insert("works/article.md".into(), "works/article-slug/index.html".into());

    let mut new = SiteHashes::new();
    new.insert("blog/bar/index.html".into(), "hash_bar".into());
    new.insert("works/article/index.html".into(), "hash_article".into());
    new.source_to_output
        .insert("blog/bar.md".into(), "blog/bar/index.html".into());
    new.source_to_output
        .insert("works/article.md".into(), "works/article/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    let mut renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    renamed.sort();
    assert_eq!(
        renamed,
        vec![
            (
                "blog/foo/index.html".to_string(),
                "blog/bar/index.html".to_string(),
            ),
            (
                "works/article-slug/index.html".to_string(),
                "works/article/index.html".to_string(),
            ),
        ],
        "FS rename and slug change must both pair, neither duplicated"
    );

    assert!(
        event.deleted_paths.is_none(),
        "both old outputs must clear from deleted_paths, got {:?}",
        event.deleted_paths
    );
}

/// Slug-dedup swap: two sources collide on their preferred slug, and the
/// rebuild reassigns which gets the unsuffixed form. Both sources have
/// stable filenames but their output URLs swap places. Both pairs must
/// land in `moved_output_paths` so a preview on either page tracks correctly.
/// Locks the invariant that the pairing loop scales across the manifest
/// rather than only handling one pair at a time.
#[test]
fn build_rebuild_event_pairs_slug_dedup_swap_for_both_sources() {
    let pairs: [(String, String); 0] = [];

    let mut prev = SiteHashes::new();
    prev.insert("post/index.html".into(), "hash_a_prev".into());
    prev.insert("post-2/index.html".into(), "hash_b_prev".into());
    prev.source_to_output
        .insert("a/post.md".into(), "post/index.html".into());
    prev.source_to_output
        .insert("b/post.md".into(), "post-2/index.html".into());

    let mut new = SiteHashes::new();
    new.insert("post/index.html".into(), "hash_b_new".into());
    new.insert("post-2/index.html".into(), "hash_a_new".into());
    new.source_to_output
        .insert("a/post.md".into(), "post-2/index.html".into());
    new.source_to_output
        .insert("b/post.md".into(), "post/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("event emits for slug-swap");

    let mut renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    renamed.sort();
    assert_eq!(
        renamed,
        vec![
            (
                "post-2/index.html".to_string(),
                "post/index.html".to_string(),
            ),
            (
                "post/index.html".to_string(),
                "post-2/index.html".to_string(),
            ),
        ],
        "both swap pairs must land in moved_output_paths",
    );

    // Each old output is also a new output (they swapped), so the diff
    // itself produces no deletions; deleted_paths should be None.
    assert!(
        event.deleted_paths.is_none(),
        "no path is truly deleted in a swap, got {:?}",
        event.deleted_paths
    );
}

/// A source whose output URL is unchanged across rebuilds must NOT be
/// emitted as a rename. Only sources with differing output paths qualify.
#[test]
fn build_rebuild_event_skips_pairing_when_output_unchanged() {
    let pairs: [(String, String); 0] = [];

    let mut prev = SiteHashes::new();
    prev.insert("blog/post/index.html".into(), "hash_a".into());
    prev.source_to_output
        .insert("blog/post.md".into(), "blog/post/index.html".into());

    let mut new = SiteHashes::new();
    new.insert("blog/post/index.html".into(), "hash_b".into()); // content changed, URL same
    new.source_to_output
        .insert("blog/post.md".into(), "blog/post/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("event emits for content change");

    // A pure content change must surface as changed_output_files, not as
    // a rename — otherwise we'd flood moved_output_paths on every edit.
    assert!(
        event.moved_output_paths.is_none(),
        "no rename for unchanged URL"
    );
}

/// If the rebuild's manifest doesn't contain the rename pair's source
/// (e.g., the rebuild hasn't caught up yet, or the source produces no
/// output — notebook/asset renames), the output-domain pair is silently
/// dropped (`moved_output_paths` stays empty). However, Task 3 (entry-id
/// PR-1) adds source-domain fields: `source_renames` still echoes the
/// watcher's pairs, so the EntryRegistry can track the rename even when
/// the output path can't be resolved.
///
/// Updated contract: a rename pair that can't resolve to output paths
/// returns `Some(event)` with `source_renames` set but no
/// `moved_output_paths` or `deleted_paths`.
#[test]
fn build_rebuild_event_drops_pair_when_output_not_in_manifest() {
    let pairs = [("blog/old.md".to_string(), "blog/new.md".to_string())];

    // Empty manifests — neither old nor new output is registered.
    let prev = SiteHashes::new();
    let new = SiteHashes::new();
    let event = build_rebuild_event_with_renames(&new, &prev, &pairs);

    // Output-domain pair can't be resolved — no moved_output_paths.
    // But source_renames is still populated for the EntryRegistry.
    let event = event.expect("rename pair always emits an event (source_renames populated)");
    assert!(
        event.moved_output_paths.is_none(),
        "output pair unresolvable — moved_output_paths stays None"
    );
    assert_eq!(
        event.source_renames.as_deref(),
        Some(&[("blog/old.md".to_string(), "blog/new.md".to_string())][..]),
        "source_renames echoes the input pair even when output is unresolvable"
    );
}

/// Unrelated changes (deletions, content changes) must still propagate
/// when a rename pair is also present.
#[test]
fn build_rebuild_event_preserves_unrelated_changes_alongside_rename() {
    let pairs = [("blog/foo.md".to_string(), "blog/bar.md".to_string())];

    let mut prev = SiteHashes::new();
    prev.insert("blog/foo/index.html".into(), "hash_a".into());
    prev.insert("unrelated.html".into(), "hash_b".into());
    prev.insert("deleted-elsewhere/index.html".into(), "hash_c".into());

    let mut new = SiteHashes::new();
    new.insert("blog/bar/index.html".into(), "hash_d".into());
    new.insert("unrelated.html".into(), "hash_e".into()); // different hash → "changed"
                                                          // deleted-elsewhere not in new → genuine deletion (not a rename)

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    // Rename pair emitted with output paths.
    let renamed = event.moved_output_paths.expect("moved_output_paths set");
    assert_eq!(renamed[0].0, "blog/foo/index.html");
    assert_eq!(renamed[0].1, "blog/bar/index.html");

    // The unrelated genuine deletion is preserved in deleted_paths.
    let deleted = event.deleted_paths.expect("deleted_paths preserved");
    assert!(deleted.iter().any(|p| p == "deleted-elsewhere/index.html"));
    // But the rename-old is NOT in deleted_paths.
    assert!(!deleted.iter().any(|p| p == "blog/foo/index.html"));

    // Unrelated content changes still propagate.
    let changed = event.changed_output_files.unwrap_or_default();
    assert!(changed.iter().any(|p| p == "unrelated.html"));
}

/// Empty input — no rename pairs and no hash diff — must return None
/// (suppress refresh).
#[test]
fn build_rebuild_event_no_pairs_no_diff_returns_none() {
    let prev = SiteHashes::new();
    let new = SiteHashes::new();
    let event = build_rebuild_event_with_renames(&new, &prev, &[]);
    assert!(
        event.is_none(),
        "no diff + no renames + no plugin change = no event"
    );
}

/// Unit test for the heuristic fallback: covers pretty URL preference,
/// flat fallback, non-md sources, and missing-from-manifest. Exercised
/// only when `source_to_output` is empty (legacy manifest pre-fix).
#[test]
fn find_output_for_source_fallback_handles_pretty_flat_and_missing() {
    let mut hashes = SiteHashes::new();
    hashes.insert("blog/pretty/index.html".into(), "h1".into());
    hashes.insert("flat-root.html".into(), "h2".into());

    // Pretty form preferred when both might match.
    assert_eq!(
        find_output_for_source("blog/pretty.md", &hashes),
        Some("blog/pretty/index.html".to_string())
    );

    // Flat form found when pretty form is absent.
    assert_eq!(
        find_output_for_source("flat-root.md", &hashes),
        Some("flat-root.html".to_string())
    );

    // Source with no output → None.
    assert_eq!(find_output_for_source("missing.md", &hashes), None);

    // Non-.md source → None (we only know how to map markdown).
    assert_eq!(find_output_for_source("image.jpg", &hashes), None);
}

/// Manifest lookup wins for cases the heuristic gets wrong:
/// slug-normalized capital/spaces/punctuation → kebab-case lowercase.
#[test]
fn find_output_for_source_resolves_slugified_titlecase_via_manifest() {
    let mut hashes = SiteHashes::new();
    // The manifest has `posts/hello-world/index.html` (slugified from `Hello World.md`),
    // not `Posts/Hello World/index.html` that the stem-based heuristic would try.
    hashes.insert("posts/hello-world/index.html".into(), "h1".into());
    hashes.source_to_output.insert(
        "Posts/Hello World.md".into(),
        "posts/hello-world/index.html".into(),
    );

    assert_eq!(
        find_output_for_source("Posts/Hello World.md", &hashes),
        Some("posts/hello-world/index.html".to_string())
    );
}

/// `readme.md` outputs to `index.html` (canonical home form), not
/// `readme/index.html` or `readme.html`. Heuristic would miss; manifest
/// catches it.
#[test]
fn find_output_for_source_resolves_readme_index_via_manifest() {
    let mut hashes = SiteHashes::new();
    hashes.insert("index.html".into(), "h1".into());
    hashes
        .source_to_output
        .insert("readme.md".into(), "index.html".into());

    assert_eq!(
        find_output_for_source("readme.md", &hashes),
        Some("index.html".to_string())
    );
}

/// Root `index.md` → `index.html`. Heuristic would compute `/index.html`
/// (leading slash from empty stem) — manifest gives the right answer.
#[test]
fn find_output_for_source_resolves_root_index_via_manifest() {
    let mut hashes = SiteHashes::new();
    hashes.insert("index.html".into(), "h1".into());
    hashes
        .source_to_output
        .insert("index.md".into(), "index.html".into());

    assert_eq!(
        find_output_for_source("index.md", &hashes),
        Some("index.html".to_string())
    );
}

/// Frontmatter `url: bar` overrides the slug. The heuristic doesn't
/// know about frontmatter; the manifest does.
#[test]
fn find_output_for_source_resolves_frontmatter_url_override_via_manifest() {
    let mut hashes = SiteHashes::new();
    hashes.insert("posts/bar/index.html".into(), "h1".into());
    hashes
        .source_to_output
        .insert("posts/foo.md".into(), "posts/bar/index.html".into());

    assert_eq!(
        find_output_for_source("posts/foo.md", &hashes),
        Some("posts/bar/index.html".to_string())
    );
}

/// Manifest lookup takes precedence over the heuristic when both could
/// resolve, so a stale heuristic match doesn't shadow the canonical
/// output. (This matters during transitional states where the
/// heuristic happens to match a different file.)
#[test]
fn find_output_for_source_prefers_manifest_over_heuristic() {
    let mut hashes = SiteHashes::new();
    // Both `posts/foo/index.html` (heuristic) and `posts/foo-2/index.html`
    // (e.g. duplicate-slug dedup) exist in the manifest. The
    // source_to_output map points to the canonical, dedup-resolved form.
    hashes.insert("posts/foo/index.html".into(), "h1".into());
    hashes.insert("posts/foo-2/index.html".into(), "h2".into());
    hashes
        .source_to_output
        .insert("posts/foo.md".into(), "posts/foo-2/index.html".into());

    assert_eq!(
        find_output_for_source("posts/foo.md", &hashes),
        Some("posts/foo-2/index.html".to_string()),
        "manifest must win over heuristic"
    );
}

/// End-to-end: a TitleCase rename that the heuristic alone could never
/// fix actually produces a usable rename signal when source_to_output
/// is populated (as it will be in any post-fix build).
#[test]
fn build_rebuild_event_resolves_slugified_rename_via_manifest() {
    let pairs = [(
        "Posts/Hello World.md".to_string(),
        "Posts/Goodbye World.md".to_string(),
    )];

    let mut prev = SiteHashes::new();
    prev.insert("posts/hello-world/index.html".into(), "h1".into());
    prev.source_to_output.insert(
        "Posts/Hello World.md".into(),
        "posts/hello-world/index.html".into(),
    );

    let mut new = SiteHashes::new();
    new.insert("posts/goodbye-world/index.html".into(), "h2".into());
    new.source_to_output.insert(
        "Posts/Goodbye World.md".into(),
        "posts/goodbye-world/index.html".into(),
    );

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(
        renamed[0],
        (
            "posts/hello-world/index.html".to_string(),
            "posts/goodbye-world/index.html".to_string()
        )
    );

    let deleted = event.deleted_paths.unwrap_or_default();
    assert!(
        !deleted.iter().any(|p| p == "posts/hello-world/index.html"),
        "rename-old output suppressed via manifest lookup"
    );
}

/// Home-override page_map promotion: `en/Mountain Home.md` is configured
/// as the home for the `en/` locale (frontmatter `home: true`),
/// so `compute_home_overrides` promotes it to `en/index.html`
/// during page_map construction. The HTML write loop registers this
/// promoted mapping in `source_to_output`. The rename-hint resolver must
/// pick it up — the heuristic alone would try `en/Mountain Home/index.html`
/// (slugified incorrectly), which would never match the manifest.
#[test]
fn find_output_for_source_resolves_home_override_via_manifest() {
    let mut hashes = SiteHashes::new();
    hashes.insert("en/index.html".into(), "h1".into());
    hashes
        .source_to_output
        .insert("en/Mountain Home.md".into(), "en/index.html".into());

    assert_eq!(
        find_output_for_source("en/Mountain Home.md", &hashes),
        Some("en/index.html".to_string()),
        "translation-home promotion must be resolved via the manifest"
    );
}

/// Two renames within one debounce window — `a.md → b.md` then `c.md → a.md`
/// — both pairs land in the watcher's stitched-rename batch before the
/// rebuild fires. After the rebuild:
///   - previous_hashes had `a.md`'s output and `c.md`'s output
///   - new_hashes has `b.md`'s output and `a.md`'s output (now containing c's content)
/// Both pairs must resolve and emit; both rename-old outputs must be
/// suppressed from deleted_paths so the iframe can navigate cleanly.
/// Frontend pair iteration order matters: pair 1 fires first, so an iframe
/// at /a/ navigates to /b/ (the original a's content), which is correct.
#[test]
fn build_rebuild_event_handles_two_rename_collision_in_one_debounce() {
    let pairs = [
        ("a.md".to_string(), "b.md".to_string()),
        ("c.md".to_string(), "a.md".to_string()),
    ];

    // previous: a/index.html and c/index.html exist with their original content.
    let mut prev = SiteHashes::new();
    prev.insert("a/index.html".into(), "hash_a_orig".into());
    prev.insert("c/index.html".into(), "hash_c_orig".into());
    prev.source_to_output
        .insert("a.md".into(), "a/index.html".into());
    prev.source_to_output
        .insert("c.md".into(), "c/index.html".into());

    // new: b/index.html (from rename 1) and a/index.html (from rename 2,
    // now containing c's original content). c/index.html is gone.
    let mut new = SiteHashes::new();
    new.insert("b/index.html".into(), "hash_a_orig".into()); // a's content moved here
    new.insert("a/index.html".into(), "hash_c_orig".into()); // c's content now here
    new.source_to_output
        .insert("b.md".into(), "b/index.html".into());
    new.source_to_output
        .insert("a.md".into(), "a/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    // Both pairs resolved to output domain.
    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(renamed.len(), 2);
    assert_eq!(
        renamed[0],
        ("a/index.html".to_string(), "b/index.html".to_string()),
        "pair 1: a → b"
    );
    assert_eq!(
        renamed[1],
        ("c/index.html".to_string(), "a/index.html".to_string()),
        "pair 2: c → a"
    );

    // Both rename-old outputs suppressed from deleted_paths. The hash diff
    // would have produced deleted_paths = ["c/index.html"] (a/index.html
    // is technically "changed" since same path with different content,
    // not deleted). After suppression, deleted_paths is None or empty.
    let deleted = event.deleted_paths.unwrap_or_default();
    assert!(
        !deleted.iter().any(|p| p == "c/index.html"),
        "c/index.html (rename-old of pair 2) must be suppressed"
    );
    assert!(
        !deleted.iter().any(|p| p == "a/index.html"),
        "a/index.html (rename-old of pair 1) must be suppressed if present"
    );
}

/// Documents the current contract: `find_output_for_source` trusts the
/// manifest entry without a defensive `files.contains_key` check. This
/// is correct given the `clear-on-PendingManifest::new` invariant
/// (which prevents stale entries from accumulating). If a future change
/// re-introduces carry-forward of `source_to_output`, this test will
/// keep passing while the integration silently regresses — so the test
/// in `manifest.rs` (`pending_manifest_new_clears_source_to_output_carry_forward`)
/// is the load-bearing one. This test pins the lookup-layer contract.
#[test]
fn find_output_for_source_trusts_manifest_entry_without_files_check() {
    let mut hashes = SiteHashes::new();
    // Map points to an output that ISN'T in `files`. Should still return
    // the manifest entry — the lookup is the manifest's authority,
    // freshness is the registration phase's authority.
    hashes
        .source_to_output
        .insert("posts/foo.md".into(), "posts/foo/index.html".into());

    assert_eq!(
        find_output_for_source("posts/foo.md", &hashes),
        Some("posts/foo/index.html".to_string())
    );
}

// ── compute_source_change_set tests ──────────────────────────────────

/// Sources present in `new` but not `previous` are creates, EXCEPT
/// the NEW side of a rename pair (which is already in source_renames).
#[test]
fn compute_source_change_set_finds_creates_excluding_rename_targets() {
    let mut prev = SiteHashes::new();
    prev.source_to_output
        .insert("existing.md".into(), "existing/index.html".into());

    let mut new = SiteHashes::new();
    new.source_to_output
        .insert("existing.md".into(), "existing/index.html".into());
    new.source_to_output
        .insert("brand-new.md".into(), "brand-new/index.html".into());
    new.source_to_output
        .insert("renamed-to.md".into(), "renamed-to/index.html".into());

    let pairs = [("renamed-from.md".to_string(), "renamed-to.md".to_string())];

    let SourceChanges { creates, deletes, .. } = compute_source_change_set(&new, &prev, &pairs);

    assert_eq!(
        creates,
        vec!["brand-new.md".to_string()],
        "renamed-to.md must be excluded — it's the new side of a rename"
    );
    assert!(deletes.is_empty(), "no deletes in this fixture");
}

/// Sources present in `previous` but not `new` are deletes, EXCEPT
/// the OLD side of a rename pair.
#[test]
fn compute_source_change_set_finds_deletes_excluding_rename_sources() {
    let mut prev = SiteHashes::new();
    prev.source_to_output
        .insert("existing.md".into(), "existing/index.html".into());
    prev.source_to_output
        .insert("gone-forever.md".into(), "gone-forever/index.html".into());
    prev.source_to_output
        .insert("renamed-from.md".into(), "renamed-from/index.html".into());

    let mut new = SiteHashes::new();
    new.source_to_output
        .insert("existing.md".into(), "existing/index.html".into());

    let pairs = [("renamed-from.md".to_string(), "renamed-to.md".to_string())];

    let SourceChanges { creates, deletes, .. } = compute_source_change_set(&new, &prev, &pairs);

    assert!(creates.is_empty(), "no creates in this fixture");
    assert_eq!(
        deletes,
        vec!["gone-forever.md".to_string()],
        "renamed-from.md must be excluded — it's the old side of a rename"
    );
}

/// Both sides of a rename are excluded simultaneously from creates and
/// deletes; unrelated creates and deletes still surface.
#[test]
fn compute_source_change_set_dedupes_rename_pair_from_both_sides() {
    let mut prev = SiteHashes::new();
    prev.source_to_output
        .insert("renamed-from.md".into(), "from/index.html".into());
    prev.source_to_output
        .insert("also-gone.md".into(), "also-gone/index.html".into());

    let mut new = SiteHashes::new();
    new.source_to_output
        .insert("renamed-to.md".into(), "to/index.html".into());
    new.source_to_output
        .insert("also-new.md".into(), "also-new/index.html".into());

    let pairs = [("renamed-from.md".to_string(), "renamed-to.md".to_string())];

    let SourceChanges { creates, deletes, .. } = compute_source_change_set(&new, &prev, &pairs);

    assert_eq!(creates, vec!["also-new.md".to_string()]);
    assert_eq!(deletes, vec!["also-gone.md".to_string()]);
}

/// When the two manifests are identical and there are no rename pairs,
/// both lists are empty.
#[test]
fn compute_source_change_set_returns_empty_for_no_changes() {
    let mut prev = SiteHashes::new();
    prev.source_to_output
        .insert("only-file.md".into(), "only-file/index.html".into());

    let mut new = SiteHashes::new();
    new.source_to_output
        .insert("only-file.md".into(), "only-file/index.html".into());

    let SourceChanges { creates, deletes, .. } = compute_source_change_set(&new, &prev, &[]);

    assert!(creates.is_empty());
    assert!(deletes.is_empty());
}

/// End-to-end wiring test: simulates the full rename flow without going
/// through the watcher or Tauri command harness. Verifies that:
///   1. `path_to_relative_key` produces source-relative paths matching
///      what `extract_rename_pairs` produces from a stitched watcher event.
///   2. `find_output_for_source` resolves the source paths to the
///      pretty-URL output paths in the manifest (the case for non-index
///      articles — the common case).
///   3. The deletion-suppression strips the rename-old output path so
///      the frontend's deletion-priority doesn't shadow the rename.
///   4. `moved_output_paths` is in OUTPUT domain so the frontend's direct
///      match against `currentPath` (also output-domain) succeeds.
#[test]
fn full_rename_flow_pretty_url_resolves_to_output_pair_and_suppresses_deletion() {
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let project_root = dir.path();
    let blog = project_root.join("blog");
    std::fs::create_dir(&blog).unwrap();
    let old = blog.join("old-post.md");
    let new = blog.join("new-post.md");
    std::fs::write(&old, "# Old Post").unwrap();

    // Apply the same path normalization the watcher's `extract_rename_pairs`
    // applies: compute relative keys for both sides (`old` before rename
    // so canonicalize() works; `new` after rename — the watcher actually
    // sees both paths post-rename, so canonicalize either falls through
    // to the raw path or, in the test, succeeds because we rename below).
    let old_rel = path_to_relative_key(project_root, &old).unwrap();
    let parent_rel = path_to_relative_key(project_root, new.parent().unwrap()).unwrap();
    let new_rel = format!(
        "{}/{}",
        parent_rel,
        new.file_name().unwrap().to_string_lossy()
    );
    std::fs::rename(&old, &new).unwrap();

    let pairs = [(old_rel, new_rel)];

    // Construct hashes simulating moss's PRETTY URL output (the common
    // case for non-index articles). This is what `previous_hashes.files`
    // and `new_hashes.files` actually look like in a real rebuild — see
    // `build/markdown/pipeline.rs` ("non-index
    // files get wrapped in a subdirectory: article.md → article/index.html").
    let mut prev = SiteHashes::new();
    prev.insert("blog/old-post/index.html".into(), "hash_x".into());
    let mut current = SiteHashes::new();
    current.insert("blog/new-post/index.html".into(), "hash_y".into());

    let event = build_rebuild_event_with_renames(&current, &prev, &pairs)
        .expect("event emits for a rename");

    // moved_output_paths is in OUTPUT domain (matches what extractPathFromUrl
    // normalizes the iframe URL to: /blog/old-post/ → blog/old-post/index.html).
    let renamed = event
        .moved_output_paths
        .expect("moved_output_paths populated");
    assert_eq!(renamed.len(), 1);
    assert_eq!(
        renamed[0],
        (
            "blog/old-post/index.html".into(),
            "blog/new-post/index.html".into()
        )
    );

    // deleted_paths does NOT include the rename-old output path. The
    // frontend's deletion-priority check would otherwise direct-match
    // and redirect home before reading moved_output_paths.
    let deleted = event.deleted_paths.unwrap_or_default();
    assert!(
        !deleted.iter().any(|p| p == "blog/old-post/index.html"),
        "rename-old output must be suppressed from deleted_paths, got {:?}",
        deleted
    );
}

// -----------------------------------------------------------------------
// extract_rename_pairs tests
//
// These tests synthesize the platform-specific events that
// `notify-debouncer-full` emits to validate moss's pair extraction.
// The crate itself stitches `Modify(Name(From))` + `Modify(Name(To))`
// into a single `Modify(Name(Both))` with `paths = [from, to]` (see
// module doc-comment for the platform table); these tests assume that
// contract and pin the moss-side handling. Cross-platform: the synthesized
// `DebouncedEvent` shape is identical on macOS, Linux, and Windows because
// the crate normalizes the stitched event to a single representation.
// -----------------------------------------------------------------------

use notify_debouncer_full::DebouncedEvent;

/// Helper: build a stitched `Modify(Name(Both))` event with two paths.
/// This matches the shape `notify-debouncer-full` emits after pairing
/// `From` + `To` events via the file-id cache (or via a platform-native
/// cookie/tracker when present).
fn synth_rename_both(from: &std::path::Path, to: &std::path::Path) -> DebouncedEvent {
    let event = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Name(
            notify::event::RenameMode::Both,
        )),
        paths: vec![from.to_path_buf(), to.to_path_buf()],
        attrs: Default::default(),
    };
    event.into()
}

/// Helper: build an UNpaired rename event (just `From` or just `To`).
/// Should NOT be extracted as a pair — that's what the debouncer's
/// stitching exists to prevent. If the debouncer fails to stitch (e.g.,
/// file-id cache miss), moss falls back to the existing manifest diff.
fn synth_rename_unpaired(
    path: &std::path::Path,
    mode: notify::event::RenameMode,
) -> DebouncedEvent {
    let event = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Name(mode)),
        paths: vec![path.to_path_buf()],
        attrs: Default::default(),
    };
    event.into()
}

/// Helper: build a content-change event (not a rename). Used to assert
/// that non-rename events don't accidentally surface as rename pairs.
fn synth_content_change(path: &std::path::Path) -> DebouncedEvent {
    let event = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Data(
            notify::event::DataChange::Content,
        )),
        paths: vec![path.to_path_buf()],
        attrs: Default::default(),
    };
    event.into()
}

/// The happy path: a single stitched rename event yields exactly one
/// `(from, to)` source-relative pair. The folder prefix is stripped.
///
/// On macOS, `tempfile::tempdir` returns `/var/folders/...` which
/// `canonicalize` resolves to `/private/var/folders/...`. So we
/// canonicalize the folder once and use the canonicalized path
/// throughout — matches the real watcher behavior (the watcher emits
/// already-canonicalized paths on macOS).
#[test]
fn extract_rename_pairs_yields_one_pair_for_stitched_event() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(folder.join("posts")).unwrap();
    let from = folder.join("posts/old.md");
    let to = folder.join("posts/new.md");
    std::fs::write(&to, "hello").unwrap();

    let ev = synth_rename_both(&from, &to);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        pairs[0],
        ("posts/old.md".to_string(), "posts/new.md".to_string())
    );
}

/// Notebook (.ipynb) renames go through the same code path; the watcher
/// emits the same `Modify(Name(Both))` shape regardless of extension.
/// (Resolving the pair to output paths is a different concern — handled
/// in `build_rebuild_event_with_renames`; notebooks may drop through if
/// `source_to_output` doesn't carry them yet.)
#[test]
fn extract_rename_pairs_handles_notebook_extension() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    let from = folder.join("analysis-old.ipynb");
    let to = folder.join("analysis-new.ipynb");
    std::fs::write(&to, "{}").unwrap();

    let ev = synth_rename_both(&from, &to);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        pairs[0],
        (
            "analysis-old.ipynb".to_string(),
            "analysis-new.ipynb".to_string()
        )
    );
}

/// Asset (.jpg/.png/etc.) renames behave the same as markdown/notebook —
/// the watcher doesn't care about the extension; the pairing is by
/// inode/file-id.
#[test]
fn extract_rename_pairs_handles_asset_extension() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(folder.join("images")).unwrap();
    let from = folder.join("images/old.jpg");
    let to = folder.join("images/new.jpg");
    std::fs::write(&to, &[0xff, 0xd8, 0xff]).unwrap(); // valid JPEG header

    let ev = synth_rename_both(&from, &to);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        pairs[0],
        ("images/old.jpg".to_string(), "images/new.jpg".to_string())
    );
}

/// Unpaired `Modify(Name(From))` (debouncer couldn't stitch — file-id
/// cache miss, race with rapid create-then-delete, …) must NOT emit a
/// rename pair. The manifest diff still surfaces the deletion as
/// `deleted_paths` so the iframe redirects home — pre-fix fallback.
#[test]
fn extract_rename_pairs_skips_unstitched_from_event() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let path = folder.join("orphan.md");

    let ev = synth_rename_unpaired(&path, notify::event::RenameMode::From);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(
        pairs.len(),
        0,
        "unpaired From event must not produce a pair"
    );
}

/// Unpaired `Modify(Name(To))` (file moved IN from outside the watched
/// tree) must NOT emit a rename pair — there's no `from` inside the
/// project; it's effectively a Create from moss's perspective.
#[test]
fn extract_rename_pairs_skips_unstitched_to_event() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let path = folder.join("arrived.md");
    std::fs::write(&path, "x").unwrap();

    let ev = synth_rename_unpaired(&path, notify::event::RenameMode::To);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 0, "unpaired To event must not produce a pair");
}

/// Non-rename events (content changes, creates, removes) must not
/// accidentally fall into the rename pair extractor.
#[test]
fn extract_rename_pairs_ignores_non_rename_events() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let path = folder.join("post.md");
    std::fs::write(&path, "x").unwrap();

    let ev = synth_content_change(&path);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 0, "content change is not a rename pair");
}

/// Multiple stitched renames in one batch each produce a pair, in
/// arrival order. The frontend iterates `moved_output_paths` in order and
/// applies the first match; preserving order keeps the
/// `a→b then c→a` collision case deterministic (see
/// `build_rebuild_event_handles_two_rename_collision_in_one_debounce`).
#[test]
fn extract_rename_pairs_preserves_batch_order() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    let from1 = folder.join("a.md");
    let to1 = folder.join("b.md");
    let from2 = folder.join("c.md");
    let to2 = folder.join("d.md");
    std::fs::write(&to1, "x").unwrap();
    std::fs::write(&to2, "x").unwrap();

    let ev1 = synth_rename_both(&from1, &to1);
    let ev2 = synth_rename_both(&from2, &to2);
    let events = vec![&ev1, &ev2];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[0].0, "a.md");
    assert_eq!(pairs[0].1, "b.md");
    assert_eq!(pairs[1].0, "c.md");
    assert_eq!(pairs[1].1, "d.md");
}

/// A `Modify(Name(Both))` event with the wrong shape (e.g., only one
/// path because of a buggy backend) is skipped, not extracted. This
/// keeps the function defensive without panicking.
#[test]
fn extract_rename_pairs_skips_malformed_both_event() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let path = folder.join("malformed.md");

    // Synthesize a Both event with only one path — the debouncer should
    // never emit this, but we defend against it.
    let event = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Name(
            notify::event::RenameMode::Both,
        )),
        paths: vec![path.to_path_buf()],
        attrs: Default::default(),
    };
    let ev: DebouncedEvent = event.into();
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 0, "Both event with len != 2 must be skipped");
}

/// Pins moss's contract on the canonical post-stitching shape that
/// `notify-debouncer-full` emits regardless of source platform:
///   - macOS: FSEvents `From` + `To` pair, matched by file-id cache.
///   - Linux: inotify `IN_MOVED_FROM` + `IN_MOVED_TO` cookie pair.
///   - Windows: `FILE_ACTION_RENAMED_OLD_NAME` + `_NEW_NAME` sequence.
/// All three surface to moss as the same `Modify(Name(Both))`
/// `DebouncedEvent`. Upstream's stitching itself is tested by the
/// crate; this test only pins moss-side extraction.
#[test]
fn extract_rename_pairs_handles_canonical_stitched_event() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    let from = folder.join("cross-platform-old.md");
    let to = folder.join("cross-platform-new.md");
    std::fs::write(&to, "x").unwrap();

    let ev = synth_rename_both(&from, &to);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        pairs[0],
        (
            "cross-platform-old.md".to_string(),
            "cross-platform-new.md".to_string()
        )
    );
}

/// End-to-end: a rebuild with one FS rename, one create, and one delete
/// produces a FileChangeEvent whose three source-domain fields each
/// carry exactly the right entries, deduped against the rename.
#[test]
fn build_rebuild_event_populates_source_domain_fields_with_dedup() {
    let pairs = [("blog/foo.md".to_string(), "blog/bar.md".to_string())];

    let mut prev = SiteHashes::new();
    prev.insert("blog/foo/index.html".into(), "hash_foo".into());
    prev.insert("gone-elsewhere/index.html".into(), "hash_gone".into());
    prev.source_to_output
        .insert("blog/foo.md".into(), "blog/foo/index.html".into());
    prev.source_to_output.insert(
        "gone-elsewhere.md".into(),
        "gone-elsewhere/index.html".into(),
    );

    let mut new = SiteHashes::new();
    new.insert("blog/bar/index.html".into(), "hash_bar".into());
    new.insert("brand-new/index.html".into(), "hash_brand".into());
    new.source_to_output
        .insert("blog/bar.md".into(), "blog/bar/index.html".into());
    new.source_to_output
        .insert("brand-new.md".into(), "brand-new/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event emits");

    assert_eq!(
        event.source_renames.as_deref(),
        Some(&[("blog/foo.md".to_string(), "blog/bar.md".to_string())][..]),
        "source_renames echoes the input rename pairs verbatim",
    );
    assert_eq!(
        event.source_creates.as_deref(),
        Some(&["brand-new.md".to_string()][..]),
        "source_creates excludes blog/bar.md (it's the new side of a rename)",
    );
    assert_eq!(
        event.source_deletes.as_deref(),
        Some(&["gone-elsewhere.md".to_string()][..]),
        "source_deletes excludes blog/foo.md (it's the old side of a rename)",
    );
}

/// When there are no source-domain changes (and no FS rename), the three
/// source-domain fields are None — matching the existing convention for
/// output-domain fields (Some(non_empty) or None, never Some(empty)).
#[test]
fn build_rebuild_event_leaves_source_domain_fields_none_when_unchanged() {
    let pairs: [(String, String); 0] = [];

    let mut prev = SiteHashes::new();
    prev.insert("only/index.html".into(), "hash_a".into());
    prev.source_to_output
        .insert("only.md".into(), "only/index.html".into());

    let mut new = SiteHashes::new();
    new.insert("only/index.html".into(), "hash_b".into()); // content changed, URL same
    new.source_to_output
        .insert("only.md".into(), "only/index.html".into());

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs)
        .expect("event emits for content change");

    assert!(event.source_creates.is_none(), "no creates");
    assert!(event.source_deletes.is_none(), "no deletes");
    assert!(event.source_renames.is_none(), "no renames");
}

fn page_hash(hash: &str) -> SourceMetadata {
    SourceMetadata { hash: hash.into(), ..Default::default() }
}

/// `modified_paths` names the page sources whose bytes moved — a slot file
/// (`footer.md`, a page source with no output of its own) included — and the
/// event emits for them even when no output changed: an edit that renders
/// identically (a blank line added in another app) leaves the preview nothing
/// to refresh, but the editor holding that file still has to reload it, or
/// its next autosave writes the old text back.
///
/// An asset is not named. This snapshot's asset hashes are refreshed by the
/// background asset walk after it is taken, so an asset edit would surface a
/// rebuild late — a claim about the wrong build.
#[test]
fn modified_paths_names_edited_page_sources_even_when_no_output_changed() {
    let mut prev = SiteHashes::new();
    prev.insert("post/index.html".into(), "100644:same-output".into());
    prev.source_to_output.insert("post.md".into(), "post/index.html".into());
    prev.sources.insert("post.md".into(), page_hash("v1"));
    prev.sources.insert("footer.md".into(), page_hash("f1"));
    prev.sources.insert("untouched.md".into(), page_hash("u"));
    prev.sources.insert("photo.jpg".into(), page_hash("p1"));

    let mut new = prev.clone();
    new.sources.insert("post.md".into(), page_hash("v2"));
    new.sources.insert("footer.md".into(), page_hash("f2"));
    new.sources.insert("photo.jpg".into(), page_hash("p2"));

    let event = build_rebuild_event_with_renames(&new, &prev, &[])
        .expect("an edited source must emit even with no output change");
    assert_eq!(
        event.modified_paths,
        Some(vec!["footer.md".to_string(), "post.md".to_string()]),
    );
    assert!(event.changed_output_files.is_none(), "the output really was identical");
}

/// The closed set of vault-config/theme keys — `.moss/config.toml`,
/// `.moss/places.toml`, `.moss/theme/style.css` — rides the same
/// modified-diff a page does, because all three are registered synchronously
/// (`manifest::is_reload_tracked_source_key`). An ordinary passthrough
/// asset elsewhere in the vault with the same `.css` extension is NOT
/// included: it is hashed by the deferred asset walk, not synchronously, so
/// admitting it here would be the exact staleness `is_page_source_key`'s
/// doc comment warns about for images.
#[test]
fn modified_paths_names_an_edited_config_toml_places_toml_and_theme_css() {
    use crate::build::manifest::{CONFIG_TOML_SOURCE_KEY, PLACES_TOML_SOURCE_KEY, USER_CSS_SOURCE_KEY};

    let mut prev = SiteHashes::new();
    prev.sources.insert("post.md".into(), page_hash("v1"));
    prev.sources.insert(CONFIG_TOML_SOURCE_KEY.into(), page_hash("cfg1"));
    prev.sources.insert(PLACES_TOML_SOURCE_KEY.into(), page_hash("places1"));
    prev.sources.insert(USER_CSS_SOURCE_KEY.into(), page_hash("css1"));
    prev.sources.insert("assets/site.css".into(), page_hash("asset-css1"));

    let mut new = prev.clone();
    new.sources.insert("post.md".into(), page_hash("v2"));
    new.sources.insert(CONFIG_TOML_SOURCE_KEY.into(), page_hash("cfg2"));
    new.sources.insert(PLACES_TOML_SOURCE_KEY.into(), page_hash("places2"));
    new.sources.insert(USER_CSS_SOURCE_KEY.into(), page_hash("css2"));
    new.sources.insert("assets/site.css".into(), page_hash("asset-css2"));

    let event = build_rebuild_event_with_renames(&new, &prev, &[])
        .expect("edited sources must emit");
    let mut modified = event.modified_paths.expect("modified_paths must be set");
    modified.sort();
    assert_eq!(
        modified,
        vec![
            CONFIG_TOML_SOURCE_KEY.to_string(),
            PLACES_TOML_SOURCE_KEY.to_string(),
            USER_CSS_SOURCE_KEY.to_string(),
            "post.md".to_string(),
        ],
        "config.toml, places.toml and the theme css join a page, but a passthrough asset css does not",
    );
}

/// Each source change lands in exactly one source-domain field. A page
/// deleted in an earlier rebuild keeps its hash in the source cache, so when a
/// file of the same name comes back — recreated, or renamed onto — its hash
/// reads as "moved"; but `source_creates` / `source_renames` already name it.
#[test]
fn a_page_returning_to_a_cached_path_is_a_create_or_rename_not_a_modification() {
    let mut prev = SiteHashes::new();
    prev.sources.insert("back.md".into(), page_hash("before-deletion"));
    prev.sources.insert("onto.md".into(), page_hash("before-deletion"));
    prev.source_to_output.insert("from.md".into(), "from/index.html".into());

    let mut new = SiteHashes::new();
    new.source_to_output.insert("back.md".into(), "back/index.html".into());
    new.sources.insert("back.md".into(), page_hash("recreated"));
    new.source_to_output.insert("onto.md".into(), "onto/index.html".into());
    new.sources.insert("onto.md".into(), page_hash("renamed-here"));
    let pairs = [("from.md".to_string(), "onto.md".to_string())];

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("a create emits");
    assert_eq!(event.source_creates, Some(vec!["back.md".to_string()]));
    assert!(event.modified_paths.is_none(), "{:?}", event.modified_paths);
}

/// The real producer, end to end: two builds of a vault on disk, the page
/// rewritten between them the way another app writes it, and the second
/// build triggered the way the watcher triggers it (`ContentOnly`, so the
/// untouched page is carried forward rather than re-read). The event built
/// from the two builds' own stashes must name exactly the edited page, in
/// the project-relative form the editor's file registry is keyed by. A
/// hand-built manifest cannot show that a real rebuild records the new hash.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_rewritten_on_disk_between_two_real_builds_is_in_modified_paths() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    /// The stash is recorded before `run_pipeline` returns; the seal tail that
    /// persists `hashes.json` — the next build's carry-forward — is detached.
    async fn wait_for_seal(folder: &str, page: &str, stashed: &SiteHashes) {
        let want = stashed.sources.get(page).map(|m| m.hash.clone());
        for _ in 0..1500 {
            if load_previous_hashes(folder).sources.get(page).map(|m| m.hash.clone()) == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the seal tail never persisted the build's manifest");
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    // Not `TempDir::new_in`: its `.tmp…` name is a hidden directory, and the
    // scan skips hidden paths, so the vault would build as empty.
    let tmp = tempfile::Builder::new().prefix("modified-paths-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(folder.join("notes")).unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    let page = "notes/片段.md";
    std::fs::write(folder.join(page), "# Clip\n\nwritten in moss\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let cell = crate::moss_paths::Served::test_cell(PathBuf::new());
    let build = |trigger: BuildTrigger| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                site_dir: Some(cell.clone()),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let stash = || crate::system::build_records::records().content_hashes(&folder_key);

    build(BuildTrigger::Full).await.expect("build 1");
    let before = stash().expect("build 1 stashes its hashes");
    wait_for_seal(&folder_key, page, &before).await;

    std::fs::write(folder.join(page), "# Clip\n\nwritten in moss\n\nand then in another app\n").unwrap();
    build(BuildTrigger::ContentOnly(vec![folder.join(page)])).await.expect("build 2");
    let after = stash().expect("build 2 stashes its hashes");
    wait_for_seal(&folder_key, page, &after).await;

    let event = build_rebuild_event_with_renames(&after, &before, &[])
        .expect("an edit on disk emits a rebuild event");
    assert_eq!(event.modified_paths, Some(vec![page.to_string()]));
}

/// A save that lands after the build read the page, and before the build
/// stashed its hashes, is built next: the stash holds the hash of the bytes
/// the render read, so a request for the page is admitted rather than gated,
/// and the next build shows the later text. The two texts are the same length,
/// so only the stat and the hash can tell them apart.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_between_the_builds_read_and_its_stash_is_built() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("save-in-window-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    let page = folder.join("note.md");
    std::fs::write(&page, "# Note\n\nfirst\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let build = |trigger: BuildTrigger| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let served = || std::fs::read_to_string(crate::moss_paths::MossPaths::new(&folder).staging_dir().join("note/index.html")).unwrap();
    let edit = || BuildTrigger::ContentOnly(vec![page.clone()]);

    build(BuildTrigger::Full).await.expect("build 1");
    std::fs::write(&page, "# Note\n\nsecond\n").unwrap();
    let p = page.clone();
    crate::build::render::blocking::AFTER_THE_READS.lock().unwrap_or_else(|e| e.into_inner()).push((root.path().to_path_buf(), Box::new(move || {
        std::fs::write(&p, "# Note\n\nthird!\n").unwrap();
    })));
    build(edit()).await.expect("build 2");
    assert!(crate::build::render::blocking::AFTER_THE_READS.lock().unwrap_or_else(|e| e.into_inner()).iter().all(|(f, _)| f != root.path()), "the second save landed inside build 2");
    assert!(served().contains("second"), "build 2 shows the text it read");
    let stash = crate::system::build_records::records().content_hashes(&folder_key).expect("build 2 stashed its hashes");
    let read = crate::build::render::blocking::source_metadata(None, b"# Note\n\nsecond\n").hash;
    assert_eq!(stash.sources.get("note.md").map(|m| m.hash.clone()), Some(read), "the stash holds the hash of the bytes build 2 read");

    let request = crate::ops::watch::worker::RebuildRequest { rename_pairs: Vec::new(), trigger: edit(), gate_paths: Some(vec![page.clone()]), reason: None };
    assert!(request.gate_admits(&folder_key, "test").await, "the second save is admitted, not gated");
    build(edit()).await.expect("build 3");
    crate::system::build_records::records().forget_content_hashes(&folder_key);
    assert!(served().contains("third!"), "the next build shows the second save");
}

/// A rebuild tells the preview what changed from inside the pipeline, the
/// moment it shows the render: `FileChanged` names the edited page and
/// the render's number, and arrives before the build reports "complete" (the
/// rest of the build — search, map assets, the media dispatch — comes after).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_watch_rebuild_sends_file_changed_when_it_shows_the_render() {
    use crate::build::progress::PipelineEvent;
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    #[derive(Default)]
    struct Heard(std::sync::Mutex<Vec<PipelineEvent>>);
    impl crate::build::ports::reporter::BuildReporter for Heard {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
        fn wants_tier1(&self) -> bool {
            true
        }
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("refresh-at-show-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    std::fs::write(folder.join("note.md"), "# Note\n\nfirst\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let build = |trigger: BuildTrigger, heard: std::sync::Arc<Heard>| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: heard.clone(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                events: heard,
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };

    build(BuildTrigger::Full, std::sync::Arc::new(Heard::default())).await.expect("build 1");

    std::fs::write(folder.join("note.md"), "# Note\n\nsecond\n").unwrap();
    let heard = std::sync::Arc::new(Heard::default());
    build(BuildTrigger::ContentOnly(vec![folder.join("note.md")]), heard.clone())
        .await
        .expect("build 2");

    let events = heard.0.lock().unwrap().clone();
    let complete = events.iter().position(|e| matches!(e, PipelineEvent::Progress { step, .. } if step == "complete"))
        .expect("the build reports complete");
    let changed: Vec<_> = events.iter().enumerate().filter_map(|(i, e)| match e {
        PipelineEvent::FileChanged(fc) => Some((i, fc.clone())),
        _ => None,
    }).collect();
    assert!(!changed.is_empty(), "a watch rebuild sends FileChanged: {events:?}");
    let (at, event) = &changed[0];
    assert_eq!(event.modified_paths, Some(vec!["note.md".to_string()]));
    assert!(
        event.changed_output_files.as_ref().is_some_and(|f| f.iter().any(|p| p.starts_with("note"))),
        "{event:?}"
    );
    assert!(event.render_seq.is_some(), "the event carries the render it shows");
    assert!(*at < complete, "FileChanged is sent when the render is shown, before \"complete\": {events:?}");
}

/// A root page renamed after a preview build's walk listed it and before the
/// build read it: that build gives way instead of announcing the page deleted,
/// and the next build announces a move, so the preview follows the page
/// instead of going home.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_renamed_between_a_builds_walk_and_its_read_is_announced_as_a_move() {
    rename_between_walk_and_read(true).await;
}

/// The same when the watcher reports the rename only after that build has
/// ended, as macOS's file events often do: the build must not wait on the
/// report to walk again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rename_the_watcher_reports_after_the_build_is_still_announced_as_a_move() {
    rename_between_walk_and_read(false).await;
}

async fn rename_between_walk_and_read(watcher_reports_first: bool) {
    use crate::build::cloud_readiness::storage::TestHold;
    use crate::build::progress::PipelineEvent;
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    #[derive(Default)]
    struct Heard(std::sync::Mutex<Vec<PipelineEvent>>);
    impl crate::build::ports::reporter::BuildReporter for Heard {
        fn report(&self, event: &PipelineEvent) {
            self.0.lock().unwrap().push(event.clone());
        }
        fn wants_tier1(&self) -> bool {
            true
        }
    }
    impl Heard {
        fn changes(&self) -> Vec<crate::types::events::FileChangeEvent> {
            self.0.lock().unwrap().iter().filter_map(|e| match e {
                PipelineEvent::FileChanged(fc) => Some(fc.clone()),
                _ => None,
            }).collect()
        }
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("rename-mid-build-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\n[About](about.md)\n").unwrap();
    std::fs::write(folder.join("about.md"), "# About\n\nAbout the garden\n").unwrap();
    std::fs::create_dir(folder.join("notes")).unwrap();
    std::fs::write(folder.join("notes/zebra.md"), "# Zebra\n").unwrap();
    let folder_key = folder.to_string_lossy().into_owned();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let build = |heard: std::sync::Arc<Heard>| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: heard.clone(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                events: heard,
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger: BuildTrigger::Full, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };

    build(std::sync::Arc::new(Heard::default())).await.expect("the build the preview shows");
    let worker = crate::ops::watch::worker::register(&folder_key);

    // Held inside a subfolder, which the walk lists after the whole root and
    // before any read: about.md is in its listing, about-us.md is not.
    let hold = std::sync::Arc::new(TestHold::install(&folder, &folder.join("notes/zebra.md")));
    let mid = std::sync::Arc::new(Heard::default());
    let in_flight = tokio::spawn(build(mid.clone()));
    let waiting = hold.clone();
    let reached = tokio::task::spawn_blocking(move || waiting.reached(std::time::Duration::from_secs(30))).await.unwrap();
    assert!(reached.is_some(), "the build's walk stops in notes/");
    std::fs::rename(folder.join("about.md"), folder.join("about-us.md")).unwrap();
    if watcher_reports_first {
        worker.enqueue(crate::ops::watch::worker::RebuildRequest::full());
    }
    hold.release();
    in_flight.await.unwrap().expect("the build in flight");
    assert!(
        !mid.changes().iter().any(|fc| fc.source_deletes.as_ref().is_some_and(|d| d.iter().any(|p| p == "about.md"))),
        "the build that lost about.md mid-build does not announce it deleted: {:?}", mid.changes()
    );

    assert!(worker.take().is_some(), "a build is queued to walk the folder again");
    let next = std::sync::Arc::new(Heard::default());
    build(next.clone()).await.expect("the queued build");
    crate::ops::watch::worker::deregister(&folder_key, &worker);
    assert!(
        next.changes().iter().any(|fc| fc.source_renames.as_ref()
            .is_some_and(|r| r.contains(&("about.md".to_string(), "about-us.md".to_string())))),
        "the queued build announces about.md moved to about-us.md: {:?}", next.changes()
    );
}

/// Each changed key reaches the client once, in the event sent when its new
/// bytes become servable. One save changes a page and a stylesheet the asset
/// walk copies: the show's event names the page and not the stylesheet, whose
/// bytes are not copied yet; the seal tail's names the stylesheet and not the
/// page, with the shown render's number.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_changed_key_is_announced_once_when_its_bytes_become_servable() {
    announce_one_save(false).await;
}

/// The same save while the place list waits in the cloud: the seal withholds
/// the generation, but the preview still serves this render from staging, so
/// the tail still names the stylesheet.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_withheld_seal_still_announces_what_the_preview_serves() {
    announce_one_save(true).await;
}

async fn announce_one_save(evict_another_page: bool) {
    use crate::build::progress::PipelineEvent;
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    #[derive(Default)]
    struct Heard(std::sync::Mutex<Vec<crate::types::events::FileChangeEvent>>);
    impl crate::build::ports::reporter::BuildReporter for Heard {
        fn report(&self, event: &PipelineEvent) {
            if let PipelineEvent::FileChanged(e) = event {
                self.0.lock().unwrap().push(e.clone());
            }
        }
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("refresh-once-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(folder.join("notes")).unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    std::fs::write(folder.join("note.md"), "# Note\n\nfirst\n").unwrap();
    std::fs::write(folder.join("notes/handout.css"), "p { color: red }\n").unwrap();
    std::fs::create_dir_all(folder.join(".moss")).unwrap();
    std::fs::write(folder.join(".moss/places.toml"), "").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let mp = crate::moss_paths::MossPaths::new(&folder);
    // The session the seal asks about when it reveals a render.
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let heard = std::sync::Arc::new(Heard::default());
    let build = || {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                events: heard.clone(),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger: BuildTrigger::Full, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let names = |e: &crate::types::events::FileChangeEvent, key: &str| e.changed_output_files.as_ref().is_some_and(|f| f.iter().any(|p| p == key));
    let names_note = |e: &crate::types::events::FileChangeEvent| e.changed_output_files.as_ref().is_some_and(|f| f.iter().any(|p| p.starts_with("note") && !p.starts_with("notes/") && p.ends_with(".html")));
    let wait_for_tail = |key: &'static str, skip: usize| {
        let heard = heard.clone();
        async move {
            for _ in 0..1500 {
                if let Some(e) = heard.0.lock().unwrap().iter().skip(skip).find(|e| names(e, key)) {
                    return e.clone();
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            panic!("no event named {key}: {:?}", heard.0.lock().unwrap());
        }
    };
    let sealed_css = |hash_of: &str| load_previous_hashes(&folder_key).files.get("notes/handout.css").is_some_and(|h| h != hash_of);

    build().await.expect("build 1");
    for _ in 0..1500 {
        if sealed_css("") { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(sealed_css(""), "build 1's seal persisted the stylesheet");
    let first_css = load_previous_hashes(&folder_key).files.get("notes/handout.css").cloned();
    heard.0.lock().unwrap().clear();

    if evict_another_page {
        session.set_preview_requirement("/note/".into(), crate::system::folder_session::PreviewSource::File("note.md".into())).unwrap();
        std::fs::remove_file(folder.join(".moss/places.toml")).unwrap();
        std::fs::write(folder.join(".moss/.places.toml.icloud"), "").unwrap();
    }
    std::fs::write(folder.join("note.md"), "# Note\n\nsecond\n").unwrap();
    std::fs::write(folder.join("notes/handout.css"), "p { color: blue }\n").unwrap();
    build().await.expect("build 2");
    if evict_another_page {
        // The place list the page does not draw is still in the cloud: shown
        // now or revealed by the seal once its stylesheets are in staging, the
        // render reaches the preview, and so must its late stylesheet.
        let late = wait_for_tail("notes/handout.css", 0).await;
        assert!(late.render_seq.is_some(), "{late:?}");
        assert!(heard.0.lock().unwrap().iter().any(names_note), "the page reached the preview: {:?}", heard.0.lock().unwrap());
        let kept = load_previous_hashes(&folder_key).files.get("notes/handout.css").cloned();
        assert_eq!(kept, first_css, "the seal withheld build 2, so hashes.json keeps build 1's stylesheet");
        return;
    }
    let show = heard.0.lock().unwrap().first().cloned().expect("the show sends an event");
    assert!(names_note(&show), "the show names the page it wrote: {show:?}");
    assert!(!names(&show, "notes/handout.css"), "the show leaves the stylesheet, not copied yet, to the tail: {show:?}");
    let tail = wait_for_tail("notes/handout.css", 1).await;
    assert!(!names_note(&tail), "the tail does not name the page the show announced: {tail:?}");
    assert_eq!(tail.render_seq, show.render_seq, "the tail carries the shown render's number");
}

/// A PDF opened in the editor before any build has sealed has no address yet,
/// so the editor asks again at each `FileChanged`: one must come once the
/// address can be read, though nothing after the show changed a page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_seal_tells_the_editor_when_a_pdf_has_its_address() {
    use crate::build::progress::PipelineEvent;
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    /// The answer the editor would get at each `FileChanged`.
    struct AsksAgain(std::path::PathBuf, std::sync::Mutex<Vec<Option<String>>>);
    impl crate::build::ports::reporter::BuildReporter for AsksAgain {
        fn report(&self, event: &PipelineEvent) {
            if let PipelineEvent::FileChanged(_) = event {
                let address = crate::ops::watch::sweep::walk::read_baseline_from_disk(&self.0)
                    .and_then(|hashes| crate::editor::resolve::links::resolve_asset_url_inner("doc.pdf", &hashes, &Default::default()));
                self.1.lock().unwrap().push(address);
            }
        }
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("first-seal-pdf-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\n![[doc.pdf]]\n").unwrap();
    std::fs::write(folder.join("doc.pdf"), b"%PDF-1.4\n%%EOF\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let mut services = crate::types::services::BuildServices::headless();
    services.session = Some(crate::system::folder_session::FolderSession::new(folder.clone()));
    let editor = std::sync::Arc::new(AsksAgain(folder.clone(), Default::default()));
    run_pipeline(PipelineConfig {
        root,
        progress: crate::build::null_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::build::ports::host::HostPorts {
            events: editor.clone(),
            spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
            services,
            ..crate::build::ports::host::test_host_ports()
        },
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build: false,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    })
    .await
    .expect("build 1");

    // The seal stashes its hashes after its last event, so the events are all in by then.
    let sealed = || crate::system::build_records::records().content_hashes(&folder_key).is_some_and(|h| h.files.contains_key("doc.pdf"));
    for _ in 0..1500 {
        if sealed() { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(sealed(), "premise: the seal finished");
    let answers = editor.1.lock().unwrap().clone();
    assert_eq!(answers.last(), Some(&Some("/doc.pdf".to_string())), "the answers at each FileChanged: {answers:?}");
}

/// Same producer as the page test above, for `.moss/theme/style.css` — the
/// vault-editable theme override, read synchronously in
/// `render::blocking::generate_blocking_content` rather than through the
/// deferred asset walk (see `manifest::is_reload_tracked_source_key`). An
/// editor with the file open must learn about an in-place edit the same way
/// it does for a page; before this fix the css half of `sources` was never
/// diffed at all, so `modified_paths` stayed empty across both builds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_theme_css_file_rewritten_on_disk_between_two_real_builds_is_in_modified_paths() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use crate::build::manifest::USER_CSS_SOURCE_KEY;

    async fn wait_for_seal(folder: &str, key: &str, stashed: &SiteHashes) {
        let want = stashed.sources.get(key).map(|m| m.hash.clone());
        for _ in 0..1500 {
            if load_previous_hashes(folder).sources.get(key).map(|m| m.hash.clone()) == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the seal tail never persisted the build's manifest");
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("modified-paths-css-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(folder.join(".moss").join("theme")).unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    let css_path = folder.join(".moss").join("theme").join("style.css");
    std::fs::write(&css_path, "@font-face { src: url(f.woff2); }\nbody { color: black; }\n").unwrap();
    let font_path = folder.join(".moss").join("theme").join("f.woff2");
    std::fs::write(&font_path, b"font one").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let cell = crate::moss_paths::Served::test_cell(PathBuf::new());
    let build = |trigger: BuildTrigger| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                site_dir: Some(cell.clone()),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let stash = || crate::system::build_records::records().content_hashes(&folder_key);

    build(BuildTrigger::Full).await.expect("build 1");
    let before = stash().expect("build 1 stashes its hashes");
    wait_for_seal(&folder_key, USER_CSS_SOURCE_KEY, &before).await;

    std::fs::write(&css_path, "@font-face { src: url(f.woff2); }\nbody { color: midnightblue; }\n").unwrap();
    build(BuildTrigger::ContentOnly(vec![css_path.clone()])).await.expect("build 2");
    let after = stash().expect("build 2 stashes its hashes");
    wait_for_seal(&folder_key, USER_CSS_SOURCE_KEY, &after).await;

    let event = build_rebuild_event_with_renames(&after.clone(), &before, &[])
        .expect("a style.css edit on disk emits a rebuild event");
    assert_eq!(event.modified_paths, Some(vec![USER_CSS_SOURCE_KEY.to_string()]));

    // A font the stylesheet points at changes the stylesheet's address while
    // `style.css` is untouched; the preview must still be told.
    std::fs::write(&font_path, b"font two").unwrap();
    build(BuildTrigger::ContentOnly(vec![font_path.clone()])).await.expect("build 3");
    let third = stash().expect("build 3 stashes its hashes");
    wait_for_seal(&folder_key, USER_CSS_SOURCE_KEY, &third).await;

    let event = build_rebuild_event_with_renames(&third, &after, &[])
        .expect("a font edit emits a rebuild event");
    assert_eq!(event.modified_paths, Some(vec![USER_CSS_SOURCE_KEY.to_string()]));
}

/// Same producer again, for `.moss/places.toml` — the hand-edited gazetteer,
/// registered from `build_inner` (`pipeline.rs`) rather than from
/// `generate_blocking_content`: `load_gazetteer` runs, and `pending` exists,
/// before that function is even called. A hand-built manifest could pin the
/// diff rule but not that this second, separate registration site actually
/// runs — only a real rebuild proves that.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_places_toml_file_rewritten_on_disk_between_two_real_builds_is_in_modified_paths() {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use crate::build::manifest::PLACES_TOML_SOURCE_KEY;

    async fn wait_for_seal(folder: &str, key: &str, stashed: &SiteHashes) {
        let want = stashed.sources.get(key).map(|m| m.hash.clone());
        for _ in 0..1500 {
            if load_previous_hashes(folder).sources.get(key).map(|m| m.hash.clone()) == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the seal tail never persisted the build's manifest");
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("modified-paths-places-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(folder.join(".moss")).unwrap();
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    let places_path = folder.join(".moss").join("places.toml");
    std::fs::write(&places_path, "[\"Kyoto\"]\nlat = 35.0116\nlng = 135.7681\nprecision = \"city\"\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let folder_key = root.as_str().to_string();
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&crate::moss_paths::MossPaths::new(&folder));
    let cell = crate::moss_paths::Served::test_cell(PathBuf::new());
    let build = |trigger: BuildTrigger| {
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                site_dir: Some(cell.clone()),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        })
    };
    let stash = || crate::system::build_records::records().content_hashes(&folder_key);

    build(BuildTrigger::Full).await.expect("build 1");
    let before = stash().expect("build 1 stashes its hashes");
    wait_for_seal(&folder_key, PLACES_TOML_SOURCE_KEY, &before).await;

    std::fs::write(&places_path, "[\"Kyoto\"]\nlat = 35.02\nlng = 135.77\nprecision = \"city\"\n").unwrap();
    build(BuildTrigger::ContentOnly(vec![places_path.clone()])).await.expect("build 2");
    let after = stash().expect("build 2 stashes its hashes");
    wait_for_seal(&folder_key, PLACES_TOML_SOURCE_KEY, &after).await;

    let event = build_rebuild_event_with_renames(&after, &before, &[])
        .expect("a places.toml edit on disk emits a rebuild event");
    assert_eq!(event.modified_paths, Some(vec![PLACES_TOML_SOURCE_KEY.to_string()]));
}

/// Paths outside the watched folder are skipped (returns None from
/// `path_to_relative_key`). A rename pair where one side escapes the
/// folder cannot be expressed in the source-domain pair format —
/// drop it rather than emit a malformed pair.
#[test]
fn extract_rename_pairs_skips_paths_outside_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    let other = tempfile::tempdir().unwrap();
    let from = folder.join("inside.md");
    let to = other.path().join("outside.md");
    std::fs::write(&to, "x").unwrap();

    let ev = synth_rename_both(&from, &to);
    let events = vec![&ev];
    let pairs = extract_rename_pairs(&events, folder.to_str().unwrap());
    assert_eq!(
        pairs.len(),
        0,
        "pair with one side outside folder must be dropped"
    );
}

#[test]
fn windows_backslash_moss_cache_is_not_watchable() {
    // The runaway-rebuild bug: on Windows the watcher receives backslash paths,
    // so the `/.moss/` gate misses and `.moss\cache` (auto-managed) is wrongly
    // treated as watchable — moss's own cache writes then retrigger the build
    // in an infinite loop. After normalization it must be rejected.
    let root = Path::new(r"C:\site");
    assert!(!path_is_watchable(root, Path::new(r"C:\site\.moss\cache\thumb.jpg")));
    assert!(!path_passes_filter(root, Path::new(r"C:\site\.moss\cache\thumb.jpg")));
    // node_modules under a backslash path must also be rejected.
    assert!(!path_is_watchable(root, Path::new(r"C:\site\node_modules\pkg\index.js")));
}

#[test]
fn windows_backslash_user_files_are_watchable() {
    // User-editable .moss files and content survive the normalized gate.
    let root = Path::new(r"C:\site");
    assert!(path_is_watchable(root, Path::new(r"C:\site\.moss\theme\style.css")));
    assert!(path_is_watchable(root, Path::new(r"C:\site\post.md")));
    assert!(path_passes_filter(root, Path::new(r"C:\site\.moss\theme\style.css")));
}

// ── source_asset_request_paths ────────────────────────────────────────────
//
// Reproduces the stale-editor-resolution bug (2026-08-14 folded-in bug): an
// external Finder move of a FOLDER of assets, or of a non-image asset,
// produced NO SourceAssetChanged (the old pass required an image extension on
// the event path), so the editor's reference resolver never revalidated when
// the follow-up rebuild's FileChanged was gated out or diff-suppressed.

/// The root as the caller holds it, not canonicalized (a temp dir under
/// macOS's `/var` symlink), still yields the request path; a path outside the
/// root yields none; a multi-folder Unicode path keeps every segment.
#[test]
fn source_asset_request_paths_resolve_against_the_root_as_given() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let img = root.join("图片").join("摄影").join("X.jpeg");
    std::fs::create_dir_all(img.parent().unwrap()).unwrap();
    std::fs::write(&img, b"fake").unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = elsewhere.path().join("photo.png");
    std::fs::write(&outside, b"fake").unwrap();

    let kind = EventKind::Create(notify::event::CreateKind::File);
    let out = source_asset_request_paths(root, kind, &[img, outside]);
    assert_eq!(out, vec!["/图片/摄影/X.jpeg".to_string()]);
}

/// A stitched folder rename (`Modify(Name(Both))`, paths = [from, to]) must
/// notify the editor for BOTH sides — this event's paths are directories, so
/// no per-child image-extension event will ever arrive.
#[test]
fn source_asset_request_paths_folder_rename_notifies_both_sides() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    // Only the to-side exists after the move (as in a real rename).
    std::fs::create_dir_all(root.join("pics")).unwrap();
    let kind = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
    let paths = vec![root.join("img"), root.join("pics")];

    let out = source_asset_request_paths(&root, kind, &paths);
    assert_eq!(out, vec!["/img".to_string(), "/pics".to_string()]);
}

/// A non-image asset move (pdf) is asset-affecting: structural events emit.
#[test]
fn source_asset_request_paths_pdf_rename_emits() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/paper.pdf"), b"p").unwrap();
    let kind = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
    let paths = vec![root.join("paper.pdf"), root.join("docs/paper.pdf")];

    let out = source_asset_request_paths(&root, kind, &paths);
    assert_eq!(out, vec!["/paper.pdf".to_string(), "/docs/paper.pdf".to_string()]);
}

/// An in-place content edit of a non-image asset does NOT emit (resolution is
/// path-keyed; only structural changes move the answer) — but an image content
/// edit still does (the editor busts `?_t=` to repaint fresh bytes).
#[test]
fn source_asset_request_paths_content_modify_images_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("paper.pdf"), b"p").unwrap();
    std::fs::write(root.join("photo.png"), b"i").unwrap();
    let kind = EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content));

    let pdf = source_asset_request_paths(&root, kind, &[root.join("paper.pdf")]);
    assert!(pdf.is_empty(), "pdf content edit must not emit");
    let png = source_asset_request_paths(&root, kind, &[root.join("photo.png")]);
    assert_eq!(png, vec!["/photo.png".to_string()]);
}

/// Markdown never emits here — page saves/renames are the rebuild's job, and
/// emitting would re-resolve the editor cache on every save.
#[test]
fn source_asset_request_paths_markdown_never_emits() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("post.md"), b"x").unwrap();
    for kind in [
        EventKind::Create(notify::event::CreateKind::File),
        EventKind::Remove(notify::event::RemoveKind::File),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
        EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)),
    ] {
        let out = source_asset_request_paths(&root, kind, &[root.join("post.md")]);
        assert!(out.is_empty(), "markdown must not emit for {kind:?}");
    }
}

/// `.moss` build outputs stay excluded on the generalized pass too.
#[test]
fn source_asset_request_paths_excludes_moss_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(MossPaths::new(&root).staging_dir().join("assets")).unwrap();
    let kind = EventKind::Create(notify::event::CreateKind::Folder);
    let out = source_asset_request_paths(&root, kind, &[MossPaths::new(&root).staging_dir().join("assets")]);
    assert!(out.is_empty(), ".moss build outputs must never notify the editor");
}

/// A directory named with an unregistered "extension" (e.g. `2026.photos`)
/// still emits while it exists on disk (create / rename-to side).
#[test]
fn source_asset_request_paths_dotted_folder_probes_is_dir() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("2026.photos")).unwrap();
    let kind = EventKind::Create(notify::event::CreateKind::Folder);
    let out = source_asset_request_paths(&root, kind, &[root.join("2026.photos")]);
    assert_eq!(out, vec!["/2026.photos".to_string()]);
}

// ── collect_raw_create_keys ──────────────────────────────────────────────

/// Helper: build a Create event with a single path.
fn synth_create(path: &std::path::Path, kind: notify::event::CreateKind) -> DebouncedEvent {
    use notify_debouncer_full::DebouncedEvent;
    let event = notify::Event {
        kind: notify::EventKind::Create(kind),
        paths: vec![path.to_path_buf()],
        attrs: Default::default(),
    };
    event.into()
}

/// A Create(File) event for a real .md file under root → key returned, no leading slash.
#[test]
fn raw_create_key_md_file_returns_relative_key() {
    // Use a non-hidden prefix: macOS tempfile::tempdir() creates `.tmpXXXX` dirs
    // which path_is_watchable correctly rejects (dotfile rule). Builder::prefix
    // avoids the leading dot so the md file passes the watchable gate.
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let subdir = root.join("posts");
    std::fs::create_dir_all(&subdir).unwrap();
    let md = subdir.join("hello.md");
    std::fs::write(&md, b"content").unwrap();

    let ev = synth_create(&md, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert_eq!(keys, vec!["posts/hello.md".to_string()]);
}

/// Dir create with is_dir=true → excluded; Create(Any) where is_dir returns true → excluded.
#[test]
fn raw_create_key_dir_creates_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let subdir = root.join("images");
    std::fs::create_dir_all(&subdir).unwrap();

    // Folder create (CreateKind::Folder) with is_dir=true → excluded
    let ev_folder = synth_create(&subdir, notify::event::CreateKind::Folder);
    let keys = collect_raw_create_keys(&[ev_folder], root, |_| true);
    assert!(keys.is_empty(), "dir create must be excluded");

    // Create(Any) where is_dir returns true → also excluded
    let ev_any = synth_create(&subdir, notify::event::CreateKind::Any);
    let keys2 = collect_raw_create_keys(&[ev_any], root, |_| true);
    assert!(keys2.is_empty(), "Create(Any) for a dir must be excluded");
}

/// Path under .moss/data/social/comment.json → excluded via is_excluded_dir_name(".moss").
/// Uses the Builder prefix for consistency with sibling tests. The hidden `.tmp` root
/// wouldn't matter here anyway — the is_excluded_dir_name component loop is the guard,
/// not the dotfile rejection.
#[test]
fn raw_create_key_moss_dir_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let moss_data = root.join(".moss").join("data").join("social");
    std::fs::create_dir_all(&moss_data).unwrap();
    let comment = moss_data.join("comment.json");
    std::fs::write(&comment, b"{}").unwrap();

    let ev = synth_create(&comment, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert!(keys.is_empty(), ".moss subpath must be excluded");
}

/// node_modules path → excluded.
///
/// Uses a non-hidden temp prefix (`watch-test-`) so the root itself passes
/// `path_is_watchable`'s dotfile rule. Without this, the hidden `.tmpXXXX`
/// root would be rejected by the dotfile guard BEFORE the `node_modules`
/// component loop runs — meaning the test would still pass even if
/// node_modules exclusion were accidentally deleted.
#[test]
fn raw_create_key_node_modules_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let nm = root.join("node_modules").join("pkg");
    std::fs::create_dir_all(&nm).unwrap();
    let f = nm.join("index.js");
    std::fs::write(&f, b"x").unwrap();

    let ev = synth_create(&f, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert!(keys.is_empty(), "node_modules must be excluded");
}

/// A file under `.moss/theme/` is watchable by `path_is_watchable` (user-
/// editable), but the `is_hidden` component loop in `raw_create_key` sees
/// the `.moss` component and returns None — so it is correctly excluded from
/// `RawFileCreated` payloads. Pins that ALL `.moss/` subdirs are excluded
/// from the raw-create key, not just `data/social`.
///
/// Uses a non-hidden prefix so the dotfile guard in `path_is_watchable`
/// doesn't reject the root and accidentally mask a missing `.moss/` guard.
#[test]
fn raw_create_key_moss_theme_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let theme_dir = root.join(".moss").join("theme");
    std::fs::create_dir_all(&theme_dir).unwrap();
    let css = theme_dir.join("style.css");
    std::fs::write(&css, b"body{}").unwrap();

    let ev = synth_create(&css, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert!(
            keys.is_empty(),
            ".moss/theme/style.css must be excluded from RawFileCreated (is_hidden loop guards .moss/)"
        );
}

/// A root `AGENTS.md` is listed in the tree but never watched: moss writes it
/// itself (agent-file sync), and its own write must not announce a created
/// file. The exclusion comes from the watch scope, not from `is_hidden`.
#[test]
fn raw_create_key_root_agent_config_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();

    for name in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
        let f = root.join(name);
        std::fs::write(&f, b"# instructions").unwrap();
        let ev = synth_create(&f, notify::event::CreateKind::File);
        let keys = collect_raw_create_keys(&[ev], root, |_| false);
        assert!(
            keys.is_empty(),
            "root {name} is outside the watch scope and must not reach RawFileCreated, got: {keys:?}"
        );
    }
}

/// The root-only half of the rule above. `posts/AGENTS.md` is an ordinary
/// article that the tree DOES show and the build DOES publish — only the
/// source root is a location tooling claims (see `left_out_of_site`).
/// Suppressing it too would trade one lie for a worse one: a real file the
/// author created, silently never flashed.
#[test]
fn raw_create_key_nested_agent_config_still_announced() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let posts = root.join("posts");
    std::fs::create_dir_all(&posts).unwrap();
    let f = posts.join("AGENTS.md");
    std::fs::write(&f, b"# an essay about agents").unwrap();

    let ev = synth_create(&f, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert_eq!(
        keys,
        vec!["posts/AGENTS.md".to_string()],
        "a non-root agent-named file is an ordinary article and must still be announced"
    );
}

/// A dotfile (hidden file) under a non-hidden root is excluded by
/// `path_is_watchable`'s dotfile-component rule, so `collect_raw_create_keys`
/// returns empty. This confirms the dotfile guard is not limited to directory
/// names — any path COMPONENT starting with `.` (outside `.moss/`) triggers it.
///
/// Uses a non-hidden root prefix so the root itself passes the watchable gate
/// and the dotfile guard is exercised on the file's own component.
#[test]
fn raw_create_key_dotfile_excluded() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let posts = root.join("posts");
    std::fs::create_dir_all(&posts).unwrap();
    let secret = posts.join(".secret.jpg");
    std::fs::write(&secret, b"hidden").unwrap();

    let ev = synth_create(&secret, notify::event::CreateKind::File);
    let keys = collect_raw_create_keys(&[ev], root, |_| false);
    assert!(
        keys.is_empty(),
        "dotfile posts/.secret.jpg must be excluded by path_is_watchable's dotfile-component rule"
    );
}

/// Modify and Remove events → no key returned.
#[test]
fn raw_create_key_only_create_events_included() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let f = root.join("post.md");
    std::fs::write(&f, b"x").unwrap();

    // Modify event
    let ev_modify = {
        use notify_debouncer_full::DebouncedEvent;
        let event = notify::Event {
            kind: notify::EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Content,
            )),
            paths: vec![f.clone()],
            attrs: Default::default(),
        };
        event.into()
    };
    // Remove event
    let ev_remove = {
        use notify_debouncer_full::DebouncedEvent;
        let event = notify::Event {
            kind: notify::EventKind::Remove(notify::event::RemoveKind::File),
            paths: vec![f.clone()],
            attrs: Default::default(),
        };
        event.into()
    };

    let keys = collect_raw_create_keys(&[ev_modify, ev_remove], root, |_| false);
    assert!(keys.is_empty(), "Modify/Remove events must yield no key");
}

/// Duplicates within a batch → deduped to one entry.
#[test]
fn raw_create_key_deduplicates_within_batch() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let f = root.join("article.md");
    std::fs::write(&f, b"x").unwrap();

    let ev1 = synth_create(&f, notify::event::CreateKind::File);
    let ev2 = synth_create(&f, notify::event::CreateKind::Any);
    let keys = collect_raw_create_keys(&[ev1, ev2], root, |_| false);
    assert_eq!(keys.len(), 1, "duplicate path in batch must be deduped");
    assert_eq!(keys[0], "article.md");
}

/// All-folder/empty batch → empty Vec.
#[test]
fn raw_create_key_all_folders_returns_empty() {
    let dir = tempfile::Builder::new()
        .prefix("watch-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let subdir = root.join("new-section");
    std::fs::create_dir_all(&subdir).unwrap();

    let ev = synth_create(&subdir, notify::event::CreateKind::Folder);
    let keys = collect_raw_create_keys(&[ev], root, |_| true);
    assert!(keys.is_empty(), "all-folder batch must return empty Vec");
}

/// Every page extension is a page to the pump and to the editor's source-asset
/// notifications, not only `md` and `markdown`.
#[test]
fn every_page_extension_is_a_page_to_the_pump() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["a.mdown", "b.mkd", "C.MD"] {
        let page = root.join(name);
        std::fs::write(&page, "# p").unwrap();
        let modify = EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content));
        assert_eq!(pump_gate(modify, root.to_str().unwrap(), std::slice::from_ref(&page)), PumpGate::DeferHashCheck, "{name}");
        assert!(source_asset_request_paths(root, EventKind::Create(CreateKind::File), &[page]).is_empty(), "{name}");
    }
}

fn manifest(pages: &[(&str, &str)], lingering: &[&str]) -> SiteHashes {
    let mut h = SiteHashes::new();
    for (src, out) in pages {
        h.insert((*out).into(), "hash".into());
        h.source_to_output.insert((*src).into(), (*out).into());
    }
    for out in lingering {
        h.insert((*out).into(), "hash".into());
    }
    h
}

fn pairs_of(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Renamed and then renamed back: the earlier pair's new source is gone and
/// its output still lingers in `files` until the generation is sealed. The
/// preview must not be told to follow the page that no longer exists.
#[test]
fn a_rename_and_its_reversal_move_nothing() {
    let prev = manifest(&[("a.md", "a/index.html")], &[]);
    let new = manifest(&[("a.md", "a/index.html")], &["b/index.html"]);
    let pairs = pairs_of(&[("a.md", "b.md"), ("b.md", "a.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs);
    let moved = event.as_ref().and_then(|e| e.moved_output_paths.as_ref());
    assert!(moved.is_none(), "no output moved, got {moved:?}");
    assert!(event.is_none_or(|e| e.source_renames.is_none()), "stale pairs must not be reported as renames");
}

/// Renamed twice in one window: neither pair is resolvable (the first one's
/// new source is gone, the second one's old source was never in the previous
/// manifest), so the event reports the net result as a delete plus a create.
#[test]
fn a_chain_of_renames_reports_a_delete_and_a_create_not_a_move() {
    let prev = manifest(&[("a.md", "a/index.html")], &[]);
    let new = manifest(&[("c.md", "c/index.html")], &["b/index.html"]);
    let pairs = pairs_of(&[("a.md", "b.md"), ("b.md", "c.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("the net change emits an event");
    assert_eq!(event.moved_output_paths, None);
    assert_eq!(event.source_renames, None);
    assert_eq!(event.source_creates, Some(vec!["c.md".to_string()]));
    assert_eq!(event.source_deletes, Some(vec!["a.md".to_string()]));
}

#[test]
fn a_stale_pair_does_not_hide_a_real_create_or_delete() {
    let prev = manifest(&[("gone.md", "gone/index.html"), ("kept.md", "kept/index.html")], &[]);
    let new = manifest(&[("kept.md", "kept/index.html"), ("fresh.md", "fresh/index.html")], &[]);
    // `gone.md` was deleted and `fresh.md` created, but the pairs name an
    // intermediate source neither manifest holds.
    let pairs = pairs_of(&[("gone.md", "middle.md"), ("middle.md", "fresh.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event");
    assert_eq!(event.source_deletes, Some(vec!["gone.md".to_string()]));
    assert_eq!(event.source_creates, Some(vec!["fresh.md".to_string()]));
    assert_eq!(event.source_renames, None);
}

/// A page renamed to a non-page extension has no output on the new side, but
/// the rename is still the file's identity: it is echoed as a rename and the
/// vanished page is not also reported as deleted.
#[test]
fn a_page_renamed_to_a_non_page_extension_is_a_rename_not_a_delete() {
    let prev = manifest(&[("a.md", "a/index.html")], &[]);
    let new = manifest(&[("other.md", "other/index.html")], &[]);
    let pairs = pairs_of(&[("a.md", "a.txt")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event");
    assert_eq!(event.source_renames, Some(pairs.clone()));
    assert_eq!(event.source_deletes, None);
    assert_eq!(event.moved_output_paths, None);
}

#[test]
fn a_non_page_renamed_to_a_page_extension_is_a_rename_not_a_create() {
    let prev = manifest(&[("other.md", "other/index.html")], &[]);
    let new = manifest(&[("other.md", "other/index.html"), ("a.md", "a/index.html")], &[]);
    let pairs = pairs_of(&[("a.txt", "a.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event");
    assert_eq!(event.source_renames, Some(pairs.clone()));
    assert_eq!(event.source_creates, None);
    assert_eq!(event.moved_output_paths, None);
}

/// Before the manifest carried `source_to_output`, outputs are found by the
/// stem guess; a rename between such manifests still moves the output.
#[test]
fn a_legacy_manifest_resolves_a_rename_through_the_stem_guess() {
    let mut prev = SiteHashes::new();
    prev.insert("a/index.html".into(), "hash".into());
    let mut new = SiteHashes::new();
    new.insert("b/index.html".into(), "hash".into());
    let pairs = pairs_of(&[("a.md", "b.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event");
    assert_eq!(event.moved_output_paths, Some(vec![("a/index.html".to_string(), "b/index.html".to_string())]));
}

/// A page that owns no output (a footer slot) is recorded only in the source
/// hashes. Renaming it is still a rename, not a delete plus a create.
#[test]
fn a_renamed_page_that_owns_no_output_is_still_reported_as_a_rename() {
    let meta = |hash: &str| SourceMetadata {
        hash: hash.into(),
        stat: FileStat::whole_second(1, 0),
    };
    let mut prev = manifest(&[("other.md", "other/index.html")], &[]);
    prev.sources.insert("footer.md".into(), meta("h"));
    let mut new = manifest(&[("other.md", "other/index.html")], &[]);
    new.sources.insert("footer2.md".into(), meta("h"));
    let pairs = pairs_of(&[("footer.md", "footer2.md")]);

    let event = build_rebuild_event_with_renames(&new, &prev, &pairs).expect("event");
    assert_eq!(event.source_renames, Some(pairs.clone()));
    assert_eq!(event.source_creates, None);
    assert_eq!(event.source_deletes, None);
}

// ── A rename the watcher could not pair, recognised by identity ─────────────
//
// macOS does not always report a rename made in Finder as one event; the
// rebuild then sees a page vanish and another appear. The same inode with the
// same content is the same file, so it is a rename, and the open document
// follows it. Anything less certain stays a delete plus a create.

fn page_hashes(path: &str, out: &str, inode: Option<u64>, hash: &str) -> SiteHashes {
    let mut h = SiteHashes::new();
    h.insert(out.into(), "out_hash".into());
    h.source_to_output.insert(path.into(), out.into());
    h.sources.insert(path.into(), crate::build::types::SourceMetadata {
        hash: hash.into(), stat: FileStat { inode, ..FileStat::whole_second(1, 1) },
    });
    h
}

#[test]
fn an_unpaired_rename_with_the_same_inode_and_content_is_a_rename() {
    let prev = page_hashes("note.md", "note/index.html", Some(42), "same");
    let new = page_hashes("field-notes.md", "field-notes/index.html", Some(42), "same");
    let event = build_rebuild_event_with_renames(&new, &prev, &[]).expect("event");
    assert_eq!(event.source_renames, Some(vec![("note.md".to_string(), "field-notes.md".to_string())]));
    assert_eq!(event.source_deletes, None);
    assert_eq!(event.source_creates, None);
}

#[test]
fn a_reused_inode_with_different_content_is_not_a_rename() {
    // Linux filesystems hand a freed inode number to the next new file.
    let prev = page_hashes("note.md", "note/index.html", Some(42), "old text");
    let new = page_hashes("other.md", "other/index.html", Some(42), "unrelated text");
    let event = build_rebuild_event_with_renames(&new, &prev, &[]).expect("event");
    assert_eq!(event.source_renames, None);
    assert_eq!(event.source_deletes, Some(vec!["note.md".to_string()]));
    assert_eq!(event.source_creates, Some(vec!["other.md".to_string()]));
}

#[test]
fn without_an_inode_on_both_sides_nothing_is_paired() {
    let prev = page_hashes("note.md", "note/index.html", None, "same");
    let new = page_hashes("field-notes.md", "field-notes/index.html", Some(42), "same");
    let event = build_rebuild_event_with_renames(&new, &prev, &[]).expect("event");
    assert_eq!(event.source_renames, None);
}

#[test]
fn two_new_pages_claiming_one_identity_pair_with_neither() {
    let prev = page_hashes("note.md", "note/index.html", Some(42), "same");
    let mut new = page_hashes("a.md", "a/index.html", Some(42), "same");
    let b = page_hashes("b.md", "b/index.html", Some(42), "same");
    new.source_to_output.extend(b.source_to_output);
    new.sources.extend(b.sources);
    let event = build_rebuild_event_with_renames(&new, &prev, &[]).expect("event");
    assert_eq!(event.source_renames, None);
}

#[test]
fn two_vanished_pages_sharing_one_identity_pair_with_neither() {
    let mut prev = page_hashes("a.md", "a/index.html", Some(42), "same");
    let b = page_hashes("b.md", "b/index.html", Some(42), "same");
    prev.source_to_output.extend(b.source_to_output);
    prev.sources.extend(b.sources);
    let new = page_hashes("c.md", "c/index.html", Some(42), "same");
    let event = build_rebuild_event_with_renames(&new, &prev, &[]).expect("event");
    assert_eq!(event.source_renames, None);
}

#[test]
fn a_page_the_watcher_already_paired_is_not_paired_again() {
    let prev = page_hashes("note.md", "note/index.html", Some(42), "same");
    let new = page_hashes("field-notes.md", "field-notes/index.html", Some(42), "same");
    let watcher = [("note.md".to_string(), "field-notes.md".to_string())];
    let event = build_rebuild_event_with_renames(&new, &prev, &watcher).expect("event");
    assert_eq!(event.source_renames, Some(watcher.to_vec()));
}

/// A page saved by renaming a temp file over it, or reported as created again,
/// is a content edit: only a path the last build did not know, or one that is
/// gone, changes the tree.
#[test]
fn an_atomic_save_of_a_known_page_is_a_content_edit() {
    use notify::event::{CreateKind, RemoveKind};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["a.md", "new.md"] {
        std::fs::write(root.join(name), "Hello.\n").unwrap();
    }
    let mut baseline = SiteHashes::default();
    for name in ["a.md", "gone.md"] {
        baseline.sources.insert(name.into(), SourceMetadata::from_stat("h".into(), FileStat::whole_second(0, 0)));
    }
    let event = |kind, paths: &[&str]| {
        let mut event = notify::Event::new(kind);
        for p in paths {
            event = event.add_path(root.join(p));
        }
        DebouncedEvent::new(event, std::time::Instant::now())
    };
    let kind = |ev: DebouncedEvent, baseline: Option<&SiteHashes>| crate::build::record::trigger_word(&classify_trigger(root, &[&ev], || baseline.cloned()));
    let renamed_over = || event(EventKind::Modify(ModifyKind::Name(RenameMode::Any)), &["a.md"]);
    assert_eq!(kind(renamed_over(), Some(&baseline)), "content");
    assert_eq!(kind(event(EventKind::Create(CreateKind::File), &["a.md"]), Some(&baseline)), "content");
    assert_eq!(kind(event(EventKind::Create(CreateKind::File), &["new.md"]), Some(&baseline)), "structural");
    assert_eq!(kind(event(EventKind::Remove(RemoveKind::File), &["gone.md"]), Some(&baseline)), "structural");
    assert_eq!(kind(event(EventKind::Modify(ModifyKind::Name(RenameMode::Both)), &["gone.md", "a.md"]), Some(&baseline)), "structural");
    assert_eq!(kind(renamed_over(), None), "structural", "with no manifest yet, nothing is known");
    let plain = event(EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Content)), &["a.md"]);
    assert!(matches!(classify_trigger(root, &[&plain], || panic!("a plain write needs no manifest")), BuildTrigger::ContentOnly(_)));
}

/// A newer render shown before an older render's seal tail wrote its files
/// lacks those keys; they are still in staging, so the show names none of
/// them deleted, and only a key gone from staging is.
#[test]
fn a_render_shown_before_the_tail_names_no_file_still_in_staging_deleted() {
    let mut before = page_at("v1");
    before.insert("research/index.md".into(), "100644:copy".into());
    before.insert("old/index.html".into(), "100644:old".into());
    let (plan, heard) = plan_with(Baseline::Shown(before));
    let on_stage = |key: &str| key == "research/index.md";

    plan.announce(&page_at("v1"), &SiteHashes::new(), |_| true, on_stage, 2, None);
    let heard = heard.0.lock().unwrap();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].deleted_paths.as_deref(), Some(&["old/index.html".to_string()][..]), "the copy is still served; the removed page is not");
}

/// A stale page that stays in staging because no sweep was licensed (a tag,
/// listing or forwarding page has no source) is dead all the same: the show
/// names it deleted, since the sweep that would have announced it never runs.
#[test]
fn a_stale_page_left_in_staging_without_a_sweep_is_still_named_deleted() {
    let stage = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(stage.path().join("tags/gone")).unwrap();
    std::fs::write(stage.path().join("tags/gone/index.html"), "dead").unwrap();
    let mut before = page_at("v1");
    before.insert("tags/gone/index.html".into(), "100644:tag".into());
    let (plan, heard) = plan_with(Baseline::Shown(before));
    let stale: std::collections::HashSet<String> = ["tags/gone/index.html".to_string()].into();

    plan.announce(&page_at("v1"), &SiteHashes::new(), |_| true, still_served(stage.path(), &stale), 2, None);
    let heard = heard.0.lock().unwrap();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].deleted_paths.as_deref(), Some(&["tags/gone/index.html".to_string()][..]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restoring_the_same_page_after_a_fallback_refreshes_the_frame_once() {
    use crate::build::lifecycle::{adopt_server, protect_current_before_rebuild, show_render};
    use crate::moss_paths::Served;
    let tmp = tempfile::tempdir().unwrap();
    let mp = MossPaths::new(tmp.path());
    for (dir, title) in [(mp.generation_dir("old"), "starter"), (mp.staging_dir(), "imported")] {
        std::fs::create_dir_all(dir.join("research")).unwrap();
        std::fs::write(dir.join("research/index.html"), format!("<title>{title}</title>")).unwrap();
    }
    mp.finish_test_generation("old");
    mp.set_current_ptr("old").unwrap();
    let cell = Served::initial(&mp).into_cell();
    let _record = adopt_server(&mp, &cell);
    let (port, _, stop) = crate::ops::serve::start_server(crate::ops::serve::ServeConfig::new(cell, 63601)).await.unwrap();
    let get = || ureq::get(&format!("http://127.0.0.1:{port}/research/?__moss_shell=1")).timeout(std::time::Duration::from_secs(5)).call().unwrap().into_string().unwrap();
    let (plan, heard) = plan_with(Baseline::Shown(page_at("imported")));
    show_render(&mp, true);
    assert!(get().contains("<title>imported</title>"));
    protect_current_before_rebuild(&mp);
    assert!(get().contains("<title>starter</title>"));
    show_render(&mp, false);
    let render = show_render(&mp, true).0;
    assert!(get().contains("<title>imported</title>"));
    let _ = stop.send(());
    let announce = |render: &crate::build::lifecycle::Render| {
        let restored = render.restored_output("/research/", &page_at("imported"));
        plan.announce(&page_at("imported"), &page_at("starter"), |_| true, |_| false, render.seq(), restored)
    };
    assert!(announce(&render));
    assert!(!announce(&render));
    assert!(!announce(&show_render(&mp, true).0));
    assert_eq!(named(&heard), [["research/index.html"]]);
    assert_eq!(heard.0.lock().unwrap()[0].render_seq, Some(render.seq()));
}

/// Blank lines added to a page and taken out again, with a build that changes
/// nothing in between, as two quick outside saves make it. The published bytes
/// never move, only the page's source lines, and the last build must still name
/// the page: the preview shows the blank lines' positions until it does.
/// Here the middle build reads the record of the build before, because the
/// blank lines' seal has not written `hashes.json` yet or withheld it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_taken_back_is_announced_when_the_build_between_reads_an_older_record() {
    change_and_take_back(false).await;
}

/// The same when that seal writes the record while the middle build waits its
/// turn, so the build has read the older record and its render finds the newer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_taken_back_is_announced_when_the_record_lands_during_the_build_between() {
    change_and_take_back(true).await;
}

async fn change_and_take_back(record_lands_mid_build: bool) {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("taken-back-").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    let (note, other) = (folder.join("note.md"), folder.join("other.md"));
    let text = "# Note\n\nfirst\n\nsecond\n";
    std::fs::write(folder.join("index.md"), "# Home\n\nbody\n").unwrap();
    std::fs::write(&note, text).unwrap();
    std::fs::write(&other, "# Other\n\nbody\n").unwrap();

    let root = crate::vault::paths::VaultRoot::resolve(&folder);
    let paths = crate::moss_paths::MossPaths::new(&folder);
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let _record = crate::build::lifecycle::lock_for(&paths);
    let build = |trigger: BuildTrigger| {
        let heard = std::sync::Arc::new(HeardChanges::default());
        let mut services = crate::types::services::BuildServices::headless();
        services.session = Some(session.clone());
        let run = run_pipeline(PipelineConfig {
            root: root.clone(),
            progress: crate::build::null_sink(),
            plugins: PluginMode::Skip,
            watch: false,
            start_server: false,
            host: crate::build::ports::host::HostPorts {
                events: heard.clone(),
                spawner: std::sync::Arc::new(crate::build::ports::spawner::TokioSpawner),
                services,
                ..crate::build::ports::host::test_host_ports()
            },
            trigger, reason: None,
            exits_after_build: false,
            site_url_override: None,
            server_port: None,
            admission_epoch: None,
            live_port: None,
            rename_pairs: Vec::new(),
        });
        async move { run.await.map(|_| heard) }
    };
    let save = |page: &PathBuf, text: &str| {
        std::fs::write(page, text).unwrap();
        BuildTrigger::ContentOnly(vec![page.clone()])
    };
    let record = || std::fs::read_to_string(paths.hashes()).unwrap_or_default();
    // The record a build's detached seal writes, once it differs from `before`.
    let sealed_after = |before: String| async move {
        for _ in 0..1500 {
            let now = record();
            if now != before && serde_json::from_str::<SiteHashes>(&now).is_ok() {
                return now;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the seal never wrote its record");
    };

    build(BuildTrigger::Full).await.expect("the first build");
    let first = sealed_after(String::new()).await;
    build(save(&note, &text.replace("\n\nsecond", "\n\n\n\n\nsecond"))).await.expect("the build with blank lines");
    let blank = sealed_after(first.clone()).await;

    std::fs::write(paths.hashes(), &first).unwrap();
    let unchanged = save(&other, "# Other\n\nbody\n");
    if record_lands_mid_build {
        // The build reads the record, takes the folder lock, then waits here.
        let stage = session.lock_stage_write().await;
        let between = tokio::spawn(build(unchanged));
        while let Some(free) = crate::infra::folder_lock::try_acquire_named(root.path(), "build").unwrap() {
            drop(free);
            assert!(!between.is_finished(), "the build must wait for the stage");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        std::fs::write(paths.hashes(), &blank).unwrap();
        drop(stage);
        between.await.unwrap().expect("the build between");
    } else {
        build(unchanged).await.expect("the build between");
    }
    let carried: SiteHashes = serde_json::from_str(&sealed_after(record()).await).unwrap();
    let page = carried.source_to_output["note.md"].clone();
    for key in carried.source_to_output.values() {
        let staged = std::fs::read(paths.staging_dir().join(key)).unwrap();
        let hash = crate::build::ship::shipped_hash(key, &Default::default(), &staged);
        assert_eq!(carried.files[key], crate::types::content::file_entry(&hash), "{key}: the sealed record describes the stage");
    }

    let heard = build(save(&note, text)).await.expect("the build that takes the change back");
    assert!(named(&heard).iter().flatten().any(|key| *key == page), "the preview is told {page} changed: {:?}", named(&heard));
}
