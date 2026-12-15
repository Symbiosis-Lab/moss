//! The folder `moss build` names for a hand upload is what a publish to the
//! person's own server, or through a plugin, sends.

use super::folder::FolderDestination;
use super::*;
use crate::build::manifest::{public_output::public_output, SealedManifest};
use crate::moss_paths::MossPaths;
use std::collections::BTreeSet;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Every file under `root`, `/`-separated, without the publish's own record.
fn files_in(root: &Path) -> BTreeSet<String> {
    walkdir::WalkDir::new(root).into_iter().map(Result::unwrap).filter(|e| !e.file_type().is_dir())
        .map(|e| crate::build::scan::path_collision::logical_path(e.path().strip_prefix(root).unwrap()))
        .filter(|path| path != RECORD_NAME)
        .collect()
}

async fn build(root: &Path) -> SealedManifest {
    let vault = crate::vault::paths::VaultRoot::resolve(root);
    let host = crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(vault.as_str())));
    crate::deploy::one_shot::build_and_seal(&vault, host, crate::build::PluginMode::Skip, false).await.unwrap().expect("a seal")
}

fn members_site() -> tempfile::TempDir {
    let site = tempfile::tempdir().unwrap();
    write(site.path(), ".moss/state.toml", "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n");
    write(site.path(), "index.md", "---\ntitle: Harbor\n---\n\nWelcome.\n");
    write(site.path(), "letter.md", "---\ntitle: Letter\nmembers: subscribers\n---\n\nOpen part.\n\n<!--members-only-->\n\nClosed part.\n");
    write(site.path(), "plan.md", "---\ntitle: Plan\ndraft: true\n---\n\nNot yet.\n");
    write(site.path(), "welcome-email.md", "---\nsubject: Hello\n---\n\nThanks for subscribing.\n");
    site
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_folder_to_upload_holds_what_every_other_road_sends() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let site = members_site();
    let sealed = build(site.path()).await;
    let mp = MossPaths::new(site.path());
    let generation = mp.generation_dir(sealed.generation_id());
    let whole = files_in(&generation);
    for private in ["_gated/letter/index.html", "plan/index.html"] {
        assert!(whole.contains(private), "the generation keeps {private} for the preview and the moss host: {whole:?}");
    }

    let output = public_output(&mp, sealed.generation_id()).unwrap();

    let server = tempfile::tempdir().unwrap();
    let dest = FolderDestination::new(server.path()).unwrap();
    publish(&dest, "site-a", &generation, &sealed.files(), &crate::deploy::progress::silent(), Allow::default()).await.unwrap();
    assert_eq!(files_in(&output), files_in(server.path()), "the person's own server");
    let plugin: BTreeSet<String> = crate::deploy::plugin_push::plugin_site_files(&sealed).into_iter().collect();
    assert_eq!(files_in(&output), plugin, "a deploy plugin");
    assert_eq!(files_in(&generation), whole, "the generation is left as it was");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_of_an_earlier_or_a_killed_build_stays_in_the_folder_to_upload() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let site = members_site();
    let sealed = build(site.path()).await;
    let mp = MossPaths::new(site.path());
    let root = mp.public_output_dir();
    let killed = root.with_extension("pending");
    let leave_behind = || {
        write(&root, &format!("{}/_gated/old/index.html", sealed.generation_id()), "old");
        write(&root, "0123456789abcdef/_gated/old/index.html", "old");
        write(&killed, &format!("{}/half.html", sealed.generation_id()), "half");
    };

    leave_behind();
    let output = public_output(&mp, sealed.generation_id()).unwrap();
    assert!(output.starts_with(&root) && output.join("index.html").is_file());
    assert!(!files_in(&root).iter().any(|f| f.contains("_gated") || f.ends_with("half.html")), "{:?}", files_in(&root));
    assert!(!killed.exists());

    // Nothing to keep back any more: the generation itself, and no copy beside it.
    for page in ["letter.md", "plan.md", "welcome-email.md"] {
        std::fs::remove_file(site.path().join(page)).unwrap();
    }
    let sealed = build(site.path()).await;
    leave_behind();
    assert_eq!(public_output(&mp, sealed.generation_id()).unwrap(), mp.generation_dir(sealed.generation_id()));
    assert!(!root.exists() && !killed.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_folder_is_named_when_the_list_of_drafts_cannot_be_read() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let site = members_site();
    let sealed = build(site.path()).await;
    let mp = MossPaths::new(site.path());
    let receipt = crate::build::manifest::publish_view::receipt_path(&mp.generations_dir(), sealed.generation_id());
    std::fs::write(&receipt, "[\"plan/ind").unwrap();
    assert!(public_output(&mp, sealed.generation_id()).is_err());
    std::fs::remove_file(&receipt).unwrap();
    assert!(public_output(&mp, sealed.generation_id()).is_err());
}
