//! Whole uploads, from an import in an open site to what the newsletter service received.
use super::*;
use crate::email::sync::sync_subscribers;
use crate::domain::seta::client::BATCH_CONFLICT;
use crate::identity::Identity;
use std::sync::Mutex;
use std::time::Duration;

const IMPORTS: &str = "/api/sites/press/subscribers/imports";
const GHOST: &str = "https://press.example/";

#[derive(Default)]
struct Api(Mutex<String>);

pub(super) fn client(session: &FolderSession) -> EmailClient {
    EmailClient::at("press", &Identity::load_for_signing(&session.folder).unwrap(), &session.extension::<Api>().0.lock().unwrap())
}

/// The newsletter service: one moss site, its readers and every batch it took.
struct Service {
    incarnation: String,
    audience: String,
    readers: BTreeMap<String, &'static str>,
    batches: Vec<ImportBatch>,
    /// Batches it still takes before it stops answering.
    takes: usize,
    max_rows: usize,
    /// Readers it still adds today.
    today: usize,
    /// Refuses the next batch without storing it.
    refuses: bool,
    /// Addresses it leaves out, each with the reason.
    leaves_out: BTreeMap<String, &'static str>,
    /// Batches it puts off: why, and the seconds until it takes a retry; `None` when it takes none.
    unsure: Vec<(&'static str, Option<i64>)>,
    /// Bodies of the questions how long a letter would take.
    estimates: Vec<Value>,
    /// The readers each letter went to.
    letters: Vec<Vec<String>>,
    /// The sends it already knows.
    sent: Vec<Value>,
}

#[path = "send_tests.rs"]
mod send;

impl Service {
    fn site(&self) -> Value {
        serde_json::json!({ "version": 1, "site_id": "press", "incarnation": self.incarnation,
            "audience_id": self.audience.repeat(64), "audience_revision": self.audience.repeat(64) })
    }

    fn with(&self, more: Value) -> Vec<u8> {
        let mut body = self.site();
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::to_vec(&body).unwrap()
    }

    fn capability(&self) -> Vec<u8> {
        self.with(serde_json::json!({ "owner_email": "owner@example.test", "scopes": [""], "statement": IMPORT_STATEMENT,
            "max_rows": self.max_rows, "ready": true }))
    }

    fn subscribers(&self) -> Vec<Value> {
        self.readers.iter().map(|(email, status)| serde_json::json!({ "email": email, "scope": "", "status": status,
            "subscribedAt": "2026-12-01T00:00:00Z", "sendable": *status == "confirmed", "held": false })).collect()
    }

    fn left_out(&self, index: usize, email: &str) -> Option<Value> {
        let reason = *self.leaves_out.get(email)?;
        let status = if matches!(reason, "undeliverable" | "malformed") { "skipped" } else { "deferred" };
        Some(serde_json::json!({ "index": index, "status": status, "reason": reason }))
    }

    fn put_off(&self, batch: &ImportBatch, reason: &str, seconds: Option<i64>) -> Vec<u8> {
        let at = seconds.map(|s| (chrono::Utc::now() + chrono::Duration::seconds(s)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        let results: Vec<_> = batch.rows.iter().enumerate().map(|(index, row)| {
            if let Some(left_out) = self.left_out(index, &row.email) { return left_out; }
            let mut row = serde_json::json!({ "index": index, "status": "deferred", "reason": reason });
            if let Some(at) = &at { row["retry_at"] = at.as_str().into(); }
            row
        }).collect();
        self.with(serde_json::json!({ "batch_id": batch.batch_id, "scope": "", "results": results, "replayed": false }))
    }

    fn take(&mut self, batch: ImportBatch) -> Vec<u8> {
        if let Some((reason, wait)) = self.unsure.pop() {
            return self.put_off(&batch, reason, wait);
        }
        let readers = batch.rows.iter().filter(|row| row.suppressed.is_none()).count();
        if readers > self.today { return self.put_off(&batch, "daily_limit", Some(86400)); }
        self.today -= readers;
        let results: Vec<_> = batch.rows.iter().enumerate().map(|(index, row)| {
            if let Some(left_out) = self.left_out(index, &row.email) { return left_out; }
            self.readers.insert(row.email.clone(), if row.suppressed.is_some() { "unsubscribed" } else { "confirmed" });
            serde_json::json!({ "index": index, "status": if row.suppressed.is_some() { "suppressed" } else { "added" } })
        }).collect();
        let receipt = self.with(serde_json::json!({ "batch_id": batch.batch_id, "scope": "", "results": results, "replayed": false }));
        self.takes -= 1;
        self.batches.push(batch);
        receipt
    }
}

/// A published site, open in moss, on a Mac with its own private storage.
struct Mac {
    _root: tempfile::TempDir,
    folder: PathBuf,
    service: Arc<Mutex<Service>>,
    imports: u64,
    open: Open,
    server: mockito::ServerGuard,
    /// One folder is open at a time, in the hosting environment other tests change.
    _alone: std::sync::MutexGuard<'static, ()>,
}

impl Mac {
    async fn new(readers: &[(&str, &'static str)]) -> Self {
        let alone = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(root.path()).unwrap();
        let (folder, data) = (base.join("site"), base.join("data"));
        fs::create_dir(&folder).unwrap();
        private_dir(&data).unwrap();
        Identity::generate().unwrap().save(&folder).unwrap();
        tests::publish(&folder, &[""], None, "first");
        let service = Arc::new(Mutex::new(Service {
            incarnation: "first".into(), audience: "a".into(), batches: Vec::new(), takes: usize::MAX, max_rows: 10_000, today: usize::MAX, refuses: false, leaves_out: BTreeMap::new(),
            unsure: Vec::new(), letters: Vec::new(), sent: Vec::new(), estimates: Vec::new(),
            readers: readers.iter().map(|(email, status)| (email.to_string(), *status)).collect(),
        }));
        let mut server = mockito::Server::new_async().await;
        let mut answers = |method: &str, path: mockito::Matcher| server.mock(method, path).with_header("content-type", "application/json");
        let at = service.clone();
        answers("GET", mockito::Matcher::Regex(format!("^{IMPORTS}(\\?.*)?$")))
            .with_body_from_request(move |_| at.lock().unwrap().capability()).create_async().await;
        let at = service.clone();
        answers("GET", mockito::Matcher::Exact(format!("{IMPORTS}-state")))
            .with_body_from_request(move |_| { let s = at.lock().unwrap(); s.with(serde_json::json!({ "subscribers": s.subscribers() })) })
            .create_async().await;
        let at = service.clone();
        answers("GET", mockito::Matcher::Exact("/api/sites/press/subscribers".into()))
            .with_body_from_request(move |_| serde_json::to_vec(&serde_json::json!({ "subscribers": at.lock().unwrap().subscribers() })).unwrap())
            .create_async().await;
        answers("GET", mockito::Matcher::Regex(format!("^{IMPORTS}/"))).with_status(404).with_body("{}").create_async().await;
        let (at, up) = (service.clone(), service.clone());
        answers("POST", mockito::Matcher::Exact(IMPORTS.into()))
            .with_status_code_from_request(move |_| {
                let up = up.lock().unwrap();
                if up.takes == 0 { 503 } else if up.refuses { 409 } else { 200 }
            })
            .with_body_from_request(move |request| {
                let mut service = at.lock().unwrap();
                if service.takes == 0 { return b"{}".to_vec(); }
                if std::mem::take(&mut service.refuses) { return serde_json::to_vec(&serde_json::json!({ "error": BATCH_CONFLICT })).unwrap(); }
                service.take(serde_json::from_slice(request.body().unwrap()).unwrap())
            }).create_async().await;
        let at = service.clone();
        answers("GET", mockito::Matcher::Exact("/api/sites/press/sent".into()))
            .with_body_from_request(move |_| serde_json::to_vec(&serde_json::json!({ "sends": at.lock().unwrap().sent })).unwrap()).create_async().await;
        let at = service.clone();
        answers("POST", mockito::Matcher::Exact("/api/sites/press/email/send".into()))
            .with_body_from_request(move |_| {
                let mut s = at.lock().unwrap();
                let to: Vec<_> = s.readers.iter().filter(|(_, status)| **status == "confirmed").map(|(email, _)| email.clone()).collect();
                let body = serde_json::json!({ "recipient_count": to.len(), "send_id": "letter", "deduped": false });
                s.letters.push(to);
                serde_json::to_vec(&body).unwrap()
            }).create_async().await;
        let at = service.clone();
        answers("POST", mockito::Matcher::Exact("/api/sites/press/email/sends/estimate".into()))
            .with_body_from_request(move |request| {
                let mut s = at.lock().unwrap();
                s.estimates.push(serde_json::from_slice(request.body().unwrap()).unwrap());
                if s.estimates.len() == 4 { return b"{}".to_vec(); }
                br#"{"recipient_count":99,"days":5}"#.to_vec()
            }).create_async().await;
        let session = crate::system::folder_session::registry().open(&folder).await;
        let url = format!("{}/", resolve_environment(folder.to_str().unwrap()).assumed_site_url("press"));
        let verdict = PublishVerdict { url, ..tests::verdict(&folder, None, "first") };
        session.extension::<DesktopFolderState>().set_latest_moss_verdict(Some(verdict));
        *session.extension::<Api>().0.lock().unwrap() = server.url();
        Self { _root: root, folder, service, imports: 0, open: Open { data, session }, server, _alone: alone }
    }

    fn save(&mut self, update: Update, entries: impl FnOnce(&str) -> BTreeMap<String, Entry>) {
        self.imports += 1;
        let id = format!("import-{}", self.imports);
        save_source(&self.open.data, &self.folder, folder_identity(&self.folder).unwrap(), &id, 1_790_000_000 + self.imports, update, entries(&id)).unwrap();
    }

    fn import_ghost(&mut self, emails: &[&str]) {
        let members: Vec<_> = emails.iter().map(|email| serde_json::json!({ "email": email, "newsletters": [{ "id": "one" }] })).collect();
        self.save(Update::Snapshot(GHOST, true), |id|
            classify(serde_json::json!({ "moss_single_newsletter_id": "one", "members": members }), id).unwrap());
    }

    fn import_csv(&mut self, emails: &[&str]) {
        let rows: String = emails.iter().map(|email| format!("{email},true\n")).collect();
        self.save(Update::Csv, |id| csv_entries(format!("email,subscribed_to_emails\n{rows}").as_bytes(), id).unwrap());
    }

    fn paste(&mut self, emails: &[&str], stated: bool) {
        self.save(Update::Paste(stated), |id| {
            let mut entries = BTreeMap::new();
            for email in emails { add_entry(&mut entries, email, Some(true), id).unwrap(); }
            entries
        });
    }

    /// Everything the service put off until tomorrow is due, and it adds `readers` more.
    fn next_day(&self, day: u32, readers: usize) {
        self.service.lock().unwrap().today = readers;
        self.open.change(|list, _| {
            for result in list.transfer.as_mut().unwrap().batches.iter_mut().filter_map(|b| b.receipt.as_mut()).flat_map(|r| &mut r.results) {
                if let Some(at) = &mut result.retry_at { *at = format!("2026-01-{day:02}T00:00:00Z"); }
            }
            Ok(((), true))
        }).unwrap();
    }

    /// The Subscribers panel's own refresh.
    async fn sync(&self) {
        let dir = moss_build::moss_paths::MossPaths::new(&self.folder).data_dir().join("email");
        fs::create_dir_all(&dir).unwrap();
        sync_subscribers(&client(&self.open.session), &dir).await.unwrap();
    }

    /// The site is deleted on the service and made again under the same name.
    fn remake(&self) {
        let mut service = self.service.lock().unwrap();
        service.incarnation = "second".into();
        service.audience = "c".into();
        service.readers.clear();
        service.batches.clear();
    }

    /// The addresses the service was asked to add, in the order they came.
    fn uploaded(&self) -> Vec<String> {
        self.service.lock().unwrap().batches.iter().flat_map(|b| &b.rows)
            .filter(|row| row.suppressed.is_none()).map(|row| row.email.clone()).collect()
    }
}

#[tokio::test]
async fn whoever_left_a_site_that_was_made_again_is_not_uploaded_to_it() {
    for emptied_by_a_sync in [true, false] {
        let mut mac = Mac::new(&[("reads@example.test", "confirmed"), ("left@example.test", "unsubscribed"),
            ("bounced@example.test", "bounced"), ("complained@example.test", "complained")]).await;
        mac.sync().await;
        mac.remake();
        if emptied_by_a_sync { mac.sync().await; }
        mac.import_ghost(&["reads@example.test", "left@example.test", "bounced@example.test", "complained@example.test", "new@example.test"]);
        assert_eq!(mac.open.drain().await, Ok(None));
        assert_eq!(mac.uploaded(), ["new@example.test", "reads@example.test"], "emptied by a sync: {emptied_by_a_sync}");
    }
}

#[tokio::test]
async fn a_new_import_after_a_transfer_uploads_the_rest_and_nobody_twice() {
    let mut mac = Mac::new(&[]).await;
    { let mut service = mac.service.lock().unwrap(); service.max_rows = 1; service.takes = 1; }
    mac.import_ghost(&["a@example.test", "b@example.test"]);
    assert!(mac.open.drain().await.is_err());
    assert_eq!(mac.uploaded(), ["a@example.test"]);
    { let mut service = mac.service.lock().unwrap(); service.incarnation = "second".into(); service.audience = "c".into(); service.takes = 9; }
    mac.import_ghost(&["a@example.test", "b@example.test", "c@example.test"]);
    assert_eq!(mac.open.drain().await, Ok(None));
    assert_eq!(mac.uploaded(), ["a@example.test", "b@example.test", "c@example.test"]);
}

#[tokio::test]
async fn a_csv_list_goes_to_a_site_made_again_and_the_older_ghost_list_does_not() {
    let mut mac = Mac::new(&[]).await;
    mac.import_ghost(&["ghost@example.test"]);
    assert_eq!(mac.open.drain().await, Ok(None));
    assert_eq!(mac.uploaded(), ["ghost@example.test"]);
    mac.remake();
    assert_eq!(mac.open.drain().await, Ok(None));
    mac.import_csv(&["csv@example.test"]);
    assert_eq!(mac.open.drain().await, Ok(None));
    assert_eq!(mac.uploaded(), ["csv@example.test"]);
}

#[tokio::test]
async fn someone_who_left_and_confirmed_on_the_site_made_again_stays() {
    let mut mac = Mac::new(&[("back@example.test", "unsubscribed")]).await;
    mac.sync().await;
    mac.remake();
    mac.sync().await;
    mac.service.lock().unwrap().readers.insert("back@example.test".into(), "confirmed");
    mac.import_ghost(&["back@example.test", "new@example.test"]);
    assert_eq!(mac.open.drain().await, Ok(None));
    assert_eq!(mac.service.lock().unwrap().readers["back@example.test"], "confirmed");
    assert!(mac.service.lock().unwrap().batches.iter().flat_map(|b| &b.rows).all(|row| row.suppressed.is_none()));
    // Moved once more: the later confirmation counts, not the earlier goodbye.
    mac.remake();
    mac.service.lock().unwrap().incarnation = "third".into();
    mac.import_ghost(&["back@example.test"]);
    assert_eq!(mac.open.drain().await, Ok(None));
    assert_eq!(mac.uploaded(), ["back@example.test"]);
}

#[tokio::test]
async fn readers_over_the_daily_limit_go_up_on_later_days_without_a_new_import() {
    let mut mac = Mac::new(&[]).await;
    { let mut service = mac.service.lock().unwrap(); service.max_rows = 1; service.today = 1; }
    let emails: Vec<_> = (10..22).map(|n| format!("reader{n}@example.test")).collect();
    let mut all: Vec<_> = emails.iter().map(String::as_str).collect();
    mac.import_ghost(&all);
    for day in 1..=all.len() {
        let next = mac.open.drain().await.unwrap();
        assert_eq!(mac.uploaded().len(), day);
        assert_eq!(next.is_some_and(|at| at > chrono::Utc::now().timestamp() + 80_000), day < all.len(), "day {day}");
        if day < all.len() { mac.next_day(day as u32, 1); }
    }
    let mut uploaded = mac.uploaded();
    uploaded.sort();
    all.sort();
    assert_eq!(uploaded, all);
}

#[tokio::test]
async fn before_the_first_publish_the_readers_it_will_add_are_counted() {
    let mut mac = Mac::new(&[]).await;
    let state = mac.folder.join(".moss/state.toml");
    let published = fs::read(&state).unwrap();
    fs::remove_file(&state).unwrap();
    mac.import_ghost(&["one@example.test", "two@example.test", "three@example.test"]);
    let waiting = |count| Ok(ReadersToAdd { count, when: ReadersWait::AtPublish, not_added: Vec::new() });
    let nothing = || Ok(ReadersToAdd::default());
    assert_eq!(mac.open.readers_to_add(true), waiting(3));
    assert_eq!(mac.open.readers_to_add(false), nothing(), "lists are not uploaded here");

    mac.import_csv(&["three@example.test", "four@example.test"]);
    assert_eq!(mac.open.readers_to_add(true), waiting(4), "one reader in two lists counts once");
    crate::vault::ghost_import::bundle::tests::staged(&mac.open.data, &mac.folder, br#"{"members":[{"email":"five@example.test","subscribed":true}]}"#);
    assert_eq!(mac.open.readers_to_add(true), waiting(4), "a list not added yet stays behind at a publish");
    fs::remove_dir_all(member_directory(&mac.open.data, &mac.folder).unwrap()).unwrap();

    let path = mac.folder.to_str().unwrap();
    let config = mac.folder.join(".moss/config.toml");
    let before = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{before}\n[hooks]\ndeploy = \"github\"\n")).unwrap();
    assert_eq!(mac.open.readers_to_add(true), nothing(), "the next publish goes elsewhere");
    crate::domain::config::save_domain_config(path, &crate::domain::types::DomainDeploymentConfig {
        deploy_method: Some("github".into()), last_deployment_url: Some("https://press.example/".into()), ..Default::default()
    }).unwrap();
    fs::write(&config, before).unwrap();
    assert_eq!(mac.open.readers_to_add(true), waiting(4), "published elsewhere before, never to moss");

    fs::write(&state, published).unwrap();
    assert_eq!(mac.open.readers_to_add(true), nothing(), "published to moss");
    mac.open.drain().await.unwrap();
    assert_eq!(mac.uploaded().len(), 4);
    assert_eq!(mac.open.readers_to_add(true), nothing());
}

#[tokio::test]
async fn readers_over_the_daily_limit_are_counted_until_they_are_added() {
    for (size, waiting) in [(120, 70), (99, 49)] {
        let mut mac = Mac::new(&[]).await;
        { let mut service = mac.service.lock().unwrap(); service.max_rows = 50; service.today = 50; }
        let emails: Vec<_> = (0..size).map(|n| format!("reader{n:03}@example.test")).collect();
        mac.import_ghost(&emails.iter().map(String::as_str).collect::<Vec<_>>());
        let takes = std::mem::replace(&mut mac.service.lock().unwrap().takes, 0);
        assert!(mac.open.drain().await.is_err());
        assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 0, when: ReadersWait::DailyLimit, not_added: Vec::new() }), "{size} readers, nothing answered yet");
        mac.service.lock().unwrap().takes = takes;
        mac.open.drain().await.unwrap();
        assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: waiting, when: ReadersWait::DailyLimit, not_added: Vec::new() }), "{size} readers");
        mac.next_day(1, 100);
        mac.service.lock().unwrap().takes = 0;
        assert!(mac.open.drain().await.is_err());
        assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: waiting, when: ReadersWait::DailyLimit, not_added: Vec::new() }), "{size} readers, retry unanswered");
        mac.service.lock().unwrap().takes = takes;
        mac.open.drain().await.unwrap();
        assert_eq!(mac.uploaded().len(), size);
        assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 0, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
    }
}

#[tokio::test]
async fn readers_the_service_leaves_out_are_listed_with_the_reason_until_they_are_added() {
    use NotAddedReason::*;
    let mut mac = Mac::new(&[]).await;
    let left_out = |mac: &Mac| mac.open.readers_to_add(true).unwrap().not_added.into_iter().map(|r| (r.email, r.reason)).collect::<Vec<_>>();
    let refused = [("bounced@example.test", "undeliverable", Undeliverable), ("full@example.test", "site_limit", SiteLimit),
        ("odd@example.test", "malformed", Malformed), ("unsure@example.test", "retry_exhausted", RetryExhausted)];
    mac.service.lock().unwrap().leaves_out = refused.iter().map(|(email, reason, _)| (email.to_string(), *reason)).collect();
    let mut emails: Vec<_> = refused.iter().map(|(email, ..)| *email).collect();
    emails.push("reader@example.test");
    mac.import_ghost(&emails);
    assert_eq!(left_out(&mac), [], "nothing answered yet");
    mac.open.drain().await.unwrap();
    let listed = |from: usize| refused[from..].iter().map(|(email, _, reason)| (email.to_string(), *reason)).collect::<Vec<_>>();
    assert_eq!(left_out(&mac), listed(0));

    mac.open.change(|list, _| Ok(((), list.removed.insert("bounced@example.test".into())))).unwrap();
    assert_eq!(left_out(&mac), listed(1), "the author removed the reader");

    mac.service.lock().unwrap().leaves_out.remove("full@example.test");
    mac.import_csv(&["full@example.test"]);
    mac.open.drain().await.unwrap();
    assert_eq!(left_out(&mac), listed(2), "a later list added the reader");
}

#[tokio::test]
async fn a_reader_left_out_of_a_batch_that_is_tried_again_stays_listed() {
    let mut mac = Mac::new(&[]).await;
    mac.service.lock().unwrap().leaves_out.insert("bounced@example.test".into(), "undeliverable");
    mac.import_ghost(&["bounced@example.test", "later@example.test"]);
    mac.service.lock().unwrap().today = 0;
    mac.open.drain().await.unwrap();
    let left_out = || vec![NotAdded { email: "bounced@example.test".into(), reason: NotAddedReason::Undeliverable }];
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 1, when: ReadersWait::DailyLimit, not_added: left_out() }));
    mac.next_day(1, 10);
    mac.open.drain().await.unwrap();
    assert_eq!(mac.uploaded(), ["later@example.test"]);
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 0, when: ReadersWait::DailyLimit, not_added: left_out() }));
}

#[tokio::test]
async fn a_reader_waiting_in_two_lists_is_counted_once_and_whoever_left_is_not() {
    let mut mac = Mac::new(&[]).await;
    mac.service.lock().unwrap().today = 0;
    mac.paste(&["a@example.test", "b@example.test", "c@example.test"], true);
    mac.open.drain().await.unwrap();
    mac.import_csv(&["b@example.test", "c@example.test", "d@example.test"]);
    mac.open.drain().await.unwrap();
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 4, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
    mac.open.change(|list, _| Ok(((), list.removed.insert("a@example.test".into())))).unwrap();
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 3, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
    mac.save(Update::Csv, |id| csv_entries(b"email,subscribed_to_emails\nd@example.test,false\n", id).unwrap());
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 2, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
}

#[tokio::test]
async fn readers_over_the_daily_limit_still_wait_while_the_service_puts_off_their_retry() {
    let mut mac = Mac::new(&[]).await;
    mac.service.lock().unwrap().today = 0;
    mac.import_ghost(&["a@example.test", "b@example.test"]);
    mac.open.drain().await.unwrap();
    mac.next_day(1, 0);
    mac.open.drain().await.unwrap();
    mac.open.change(|list, _| {
        for result in &mut list.transfer.as_mut().unwrap().batches[0].receipt.as_mut().unwrap().results {
            result.reason = Some("history_unavailable".into());
        }
        Ok(((), true))
    }).unwrap();
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 2, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
}

#[tokio::test]
async fn a_reader_another_list_already_added_is_not_waiting() {
    let mut mac = Mac::new(&[]).await;
    mac.service.lock().unwrap().today = 0;
    mac.paste(&["a@example.test", "b@example.test"], true);
    mac.open.drain().await.unwrap();
    mac.service.lock().unwrap().today = 9;
    mac.import_csv(&["a@example.test"]);
    mac.open.drain().await.unwrap();
    assert_eq!(mac.uploaded(), ["a@example.test"]);
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 1, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
}

#[tokio::test]
async fn readers_only_a_replaced_ghost_list_left_waiting_are_not_counted() {
    let mut mac = Mac::new(&[]).await;
    mac.service.lock().unwrap().today = 0;
    mac.import_ghost(&["a@example.test", "b@example.test"]);
    mac.open.drain().await.unwrap();
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 2, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
    mac.import_ghost(&["a@example.test", "b@example.test"]);
    mac.open.drain().await.unwrap();
    mac.open.change(|list, _| {
        for result in &mut list.transfer.as_mut().unwrap().batches.last_mut().unwrap().receipt.as_mut().unwrap().results {
            *result = ImportResult { index: result.index, status: "skipped".into(), reason: None, retry_at: None };
        }
        Ok(((), true))
    }).unwrap();
    assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count: 0, when: ReadersWait::DailyLimit, not_added: Vec::new() }));
}

#[tokio::test]
async fn a_pasted_list_carries_the_statement_only_if_it_was_made() {
    for stated in [true, false] {
        let mut mac = Mac::new(&[]).await;
        mac.paste(&["pasted@example.test"], stated);
        assert_eq!(mac.open.drain().await, Ok(None));
        let service = mac.service.lock().unwrap();
        assert_eq!(service.batches.len(), 1);
        let sent = serde_json::to_value(&service.batches[0]).unwrap();
        assert_eq!(sent.to_string().contains(IMPORT_STATEMENT), stated, "{sent}");
    }
}

#[tokio::test]
async fn a_batch_the_site_refuses_for_good_is_sent_once_and_the_others_go_now() {
    let mut mac = Mac::new(&[]).await;
    { let mut service = mac.service.lock().unwrap(); service.max_rows = 1; service.refuses = true; }
    mac.import_ghost(&["a@example.test", "b@example.test"]);
    for _ in 0..2 {
        assert_eq!(mac.open.drain().await, Ok(None));
        assert_eq!(mac.uploaded(), ["b@example.test"]);
    }
}

impl Mac {
    /// What the last check of the site found.
    fn site_is(&self, state: PublishVerdictState) { site_is(&self.open.session, state) }
}

fn site_is(session: &FolderSession, state: PublishVerdictState) {
    let at = session.extension::<DesktopFolderState>();
    let verdict = PublishVerdict { state, ..at.latest_moss_verdict().unwrap() };
    at.set_latest_moss_verdict(Some(verdict));
}

/// The app around the transfer, with a site that is live when it is asked again.
#[derive(Clone)]
struct LiveWhenAsked { data: PathBuf, asked: Arc<std::sync::atomic::AtomicUsize> }

impl online::TransferPorts for LiveWhenAsked {
    fn private_data(&self) -> Option<PathBuf> { Some(self.data.clone()) }
    async fn check_site(&self, session: &Arc<FolderSession>) {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        site_is(session, PublishVerdictState::Live);
        online::answered(self, session, PublishVerdictState::Live, true);
    }
    fn readers_changed(&self) {}
}

/// From the answer to a publish until the service has the readers, with nothing pressed or opened. It waits
/// the first pause for real, because the app runs the questions on its own runtime.
#[tokio::test]
async fn a_publish_the_site_answers_late_starts_the_upload_without_reopening_the_folder() {
    let mut mac = Mac::new(&[]).await;
    let emails: Vec<String> = (0..12).map(|n| format!("reader{n:02}@example.test")).collect();
    mac.import_ghost(&emails.iter().map(String::as_str).collect::<Vec<_>>());
    let app = LiveWhenAsked { data: mac.open.data.clone(), asked: Default::default() };
    let session = &mac.open.session;
    mac.site_is(PublishVerdictState::UnreachableHere);
    online::answered(&app, session, PublishVerdictState::UnreachableHere, true);
    assert_eq!(mac.uploaded().len(), 0);
    let _ = tokio::time::timeout(Duration::from_secs(20), async {
        while mac.uploaded().len() < 12 { tokio::time::sleep(Duration::from_millis(100)).await; }
    }).await;
    assert_eq!((app.asked.load(std::sync::atomic::Ordering::SeqCst), mac.uploaded().len()), (1, 12));
}

#[tokio::test]
async fn a_site_that_does_not_open_and_a_computer_offline_are_named_and_every_other_answer_is_asked_again() {
    let mut mac = Mac::new(&[]).await;
    assert_eq!(mac.open.held_by_site(), Ok(None));
    mac.site_is(PublishVerdictState::UnreachableHere);
    assert_eq!(mac.open.held_by_site(), Ok(None), "nobody waits");
    mac.import_ghost(&["one@example.test"]);
    for (state, count, when) in [
        (PublishVerdictState::UnreachableHere, 1, ReadersWait::WhenOnline),
        (PublishVerdictState::Offline, 1, ReadersWait::WhenBackOnline),
        (PublishVerdictState::Incomplete, 0, ReadersWait::DailyLimit),
        (PublishVerdictState::Outdated, 0, ReadersWait::DailyLimit),
    ] {
        mac.site_is(state);
        assert_eq!(mac.open.held_by_site(), Ok(Some(state)));
        assert_eq!(mac.open.readers_to_add(true), Ok(ReadersToAdd { count, when, not_added: Vec::new() }));
    }
    mac.site_is(PublishVerdictState::Live);
    assert_eq!(mac.open.held_by_site(), Ok(None));
}

#[tokio::test(start_paused = true)]
async fn the_site_is_asked_soon_at_first_then_less_often_for_an_hour() {
    let start = tokio::time::Instant::now();
    let times = std::cell::RefCell::new(Vec::new());
    let times = &times;
    let ask = |now| online::ask_while(|| true, now, move || async move { times.borrow_mut().push(start.elapsed().as_secs()) });
    ask(false).await;
    assert_eq!(times.borrow()[..8], [5, 15, 35, 75, 135, 195, 315, 615]);
    let last = *times.borrow().last().unwrap();
    assert!((3300..=3600).contains(&last), "{last}");

    times.borrow_mut().clear();
    let pressed = start.elapsed().as_secs();
    ask(true).await;
    assert_eq!(times.borrow()[..2], [pressed, pressed + 5], "a press asks at once and starts the pauses again");

    times.borrow_mut().clear();
    online::ask_while(|| times.borrow().len() < 4, false, || async { times.borrow_mut().push(0) }).await;
    assert_eq!(times.borrow().len(), 4, "no question after the site answered");
}
