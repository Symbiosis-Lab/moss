//! The folder `moss build` names for a hand upload is what a publish to the
//! person's own server, or through a plugin, sends.

use super::folder::FolderDestination;
use super::*;
use crate::build::manifest::{public_output::public_output, SealedManifest};
use crate::moss_paths::MossPaths;
use std::collections::BTreeSet;
use std::path::PathBuf;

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

/// The members' site with one plain page more, and its first folder to upload.
#[cfg(unix)]
async fn first_output() -> (tempfile::TempDir, MossPaths, PathBuf) {
    let site = members_site();
    write(site.path(), "tide.md", "---\ntitle: Tide\n---\n\nHigh at noon.\n");
    let sealed = build(site.path()).await;
    let mp = MossPaths::new(site.path());
    let output = public_output(&mp, sealed.generation_id()).unwrap();
    (site, mp, output)
}

#[cfg(target_os = "macos")]
fn inode(path: &Path) -> u64 {
    std::os::unix::fs::MetadataExt::ino(&std::fs::symlink_metadata(path).unwrap())
}

#[cfg(unix)]
fn again(mp: &MossPaths, output: &Path) -> PathBuf {
    public_output(mp, output.file_name().unwrap().to_str().unwrap()).unwrap()
}

/// `output` holds what the generation it names holds, and nothing private.
#[cfg(unix)]
fn assert_true_copy(mp: &MossPaths, output: &Path) {
    let generation = mp.generation_dir(output.file_name().unwrap().to_str().unwrap());
    for rel in files_in(output) {
        assert!(!output.join(&rel).is_symlink(), "{rel} is a link");
        assert_eq!(std::fs::read(output.join(&rel)).unwrap(), std::fs::read(generation.join(&rel)).unwrap(), "{rel}");
        assert!(!rel.starts_with("_gated") && !rel.starts_with("plan/"), "{rel}");
    }
    let private = crate::build::manifest::publish_view::preview_only(&generation).unwrap();
    let public: BTreeSet<String> = files_in(&generation).into_iter()
        .filter(|rel| !private.contains(rel) && !crate::build::emit::members::withheld(rel)).collect();
    assert_eq!(files_in(output), public);
}

// Only a Mac keeps the generation record that proves a file unchanged; elsewhere every file is copied again.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_nobody_touched_is_not_copied_again() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (site, mp, output) = first_output().await;
    let before = [inode(&output.join("index.html")), inode(&output.join("tide/index.html"))];
    assert_eq!(again(&mp, &output), output);
    assert_eq!([inode(&output.join("index.html")), inode(&output.join("tide/index.html"))], before);

    // An edit copies the page it changed, into the folder of the new generation.
    let script = files_in(&output).into_iter().find(|f| f.ends_with(".css")).expect("a stylesheet");
    let kept = inode(&output.join(&script));
    write(site.path(), "tide.md", "---\ntitle: Tide\n---\n\nHigh at one.\n");
    let edited = public_output(&mp, build(site.path()).await.generation_id()).unwrap();
    assert_ne!(edited, output);
    assert!(!output.exists());
    assert_eq!(inode(&edited.join(&script)), kept);
    assert_ne!(inode(&edited.join("tide/index.html")), before[1]);
    assert_true_copy(&mp, &edited);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_made_in_the_folder_to_upload_does_not_outlive_the_next_build() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, mp, output) = first_output().await;
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "index.html", "theirs");

    // Same length, and the modification time put back.
    let page = output.join("index.html");
    let was = std::fs::metadata(&page).unwrap();
    let mut bytes = std::fs::read(&page).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&page, bytes).unwrap();
    std::fs::File::options().write(true).open(&page).unwrap().set_modified(was.modified().unwrap()).unwrap();
    assert_eq!(std::fs::metadata(&page).unwrap().modified().unwrap(), was.modified().unwrap());
    again(&mp, &output);
    assert_true_copy(&mp, &output);

    // A file, a folder, the generation's folder and the whole output, each
    // replaced by a link out of the site.
    std::fs::remove_file(&page).unwrap();
    std::os::unix::fs::symlink(outside.path().join("index.html"), &page).unwrap();
    again(&mp, &output);
    assert_true_copy(&mp, &output);
    for linked in [output.join("tide"), output.clone(), mp.public_output_dir()] {
        std::fs::remove_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink(outside.path(), &linked).unwrap();
        again(&mp, &output);
        assert!(!linked.is_symlink());
        assert_true_copy(&mp, &output);
        assert_eq!(files_in(outside.path()), BTreeSet::from(["index.html".to_string()]));
        assert_eq!(std::fs::read_to_string(outside.path().join("index.html")).unwrap(), "theirs");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_turned_private_leaves_the_folder_to_upload() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (site, mp, _) = first_output().await;
    let cases = [("draft: true", "tide"), ("members: subscribers", "_gated")];
    for ((private, held), fails_first) in cases.into_iter().flat_map(|case| [(case, false), (case, true)]) {
        write(site.path(), "tide.md", "---\ntitle: Tide\n---\n\nHigh at noon.\n");
        let output = public_output(&mp, build(site.path()).await.generation_id()).unwrap();
        assert!(output.join("tide/index.html").is_file());

        write(site.path(), "tide.md", &format!("---\ntitle: Tide\n{private}\n---\n\nOpen.\n\n<!--members-only-->\n\nHigh at noon.\n"));
        let sealed = build(site.path()).await;
        if fails_first {
            // No folder at all, and nothing kept for the build after it.
            let source = mp.generation_dir(sealed.generation_id()).join("index.html");
            let mode = |mode| std::fs::set_permissions(&source, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            std::fs::remove_file(output.join("index.html")).unwrap();
            mode(0o000);
            assert!(public_output(&mp, sealed.generation_id()).is_err());
            assert!(!mp.public_output_dir().exists());
            mode(0o644);
        }

        let output = public_output(&mp, sealed.generation_id()).unwrap();
        assert!(!output.join(held).exists(), "{private}, after a failed build: {fails_first}");
        assert_true_copy(&mp, &output);
        for page in files_in(&output) {
            assert!(!String::from_utf8_lossy(&std::fs::read(output.join(&page)).unwrap()).contains("High at noon"), "{page}");
        }
    }
}

/// The copy of a generation file someone edited is not taken for what the
/// generation's record says, so it goes when the generation is put right.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_generation_file_does_not_stay_in_the_folder_to_upload() {
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, mp, output) = first_output().await;
    let source = mp.generation_dir(output.file_name().unwrap().to_str().unwrap()).join("tide/index.html");
    let (right, was) = (std::fs::read(&source).unwrap(), std::fs::metadata(&source).unwrap().modified().unwrap());
    std::fs::write(&source, "edited").unwrap();
    std::fs::remove_file(output.join("tide/index.html")).unwrap();
    again(&mp, &output);
    std::fs::write(&source, right).unwrap();
    std::fs::File::options().write(true).open(&source).unwrap().set_modified(was).unwrap();
    again(&mp, &output);
    assert_true_copy(&mp, &output);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_that_cannot_finish_the_folder_leaves_none() {
    use std::os::unix::fs::PermissionsExt;
    let _builds = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, mp, output) = first_output().await;
    let generation = output.file_name().unwrap().to_str().unwrap().to_string();

    let source = mp.generation_dir(&generation).join("tide/index.html");
    std::fs::remove_file(output.join("tide/index.html")).unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(public_output(&mp, &generation).is_err());
    assert!(!mp.public_output_dir().exists());
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o644)).unwrap();
    again(&mp, &output);
    assert_true_copy(&mp, &output);

    // A receipt that cannot be read proves nothing, and stops nothing.
    std::fs::write(mp.public_output_dir().with_extension("json"), "{\"gener").unwrap();
    again(&mp, &output);
    assert_true_copy(&mp, &output);

    let drafts = crate::build::manifest::publish_view::receipt_path(&mp.generations_dir(), &generation);
    std::fs::write(&drafts, "[\"plan/ind").unwrap();
    assert!(public_output(&mp, &generation).is_err());
    assert!(!mp.public_output_dir().exists());
}
