use super::*;
use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}};
use crate::system::window::ExtractedCookie;

struct Panel {
    trace: Mutex<Vec<&'static str>>,
    polls: AtomicUsize,
    signals: AtomicUsize,
    stop_after_capture: bool,
    initial: Signal,
    transient_read: bool,
    asked: Mutex<Vec<String>>,
}
impl Panel {
    fn new(initial: Signal) -> Self {
        Self { trace: Mutex::new(vec![]), polls: AtomicUsize::new(0), signals: AtomicUsize::new(0),
            stop_after_capture: false, initial, transient_read: false, asked: Mutex::new(vec![]) }
    }
}
#[async_trait::async_trait]
impl LoginPanel for Panel {
    async fn clear(&self, domain: &str) -> Result<(), String> {
        self.trace.lock().unwrap().push("clear");
        self.asked.lock().unwrap().push(format!("clear {domain}"));
        Ok(())
    }
    async fn open(&self, url: &url::Url) -> Result<(), String> {
        self.trace.lock().unwrap().push("open");
        self.asked.lock().unwrap().push(format!("open {url}"));
        Ok(())
    }
    async fn cookies(&self, domain: &str) -> Result<Vec<ExtractedCookie>, String> {
        self.trace.lock().unwrap().push("poll");
        self.asked.lock().unwrap().push(format!("cookies {domain}"));
        if self.transient_read && self.polls.fetch_add(1, Ordering::Relaxed) == 0 { return Err("transient read".into()); }
        Ok(vec![ExtractedCookie { name: SESSION_COOKIE.into(), value: "synthetic-cookie".into(), domain: domain.into() }])
    }
    async fn transferring(&self) -> Result<(), String> {
        self.trace.lock().unwrap().push("progress");
        Ok(())
    }
    async fn close(&self) -> Result<(), String> { self.trace.lock().unwrap().push("close"); Ok(()) }
    fn signal(&self) -> Signal {
        if self.stop_after_capture && self.signals.fetch_add(1, Ordering::Relaxed) > 0 { Signal::Cancel }
        else { self.initial }
    }
}

#[test]
fn poll_ignores_unrelated_or_empty_cookies_and_refuses_ambiguity() {
    let cookie = |name: &str, domain: &str, value: &str| ExtractedCookie { name: name.into(), domain: domain.into(), value: value.into() };
    assert_eq!(captured_cookie(vec![cookie("other", "site.test", "x"), cookie(SESSION_COOKIE, "evil.site.test", "x"), cookie(SESSION_COOKIE, "site.test", "")], "site.test").unwrap(), None);
    assert_eq!(captured_cookie(vec![cookie(SESSION_COOKIE, ".site.test", "synthetic")], "site.test").unwrap(), Some("synthetic".into()));
    assert!(captured_cookie(vec![cookie(SESSION_COOKIE, "site.test", "a"), cookie(SESSION_COOKIE, "site.test", "b")], "site.test").is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn success_logs_out_then_clears_before_handoff_and_retries_cookie_read_errors() {
    let mut server = mockito::Server::new_async().await;
    let mocks = http::tests::fixtures(&mut server, 200).await;
    let logout = server.mock("DELETE", "/ghost/api/admin/session/")
        .match_header("cookie", "ghost-admin-api-session=synthetic-cookie")
        .with_status(204).create_async().await;
    let mut panel = Panel::new(Signal::Continue); panel.transient_read = true;
    let cache = tempfile::tempdir().unwrap();
    let exported = export(&panel, &server.url(), cache.path(), url::Url::parse(&format!("{}/ghost/", server.url())).unwrap()).await.unwrap();
    let Export::Bundle(bundle) = exported else { panic!("expected a bundle") };
    assert!(bundle.path().join("export.json").exists());
    assert_eq!(*panel.trace.lock().unwrap(), ["clear", "open", "poll", "poll", "progress", "close", "clear"]);
    logout.assert_async().await;
    for mock in mocks { mock.assert_async().await; }
    let path = bundle.path().to_owned(); drop(bundle); assert!(!path.exists());
}

#[tokio::test]
async fn fallback_cancel_and_close_or_folder_switch_clear_without_handoff() {
    for (signal, stop_after_capture) in [(Signal::PublicOnly, false), (Signal::Cancel, false), (Signal::Continue, true)] {
        let mut server = mockito::Server::new_async().await;
        let logout = server.mock("DELETE", "/ghost/api/admin/session/").with_status(204)
            .expect(1).create_async().await;
        let mut panel = Panel::new(signal); panel.stop_after_capture = stop_after_capture;
        let cache = tempfile::tempdir().unwrap();
        let result = export(&panel, &server.url(), cache.path(), url::Url::parse(&format!("{}/ghost/", server.url())).unwrap()).await;
        if signal == Signal::PublicOnly { assert!(matches!(result, Ok(Export::PublicOnly))); }
        else { assert!(result.is_err()); }
        let trace = panel.trace.lock().unwrap();
        assert_eq!(trace.contains(&"progress"), signal != Signal::Cancel);
        assert!(trace.starts_with(&["clear", "open"]));
        assert!(trace.ends_with(&["close", "clear"]));
        let imports = cache.path().join("imports");
        assert!(!imports.exists() || std::fs::read_dir(imports).unwrap().count() == 0);
        logout.assert_async().await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn export_failure_still_deletes_session_and_staging() {
    let mut server = mockito::Server::new_async().await;
    let bad = server.mock("GET", "/ghost/api/admin/db/").with_status(200).with_body("invalid json").create_async().await;
    let logout = server.mock("DELETE", "/ghost/api/admin/session/").with_status(204).create_async().await;
    let panel = Panel::new(Signal::Continue);
    let cache = tempfile::tempdir().unwrap();
    assert!(export(&panel, &server.url(), cache.path(), url::Url::parse(&format!("{}/ghost/", server.url())).unwrap()).await.is_err());
    assert_eq!(std::fs::read_dir(cache.path().join("imports")).unwrap().count(), 0);
    assert!(panel.trace.lock().unwrap().ends_with(&["close", "clear"]));
    bad.assert_async().await; logout.assert_async().await;
}

#[cfg(unix)]
#[tokio::test]
async fn an_admin_on_another_host_is_where_the_session_is_read_and_used() {
    let mut server = mockito::Server::new_async().await;
    let mocks = http::tests::fixtures(&mut server, 200).await;
    let logout = server.mock("DELETE", "/ghost/api/admin/session/").with_status(204).create_async().await;
    let panel = Panel::new(Signal::Continue);
    let cache = tempfile::tempdir().unwrap();
    let admin = url::Url::parse(&format!("{}/ghost/", server.url())).unwrap();
    let host = admin.host_str().unwrap().to_string();
    let Export::Bundle(_) = export(&panel, "https://writer.example/", cache.path(), admin.clone()).await.unwrap() else {
        panic!("expected a bundle")
    };
    let asked = panel.asked.lock().unwrap().clone();
    assert_eq!(asked.first().unwrap(), &format!("clear {host}"));
    assert!(asked.contains(&format!("open {admin}")));
    assert!(asked.iter().all(|line| !line.contains("writer.example")), "{asked:?}");
    logout.assert_async().await;
    for mock in mocks { mock.assert_async().await; }
}

#[cfg(unix)]
#[tokio::test]
async fn a_bundle_the_engine_refuses_keeps_no_readers_and_starts_nothing() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let bundle = bundle::Bundle::create(&root.path().join("cache")).unwrap();
    bundle.write("members.json", br#"{"members":[]}"#).unwrap();
    let started = std::sync::atomic::AtomicBool::new(false);
    let (result, _) = import_export(Export::Bundle(bundle), None, &data, &site, || true, |_, _, _| {
        started.store(true, Ordering::Relaxed);
        async { Ok::<_, String>(()) }
    }).await;
    assert!(result.is_err());
    assert!(!started.load(Ordering::Relaxed));
    assert!(!data.join("imports").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn ghost_replaced_destination_cannot_start_or_finish_a_reader_handoff() {
    for phase in ["export", "writing", "reopen", "public"] {
        let root = tempfile::tempdir().unwrap();
        let site = root.path().join("site");
        std::fs::create_dir(&site).unwrap();
        let data = root.path().join("data");
        let registry = crate::system::FolderSessionRegistry::new();
        let session = registry.open(&site).await;
        let live = destination(&site, || session.is_current()).unwrap();
        let replace = || {
            std::fs::rename(&site, root.path().join("previous")).unwrap();
            std::fs::create_dir(&site).unwrap();
        };
        let mut bundle = bundle::Bundle::create(&root.path().join("cache")).unwrap();
        bundle.source = "https://writer.example/".into();
        bundle.write("export.json", br#"{"db":[{"data":{"posts":[]}}]}"#).unwrap();
        if phase == "public" {
            let (result, _) = import_export(Export::PublicOnly, None, &data, &site, live, |_, _, _| async {
                replace();
                Ok::<_, String>(())
            }).await;
            assert!(result.is_err());
            continue;
        }
        if phase == "export" { replace(); }
        let (result, kept) = import_export(Export::Bundle(bundle), None, &data, &site, live, |_, options, _| async {
            assert_ne!(phase, "export");
            let engine = options.private_members_dir.unwrap().join("engine");
            std::fs::create_dir(&engine).unwrap();
            bundle::private_write(&engine.join("members.json"), br#"{"members":[{}]}"#).unwrap();
            if phase == "writing" { replace(); } else { registry.open(&site).await; }
            Ok::<_, String>(())
        }).await;
        assert!(result.is_err() && !kept, "{phase}");
        assert!(reader_files(&data).is_empty());
        assert!(!walkdir::WalkDir::new(&data).into_iter().flatten().any(|e| e.file_name() == ".ready-ghost"));
        assert_eq!(std::fs::read_dir(&site).unwrap().count(), 0);
    }
}

/// Every `members.json` under `dir`, at any depth.
fn reader_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    walkdir::WalkDir::new(dir).into_iter().filter_map(Result::ok)
        .filter(|entry| entry.file_name() == "members.json").map(|entry| entry.into_path()).collect()
}

#[cfg(unix)]
#[tokio::test]
async fn a_signed_in_import_carries_the_typed_address_as_the_own_site() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let typed = Some("http://10.0.0.7/".to_string());
    let public = import_export(Export::PublicOnly, typed.clone(), &root.path().join("data"), &site, || true,
        |_, options, _| async move { Ok::<_, String>((options.own_site, options.capture_ghost_design)) }).await.0.unwrap();
    assert_eq!(public, (typed.clone(), false));
    let mut bundle = bundle::Bundle::create(&root.path().join("cache")).unwrap();
    bundle.source = "https://writer.example/".into();
    bundle.write("export.json", br#"{"db":[{"data":{"posts":[]}}]}"#).unwrap();
    bundle.write("site.json", br#"{"url":"http://10.9.9.9/"}"#).unwrap();
    let signed_in = import_export(Export::Bundle(bundle), typed.clone(), &root.path().join("data"), &site, || true,
        |_, options, _| async move { Ok::<_, String>((options.own_site, options.capture_ghost_design)) }).await.0.unwrap();
    assert_eq!(signed_in, (typed, true), "the export's own address grants nothing");
}

#[cfg(unix)]
#[tokio::test]
async fn a_signed_in_export_recovers_its_private_subscribers_on_reopen() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let cache = root.path().join("cache");
    let mut bundle = bundle::Bundle::create(&cache).unwrap();
    bundle.source = "https://writer.example/".into();
    bundle.write("export.json", br#"{"db":[{"data":{"posts":[{"id":"1","uuid":"u1","slug":"hello","title":"Hello","html":"<p>Public words.</p>","status":"published","visibility":"public"}],"settings":[{"key":"title","value":"Writer"}]}}]}"#).unwrap();
    bundle.write("site.json", br#"{"url":"https://writer.example/"}"#).unwrap();
    bundle.write("members.json", br#"{"moss_complete":true,"moss_single_newsletter_id":"n1","members":[{"email":"reader@example.test","subscribed":true,"newsletters":[{"id":"n1"}]}]}"#).unwrap();
    let into = site.clone();
    let (imported, kept) = import_export(Export::Bundle(bundle), None, &data, &site, || true, |staged, options, _| async move {
        let export = staged.expect("a bundle");
        moss_build::vault::import::import_source(&export.to_string_lossy(), &into, options, |_| {}).await
    }).await;
    let imported = imported.unwrap();
    assert!(kept, "a completed import keeps the reader handoff");
    assert!(imported.scrape.total_pages > 0);
    let kept = imported.subscribers.expect("the engine kept the readers").files;
    let private = data.canonicalize().unwrap();
    assert!(kept.iter().all(|file| file.starts_with(&private)), "{kept:?}");
    bundle::recover_subscribers(&data, &site).unwrap();
    bundle::recover_subscribers(&data, &site).unwrap();
    assert!(bundle::pending_members(&data, &site).unwrap().is_none());
    let mut rows = vec![];
    bundle::subscribers::append_local(&data, &site, &mut rows).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].email, "reader@example.test");
    assert_eq!(rows[0].status, crate::email::SubscriberStatus::Queued);
    assert!(!site.join(".moss/data/email/outbox.jsonl").exists());
    assert!(std::fs::read_dir(&site).unwrap().count() > 0, "pages were written");
    assert!(reader_files(&site).is_empty(), "no reader in the folder");
    assert!(reader_files(&cache).is_empty(), "staging is gone");
}

/// What the author is told once `exported` has been imported.
async fn told_after(exported: Export, live: bool, outcome: Result<(), String>) -> Vec<crate::system::utils::ToastPayload> {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let mut told = vec![];
    let finished = outcome.is_ok() && live;
    let (result, _) = crate::vault::ghost_browser::import_and_tell(exported, None, &root.path().join("data"), &site, || live,
        |_, _, _| async move { outcome }, |toast| told.push(toast)).await;
    assert_eq!(result.is_ok(), finished);
    told
}

async fn public_site_only() -> Export {
    let mut server = mockito::Server::new_async().await;
    let _logout = server.mock("DELETE", "/ghost/api/admin/session/").with_status(204).create_async().await;
    let cache = tempfile::tempdir().unwrap();
    let admin = url::Url::parse(&format!("{}/ghost/", server.url())).unwrap();
    export(&Panel::new(Signal::PublicOnly), &server.url(), cache.path(), admin).await.unwrap()
}

#[tokio::test]
async fn choosing_public_site_only_ends_with_the_readers_left_out() {
    let told = told_after(public_site_only().await, true, Ok(())).await;
    assert_eq!(told.len(), 1);
    let words = crate::infra::app_strings::app_t(crate::infra::app_config::app_language(), "ghost_readers_left_out");
    assert_eq!(told[0].what, words);
    assert_eq!(told[0].persistent, Some(true), "it stays until the author closes it");
}

#[tokio::test]
async fn a_public_import_that_failed_or_was_cancelled_says_nothing_about_readers() {
    assert!(told_after(public_site_only().await, true, Err("Could not reach the site.".into())).await.is_empty());
    assert!(told_after(public_site_only().await, false, Ok(())).await.is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_signed_in_import_never_says_its_readers_were_left_out() {
    let cache = tempfile::tempdir().unwrap();
    let mut bundle = bundle::Bundle::create(cache.path()).unwrap();
    bundle.source = "https://writer.example/".into();
    bundle.write("export.json", br#"{"db":[{"data":{"posts":[]}}]}"#).unwrap();
    bundle.write("site.json", br#"{"url":"https://writer.example/"}"#).unwrap();
    assert!(told_after(Export::Bundle(bundle), true, Ok(())).await.is_empty());
}

#[test]
fn a_signal_survives_its_one_byte_and_an_unknown_byte_cancels() {
    for signal in [Signal::Continue, Signal::PublicOnly, Signal::Cancel] {
        assert_eq!(Signal::from(signal as u8), signal);
    }
    assert_eq!(Signal::from(9), Signal::Cancel);
}

/// Signs in the way a person does on Ghost's page in the panel: the browser
/// posts the form, keeps the Set-Cookie for the admin host, and loses it when
/// cleared. The credentials stay in this value.
struct SignInPanel {
    admin: url::Url,
    email: String,
    password: String,
    client: reqwest::Client,
    jar: Mutex<Vec<ExtractedCookie>>,
    trace: Mutex<Vec<String>>,
    /// The old session's status on a credentialed request once the panel closes.
    after_logout: Mutex<Option<u16>>,
    captured: Mutex<Option<String>>,
}
#[async_trait::async_trait]
impl LoginPanel for SignInPanel {
    async fn clear(&self, domain: &str) -> Result<(), String> {
        self.trace.lock().unwrap().push(format!("clear {domain}"));
        self.jar.lock().unwrap().retain(|cookie| cookie.domain != domain);
        Ok(())
    }
    async fn open(&self, url: &url::Url) -> Result<(), String> {
        self.trace.lock().unwrap().push(format!("open {url}"));
        let response = self.client.post(url.join("api/admin/session/").unwrap())
            .header("Origin", url.origin().ascii_serialization())
            .json(&serde_json::json!({ "username": self.email, "password": self.password }))
            .send().await.map_err(|e| e.to_string())?;
        assert!(response.status().is_success(), "Ghost refused the sign-in: {}", response.status());
        let headers = response.headers().clone();
        response.bytes().await.map_err(|e| e.to_string())?;
        let host = url.host_str().unwrap().to_string();
        for header in headers.get_all("set-cookie") {
            let pair = header.to_str().unwrap().split(';').next().unwrap();
            let (name, value) = pair.split_once('=').unwrap();
            if name == SESSION_COOKIE { *self.captured.lock().unwrap() = Some(value.to_string()); }
            self.jar.lock().unwrap().push(ExtractedCookie { name: name.into(), value: value.into(), domain: host.clone() });
        }
        Ok(())
    }
    async fn cookies(&self, domain: &str) -> Result<Vec<ExtractedCookie>, String> {
        self.trace.lock().unwrap().push(format!("cookies {domain}"));
        Ok(self.jar.lock().unwrap().iter().filter(|cookie| cookie.domain == domain).cloned().collect())
    }
    async fn close(&self) -> Result<(), String> {
        self.trace.lock().unwrap().push("close".into());
        let session = self.captured.lock().unwrap().clone().expect("a captured session");
        let status = self.client.get(self.admin.join("api/admin/users/me/").unwrap())
            .header("Origin", self.admin.origin().ascii_serialization())
            .header("Cookie", format!("{SESSION_COOKIE}={session}"))
            .send().await.map_err(|e| e.to_string())?.status();
        *self.after_logout.lock().unwrap() = Some(status.as_u16());
        Ok(())
    }
    fn signal(&self) -> Signal { Signal::Continue }
}

fn files_under(dir: &std::path::Path) -> Vec<String> {
    let mut files: Vec<_> = walkdir::WalkDir::new(dir).into_iter().filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned()).collect();
    files.sort();
    files
}

/// The signed-in journey against a real Ghost, with its admin on a second
/// origin: `node scripts/dev/ghost-test-site.mjs --admin-elsewhere`, then
/// MOSS_GHOST_TEST_SITE, MOSS_GHOST_TEST_EMAIL and MOSS_GHOST_TEST_PASSWORD.
/// It runs what `start_ghost_import` runs; only the WebKit panel is replaced.
#[tokio::test]
#[ignore]
async fn ghost_live_journey() {
    let (Ok(site), Ok(email), Ok(password)) = (std::env::var("MOSS_GHOST_TEST_SITE"),
        std::env::var("MOSS_GHOST_TEST_EMAIL"), std::env::var("MOSS_GHOST_TEST_PASSWORD")) else {
        panic!("start the test Ghost and set MOSS_GHOST_TEST_SITE, _EMAIL and _PASSWORD");
    };
    moss_build::vault::import::scrape::fetch::allow_loopback();
    // As the app does at startup: a members page raises the folder's floor to this moss.
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));

    // The door: Ghost, and the admin on another host.
    let found = crate::scrape::recognise_import_source(site.clone(), true).await.unwrap();
    assert!(matches!(found.kind, moss_build::vault::import::SourceKind::Ghost), "{found:?}");
    let shown_admin = found.admin.clone().expect("an admin address");
    let admin_url = resolve_admin(&site).await.unwrap();
    assert_eq!(admin_url.as_str(), shown_admin);
    let site_host = url::Url::parse(&site).unwrap().host_str().unwrap().to_string();
    let admin_host = admin_url.host_str().unwrap().to_string();
    assert_ne!(site_host, admin_host);
    println!("door: {} · Ghost · sign in at {}", found.host.as_deref().unwrap_or_default(), admin_host);

    // Sign-in, export and session end.
    let root = tempfile::tempdir().unwrap();
    let (cache, data, folder) = (root.path().join("cache"), root.path().join("data"), root.path().join("site"));
    std::fs::create_dir(&folder).unwrap();
    let panel = SignInPanel {
        admin: admin_url.clone(), email, password,
        client: crate::system::proxy_reqwest::build_client(|b| b.redirect(reqwest::redirect::Policy::none())).unwrap(),
        jar: Mutex::new(vec![]), trace: Mutex::new(vec![]), after_logout: Mutex::new(None), captured: Mutex::new(None),
    };
    let exported = export(&panel, &site, &cache, admin_url.clone()).await.unwrap();
    let Export::Bundle(_) = exported else { panic!("expected a bundle") };
    let trace = panel.trace.lock().unwrap().clone();
    println!("panel: {}", trace.join(" → "));
    assert_eq!(trace.first().unwrap(), &format!("clear {admin_host}"));
    assert!(trace.contains(&format!("open {admin_url}")));
    assert!(trace.ends_with(&["close".into(), format!("clear {admin_host}")]));
    assert!(trace.iter().all(|line| !line.contains(&site_host)), "nothing on the site's host: {trace:?}");
    assert!(panel.jar.lock().unwrap().is_empty(), "cookies cleared on the admin host");
    let after = panel.after_logout.lock().unwrap().unwrap();
    println!("old session after DELETE /ghost/api/admin/session/: {after}");
    assert!(after == 401 || after == 403, "the session still answers: {after}");

    // Import through the engine; readers wait in app data.
    let registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    let name = site_host.clone();
    let into = folder.to_string_lossy().into_owned();
    let (result, kept) = import_export(exported, None, &data, &folder, || true, |staged, options, missing| async move {
        println!("parts missing: {missing}");
        let input = staged.expect("a bundle");
        crate::scrape::run_import_with_registry(input.to_string_lossy().into_owned(), into, options, &name, registry, "main".into()).await
    }).await;
    let result = result.unwrap();
    assert!(kept);
    println!("imported {} pages", result.total_pages);

    let pages = files_under(&folder);
    println!("folder:\n  {}", pages.join("\n  "));
    for file in &pages {
        let text = std::fs::read_to_string(folder.join(file)).unwrap_or_default();
        assert!(!text.contains("reader@example.com") && !text.contains("quiet@example.com"), "member data in {file}");
    }
    assert!(reader_files(&folder).is_empty());
    assert!(reader_files(&cache).is_empty() && files_under(&cache).is_empty(), "staging is gone: {:?}", files_under(&cache));
    let exports = reader_files(&data);
    assert_eq!(exports.len(), 1);
    let archive = std::fs::read_to_string(&exports[0]).unwrap();
    assert!(archive.contains("reader@example.com") && archive.contains("quiet@example.com"));
    bundle::queue_subscribers(&data, &folder).unwrap();
    let mut rows = vec![];
    bundle::subscribers::append_local(&data, &folder, &mut rows).unwrap();
    assert_eq!(rows.len(), 1, "only the subscribed reader joins the local list");
    assert_eq!(rows[0].email, "reader@example.com");
    assert_eq!(rows[0].status, crate::email::SubscriberStatus::Queued);
    assert!(!folder.join(".moss/data/email/outbox.jsonl").exists());
    assert!(bundle::pending_members(&data, &folder).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn a_reader_claim_is_private_until_atomic_completion() {
    let root = tempfile::tempdir().unwrap();
    let site = root.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let data = root.path().join("data");
    let source = "https://example.test/";
    for signed in [false, true] {
        let readers = if signed { bundle::preserve_signed_in(&data, &site, source) }
            else { bundle::preserve_members(&data, &site) }.unwrap();
        let dir = readers.directory().to_owned();
        let record: bundle::MemberHandoff = serde_json::from_slice(&std::fs::read(dir.join("pending.json")).unwrap()).unwrap();
        let files = dir.join("members");
        std::fs::create_dir(&files).unwrap();
        bundle::private_write(&files.join("members.csv"), b"email,subscribed_to_emails\na@example.test,true\n").unwrap();
        assert!(bundle::pending_emails(&data, &site, &record.id).is_err());
        assert!(bundle::remove_pending_members(&data, &site, &record.id).is_err());
        if signed {
            std::fs::create_dir(dir.join(".ready-ghost")).unwrap();
            assert!(readers.settle_signed_in(&Ok::<(), ()>(())).is_err());
            assert!(!dir.exists());
        } else {
            assert!(!readers.settle(&Err::<(), ()>(())));
        }
    }
    let readers = bundle::preserve_signed_in(&data, &site, source).unwrap();
    let dir = readers.directory().to_owned();
    let files = dir.join("members");
    std::fs::create_dir(&files).unwrap();
    bundle::private_write(&files.join("members.json"), br#"{"members":[]}"#).unwrap();
    drop(readers);
    assert!(bundle::pending_members(&data, &site).unwrap().is_none());
    assert!(bundle::preserve_signed_in(&data, &site, "https://other.test/").is_err());
    bundle::private_write(&dir.join(".ready-ghost"), b"partial").unwrap();
    assert!(bundle::recover_subscribers(&data, &site).is_err());
    assert!(bundle::pending_members(&data, &site).unwrap().is_none());
    std::fs::remove_file(dir.join(".ready-ghost")).unwrap();
    assert!(bundle::preserve_signed_in(&data, &site, source).is_ok());
}
