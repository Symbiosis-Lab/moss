//! A build on a folder an older moss built, its output still in it, writes to
//! this computer's store and leaves the older output and a sync client's copy
//! of the shared store as they are.

use std::path::{Path, PathBuf};

use moss_build::build::cache::ObjectStore;
use moss_build::build::{null_sink, BuildTrigger, PipelineConfig, PluginMode};
use moss_build::cli::host::cli_host_ports;
use moss_build::vault_root::VaultRoot;

fn blob(dir: &Path, bytes: &[u8]) -> String {
    ObjectStore::new(dir.to_path_buf()).store_bytes(bytes).expect("stored")
}

fn site() -> (tempfile::TempDir, PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new().prefix("moss-tree-migration").tempdir_in(&base).unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    std::fs::write(folder.join("index.md"), "---\ntitle: Home\n---\n\nHello.\n").unwrap();
    (tmp, folder)
}

async fn build(turn: &crate::site::Turn, folder: &Path, trigger: BuildTrigger) {
    let folder_str = folder.to_string_lossy().to_string();
    crate::site::run(turn, PipelineConfig {
        root: VaultRoot::resolve(folder),
        progress: null_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: cli_host_ports(&moss_build::system::folder_session::FolderSession::new(std::path::PathBuf::from(&folder_str))),
        trigger, reason: None,
        exits_after_build: true,
        site_url_override: Some("https://example.com".to_string()),
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    })
    .await
    .expect("build");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_build_leaves_the_output_an_older_moss_kept_in_the_folder() {
    let turn = crate::site::turn();
    let (_tmp, folder) = site();
    let moss = folder.join(".moss");
    let left = ["build", "build 2", "build.nosync", "build.nosync 2", "cache 2"].map(|name| moss.join(name));
    let blobs = left.each_ref().map(|dir| {
        let objects = if dir.ends_with("cache 2") { dir.join("objects") } else { dir.join("cache").join("objects") };
        let oid = blob(&objects, dir.to_string_lossy().as_bytes());
        ObjectStore::new(objects).blob_path(&oid)
    });

    build(&turn, &folder, moss_build::build::BuildTrigger::Full).await;

    let paths = moss_build::moss_paths::MossPaths::new(&folder);
    assert!(paths.staging_dir().join("index.html").exists(), "the build wrote its output to the store");
    assert!(!paths.staging_dir().starts_with(&folder));
    for blob in &blobs {
        assert!(blob.exists(), "{} stays", blob.display());
    }
    assert!(paths.cache_objects().join(blobs[4].strip_prefix(left[4].join("objects")).unwrap()).exists(), "the copy's blob joined the store");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_rebuild_leaves_a_copys_entries_for_the_next_full_build() {
    let turn = crate::site::turn();
    let (_tmp, folder) = site();
    build(&turn, &folder, BuildTrigger::Full).await;
    let copy = folder.join(".moss").join("cache 2").join("objects");
    let oid = blob(&copy, b"only the copy holds this");
    let page = folder.join("index.md");
    std::fs::write(&page, "---\ntitle: Home\n---\n\nHello again.\n").unwrap();
    let paths = moss_build::moss_paths::MossPaths::new(&folder);
    let taken = ObjectStore::new(paths.cache_objects()).blob_path(&oid);

    build(&turn, &folder, BuildTrigger::ContentOnly(vec![page])).await;
    assert!(!taken.exists(), "an edit's rebuild does not list the copy");

    build(&turn, &folder, BuildTrigger::Full).await;
    assert!(taken.exists(), "the next full build takes it");
}
