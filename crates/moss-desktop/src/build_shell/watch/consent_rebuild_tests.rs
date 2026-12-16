//! Activating a plugin (an install) changes what the site is
//! built with while no file the watcher sees changes, so `activate` itself must
//! request the rebuild. It reaches the folder's worker, which builds it and
//! does not build inline.

use super::open_race_tests::{a_session, fixture_folder};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn activating_a_plugin_enqueues_a_rebuild_on_the_folders_worker() {
    let (_tmp, folder) = fixture_folder();
    let session = crate::system::folder_session::FolderSession::new(folder.clone().into());
    let host = RebuildHost::resolve(None, &session);
    ensure_rebuild_worker(None, &session);
    let handle = worker::get(&folder).expect("worker registered");
    assert!(handle.last_completed().is_none(), "nothing built yet");

    crate::plugins::plugin_install::activate(&host, &folder, "stranger").await;
    wait_for_a_build(&folder, "the plugin was activated").await;
}

async fn wait_for_a_build(folder: &str, what: &str) {
    let handle = worker::get(folder).expect("worker registered");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while handle.last_completed().is_none() {
        assert!(std::time::Instant::now() < deadline, "no rebuild ran after {what}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Updating or removing a plugin changes only `.moss/plugins`, which the
/// watcher does not follow.
#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_update_or_removal_enqueues_a_rebuild_on_the_folders_worker() {
    let (_tmp, folder) = fixture_folder();
    ensure_rebuild_worker(None, &a_session(&folder));
    crate::plugins::plugin_install::restart_plugins(None, folder.clone()).await;
    wait_for_a_build(&folder, "the plugins changed").await;
}

/// The site's address is in `.moss/state.toml`, which the watcher does not
/// follow, and the pages' canonical links are built from it.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_site_address_enqueues_a_rebuild_on_the_folders_worker() {
    let (_tmp, folder) = fixture_folder();
    ensure_rebuild_worker(None, &a_session(&folder));
    crate::deploy::save_site_url(None, folder.clone(), "http://example.onion/".into()).await.unwrap();
    wait_for_a_build(&folder, "the site address changed").await;
}

/// A rename or a new page the app makes is not left to the watcher, which
/// can miss it: each asks the folder's worker for its rebuild.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_the_app_made_enqueues_a_rebuild_on_the_folders_worker() {
    use moss_build::commands::Change;
    let (_tmp, folder) = fixture_folder();
    let root = std::path::Path::new(&folder);
    ensure_rebuild_worker(None, &a_session(&folder));
    let handle = worker::get(&folder).expect("worker registered");
    let moved = [("untitled.md".to_string(), "quiet-harbour.md".to_string())];
    let created = [root.join("untitled.md").to_string_lossy().into_owned()];

    for change in [Change::Moved(&moved), Change::Created(&created)] {
        let what = change.what();
        let before = handle.last_completed();
        hand_off(None, root, change);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while handle.last_completed() == before {
            assert!(std::time::Instant::now() < deadline, "no rebuild ran after the {what}");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}
