//! Tests for the Versions command bodies: the pure row mappings, the rules
//! the bodies add on top of the store (a caller-supplied version id is
//! checked against the records the store lists; saving and restoring read the
//! disk, never a build), and the trash wiring a site restore hands down.
//!
//! What is deliberately NOT here: a second copy of the store's own coverage.
//! `record_tests`, `restore_tests`, `timeline_tests` and `store_tests` already
//! prove snapshotting, restoring and folding; these tests only exercise what
//! this file decides.

use std::path::{Path, PathBuf};

use sha2::Digest;

use super::*;
use crate::build::manifest::{HashBucket, PendingManifest, SealedManifest};
use crate::build::served_path::ServedPath;
use crate::build::stat::FileStat;
use crate::build::types::SourceMetadata;
use crate::types::content::SiteHashes;

fn tmp_vault() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    (dir, vault)
}

/// A sealed manifest describing exactly the given source files, as though a
/// build had just rendered each one to `<stem>/index.html`.
fn manifest_of(pages: &[(&str, &[u8])]) -> SealedManifest {
    let mut pending = PendingManifest::new(SiteHashes::default());
    for (src, bytes) in pages {
        let out = format!("{}/index.html", src.trim_end_matches(".md"));
        let sp = ServedPath::from_source(&out).unwrap();
        pending.register(&sp, bytes, HashBucket::Files);
        pending.register_source_mapping(src.to_string(), &sp);
        pending.register_page_source_hash(
            src.to_string(),
            SourceMetadata {
                hash: format!("{:x}", sha2::Sha256::digest(bytes)),
                stat: FileStat::whole_second(bytes.len() as u64, 1),
            },
        );
    }
    pending.seal()
}

fn empty_record(target: &str, trigger: Trigger, label: Option<&str>) -> PublishRecord {
    PublishRecord {
        version: 1,
        published_at: "2026-09-10T08:12:33Z".to_string(),
        target: target.to_string(),
        generation_id: "gen1".to_string(),
        git_head: None,
        trigger,
        label: label.map(str::to_string),
        entries: Default::default(),
    }
}

// ── The row mappings ──────────────────────────────────────────────────────

#[test]
fn trigger_str_covers_every_variant_with_the_designs_own_words() {
    assert_eq!(trigger_str(Trigger::Publish), "publish");
    assert_eq!(trigger_str(Trigger::Manual), "manual");
    assert_eq!(trigger_str(Trigger::Restore), "restore");
    assert_eq!(trigger_str(Trigger::Displaced), "displaced");
}

#[test]
fn to_version_row_carries_every_field_through_unchanged() {
    let row = super::super::Row {
        id: "abc".to_string(),
        published_at: "2026-09-10T08:12:33Z".to_string(),
        target: "moss:test".to_string(),
        trigger: Trigger::Manual,
        label: Some("Before rewriting the intro".to_string()),
        changed: 3,
        added: 1,
        removed: 0,
    };
    let out = to_version_row(row);
    assert_eq!(out.id, "abc");
    assert_eq!(out.published_at, "2026-09-10T08:12:33Z");
    assert_eq!(out.target, "moss:test");
    assert_eq!(out.trigger, "manual");
    assert_eq!(out.label.as_deref(), Some("Before rewriting the intro"));
    assert_eq!((out.changed, out.added, out.removed), (3, 1, 0));
}

#[test]
fn version_row_from_record_has_no_prior_record_to_diff_so_every_count_is_zero() {
    let record = empty_record("moss:test", Trigger::Manual, Some("A checkpoint"));
    let out = version_row_from_record("2026-09-10T08-12-33Z-gen1".to_string(), &record);
    assert_eq!(out.id, "2026-09-10T08-12-33Z-gen1");
    assert_eq!(out.trigger, "manual");
    assert_eq!(out.label.as_deref(), Some("A checkpoint"));
    assert_eq!((out.changed, out.added, out.removed), (0, 0, 0));
}

#[test]
fn version_row_from_record_reads_a_publish_trigger_as_publish() {
    let record = empty_record("moss:test", Trigger::Publish, None);
    let out = version_row_from_record("id".to_string(), &record);
    assert_eq!(out.trigger, "publish");
    assert_eq!(out.label, None);
}

// ── What the bodies decide ────────────────────────────────────────────────

/// Saving, comparing and restoring work with no build at all: the folder has
/// never been built, so there is no manifest, and each answers from the disk.
#[test]
fn save_compare_and_restore_need_no_build() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"first").unwrap();

    let saved = save_version(&vault, Some("First draft".to_string())).unwrap();
    std::fs::write(vault.join("a.md"), b"second").unwrap();

    let drill = list_versions(&vault, VersionScope::Site, Some(saved.id.clone())).unwrap();
    assert_eq!(drill.changed_since.len(), 1, "the edit since the save is seen without a build");
    assert_eq!(drill.changed_since[0].source_path, "a.md");

    let report = restore_version(&vault, &saved.id, VersionScope::Page("a.md".to_string()), RestoreMode::InPlace).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(std::fs::read(vault.join("a.md")).unwrap(), b"first");
    let undo = report.undo_id.expect("the edited page was saved before the restore");
    assert_eq!(read_version(&vault, &undo, "a.md").unwrap().text.as_deref(), Some("second"));
}

#[test]
fn a_damaged_copy_is_not_reported_as_not_kept() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"published").unwrap();
    let saved = save_version(&vault, None).unwrap();
    let kept = crate::deploy::history::store::object_store(HistoryStore::in_vault(&vault).store_dir());
    std::fs::write(kept.blob_path(&format!("{:x}", sha2::Sha256::digest(b"published"))), b"publi").unwrap();

    let version = read_version(&vault, &saved.id, "a.md").unwrap();

    assert!(!version.kept && version.unreadable && version.text.is_none());
}

/// A version id is joined into a filename by the store, so an id the store
/// does not list must be refused before it reaches one. Over Tauri IPC the id
/// is always a row moss listed; over the HTTP carrier it is whatever the
/// request body said, and `../` would otherwise escape `publishes/` and
/// restore a file the caller planted.
#[test]
fn a_version_id_the_store_does_not_list_never_reaches_the_filesystem() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"present").unwrap();
    let store = HistoryStore::in_vault(&vault);
    store
        .snapshot(&vault, &SourceTree::from_sealed(&manifest_of(&[("a.md", b"present")])), "moss", "2026-01-01T00:00:00Z")
        .unwrap();

    // The escape target: a real, loadable record one directory above
    // `publishes/`, whose stored bytes differ from what is on disk now.
    let (real_id, mut planted) = store.list_records().pop().unwrap();
    planted.published_at = "2020-01-01T00:00:00Z".to_string();
    let outside = store.store_dir().join("planted.json");
    std::fs::write(&outside, serde_json::to_vec(&planted).unwrap()).unwrap();
    assert!(outside.exists(), "the escape target must exist for this to mean anything");

    for escape in ["../planted", &format!("../publishes/{real_id}")] {
        let err = restore_version(&vault, escape, VersionScope::Site, RestoreMode::InPlace)
            .expect_err("an unlisted id must be refused");
        assert!(err.contains("no such version"), "got: {err}");
    }
    let err = read_version(&vault, "../planted", "a.md").expect_err("unlisted id");
    assert!(err.contains("no such version"), "got: {err}");

    let err = list_versions(&vault, VersionScope::Site, Some("../planted".to_string()))
        .expect_err("unlisted id");
    assert!(err.contains("no such version"), "got: {err}");

    // Nothing was written back and no pre-restore record was left behind.
    assert_eq!(std::fs::read(vault.join("a.md")).unwrap(), b"present");
    assert_eq!(store.list_records().len(), 1, "a refused restore writes no backup record");
}

/// A site restore trashes what the site has gained since the version, and the
/// paths it hands the trash closure are vault-relative, so the closure has to
/// join them onto the root before the delete core's containment check sees
/// them. `restore::real_trash` does; a closure that forwarded the relative path
/// unchanged (which the app's command used to pass) failed every such page and
/// reported it under `failed` instead of `trashed`.
///
/// The restore runs with a recording trash, so no real file reaches the
/// developer's OS Trash; the join itself is checked on an already-gone path,
/// which the delete core treats as the goal state.
#[test]
fn a_site_restore_trashes_pages_added_since_the_version() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"hello").unwrap();
    let store = HistoryStore::in_vault(&vault);
    store
        .snapshot(&vault, &SourceTree::from_sealed(&manifest_of(&[("a.md", b"hello")])), "moss", "2026-01-01T00:00:00Z")
        .unwrap();
    let (id, _) = store.list_records().pop().unwrap();
    std::fs::write(vault.join("since.md"), b"new page").unwrap();

    let trashed = std::sync::Mutex::new(Vec::new());
    let trash = |_: &Path, rel: &str| -> Result<(), String> {
        trashed.lock().unwrap().push(rel.to_string());
        Ok(())
    };
    let report = restore_version_with(&vault, &id, VersionScope::Site, RestoreMode::InPlace, &trash).unwrap();

    assert_eq!(report.trashed, vec!["since.md".to_string()], "failed: {:?}", report.failed);
    assert_eq!(*trashed.lock().unwrap(), vec!["since.md".to_string()]);
    assert_eq!(restore::real_trash(&vault, "gone.md"), Ok(()), "the default trash joins the path onto the root");
}

/// A whole-site restore to a kept outside edit is refused before anything is
/// saved: no backup record, no Undo for a restore that did nothing.
#[test]
fn a_site_restore_to_a_kept_outside_edit_is_refused_before_any_backup() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"mine").unwrap();
    let store = HistoryStore::in_vault(&vault);
    let id = store.keep_displaced(&vault, "a.md", b"theirs").unwrap().unwrap();

    let err = restore_version(&vault, &id, VersionScope::Site, RestoreMode::InPlace).unwrap_err();

    assert!(err.contains("kept outside edit"), "{err}");
    assert_eq!(store.list_records().len(), 1, "nothing but the kept edit itself");
}

/// A page restore answers the backup it wrote as `undo_id`, read from the
/// writer itself: a newer record of another kind is never mistaken for it.
#[test]
fn a_page_restore_names_its_own_backup_even_when_another_record_is_newer() {
    let (_dir, vault) = tmp_vault();
    std::fs::write(vault.join("a.md"), b"v2").unwrap();
    let store = HistoryStore::in_vault(&vault);
    store.snapshot(&vault, &SourceTree::from_sealed(&manifest_of(&[("a.md", b"v1")])), "moss", "2026-01-01T00:00:00Z").unwrap();
    let (id, _) = store.list_records().pop().unwrap();
    store.keep_displaced(&vault, "b.md", b"an agent's page").unwrap();

    let report = restore_version(&vault, &id, VersionScope::Page("a.md".to_string()), RestoreMode::InPlace).unwrap();

    let undo = store.load_record(report.undo_id.as_deref().expect("a backup was written")).unwrap();
    assert_eq!(undo.trigger, Trigger::Restore);
}

/// Publishes `pages` (written to disk first) as one version and returns its id.
fn publish(vault: &Path, pages: &[(&str, &[u8])], at: &str) -> String {
    for (path, bytes) in pages {
        let full = vault.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, bytes).unwrap();
    }
    let store = HistoryStore::in_vault(vault);
    store.snapshot(vault, &SourceTree::from_sealed(&manifest_of(pages)), "moss", at).unwrap().expect("a new version")
}

/// A folder's timeline holds the publishes that changed something under it,
/// counted under it only; `posts-old.md` shares the folder's prefix and is
/// outside it.
#[test]
fn a_folder_lists_only_the_versions_that_touched_it_with_its_own_counts() {
    let (_dir, vault) = tmp_vault();
    let first = publish(&vault, &[("posts/a.md", b"a1"), ("about.md", b"x1"), ("posts-old.md", b"o1")], "2026-01-01T00:00:00Z");
    publish(&vault, &[("posts/a.md", b"a1"), ("about.md", b"x2"), ("posts-old.md", b"o2")], "2026-01-02T00:00:00Z");
    let third = publish(&vault, &[("posts/a.md", b"a2"), ("posts/b.md", b"b1"), ("about.md", b"x2"), ("posts-old.md", b"o2")], "2026-01-03T00:00:00Z");

    let list = list_versions(&vault, VersionScope::Folder("posts/".to_string()), None).unwrap();

    let rows: Vec<_> = list.rows.iter().map(|r| (r.id.as_str(), r.changed, r.added, r.removed)).collect();
    assert_eq!(rows, [(first.as_str(), 0, 1, 0), (third.as_str(), 1, 1, 0)]);
}

/// A folder version's drill-down and its restore see only the folder: the
/// confirmation's Trash list is what the restore then trashes, and an edit
/// outside the folder survives the restore.
#[test]
fn a_folder_restore_reverts_and_trashes_only_under_the_folder() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("posts/a.md", b"a1"), ("about.md", b"x1")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join("posts/a.md"), b"a2").unwrap();
    std::fs::write(vault.join("posts/new.md"), b"new").unwrap();
    std::fs::write(vault.join("posts/new.png"), b"picture").unwrap();
    std::fs::write(vault.join("about.md"), b"x2").unwrap();
    std::fs::write(vault.join("since.md"), b"outside").unwrap();
    let folder = VersionScope::Folder("posts".to_string());

    let drill = list_versions(&vault, folder.clone(), Some(id.clone())).unwrap();
    let mut changed: Vec<_> = drill.changed_since.iter().map(|c| c.source_path.as_str()).collect();
    changed.sort();
    assert_eq!(changed, ["posts/a.md", "posts/new.md", "posts/new.png"]);
    assert_eq!(drill.to_trash, ["posts/new.md"], "a picture added since is left on disk");

    let trashed = std::sync::Mutex::new(Vec::new());
    let trash = |_: &Path, rel: &str| -> Result<(), String> {
        trashed.lock().unwrap().push(rel.to_string());
        Ok(())
    };
    let report = restore_version_with(&vault, &id, folder, RestoreMode::InPlace, &trash).unwrap();

    assert_eq!(report.restored, ["posts/a.md"], "failed: {:?}", report.failed);
    assert_eq!(report.trashed, drill.to_trash);
    assert_eq!(*trashed.lock().unwrap(), drill.to_trash);
    assert_eq!(std::fs::read(vault.join("posts/a.md")).unwrap(), b"a1");
    assert_eq!(std::fs::read(vault.join("about.md")).unwrap(), b"x2", "outside the folder is untouched");
}

/// "Save a copy" writes one file beside one page; for a folder or the site
/// it is refused before any backup is written.
#[test]
fn only_a_page_restores_as_a_copy() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("posts/a.md", b"a1")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join("posts/a.md"), b"a2").unwrap();

    for scope in [VersionScope::Site, VersionScope::Folder("posts".to_string())] {
        let err = restore_version(&vault, &id, scope, RestoreMode::AsCopy).unwrap_err();
        assert!(err.contains("only a page"), "{err}");
    }
    assert_eq!(HistoryStore::in_vault(&vault).list_records().len(), 1, "no backup for a refused restore");

    let report = restore_version(&vault, &id, VersionScope::Page("posts/a.md".to_string()), RestoreMode::AsCopy).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(std::fs::read(vault.join("posts/a.md")).unwrap(), b"a2", "the present page is left alone");
}

/// A folder or page path that names nothing inside the site is refused
/// rather than answered with an empty history.
#[test]
fn a_scope_path_outside_the_site_is_refused() {
    let (_dir, vault) = tmp_vault();
    for bad in ["", "/", "../posts", "posts/../..", "/etc", "./posts"] {
        let err = list_versions(&vault, VersionScope::Folder(bad.to_string()), None).unwrap_err();
        assert!(err.contains("not a path inside the site"), "{bad:?}: {err}");
    }
    let err = list_versions(&vault, VersionScope::Page(String::new()), None).unwrap_err();
    assert!(err.contains("not a path inside the site"), "{err}");
    assert!(list_versions(&vault, VersionScope::Page("posts/a.md".to_string()), Some("id".to_string())).is_err());
}

/// `reveal_history_store` resolves the vault's own store directory, with no
/// caller-supplied path anywhere in it. Asserted on the path rather than by
/// spawning a file manager, which a test may not do.
#[test]
fn reveal_targets_the_vaults_own_history_store() {
    let (_dir, vault) = tmp_vault();
    assert_eq!(
        HistoryStore::in_vault(&vault).store_dir(),
        Path::new(&vault).join(".moss").join("history")
    );
}

#[test]
fn an_unavailable_undo_blob_stops_the_whole_scope_even_on_dedup() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("a.md", b"old")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join("a.md"), "new").unwrap();
    std::fs::write(vault.join("added.md"), "keep").unwrap();
    let undo = save_version(&vault, None).unwrap();
    let store = HistoryStore::in_vault(&vault);
    let record = store.load_record(&undo.id).unwrap();
    let objects = super::super::store::object_store(store.store_dir());
    std::fs::remove_file(objects.blob_path(&record.entries["added.md"].hash)).unwrap();
    let calls = std::cell::Cell::new(0);
    let trash = |_: &Path, _: &str| { calls.set(calls.get() + 1); Ok(()) };
    let result = restore_version_with(&vault, &id, VersionScope::Site, RestoreMode::InPlace, &trash);
    assert!(result.unwrap_err().contains("added.md"));
    assert_eq!(calls.get(), 0);
    assert_eq!(std::fs::read(vault.join("a.md")).unwrap(), b"new");
    assert_eq!(store.list_records().len(), 2);

    let page = VersionScope::Page("a.md".into());
    let report = restore_version(&vault, &id, page, RestoreMode::InPlace).unwrap();
    assert!(report.undo_id.is_none());
    assert_eq!(std::fs::read(vault.join("a.md")).unwrap(), b"old");
}

#[test]
fn disabled_history_cannot_lose_local_changes() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("a.md", b"old")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join(".moss/config.toml"), "[history]\nenabled = false\n").unwrap();
    let path = vault.join("a.md");
    std::fs::write(&path, "new").unwrap();
    let page = VersionScope::Page("a.md".into());
    assert!(restore_version(&vault, &id, page.clone(), RestoreMode::InPlace).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
}

#[test]
fn restoring_a_copy_cannot_replace_an_earlier_copy() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("a.md", b"old")], "2026-01-01T00:00:00Z");
    let path = vault.join("a.md");
    let copy = || restore_version(&vault, &id, VersionScope::Page("a.md".into()), RestoreMode::AsCopy).unwrap();
    assert!(copy().failed.is_empty());
    let sibling = std::fs::read_dir(&vault).unwrap().flatten().map(|e| e.path())
        .find(|p| p != &path && p.is_file()).unwrap();
    std::fs::write(&sibling, "edited copy").unwrap();
    assert_eq!(copy().failed.len(), 1);
    assert_eq!(std::fs::read(sibling).unwrap(), b"edited copy");
}

#[test]
fn an_empty_blob_is_not_a_recoverable_backup() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("a.md", b"old")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join("a.md"), []).unwrap();
    let page = VersionScope::Page("a.md".into());
    assert!(restore_version(&vault, &id, page, RestoreMode::InPlace).is_err());
    assert_eq!(std::fs::metadata(vault.join("a.md")).unwrap().len(), 0);
}

#[cfg(unix)]
#[test]
fn an_untracked_link_cannot_be_replaced_without_a_backup() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("a.md", b"old")], "2026-01-01T00:00:00Z");
    let path = vault.join("a.md");
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink("missing", &path).unwrap();
    let request = restore::Request {
        vault: &vault, store: HistoryStore::in_vault(&vault), id,
        current: SourceTree::from_sources(Default::default()), target: "moss".into(),
    };
    assert!(request.apply(VersionScope::Page("a.md".into()), RestoreMode::InPlace, &|_, _| panic!()).is_err());
    assert_eq!(std::fs::read_link(&path).unwrap(), Path::new("missing"));
}

#[cfg(unix)]
#[test]
fn a_linked_parent_cannot_redirect_restore_or_copy() {
    let (dir, vault) = tmp_vault();
    let id = publish(&vault, &[("posts/a.md", b"old")], "2026-01-01T00:00:00Z");
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::rename(vault.join("posts"), dir.path().join("before")).unwrap();
    std::os::unix::fs::symlink(&outside, vault.join("posts")).unwrap();
    for mode in [RestoreMode::AsCopy, RestoreMode::InPlace] {
        let answer = restore_version(&vault, &id, VersionScope::Page("posts/a.md".into()), mode);
        assert!(answer.is_err() || !answer.unwrap().failed.is_empty());
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    }
}

#[test]
fn a_later_removal_rechecks_its_backup_after_an_earlier_change() {
    let (_dir, vault) = tmp_vault();
    let id = publish(&vault, &[("home.md", b"old")], "2026-01-01T00:00:00Z");
    std::fs::write(vault.join("a.md"), "one").unwrap();
    std::fs::write(vault.join("b.md"), "two").unwrap();
    let trash = |root: &Path, path: &str| {
        assert_eq!(path, "a.md");
        std::fs::write(root.join("b.md"), "later").unwrap();
        Ok(())
    };
    let report = restore_version_with(&vault, &id, VersionScope::Site, RestoreMode::InPlace, &trash).unwrap();
    assert_eq!(report.trashed, ["a.md"]);
    assert_eq!(report.failed[0].path, "b.md");
    assert_eq!(std::fs::read(vault.join("b.md")).unwrap(), b"later");
}
