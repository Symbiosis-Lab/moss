//! An editor save builds with the file watcher blind: the save hands its own
//! request to the folder's worker (`hand_off`), so the preview does not wait
//! for an OS event that can come late or never.
//!
//! No watcher is armed here, so nothing but the save's own request can build.
//! Driven for real from the engine's `save_editor_content` down: the desktop's
//! `hand_off`, the engine's `request_for` filter, the folder's worker loop, the
//! real `attempt_admitted_rebuild` with its content-hash gate, and a real
//! pipeline whose output is read back. The one stand-in is the command host:
//! `DesktopHost` needs a Wry `AppHandle`, which no Rust test here can make, so
//! `SavingHost::changed` calls the same `ask_for_rebuild` with no app.

use super::hidden_defer_tests::{rig_in, Rig};
use super::*;
use crate::editor::engine_host::ask_for_rebuild;
use crate::system::cadence::CadenceState;
use moss_build::commands::rename_undo::RenameUndoStore;
use moss_build::commands::{Change, CommandHost};
use moss_build::editor::filesystem::PublishDateMemo;
use moss_build::editor::resolve::asset_resolver::EditorScope;
use std::path::{Path, PathBuf};
use std::time::Duration;

struct SavingHost {
    root: PathBuf,
    scope: EditorScope,
    undo: RenameUndoStore,
    dates: PublishDateMemo,
}

impl CommandHost for SavingHost {
    fn root(&self) -> &Path {
        &self.root
    }
    fn scope(&self) -> EditorScope {
        self.scope
    }
    fn rename_undo(&self) -> &RenameUndoStore {
        &self.undo
    }
    fn publish_dates(&self) -> &PublishDateMemo {
        &self.dates
    }
    fn served_dir(&self) -> PathBuf {
        self.root.join(".moss")
    }
    fn preview_origin(&self) -> Option<String> {
        None
    }
    fn publish(&self, _: &moss_build::types::events::MossEvent) {}
    fn changed(&self, change: Change<'_>) {
        ask_for_rebuild(self.scope, None, &self.root, change);
    }
}

/// A two-page site, its folder spelled canonically or through a symlink, with
/// its worker running and its first build done. Returns the rig, the canonical
/// path of `a.md` and the builds so far.
async fn opened(through_link: bool) -> (Rig, PathBuf, usize) {
    let tmp = tempfile::tempdir().unwrap();
    let vault = tmp.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("index.md"), "# Home\n").unwrap();
    std::fs::write(vault.join("a.md"), "---\ntitle: A\n---\nfirst body\n").unwrap();
    let canonical = vault.canonicalize().unwrap();
    let folder = if through_link {
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&canonical, &link).unwrap();
        link
    } else {
        canonical.clone()
    };
    assert_eq!(folder == canonical, !through_link, "opened as {} (canonical {})", folder.display(), canonical.display());
    let rig = rig_in(&CadenceState::new(), tmp, folder.to_string_lossy().into_owned());
    let base = rig.warm().await;
    (rig, canonical.join("a.md"), base)
}

async fn save(rig: &Rig, scope: EditorScope, body: &str) {
    let host = SavingHost { root: PathBuf::from(&rig.folder), scope, undo: RenameUndoStore::default(), dates: PublishDateMemo::default() };
    let run = |cmd: &'static str, args: serde_json::Value| moss_build::commands::dispatch(&host, cmd, args);
    let parsed = run("parse_frontmatter", serde_json::json!({ "filePath": "a.md" })).await.expect("a command").expect("parsed");
    let args = serde_json::json!({ "filePath": "a.md", "frontmatter": { "title": "A" }, "body": body, "expectedHash": parsed["hash"] });
    let saved = run("save_editor_content", args).await.expect("a command").expect("saved");
    assert_eq!(saved["status"], "saved", "{saved}");
}

fn served_page(rig: &Rig) -> String {
    let moss_dir = Path::new(&rig.folder).join(".moss");
    let served = moss_build::ops::serve::serve_dir_for_site_path(moss_dir.to_str().unwrap());
    std::fs::read_to_string(served.dir.join("a").join("index.html")).unwrap_or_default()
}

async fn a_save_builds_once_with_the_watcher_blind(through_link: bool) {
    let (rig, page, base) = opened(through_link).await;

    save(&rig, EditorScope::Site, "second body").await;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while rig.builds() == base {
        assert!(std::time::Instant::now() < deadline, "the save of a page in {} was never built", rig.folder);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    rig.quiesce().await;
    assert_eq!(rig.builds(), base + 1);
    assert!(served_page(&rig).contains("second body"), "the preview serves the saved text:\n{}", served_page(&rig));

    // The watcher's event for the same write, arriving after the save built:
    // the same request the pump makes for a page modify, through its dispatch.
    let late = moss_build::ops::watch::request_for(Path::new(&rig.folder), Change::Wrote(&page)).expect("the watcher asks for a page write");
    request_rebuild(&rig.host, None, late).await;
    rig.quiesce().await;
    assert_eq!(rig.builds(), base + 1, "one save and its late watcher event build once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_in_a_folder_opened_by_its_own_path_builds_once_with_the_watcher_blind() {
    a_save_builds_once_with_the_watcher_blind(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_in_a_folder_opened_through_a_symlink_builds_once_with_the_watcher_blind() {
    a_save_builds_once_with_the_watcher_blind(true).await;
}

/// A loose document's folder is not a site, so its save asks for no build.
#[tokio::test(flavor = "multi_thread")]
async fn a_save_outside_a_site_builds_nothing() {
    let (rig, _, base) = opened(false).await;
    save(&rig, EditorScope::Folder, "second body").await;
    rig.quiesce().await;
    assert_eq!(rig.builds(), base, "a loose document's save built {}", rig.folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn ghost_preview_serves_each_ready_batch_without_a_watcher_and_stops_on_close() {
    let (rig, page, base) = opened(false).await;
    let session = super::open_race_tests::a_session(&rig.folder);
    for (i, content) in ["Imported pages", "Final design"].iter().enumerate() {
        std::fs::write(&page, format!("---\ntitle: A\n---\n{content}\n")).unwrap();
        import_ready(None, &session);
        rig.wait_for_builds(base + i + 1).await;
        rig.quiesce().await;
        assert!(served_page(&rig).contains(content));
    }
    session.cancel.cancel();
    import_ready(None, &session);
    rig.quiesce().await;
    assert_eq!(rig.builds(), base + 2);
}
