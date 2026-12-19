use super::super::{write, CommandError};
use super::{RenameUndoStore, RENAME_UNDO_CAPACITY};
use super::super::tests::{ok, pages, TestHost};
use crate::editor::rename_plan::RenameApplyResult;
use serde_json::{json, Value};
use std::path::Path;

#[tokio::test]
async fn a_loose_rename_moves_the_file_and_rewrites_no_link() {
    let (_d, root) = pages();
    let host = TestHost::loose(&root);
    let summary: Value =
        ok(write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "a.md", "newPath": "c.md" })).await).await;
    assert!(root.join("c.md").exists() && !root.join("a.md").exists());
    assert_eq!(std::fs::read_to_string(root.join("b.md")).unwrap(), "see [A](a.md)");
    assert_eq!(summary["undo_id"], json!(""), "{summary}");
    assert_eq!(*host.announced.lock().unwrap(), vec![("a.md".to_string(), "c.md".to_string())]);
}

#[tokio::test]
async fn a_site_rename_rewrites_links_and_announces_the_move() {
    let (_d, root) = pages();
    let host = TestHost::site(&root);
    ok::<Value>(write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "a.md", "newPath": "c.md" })).await).await;
    assert!(std::fs::read_to_string(root.join("b.md")).unwrap().contains("c.md"));
    assert_eq!(*host.announced.lock().unwrap(), vec![("a.md".to_string(), "c.md".to_string())]);
    assert_eq!(*host.moved.lock().unwrap(), *host.announced.lock().unwrap(), "the host hears the move was made");
}

#[tokio::test]
async fn a_page_made_for_a_page_becomes_a_folder_and_undoes_as_one() {
    let (_d, root) = pages();
    let host = TestHost::site(&root);
    let made: Value = ok(write::dispatch(&host, "create_for_page", json!({ "page": "a.md", "kind": "page", "name": "Idea" })).await).await;
    assert_eq!(made["path"], json!("a/Idea.md"), "{made}");
    assert_eq!(made["reference"], json!("[[Idea]]"));
    assert!(root.join("a/a.md").exists() && !root.join("a.md").exists());
    assert_eq!(*host.moved.lock().unwrap(), vec![("a.md".to_string(), "a/a.md".to_string())]);
    ok::<Value>(write::dispatch(&host, "undo_rename", json!({ "undoId": made["summary"]["undo_id"] })).await).await;
    assert!(root.join("a.md").exists() && !root.join("a").exists());
}

#[tokio::test]
async fn a_renamed_picture_is_told_to_the_host() {
    let (_d, root) = pages();
    // allow:raw_write test fixture picture in a temp folder
    std::fs::write(root.join("pic.png"), b"png").unwrap();
    let host = TestHost::site(&root);
    ok::<Value>(write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "pic.png", "newPath": "photo.png" })).await).await;
    assert!(root.join("photo.png").exists());
    assert_eq!(*host.moved.lock().unwrap(), vec![("pic.png".to_string(), "photo.png".to_string())]);
}

#[tokio::test]
async fn undo_announces_the_reverse_move() {
    let (_d, root) = pages();
    let host = TestHost::site(&root);
    let summary: Value =
        ok(write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "a.md", "newPath": "c.md" })).await).await;
    ok::<Value>(write::dispatch(&host, "undo_rename", json!({ "undoId": summary["undo_id"] })).await).await;
    assert!(root.join("a.md").exists());
    assert_eq!(host.announced.lock().unwrap().last(), Some(&("c.md".to_string(), "a.md".to_string())));
    assert_eq!(host.moved.lock().unwrap().last(), Some(&("c.md".to_string(), "a.md".to_string())));
}

/// `decoy/x.md` makes `x.md` ambiguous, so the links cannot resolve by unique name.
#[tokio::test]
async fn a_batch_move_rewrites_links_to_each_suffixed_page_and_undoes_as_one() {
    let (_d, root) = pages();
    for (rel, text) in [("one/x.md", "# one"), ("two/x.md", "# two"), ("decoy/x.md", "# decoy"), ("c.md", "[1](one/x.md) [2](two/x.md)")] {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        // allow:raw_write test fixture pages in a temp folder
        std::fs::write(root.join(rel), text).unwrap();
    }
    std::fs::create_dir(root.join("dest")).unwrap();
    let host = TestHost::site(&root);
    let summary: Value =
        ok(write::dispatch(&host, "move_entries", json!({ "paths": ["one/x.md", "two/x.md"], "targetDir": "dest" })).await).await;
    assert_eq!(std::fs::read_to_string(root.join("dest/x-2.md")).unwrap(), "# two");
    assert_eq!(std::fs::read_to_string(root.join("c.md")).unwrap(), "[1](dest/x.md) [2](dest/x-2.md)");
    assert_eq!(summary["edited_link_count"], json!(2), "{summary}");
    assert_eq!(
        *host.announced.lock().unwrap(),
        vec![("one/x.md".to_string(), "dest/x.md".to_string()), ("two/x.md".to_string(), "dest/x-2.md".to_string())]
    );
    ok::<Value>(write::dispatch(&host, "undo_rename", json!({ "undoId": summary["undo_id"] })).await).await;
    assert!(root.join("one/x.md").exists() && root.join("two/x.md").exists());
    assert_eq!(std::fs::read_to_string(root.join("c.md")).unwrap(), "[1](one/x.md) [2](two/x.md)");
}

#[tokio::test]
async fn a_duplicate_lands_beside_its_source_and_never_copies_the_folder_or_outside_it() {
    let (_d, root) = pages();
    std::fs::create_dir(root.join("posts")).unwrap();
    // allow:raw_write test fixture pages in a temp folder
    std::fs::write(root.join("posts/p.md"), "# p").unwrap();
    let host = TestHost::site(&root);
    let copy: String = ok(write::dispatch(&host, "duplicate_entry", json!({ "path": "a.md" })).await).await;
    assert_eq!(Path::new(&copy), root.join("a-2.md"));
    assert_eq!(std::fs::read(root.join("a-2.md")).unwrap(), std::fs::read(root.join("a.md")).unwrap());
    let folder: String = ok(write::dispatch(&host, "duplicate_entry", json!({ "path": "posts" })).await).await;
    assert_eq!(std::fs::read_to_string(Path::new(&folder).join("p.md")).unwrap(), "# p");
    for refused in [".", "../elsewhere.md"] {
        let out = write::dispatch(&host, "duplicate_entry", json!({ "path": refused })).await;
        assert!(matches!(out, Some(Err(CommandError::Failed(_)))), "{refused}: {out:?}");
    }
}

/// A loose rename that cannot happen takes back the move it announced.
#[tokio::test]
async fn a_failed_loose_rename_withdraws_its_announcement() {
    let (_d, root) = pages();
    let host = TestHost::loose(&root);
    let out = write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "a.md", "newPath": "no-dir/c.md" })).await;
    assert!(matches!(out, Some(Err(_))), "{out:?}");
    assert!(root.join("a.md").exists());
    assert_eq!(*host.withdrawn.lock().unwrap(), *host.announced.lock().unwrap());
    assert!(!host.withdrawn.lock().unwrap().is_empty());
    assert!(host.moved.lock().unwrap().is_empty(), "a move that failed asks for no rebuild");
}

/// The delete is refused at its first path (outside the folder), after the
/// clean has run: a site has lost its links to `a.md`, a loose folder keeps
/// them. Nothing reaches the OS trash.
#[tokio::test]
async fn a_loose_delete_leaves_links_to_the_deleted_page() {
    let args = json!({ "paths": ["a.md"] });
    let (_d, root) = pages();
    ok::<Value>(write::dispatch(&TestHost::loose(&root), "clean_references_and_delete", args.clone()).await).await;
    assert!(!root.join("a.md").exists());
    assert_eq!(std::fs::read_to_string(root.join("b.md")).unwrap(), "see [A](a.md)");
    let (_d, root) = pages();
    ok::<Value>(write::dispatch(&TestHost::site(&root), "clean_references_and_delete", args).await).await;
    assert!(!std::fs::read_to_string(root.join("b.md")).unwrap().contains("a.md"));
}

/// A folder move announces every page under it, the folder's own home page
/// renamed with it included, and its undo announces the reverse.
#[tokio::test]
async fn a_folder_move_announces_each_page_inside_and_undo_reverses_them() {
    let (_d, root) = pages();
    std::fs::create_dir_all(root.join("posts/deep")).unwrap();
    for page in ["posts/posts.md", "posts/deep/c.md"] {
        // allow:raw_write test fixture pages in a temp folder
        std::fs::write(root.join(page), "# page").unwrap();
    }
    let host = TestHost::site(&root);
    let summary: Value =
        ok(write::dispatch(&host, "rename_entry_with_refs", json!({ "oldPath": "posts", "newPath": "essays" })).await).await;
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let mut moved = host.announced.lock().unwrap().clone();
    moved.sort();
    assert_eq!(moved, vec![pair("posts/deep/c.md", "essays/deep/c.md"), pair("posts/posts.md", "essays/essays.md")]);
    host.announced.lock().unwrap().clear();
    ok::<Value>(write::dispatch(&host, "undo_rename", json!({ "undoId": summary["undo_id"] })).await).await;
    let mut back = host.announced.lock().unwrap().clone();
    back.sort();
    assert_eq!(back, vec![pair("essays/deep/c.md", "posts/deep/c.md"), pair("essays/essays.md", "posts/posts.md")]);
}

#[test]
fn an_undo_id_works_once_and_an_unknown_one_not_at_all() {
    let store = RenameUndoStore::default();
    let id = store.summarize_and_store(Path::new("/f"), RenameApplyResult::default()).undo_id;
    assert!(store.take(&id).is_some());
    assert!(store.take(&id).is_none());
    assert!(store.take("no-such-id").is_none());
}

#[test]
fn the_undo_store_keeps_only_the_newest_renames() {
    let store = RenameUndoStore::default();
    let ids: Vec<String> = (0..=RENAME_UNDO_CAPACITY)
        .map(|_| store.summarize_and_store(Path::new("/f"), RenameApplyResult::default()).undo_id)
        .collect();
    assert!(store.take(&ids[0]).is_none(), "the oldest is dropped past capacity");
    assert!(store.take(&ids[RENAME_UNDO_CAPACITY]).is_some());
}

/// An id minted in one folder does not undo anything once the host is in another.
#[tokio::test]
async fn undo_refuses_a_rename_from_another_folder() {
    let host = TestHost::site(Path::new("/now/open"));
    let id = host.undo.summarize_and_store(Path::new("/was/open"), RenameApplyResult::default()).undo_id;
    match write::dispatch(&host, "undo_rename", json!({ "undoId": id })).await {
        Some(Err(CommandError::Failed(msg))) => assert!(msg.contains("folder has changed"), "{msg}"),
        other => panic!("expected the folder check to refuse, got {other:?}"),
    }
}
