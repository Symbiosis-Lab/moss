use super::*;

#[cfg(test)]
mod caller_gate_and_confinement_tests {
    use super::*;

    // `refuse_unsafe_scrape_url`'s own tests (scheme, loopback, link-local,
    // the IPv4-mapped-IPv6 bypass, localhost, and the redirect-hop
    // revalidation this command's fetch path also depends on) live with the
    // function itself in `moss_build::vault::import::scrape::run` — this
    // file only wires it in as `start_native_import_task`'s second gate.

    // ── output_dir confinement (path traversal) ─────────────────────────

    /// Same call `start_native_import_task` makes to confine `output_dir` —
    /// proves a traversal attempt is refused before it ever reaches
    /// `scrape_to_folder` as a write target.
    #[test]
    fn output_dir_traversal_is_refused() {
        let project_root = std::path::Path::new("/Users/writer/my-site");
        let err = crate::vault::fs::validate_entry_path(
            project_root,
            "/Users/writer/my-site/../../etc",
        )
        .expect_err("a traversal output_dir must be refused");
        assert!(err.to_lowercase().contains("traversal"), "{err}");
    }

    #[test]
    fn output_dir_outside_the_vault_is_refused() {
        let project_root = std::path::Path::new("/Users/writer/my-site");
        crate::vault::fs::validate_entry_path(project_root, "/Users/writer/other-site")
            .expect_err("an output_dir outside the project root must be refused");
    }

    #[test]
    fn output_dir_inside_the_vault_is_accepted() {
        let temp = tempfile::tempdir().unwrap();
        let sub = temp.path().join("posts");
        std::fs::create_dir(&sub).unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let sub_canon = std::fs::canonicalize(&sub).unwrap();
        crate::vault::fs::validate_entry_path(&root, sub_canon.to_str().unwrap())
            .expect("a real subdirectory of the vault must be accepted");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore] // network: hits https://example.com/; run with --ignored for integration smoke
    async fn import_task_succeeds_drives_panel_task() {
        use std::sync::{Arc, Mutex};
        use crate::tasks::{TaskRegistry, TaskScope, TaskKind, TaskState, WindowId};

        let emitted: Arc<Mutex<Vec<crate::tasks::PanelTaskWire>>> = Arc::new(Mutex::new(vec![]));
        let emitted_clone = Arc::clone(&emitted);
        let reg = Arc::new(TaskRegistry::new());
        reg.set_emitter(Box::new(move |wire| {
            emitted_clone.lock().unwrap().push(wire);
        }));

        let result = run_import_with_registry(
            "https://example.com/".to_string(),
            std::env::temp_dir().to_string_lossy().to_string(),
            ImportOptions::default(),
            "example.com",
            reg.clone(),
            WindowId::from("main"),
        ).await;

        assert!(result.is_ok(), "expected Ok from scrape");
        let snaps = emitted.lock().unwrap();
        assert!(
            snaps.iter().any(|w| matches!(w.state, TaskState::Running { .. })),
            "expected at least one Running snapshot"
        );
        assert!(
            matches!(snaps.last().unwrap().state, TaskState::Succeeded { .. }),
            "expected final Succeeded snapshot; got {:?}", snaps.last().map(|w| &w.state)
        );
    }

    #[tokio::test]
    async fn import_task_failed_drives_panel_task_failed() {
        use std::sync::{Arc, Mutex};
        use crate::tasks::{TaskRegistry, TaskState, WindowId};

        let emitted: Arc<Mutex<Vec<crate::tasks::PanelTaskWire>>> = Arc::new(Mutex::new(vec![]));
        let emitted_clone = Arc::clone(&emitted);
        let reg = Arc::new(TaskRegistry::new());
        reg.set_emitter(Box::new(move |wire| {
            emitted_clone.lock().unwrap().push(wire);
        }));

        // Non-existent output_dir → scrape_to_folder returns Err immediately
        // (tasks.rs line 89: `if !out_dir.exists() { return Err(...) }`).
        let result = run_import_with_registry(
            "https://example.com/".to_string(),
            "/nonexistent_8675309/".to_string(),
            ImportOptions::default(),
            "example.com",
            reg.clone(),
            WindowId::from("main"),
        ).await;

        assert!(result.expect_err("expected Err from non-existent dir").reported, "the task's notice already said it");
        let snaps = emitted.lock().unwrap();
        // spawn fires before scrape_to_folder is called → at least one Running snapshot
        assert!(
            snaps.iter().any(|w| matches!(w.state, TaskState::Running { .. })),
            "expected at least one Running snapshot before failure"
        );
        assert!(
            matches!(snaps.last().unwrap().state, TaskState::Failed { .. }),
            "expected final Failed snapshot; got {:?}", snaps.last().map(|w| &w.state)
        );
    }
}


#[test]
fn new_import_folder_preparation_preserves_existing_content_and_returns_canonical_path() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let folder = home.join("new-site");
    let prepared = prepare_new_import_folder(&folder, home).unwrap();
    assert_eq!(prepared, std::fs::canonicalize(&folder).unwrap());
    std::fs::write(folder.join("keep.md"), "keep this").unwrap();
    assert!(prepare_new_import_folder(&folder, home).is_err());
    assert_eq!(std::fs::read_to_string(folder.join("keep.md")).unwrap(), "keep this");
    assert!(prepare_new_import_folder(std::path::Path::new("relative"), home).is_err());
    assert!(prepare_new_import_folder(&home.join("untouched/../escape"), home).is_err());
    assert!(!home.join("untouched").exists());
}

#[test]
fn admission_refuses_credentials_relative_paths_and_unsafe_network_sources() {
    for source in [
        "https://user:password@example.com", "https://user@example.com",
        "http://127.0.0.1/", "http://[::1]/", "http://localhost/",
        "http://169.254.169.254/", "ftp://example.com", "file:///etc/passwd", "not a URL", "relative/export.zip",
    ] {
        assert!(admit_source(source).is_err(), "accepted {source}");
    }
    admit_source("https://writer.example/posts").unwrap();
    admit_source(&std::env::temp_dir().join("ghost.zip").to_string_lossy()).unwrap();
}

#[test]
fn the_task_is_named_after_the_host_or_the_file() {
    assert_eq!(source_name("https://writer.example/posts"), "writer.example");
    assert_eq!(source_name("/Users/someone/ghost-export.zip"), "ghost-export.zip");
}

/// A local export is read by the engine: its kind and its site's host, not a refusal.
#[tokio::test]
async fn a_local_ghost_export_is_recognised_as_ghost_and_a_plain_file_as_an_export() {
    let dir = tempfile::tempdir().unwrap();
    let export = dir.path().join("export");
    std::fs::create_dir(&export).unwrap();
    std::fs::write(export.join("export.json"), r#"{"db":[{"data":{"posts":[],"settings":[{"key":"title","value":"Writer"}]}}]}"#).unwrap();
    std::fs::write(export.join("site.json"), r#"{"url":"https://writer.example/"}"#).unwrap();
    let found = recognise_import_source(export.to_string_lossy().into_owned(), true).await.unwrap();
    assert!(matches!(found.kind, SourceKind::Ghost));
    assert_eq!(found.host.as_deref(), Some("writer.example"));
    assert_eq!(found.title.as_deref(), Some("Writer"));
    assert_eq!(found.admin, None, "a file has no sign-in");
    let page = dir.path().join("page.html");
    std::fs::write(&page, "<p>not a Ghost export</p>").unwrap();
    assert!(matches!(recognise_import_source(page.to_string_lossy().into_owned(), true).await.unwrap().kind, SourceKind::File));
}

/// A dropped Ghost export: its readers end as the folder's waiting list, the
/// one the door asks about, and no other copy is left anywhere.
#[cfg(unix)]
#[tokio::test]
async fn a_dropped_export_with_readers_ends_as_the_folders_waiting_list() {
    use crate::vault::ghost_import::bundle;
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    let root = tempfile::tempdir().unwrap();
    let (site, data, cache) = (root.path().join("site"), root.path().join("data"), root.path().join("cache"));
    std::fs::create_dir(&site).unwrap();
    let export = root.path().join("export");
    std::fs::create_dir(&export).unwrap();
    std::fs::write(export.join("export.json"), r#"{"db":[{"data":{"posts":[{"id":"1","uuid":"u1","slug":"hello","title":"Hello","html":"<p>Public words.</p>","status":"published","visibility":"public"}],"settings":[{"key":"title","value":"Writer"}]}}]}"#).unwrap();
    std::fs::write(export.join("site.json"), r#"{"url":"https://writer.example/"}"#).unwrap();
    std::fs::write(export.join("members.json"), r#"{"members":[{"email":"one@example.test","subscribed":true},{"email":"two@example.test","subscribed":true},{"email":"unknown@example.test"}]}"#).unwrap();
    let ended = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    registry.set_emitter(Box::new({
        let ended = ended.clone();
        move |wire| if let crate::tasks::TaskState::Succeeded { receipt, .. } = wire.state { ended.lock().unwrap().push(receipt) }
    }));
    let import = || import_keeping_readers(export.to_string_lossy().into_owned(), true, site.to_string_lossy().into_owned(), false,
        Readers { project: &site, data: &data, cache: &cache },
        "export", registry.clone(), "main".into());
    let files_named = |dir: &std::path::Path| walkdir::WalkDir::new(dir).into_iter().filter_map(Result::ok)
        .filter(|entry| entry.file_name() == "members.json").count();

    let (imported, kept) = import().await;
    let written = imported.unwrap().total_pages;
    assert!(written > 0);
    assert!(kept, "this import's readers are the list, so they are announced");
    let waiting = bundle::pending_members(&data, &site).unwrap().expect("the readers wait for the folder");
    assert_eq!(waiting.readers, 2);
    assert_eq!(std::fs::read_dir(data.join("imports")).unwrap().count(), 1, "one list, no orphan beside it");
    assert_eq!(files_named(&data), 1);
    assert_eq!(files_named(&site), 0, "no reader in the folder");

    // Imported again while that list waits: the list stays as it was and the
    // new readers are not kept anywhere, nor announced as this import's.
    let (imported, kept) = import().await;
    let again = imported.unwrap();
    assert_eq!((again.total_pages, again.kept_pages), (0, written), "the folder already has every page");
    assert!(!kept);
    let still = bundle::pending_members(&data, &site).unwrap().unwrap();
    assert_eq!((still.id.as_str(), still.readers), (waiting.id.as_str(), 2));
    assert_eq!(files_named(&data), 1);
    assert_eq!(files_named(&cache), 0);
    assert_eq!(files_named(&site), 0);
    // No renderer draws this task's receipt: the editor words both counts itself.
    assert_eq!(*ended.lock().unwrap(), [None, None]);
}

/// The engine keeps an export's readers before it writes a page, so a folder it
/// cannot write fails after they are kept: the failed import keeps none of
/// them, and the retry is not refused for a list nobody can use.
#[cfg(unix)]
#[tokio::test]
async fn a_failed_import_keeps_no_readers_and_the_retry_starts() {
    use crate::vault::ghost_import::bundle;
    use std::os::unix::fs::PermissionsExt;
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    let root = tempfile::tempdir().unwrap();
    let (site, data, cache) = (root.path().join("site"), root.path().join("data"), root.path().join("cache"));
    std::fs::create_dir(&site).unwrap();
    let export = root.path().join("export");
    std::fs::create_dir(&export).unwrap();
    std::fs::write(export.join("export.json"), r#"{"db":[{"data":{"posts":[{"id":"1","uuid":"u1","slug":"hello","title":"Hello","html":"<p>Public words.</p>","status":"published","visibility":"public"}],"settings":[{"key":"title","value":"Writer"}]}}]}"#).unwrap();
    std::fs::write(export.join("site.json"), r#"{"url":"https://writer.example/"}"#).unwrap();
    std::fs::write(export.join("members.json"), r#"{"members":[{"email":"one@example.test"},{"email":"two@example.test"}]}"#).unwrap();
    let registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    let import = || import_keeping_readers(export.to_string_lossy().into_owned(), true, site.to_string_lossy().into_owned(), false,
        Readers { project: &site, data: &data, cache: &cache },
        "export", registry.clone(), "main".into());

    std::fs::set_permissions(&site, std::fs::Permissions::from_mode(0o555)).unwrap();
    let (failed, kept) = import().await;
    std::fs::set_permissions(&site, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failed.is_err());
    assert!(!kept, "nothing to announce");
    assert!(bundle::pending_members(&data, &site).unwrap().is_none());
    assert_eq!(std::fs::read_dir(data.join("imports")).unwrap().count(), 0, "no reader data is left behind");

    let (retried, kept) = import().await;
    assert!(retried.unwrap().total_pages > 0);
    assert!(kept, "the retry's readers are the list");
}

#[tokio::test]
async fn ghost_export_replays_its_phase_to_a_late_listener_and_stops_by_the_same_id() {
    use std::sync::{Arc, Mutex};
    let registry = Arc::new(crate::tasks::TaskRegistry::new());
    let task = ImportTask::start(registry.clone(), "main".into(), engine::CancellationToken::new(), Some("Ghost"));
    task.handle.progress(None, Some("Export".into()));
    let id = task.handle.id;
    let seen = Arc::new(tokio::sync::Notify::new());
    let wires = Arc::new(Mutex::new(Vec::new()));
    registry.set_emitter(Box::new({
        let wires = wires.clone();
        let seen = seen.clone();
        move |wire| {
            wires.lock().unwrap().push(wire);
            seen.notify_one();
        }
    }));
    let result = task.track(async {
        tokio::time::timeout(std::time::Duration::from_secs(2), seen.notified()).await.unwrap();
        assert!(running::stop(id));
        assert!(task.cancel.is_cancelled());
        Err("Import cancelled.".into())
    }).await;
    assert!(task.finish(result).is_err());
    assert!(!running::stop(id));
    let wires = wires.lock().unwrap();
    assert!(wires.iter().all(|w| w.id == id && w.title.as_deref() == Some("Ghost")));
    assert!(matches!(&wires[0].state, crate::tasks::TaskState::Running { message: Some(m), .. } if m == "Export"));
    assert!(matches!(wires.last().unwrap().state, crate::tasks::TaskState::Cancelled));
}

#[tokio::test]
async fn ghost_stop_after_ledger_reconciles_committed_pages_and_finishes_cancelled() {
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    let bundle = root.path().join("export");
    std::fs::create_dir(&site).unwrap();
    std::fs::create_dir(&bundle).unwrap();
    std::fs::write(bundle.join("site.json"), r#"{"url":"http://127.0.0.1:9/"}"#).unwrap();
    std::fs::write(bundle.join("export.json"), r#"{"db":[{"data":{"posts":[{"id":"one","uuid":"u1","slug":"one","type":"post","status":"published","visibility":"public","html":"<p>Words</p>","title":"One"}]}}]}"#).unwrap();
    let registry = Arc::new(crate::tasks::TaskRegistry::new());
    let task = ImportTask::start(registry, "main".into(), engine::CancellationToken::new(), Some("Ghost"));
    let refreshes = AtomicUsize::new(0);
    let result = task.run(bundle.to_string_lossy().into_owned(), site.to_string_lossy().into_owned(),
        ImportOptions { capture_ghost_design: true, ..Default::default() }, "test", || {
            assert!(site.join("index.md").is_file());
            if refreshes.fetch_add(1, Ordering::Relaxed) == 0 { assert!(running::stop(task.handle.id)); }
        }).await;
    assert_eq!(task.finish(result).unwrap_err().message, "Import cancelled.");
    assert_eq!(refreshes.load(Ordering::Relaxed), 2);
}

/// A running import is a top-level preview row with no title, so the panel
/// draws its message: where from, and how many pages it has done so far.
#[tokio::test]
async fn a_running_import_says_where_from_and_how_many_pages() {
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    let root = tempfile::tempdir().unwrap();
    let (site, export) = (root.path().join("site"), root.path().join("export"));
    std::fs::create_dir(&site).unwrap();
    std::fs::create_dir(&export).unwrap();
    let post = |n: u8| format!(r#"{{"id":"{n}","uuid":"u{n}","slug":"post-{n}","title":"Post {n}","html":"<p>Words {n}.</p>","status":"published","visibility":"public"}}"#);
    std::fs::write(export.join("export.json"), format!(r#"{{"db":[{{"data":{{"posts":[{},{},{}],"settings":[{{"key":"title","value":"Writer"}}]}}}}]}}"#, post(1), post(2), post(3))).unwrap();
    std::fs::write(export.join("site.json"), r#"{"url":"https://writer.example/"}"#).unwrap();
    let wires = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    registry.set_emitter(Box::new({
        let wires = wires.clone();
        move |wire| wires.lock().unwrap().push(wire)
    }));

    let imported = run_import_with_registry(export.to_string_lossy().into_owned(), site.to_string_lossy().into_owned(),
        ImportOptions::default(), "writer.example", registry, "main".into()).await;

    assert!(imported.unwrap().total_pages >= 3);
    let wires = wires.lock().unwrap();
    assert!(wires.iter().all(|w| w.scope == crate::tasks::TaskScope::Preview && w.parent.is_none() && w.title.is_none()));
    let said: Vec<_> = wires.iter().filter_map(|w| match &w.state {
        crate::tasks::TaskState::Running { message: Some(m), .. } => Some(m.as_str()),
        _ => None,
    }).collect();
    assert!(said.contains(&"Importing from writer.example"), "{said:?}");
    assert!(said.contains(&"Importing from writer.example · 1 page"), "{said:?}");
    assert!(said.contains(&"Importing from writer.example · 2 pages"), "{said:?}");
    assert!(matches!(wires.last().unwrap().state, crate::tasks::TaskState::Succeeded { receipt: None, .. }));
}

/// A site on the person's own network, at an address nothing answers on.
const OWN_NETWORK_SITE: &str = "http://10.255.255.1:9/";

/// Whether the engine refused `result`'s address as a private address the person did not give.
fn refused_as_not_given<T, E: std::fmt::Debug>(result: Result<Result<T, E>, tokio::time::error::Elapsed>) -> bool {
    matches!(result, Ok(Err(e)) if format!("{e:?}").contains("other than the one you gave"))
}

#[test]
fn the_own_site_is_the_typed_address_and_never_a_file_or_a_link() {
    assert_eq!(own_site("  http://10.0.0.7/blog ", true), Some("http://10.0.0.7/blog".into()));
    assert_eq!(own_site("http://10.0.0.7/blog", false), None);
    assert_eq!(own_site("/Users/writer/export.zip", true), None);
}

/// Runs `work` for at most three seconds. The runtime is dropped without
/// waiting for the connect the engine left blocking on a silent address.
fn within_three_seconds<F: std::future::Future>(work: F) -> Result<F::Output, tokio::time::error::Elapsed> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let outcome = runtime.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(3), work).await });
    runtime.shutdown_background();
    outcome
}

#[test]
fn a_typed_address_on_the_persons_network_is_looked_at() {
    let seen = within_three_seconds(recognise_import_source(OWN_NETWORK_SITE.into(), true));
    assert!(!refused_as_not_given(seen.map(|found| found.map_err(|refusal| format!("{refusal:?}")))));
}

#[test]
fn an_address_on_the_persons_network_filled_by_a_link_is_refused() {
    let seen = within_three_seconds(recognise_import_source(OWN_NETWORK_SITE.into(), false));
    assert!(matches!(seen, Ok(Err(ImportRefusal::FromLink))));
}

/// An import dropped mid-run, as the Ghost door does when the folder changes,
/// ends its row rather than leaving it in the panel.
#[test]
fn an_import_dropped_unfinished_ends_its_row() {
    let root = tempfile::tempdir().unwrap();
    let ended = std::sync::Arc::new(std::sync::Mutex::new(None));
    let registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    registry.set_emitter(Box::new({
        let ended = ended.clone();
        move |wire| *ended.lock().unwrap() = Some(wire.state)
    }));
    let options = ImportOptions { own_site: Some(OWN_NETWORK_SITE.into()), ..Default::default() };
    let import = run_import_with_registry(OWN_NETWORK_SITE.into(), root.path().to_string_lossy().into_owned(),
        options, "10.255.255.1", registry, "main".into());
    assert!(within_three_seconds(import).is_err(), "nothing answers, so the import is still running when dropped");
    assert!(matches!(*ended.lock().unwrap(), Some(crate::tasks::TaskState::Cancelled)));
}

#[test]
fn a_typed_address_on_the_persons_network_is_imported() {
    let root = tempfile::tempdir().unwrap();
    let (site, data, cache) = (root.path().join("site"), root.path().join("data"), root.path().join("cache"));
    std::fs::create_dir(&site).unwrap();
    let import = import_keeping_readers(OWN_NETWORK_SITE.into(), true, site.to_string_lossy().into_owned(), false,
        Readers { project: &site, data: &data, cache: &cache },
        "10.255.255.1", std::sync::Arc::new(crate::tasks::TaskRegistry::new()), "main".into());
    let imported = within_three_seconds(async { import.await.0 });
    assert!(!refused_as_not_given(imported));
}

/// Whole-site crawls the stop and quit tests run against: the site asks for a
/// 30 second pause between requests, so a crawl is always in a wait.
mod stopping {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    // Loopback admission and quitting affect every import in this process.
    fn isolated_crawl() -> bool {
        let name = std::thread::current().name().unwrap().to_owned();
        let args = ["--exact", name.as_str(), "--test-threads=1"];
        if std::env::args().skip(1).eq(args.map(String::from)) {
            moss_build::vault::import::scrape::fetch::allow_loopback();
            return true;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(args).output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && stdout.contains("test result: ok. 1 passed; 0 failed"),
            "{stdout}\n{}", String::from_utf8_lossy(&output.stderr));
        false
    }

    struct Run {
        site: tempfile::TempDir,
        result: Result<ScrapeResult, ImportError>,
        last: Option<crate::tasks::TaskState>,
        took: Duration,
    }

    fn page(text: &str) -> String {
        format!("<html><body><article><p>{text}, long enough to be extracted as content by the generic scorer.</p></article></body></html>")
    }

    async fn slow_site() -> mockito::ServerGuard {
        let mut server = mockito::Server::new_async().await;
        let base = server.url();
        server.mock("GET", "/robots.txt").with_body(format!("Sitemap: {base}/sitemap.xml\nCrawl-delay: 30\n")).create_async().await;
        let urls: String = ["a", "b", "c"].iter().map(|p| format!("<url><loc>{base}/{p}</loc></url>")).collect();
        server.mock("GET", "/sitemap.xml").with_header("content-type", "application/xml")
            .with_body(format!("<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>")).create_async().await;
        for path in ["/", "/a", "/b", "/c"] {
            server.mock("GET", path).with_header("content-type", "text/html").with_body(page(&format!("Page {path}"))).create_async().await;
        }
        server
    }

    /// Crawls `server` whole, runs `stop` once the first page is fetched and
    /// the crawl is waiting out the site's pause.
    async fn crawl_then<F, Fut>(server: &mockito::ServerGuard, stop: F) -> Run
    where F: FnOnce(crate::tasks::TaskId) -> Fut, Fut: std::future::Future<Output = ()> {
        moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
        let site = tempfile::tempdir().unwrap();
        let wires = Arc::new(Mutex::new(Vec::new()));
        let registry = Arc::new(crate::tasks::TaskRegistry::new());
        registry.set_emitter(Box::new({ let wires = wires.clone(); move |wire| wires.lock().unwrap().push(wire) }));
        let options = ImportOptions { recursive: true, own_site: Some(server.url()), ..Default::default() };
        let started = Instant::now();
        let import = run_import_with_registry(server.url(), site.path().to_string_lossy().into_owned(), options, "example.com", registry, "main".into());
        let stopper = async {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let id = wires.lock().unwrap().first().expect("the row exists").id;
            stop(id).await;
        };
        let (result, ()) = tokio::join!(import, stopper);
        let last = wires.lock().unwrap().last().map(|wire| wire.state.clone());
        Run { site, result, last, took: started.elapsed() }
    }

    fn md_files(site: &std::path::Path) -> usize {
        std::fs::read_dir(site).unwrap().filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "md")).count()
    }

    fn assert_stopped_with_the_first_page(run: &Run) {
        assert!(run.took < Duration::from_secs(10), "the stop ended the wait: {:?}", run.took);
        let scrape = run.result.as_ref().expect("a stopped import still succeeds");
        assert!(scrape.stopped && scrape.success, "{scrape:?}");
        assert_eq!(scrape.total_pages, 1);
        assert_eq!(md_files(run.site.path()), 1, "the fetched page is on disk");
        let Some(crate::tasks::TaskState::Succeeded { receipt, .. }) = &run.last else { panic!("{:?}", run.last) };
        assert_eq!(receipt.as_deref(), Some(crate::infra::app_advisory::fmt("import_stopped", &[("count", "1")]).as_str()));
    }

    /// The row's Stop button runs `cancel_task`, which stops the import by its task id.
    #[tokio::test]
    async fn stopping_during_the_crawl_delay_ends_at_once_and_keeps_the_pages() {
        if !isolated_crawl() { return; }
        let server = slow_site().await;
        let run = crawl_then(&server, |id| async move { assert!(running::stop(id)); }).await;
        assert_stopped_with_the_first_page(&run);
    }

    /// A quit stops every running import and waits for it to write.
    #[tokio::test]
    async fn quitting_mid_crawl_writes_the_pages_fetched() {
        if !isolated_crawl() { return; }
        let server = slow_site().await;
        let run = crawl_then(&server, |_| running::stop_all(Duration::from_secs(10))).await;
        assert_stopped_with_the_first_page(&run);
    }

    /// A site larger than the page cap: the import brings the cap's worth and says so.
    #[tokio::test]
    async fn a_crawl_cut_by_the_page_cap_says_so() {
        if !isolated_crawl() { return; }
        moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
        let mut server = mockito::Server::new_async().await;
        let links: String = (1..=205).map(|n| format!("<a href=\"/p{n}\">Page {n}</a> ")).collect();
        server.mock("GET", "/").with_header("content-type", "text/html")
            .with_body(page(&format!("Home {links}"))).create_async().await;
        server.mock("GET", mockito::Matcher::Regex(r"^/p\d+$".into())).with_header("content-type", "text/html")
            .with_body(page("A page of the site")).create_async().await;
        let site = tempfile::tempdir().unwrap();
        let last = Arc::new(Mutex::new(None));
        let registry = Arc::new(crate::tasks::TaskRegistry::new());
        registry.set_emitter(Box::new({ let last = last.clone(); move |wire| *last.lock().unwrap() = Some(wire.state) }));
        let options = ImportOptions { recursive: true, own_site: Some(server.url()), ..Default::default() };
        let scrape = run_import_with_registry(server.url(), site.path().to_string_lossy().into_owned(), options, "example.com", registry, "main".into())
            .await.expect("the import succeeds");
        assert!(scrape.capped && !scrape.stopped, "{scrape:?}");
        let Some(crate::tasks::TaskState::Succeeded { receipt, .. }) = last.lock().unwrap().clone() else { panic!("not succeeded") };
        assert_eq!(receipt, Some(crate::infra::app_advisory::fmt("import_capped", &[("count", &scrape.total_pages.to_string())])));
    }
}

#[test]
fn only_the_open_site_with_no_files_of_the_author_is_an_empty_site() {
    let site = tempfile::tempdir().unwrap();
    let sub = site.path().join("notes");
    std::fs::create_dir(site.path().join(".moss")).unwrap();
    assert!(is_empty_site(site.path(), site.path()), "moss's own folder is not the author's");
    let other = tempfile::tempdir().unwrap();
    assert!(!is_empty_site(other.path(), site.path()), "an empty folder that is not the open site");
    std::fs::create_dir(&sub).unwrap();
    assert!(!is_empty_site(&sub, site.path()), "an empty folder in a site is not the site");
    std::fs::remove_dir(&sub).unwrap();
    std::fs::write(site.path().join("mine.md"), "Mine").unwrap();
    assert!(!is_empty_site(site.path(), site.path()));
    assert!(!is_empty_site(&site.path().join("gone"), &site.path().join("gone")));
}
