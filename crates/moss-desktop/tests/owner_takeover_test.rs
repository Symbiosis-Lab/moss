//! Desktop admission against a separate process holding the real owner lock.
use std::{fs, io::{BufRead, BufReader, Read, Write}, path::PathBuf, process::{Command, Stdio}};
use moss::preview::takeover::{EngineHandle, EngineState};
use moss_build::ops::serve::{ownership::{acquire, HostKind}, start_server, InvokeCtx, ServeConfig};

static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Holder(std::process::Child, BufReader<std::process::ChildStdout>);
impl Drop for Holder {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

struct Site { dir: tempfile::TempDir, folder: PathBuf }
impl Site {
    fn new() -> Self {
        let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let folder = dir.path().join("site");
        fs::create_dir_all(folder.join(".moss/build.nosync/current")).unwrap();
        fs::write(folder.join("index.md"), "# Editable\n").unwrap();
        fs::create_dir(dir.path().join("home")).unwrap();
        std::env::set_var("MOSS_HOME", dir.path().join("home"));
        Self { dir, folder }
    }
    fn hold(&self, mode: &str) -> Holder {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "hold_the_folder", "--nocapture"])
            .env("HOLD_FOLDER", &self.folder).env("HOLD_MODE", mode)
            .env("MOSS_HOME", self.dir.path().join("home"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut holder = Holder(child, BufReader::new(stdout));
        assert!(holder.1.by_ref().lines().map_while(Result::ok).any(|s| s == "held"));
        holder
    }
}
impl Drop for Site { fn drop(&mut self) { std::env::remove_var("MOSS_HOME"); } }

#[tokio::test]
#[ignore = "child process fixture"]
async fn hold_the_folder() {
    let folder = PathBuf::from(std::env::var("HOLD_FOLDER").unwrap());
    let mode = std::env::var("HOLD_MODE").unwrap();
    let (_guard, server) = if mode == "unresponsive" {
        (Some(acquire(&folder, HostKind::Cli, "0.15.23".into(), "http://127.0.0.1:9".into()).unwrap()), None)
    } else {
        let cell = moss_build::moss_paths::Served::initial(&moss_build::moss_paths::MossPaths::new(&folder)).into_cell();
        let server = start_server(ServeConfig {
            kind: if mode == "desktop" { HostKind::Desktop } else { HostKind::Cli },
            invoke: Some(InvokeCtx::standalone()),
            ..ServeConfig::new(cell, 62170)
        }).await.unwrap();
        let kind = if mode == "desktop" { HostKind::Desktop } else { HostKind::Cli };
        let guard = acquire(&folder, kind, mode, format!("http://127.0.0.1:{}", server.0)).unwrap();
        (Some(guard), Some(server))
    };
    println!("held");
    tokio::task::spawn_blocking(|| { let mut line = String::new(); std::io::stdin().read_line(&mut line).unwrap(); }).await.unwrap();
    if let Some((port, _, shutdown)) = server {
        shutdown.send(()).unwrap();
        while moss_build::ops::serve::port::verify_server_ready(port).await.is_ok() { tokio::task::yield_now().await; }
    }
    println!("offline");
    std::future::pending::<()>().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn attaches_without_yield_to_older_newer_and_desktop_owners() {
    let _env = ENV.lock().await;
    for version in ["0.15.23", "99.0.0", "desktop"] {
        let site = Site::new();
        let _holder = site.hold(version);
        let state = EngineState::default();
        let handle = state.resolve(&site.folder, "0.15.28".into()).await.unwrap();
        assert!(matches!(handle, EngineHandle::Attached(_)));
        assert!(handle.local().is_none());
        let view = handle.view();
        assert_eq!(view.engine_version.as_deref(), Some(version));
        assert!(view.preview_port.is_some());
        let serialized = serde_json::to_string(&view).unwrap();
        assert!(!serialized.contains("token"));
        // A second open still attaches: no automatic yield stopped the holder.
        assert!(matches!(state.resolve(&site.folder, "0.15.28".into()).await.unwrap(), EngineHandle::Attached(_)));
        // Source I/O remains available before any desktop build has run.
        let changed = "# Saved from desktop\n";
        let path = site.folder.join("index.md");
        let read = fs::read(&path).unwrap();
        let result = moss_build::editor::content::persist_editor_content(
            &path.to_string_lossy(), &serde_json::json!({}), changed,
            &moss_build::editor::content::content_hash(&read), false,
            &[],
        ).unwrap();
        assert!(matches!(result, moss_build::editor::content::SaveResult::Saved { .. }));
        assert_eq!(fs::read_to_string(site.folder.join("index.md")).unwrap(), changed);
    }
}

#[tokio::test]
async fn unresponsive_owner_never_authorizes_a_second_writer_retry_acquires_after_exit() {
    let _env = ENV.lock().await;
    let site = Site::new();
    let holder = site.hold("unresponsive");
    let state = EngineState::default();
    for _ in 0..2 {
        let handle = state.resolve(&site.folder, "0.15.28".into()).await.unwrap();
        assert!(matches!(handle, EngineHandle::Unresponsive { .. }));
        let path = site.folder.join("index.md");
        let read = fs::read(&path).unwrap();
        moss_build::editor::content::persist_editor_content(
            &path.to_string_lossy(), &serde_json::json!({}), "Still editable\n",
            &moss_build::editor::content::content_hash(&read), false,
            &[],
        ).unwrap();
        assert!(handle.local().is_none());
    }
    drop(holder);
    let local = state.resolve(&site.folder, "0.15.28".into()).await.unwrap();
    let guard = local.local().expect("only released kernel lock permits startup");
    assert!(guard.replaced_stale_record());
}

#[tokio::test]
async fn switching_folders_does_not_rekey_local_authority_onto_an_attached_folder() {
    let _env = ENV.lock().await;
    let site = Site::new();
    let _holder = site.hold("0.15.23");
    let other = site.dir.path().join("other");
    fs::create_dir(&other).unwrap();
    let state = EngineState::default();
    assert!(state.resolve(&other, "0.15.28".into()).await.unwrap().local().is_some());
    assert!(state.resolve(&site.folder, "0.15.28".into()).await.unwrap().local().is_none());
}

#[tokio::test]
async fn ownership_outlives_cancelled_sessions_and_all_writer_leases() {
    let _env = ENV.lock().await;
    let site = Site::new();
    let state = EngineState::default();
    let handle = state.resolve(&site.folder, "0.15.28".into()).await.unwrap();
    let writer = handle.local().unwrap();
    let session = moss_build::system::folder_session::FolderSession::new(site.folder.clone());
    writer.bind_session(session.clone());
    let background = session.hold_ui_bound();
    drop(handle);
    let (_, handle) = state.take_except(None).pop().unwrap();
    assert!(session.cancel.is_cancelled());
    let EngineHandle::Local(retired) = handle else { panic!("a local owner") };
    let drain = retired.drain(&site.folder);
    tokio::pin!(drain);
    tokio::select! {
        biased;
        _ = &mut drain => panic!("released while foreground and background writers live"),
        _ = tokio::task::yield_now() => {}
    }
    drop(writer);
    assert!(moss_build::infra::folder_lock::try_acquire_named(&site.folder, "owner").unwrap().is_none());
    tokio::select! {
        biased;
        _ = &mut drain => panic!("released while a background writer lives"),
        _ = tokio::task::yield_now() => {}
    }
    drop(background);
    drain.await;
    assert!(moss_build::infra::folder_lock::try_acquire_named(&site.folder, "owner").unwrap().is_some());
}

#[tokio::test]
async fn publish_identity_refuses_a_new_active_folder_under_the_old_folders_lease() {
    let _env = ENV.lock().await;
    let site = Site::new();
    let _holder = site.hold("0.15.23");
    let local = site.dir.path().join("local");
    fs::create_dir(&local).unwrap();
    let engines = EngineState::default();
    let _lease = engines.resolve(&local, "0.15.28".into()).await.unwrap().local().unwrap();
    let app = moss::state::AppState::new();
    app.set_project(local.clone());
    let admitted = app.require_project_path().unwrap();
    app.set_project(site.folder.clone());

    let refusal = app.publish_identity(&admitted, Some("local-site")).unwrap_err();
    assert_eq!(refusal.to_string(), "The open folder has changed");
    assert_eq!(app.resolve_identity_for(&admitted).unwrap_err(), "The open folder has changed");
    assert!(!local.join(".moss/identity").exists());
    assert!(!site.folder.join(".moss/identity").exists());
    assert!(engines.resolve(&site.folder, "0.15.28".into()).await.unwrap().local().is_none());

    // A matching service still reaches the ordinary missing-key refusal.
    // No test keys or system credential store are read by either branch.
    app.set_project(admitted.clone());
    assert!(matches!(app.publish_identity(&admitted, Some("local-site")), Err(moss_build::deploy::PublishError::NotSignedIn { .. })));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unresponsive_attachment_keeps_last_preview_and_closing_does_not_stop_owner() {
    let _env = ENV.lock().await;
    let site = Site::new();
    let mut holder = site.hold("0.15.23");
    let state = EngineState::default();
    let port = state.resolve(&site.folder, "0.15.28".into()).await.unwrap().view().preview_port;
    drop(state.take_except(None));
    assert!(matches!(state.resolve(&site.folder, "0.15.28".into()).await.unwrap(), EngineHandle::Attached(_)), "closing an attachment must leave its owner serving");
    holder.0.stdin.as_mut().unwrap().write_all(b"offline\n").unwrap();
    let mut line = String::new();
    holder.1.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "offline");
    let unavailable = state.resolve(&site.folder, "0.15.28".into()).await.unwrap();
    assert!(matches!(unavailable, EngineHandle::Unresponsive { .. }));
    assert_eq!(unavailable.view().preview_port, port);
    assert!(unavailable.local().is_none());
}
