use super::*;

#[test]
fn only_local_handles_authorize_writes_and_unresponsive_keeps_preview() {
    let unresponsive = EngineHandle::Unresponsive { last_preview: None };
    assert!(unresponsive.local().is_none());
    assert_eq!(unresponsive.view().mode, EngineMode::Unresponsive);
    assert_eq!(unresponsive.view().preview_port, None);
}

#[tokio::test]
async fn takeover_prepares_before_readiness_and_starts_serving_once() {
    let dir = tempfile::tempdir().unwrap();
    let session = crate::system::FolderSession::new(dir.path().into());
    let startup = SessionStartup::default();
    let events = Mutex::new(Vec::new());
    let start = || startup.start(&session, async {
        events.lock().unwrap().push("worker");
        events.lock().unwrap().push("sweep");
    }, Some(async {
        assert_eq!(*events.lock().unwrap(), ["worker", "sweep"]);
        events.lock().unwrap().push("build");
        Ok(())
    }), || events.lock().unwrap().push("serving"));
    let (first, duplicate) = tokio::join!(start(), start());
    first.unwrap();
    duplicate.unwrap();
    assert_eq!(*events.lock().unwrap(), ["worker", "sweep", "build", "serving"]);
}

#[tokio::test]
async fn open_preparation_and_takeover_share_startup_and_wait_for_readiness() {
    let dir = tempfile::tempdir().unwrap();
    let session = crate::system::FolderSession::new(dir.path().into());
    let startup = SessionStartup::default();
    startup.start(&session, async {}, None::<std::future::Ready<Result<(), String>>>, || panic!("open not ready")).await.unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let serving = std::sync::atomic::AtomicBool::new(false);
    let first = startup.start(&session, async { panic!("prepared twice") }, Some(async {
        rx.await.unwrap();
        Ok(())
    }), || serving.store(true, std::sync::atomic::Ordering::SeqCst));
    let duplicate = startup.start(&session, async { panic!("prepared twice") }, Some(async {
        panic!("duplicate readiness must join the first")
    }), || panic!("duplicate watch"));
    tokio::pin!(first, duplicate);
    tokio::select! {
        biased;
        _ = &mut first => panic!("must wait for readiness"),
        _ = &mut duplicate => panic!("must join readiness"),
        _ = tokio::task::yield_now() => {}
    }
    assert!(!serving.load(std::sync::atomic::Ordering::SeqCst));
    tx.send(()).unwrap();
    let (first, duplicate) = tokio::join!(first, duplicate);
    first.unwrap();
    duplicate.unwrap();
    assert!(serving.load(std::sync::atomic::Ordering::SeqCst));
}

#[tokio::test]
async fn failed_takeover_readiness_retries_without_replacing_services() {
    let dir = tempfile::tempdir().unwrap();
    let session = crate::system::FolderSession::new(dir.path().into());
    let startup = SessionStartup::default();
    let result = startup.start(&session, async {}, Some(async { Err("build failed".into()) }), || panic!("failed build started serving")).await;
    assert_eq!(result.unwrap_err(), "build failed");
    let mut served = false;
    startup.start(&session, async { panic!("worker/sweep replaced") }, Some(async { Ok(()) }), || served = true).await.unwrap();
    assert!(served);
}

#[tokio::test]
async fn cancellation_during_readiness_never_starts_serving() {
    let dir = tempfile::tempdir().unwrap();
    let session = crate::system::FolderSession::new(dir.path().into());
    let startup = SessionStartup::default();
    let result = startup.start(&session, async {}, Some(async {
        session.cancel.cancel();
        Ok(())
    }), || panic!("retired session started serving")).await;
    assert_eq!(result.unwrap_err(), "The open folder has changed");
    assert!(startup.start(&session, async { panic!("retired preparation") }, Some(async { panic!("retired readiness") }), || panic!("retired serving")).await.is_err());
}

#[tokio::test]
async fn same_folder_replacement_gets_fresh_startup_under_the_same_owner() {
    let dir = tempfile::tempdir().unwrap();
    let engines = EngineState::default();
    let owner = engines.resolve(dir.path(), "test".into()).await.unwrap().local().unwrap();
    let first = crate::system::FolderSession::new(dir.path().into());
    let old = owner.session(first.clone());
    old.startup.start(&first, async {}, Some(async { Ok(()) }), || {}).await.unwrap();
    first.cancel.cancel();
    let replacement = crate::system::FolderSession::new(dir.path().into());
    let new = owner.session(replacement.clone());
    assert!(Arc::ptr_eq(&new, &owner.session(replacement.clone())));
    assert!(!Arc::ptr_eq(&old, &new));
    let events = Mutex::new(Vec::new());
    new.startup.start(&replacement, async { events.lock().unwrap().push("prepare") }, Some(async { Ok(()) }), || events.lock().unwrap().push("serve")).await.unwrap();
    assert_eq!(*events.lock().unwrap(), ["prepare", "serve"]);
    drop(engines.take_except(None));
    assert!(replacement.cancel.is_cancelled());
}
