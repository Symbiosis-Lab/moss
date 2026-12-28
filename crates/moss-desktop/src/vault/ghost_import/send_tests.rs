//! A letter sent while an imported list is still going up.
use super::*;
use crate::email::audience::reaches_imported;
use crate::email::commands::{deliver, send_days, SendArticleArgs};
use crate::email::types::{ArticleSend, Audience, SendResult};
use std::time::Duration;

const LONG: Duration = Duration::from_secs(60);
const OUTAGE: &str = "history_unavailable";

fn args(folder: &Path) -> SendArticleArgs {
    serde_json::from_value(serde_json::json!({ "project_path": folder, "article_id": "first.md", "title": "First", "description": null,
        "body_markdown": "", "article_scope": "", "site_base_url": "https://press.example", "site_name": "Press",
        "subject": "First", "preview": "" })).unwrap()
}

fn letter(send_id: String, audience: &Audience) -> ArticleSend {
    serde_json::from_value(serde_json::json!({ "site_id": "press", "article_id": "first.md", "send_id": send_id, "title": "First",
        "subject": "First", "preview": "", "from_name": "Press", "body_html": "<p>First</p>", "body_text": "First",
        "read_on_web_url": "https://press.example/first/", "article_scope": "", "audience": audience })).unwrap()
}

fn readers(count: usize) -> Vec<String> { (0..count).map(|n| format!("reader{n:02}@example.test")).collect() }

impl Mac {
    /// Ninety-nine readers imported from Ghost, in uploads of at most 33.
    async fn with_99() -> Self {
        let mut mac = Self::new(&[]).await;
        mac.service.lock().unwrap().max_rows = 33;
        let all = readers(99);
        mac.import_ghost(&all.iter().map(String::as_str).collect::<Vec<_>>());
        mac
    }

    /// Send, as pressed in the composer.
    async fn send(&self, audience: Audience, limit: Duration) -> Result<SendResult, String> {
        let uploaded = async { self.open.settle(limit, reaches_imported(&audience)).await.map(|_| ()) };
        deliver(&client(&self.open.session), &args(&self.folder), &audience, uploaded, |_| (), |_| (), |id| letter(id, &audience)).await
    }

    fn letters(&self) -> Vec<usize> { self.service.lock().unwrap().letters.iter().map(Vec::len).collect() }

    fn sent_records(&self) -> String {
        let dir = moss_build::moss_paths::MossPaths::new(&self.folder).data_dir().join("email");
        fs::read_to_string(dir.join("sent.jsonl")).unwrap_or_default()
    }

    /// The service's side of a connection that failed: whether it answers now, and its open sockets.
    fn connections(&self) -> String {
        let at = self.server.socket_address();
        let again: Vec<_> = (0..3).map(|_| std::net::TcpStream::connect_timeout(&at, Duration::from_secs(5)).map(drop)).collect();
        let sockets = std::process::Command::new("lsof")
            .args(["-nP", "-a", "-p", &std::process::id().to_string(), &format!("-iTCP:{}", at.port())]).output();
        format!("{at} answers {again:?}\n{}", sockets.map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stdout).into_owned()))
    }

    /// Drops the next connection to the service and lets every later one through.
    async fn drop_next_connection(&self) {
        let front = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        *self.open.session.extension::<Api>().0.lock().unwrap() = format!("http://{}", front.local_addr().unwrap());
        let service = self.server.socket_address();
        tokio::spawn(async move {
            drop(front.accept().await.unwrap());
            loop {
                let (mut near, _) = front.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut far = tokio::net::TcpStream::connect(service).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
                });
            }
        });
    }
}

#[tokio::test]
async fn send_pressed_during_the_upload_of_99_readers_reaches_all_99() {
    let mac = Mac::with_99().await;
    let upload = async {
        let runner = mac.open.session.extension::<Runner>();
        let _turn = runner.lock.lock().await;
        mac.open.drain().await
    };
    let (upload, sent) = tokio::join!(upload, mac.send(Audience::All, LONG));
    assert_eq!((upload, sent.unwrap().recipient_count), (Ok(None), 99));
    assert_eq!(mac.service.lock().unwrap().letters, [readers(99)]);
}

#[tokio::test]
async fn send_starts_an_upload_that_is_not_running() {
    let mac = Mac::with_99().await;
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 99);
}

#[tokio::test]
async fn send_waits_for_readers_the_service_could_not_judge_yet() {
    let mac = Mac::with_99().await;
    mac.service.lock().unwrap().unsure = vec![(OUTAGE, Some(2))];
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 99);
}

#[tokio::test]
async fn without_an_answer_in_time_nothing_is_sent_and_the_author_can_try_again() {
    let mac = Mac::with_99().await;
    for silent in [true, false] {
        let mut service = mac.service.lock().unwrap();
        service.takes = if silent { 0 } else { usize::MAX };
        service.unsure = if silent { vec![] } else { vec![(OUTAGE, Some(3600))] };
        drop(service);
        let began = std::time::Instant::now();
        let error = mac.send(Audience::All, Duration::from_secs(3)).await.unwrap_err();
        assert_eq!(error, "readers_uploading", "silent {silent}, after {:?}, {}", began.elapsed(), mac.connections());
        assert_eq!((mac.letters(), mac.sent_records()), (vec![], String::new()));
    }
    mac.next_day(1, usize::MAX);
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 99);
}

#[tokio::test]
async fn a_send_whose_first_request_fails_sends_nothing_and_the_next_press_reaches_all_99() {
    let mac = Mac::with_99().await;
    mac.drop_next_connection().await;
    let sent = mac.send(Audience::All, LONG).await;
    assert_eq!((mac.letters(), mac.sent_records()), (vec![], String::new()));
    let error = sent.unwrap_err();
    assert!(error.contains("error sending request"), "{error}");
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 99);
    assert_eq!(mac.letters(), [99]);
}

#[tokio::test]
async fn readers_refused_or_put_off_to_another_day_do_not_hold_a_letter() {
    let first = |set: fn(&mut Service)| async move {
        let mac = Mac::with_99().await;
        set(&mut mac.service.lock().unwrap());
        mac.send(Audience::All, LONG).await.unwrap().recipient_count
    };
    assert_eq!(first(|s| s.today = 66).await, 66, "over the daily limit");
    assert_eq!(first(|s| s.refuses = true).await, 66, "refused");
    assert_eq!(first(|s| s.unsure = vec![("daily_limit", Some(30))]).await, 66, "over the daily limit, just before the next day");
    assert_eq!(first(|s| s.unsure = vec![("site_limit", None)]).await, 66, "over the site limit");
    assert_eq!(first(|s| s.unsure = vec![("retry_exhausted", None)]).await, 66, "never to be judged");
}

#[tokio::test]
async fn readers_the_service_judges_after_the_wait_ends_stop_a_letter_at_once() {
    let mac = Mac::with_99().await;
    mac.service.lock().unwrap().unsure = vec![(OUTAGE, Some(3600))];
    let sent = tokio::time::timeout(Duration::from_secs(20), mac.send(Audience::All, LONG)).await.expect("answers at once");
    assert_eq!((sent.unwrap_err().as_str(), mac.letters()), ("readers_uploading", vec![]));
}

#[tokio::test]
async fn a_refused_retry_that_is_sent_again_holds_a_letter_until_its_answer() {
    let mac = Mac::with_99().await;
    mac.service.lock().unwrap().unsure = vec![(OUTAGE, Some(3600))];
    mac.open.drain().await.unwrap();
    mac.next_day(1, usize::MAX);
    mac.service.lock().unwrap().refuses = true;
    mac.open.drain().await.unwrap();
    assert!(mac.open.awaited().unwrap().readers.is_empty());
    mac.service.lock().unwrap().takes = 0;
    mac.open.drain().await.unwrap_err();
    assert_eq!(mac.open.awaited().unwrap().readers.len(), 33);
    mac.service.lock().unwrap().takes = usize::MAX;
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 99);
}

#[tokio::test]
async fn a_letter_to_another_language_section_waits_for_withdrawals_only() {
    let mut mac = Mac::with_99().await;
    mac.service.lock().unwrap().takes = 0;
    let short = Duration::from_secs(3);
    mac.send(Audience::Scope("zh".into()), LONG).await.unwrap();
    mac.send(Audience::Scope(String::new()), short).await.unwrap_err();
    assert_eq!(mac.letters().len(), 1, "imported readers get the letters of the root language");

    mac.save(Update::Csv, |id| csv_entries(b"email,subscribed_to_emails\nleft@example.test,false\n", id).unwrap());
    mac.send(Audience::Scope("zh".into()), short).await.unwrap_err();
    mac.service.lock().unwrap().takes = usize::MAX;
    mac.send(Audience::Scope("zh".into()), LONG).await.unwrap();
    assert_eq!(mac.letters().len(), 2);
}

#[tokio::test]
async fn an_earlier_send_that_arrived_is_not_called_unsent() {
    let mac = Mac::with_99().await;
    {
        let mut service = mac.service.lock().unwrap();
        service.takes = 0;
        service.sent = vec![serde_json::json!({ "send_id": "earlier", "article_id": "first.md",
            "audience": { "type": "all" }, "status": "in_flight", "recipient_count": null, "sent_at": "2026-12-01T00:00:00Z" })];
    }
    let error = mac.send(Audience::All, Duration::from_secs(3)).await.unwrap_err();
    assert!(error.starts_with("The email service didn't accept the send."), "{error}");
}

#[tokio::test]
async fn a_list_that_changed_is_named_as_unchecked() {
    let mac = Mac::with_99().await;
    let changed = async { Err(CHANGED.to_string()) };
    let sent = deliver(&client(&mac.open.session), &args(&mac.folder), &Audience::All, changed, |_| (), |_| (), |id| letter(id, &Audience::All)).await;
    assert_eq!((sent.unwrap_err().as_str(), mac.letters()), ("readers_unchecked", vec![]));
}

#[tokio::test]
async fn readers_added_so_far_count_until_the_local_list_has_them() {
    let mac = Mac::with_99().await;
    mac.service.lock().unwrap().takes = 1;
    mac.open.drain().await.unwrap_err();
    let count = |added| mac.open.uploading(added).unwrap().len();
    assert_eq!((count(false), count(true)), (66, 99));
    mac.service.lock().unwrap().takes = usize::MAX;
    mac.open.drain().await.unwrap();
    assert_eq!((count(false), count(true)), (0, 0));
}

#[tokio::test]
async fn a_reader_who_left_while_put_off_does_not_hold_the_others() {
    let mut mac = Mac::new(&[]).await;
    mac.import_csv(&["ann@example.test", "bea@example.test"]);
    mac.service.lock().unwrap().unsure = vec![(OUTAGE, Some(3600))];
    mac.open.drain().await.unwrap();
    mac.save(Update::Csv, |id| csv_entries(b"email,subscribed_to_emails\nann@example.test,false\n", id).unwrap());
    assert_eq!(mac.open.awaited().unwrap().readers.into_iter().collect::<Vec<_>>(), ["bea@example.test"]);
    mac.next_day(1, usize::MAX);
    assert_eq!(mac.send(Audience::All, Duration::from_secs(5)).await.unwrap().recipient_count, 1);
}

#[tokio::test]
async fn a_letter_waits_only_for_an_imported_list_and_a_test_letter_for_nothing() {
    let mac = Mac::new(&[("ann@example.test", "confirmed")]).await;
    mac.service.lock().unwrap().takes = 0;
    assert_eq!(mac.open.settle(LONG, true).await, Ok(false));
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 1);
    drop(mac);

    let mac = Mac::with_99().await;
    mac.send(Audience::Test("ann@example.test".into()), LONG).await.unwrap();
    assert!(mac.uploaded().is_empty());
}

#[tokio::test]
async fn the_awaited_readers_are_those_a_letter_would_wait_for() {
    let after = |set: fn(&mut Service)| async move {
        let mac = Mac::with_99().await;
        assert_eq!(mac.open.awaited().unwrap().readers.into_iter().collect::<Vec<_>>(), readers(99));
        assert!(mac.uploaded().is_empty());
        set(&mut mac.service.lock().unwrap());
        let _ = mac.open.drain().await;
        mac.open.awaited().unwrap().readers.len()
    };
    assert_eq!(after(|_| ()).await, 0, "all answered");
    assert_eq!(after(|s| s.takes = 1).await, 66, "the service stopped answering");
    assert_eq!(after(|s| s.unsure = vec![(OUTAGE, Some(3600))]).await, 33, "not judged yet");
    assert_eq!(after(|s| s.unsure = vec![("retry_exhausted", None)]).await, 0, "never to be judged");
    assert_eq!(after(|s| s.today = 66).await, 0, "over the daily limit");
    assert_eq!(after(|s| s.refuses = true).await, 0, "refused");
}

#[tokio::test]
async fn readers_behind_a_refused_withdrawal_do_not_hold_a_letter() {
    let mut mac = Mac::new(&[("bea@example.test", "confirmed")]).await;
    mac.save(Update::Csv, |id| csv_entries(b"email,subscribed_to_emails\nann@example.test,true\nleft@example.test,false\n", id).unwrap());
    let before = mac.open.awaited().unwrap();
    assert_eq!((before.readers.len(), before.withdrawals), (1, true));
    mac.service.lock().unwrap().refuses = true;
    assert_eq!(mac.send(Audience::All, LONG).await.unwrap().recipient_count, 1);
}

#[tokio::test]
async fn a_letter_waits_for_the_import_that_replaced_a_lost_request() {
    let mut mac = Mac::new(&[]).await;
    let export = |mac: &Mac| {
        let members = readers(3).into_iter().map(|email| serde_json::json!({ "email": email, "newsletters": [{ "id": "one" }] }))
            .chain([serde_json::json!({ "email": "left@example.test", "newsletters": [] })]).collect::<Vec<_>>();
        let entries = classify(serde_json::json!({ "moss_single_newsletter_id": "one", "members": members }), "export").unwrap();
        save_source(&mac.open.data, &mac.folder, folder_identity(&mac.folder).unwrap(), "export", 1_790_000_000, Update::Snapshot(GHOST, true), entries).unwrap();
    };
    export(&mac);
    mac.service.lock().unwrap().takes = 0;
    mac.open.drain().await.unwrap_err();
    mac.import_csv(&["ann@example.test"]);
    export(&mac);
    let same = mac.open.change(|list, _| Ok((list.migration.as_ref().unwrap().authority == list.transfer.as_ref().unwrap().batches[0].request.authority, false)));
    assert_eq!(same, Ok(true), "a site takes one export, known by its handoff and time");
    assert_eq!(mac.open.awaited().unwrap().readers.len(), 4);
    mac.service.lock().unwrap().takes = 3;
    assert_eq!(mac.send(Audience::All, Duration::from_secs(5)).await.unwrap().recipient_count, 4);
    let left = mac.open.change(|list, _| Ok((list.transfer.as_ref().unwrap().batches.iter().any(|b| b.superseded && b.receipt.is_none()), false))).unwrap();
    assert!(left, "the replaced request never got an answer");
}

#[tokio::test]
async fn readers_over_the_daily_limit_hold_a_letter_only_while_the_service_takes_them() {
    let mac = Mac::with_99().await;
    let held = || mac.open.awaited().unwrap().readers.len();
    mac.service.lock().unwrap().today = 66;
    mac.open.drain().await.unwrap();
    assert_eq!(held(), 0, "until tomorrow");
    mac.next_day(1, 0);
    assert_eq!(held(), 33, "the next day has come");
    mac.open.drain().await.unwrap();
    assert_eq!(held(), 0, "put off once more");
}

#[tokio::test]
async fn the_days_a_letter_takes_include_the_readers_still_uploading() {
    let mac = Mac::with_99().await;
    let ask = |audience: Audience, left_out: Vec<String>| {
        let mac = &mac;
        async move { send_days(&client(&mac.open.session), &audience, &left_out, &mac.open.uploading(false).unwrap()).await }
    };
    assert_eq!(ask(Audience::All, vec![]).await, Some(5));
    assert_eq!(ask(Audience::All, vec!["Reader05@example.test".into()]).await, Some(5));
    assert_eq!(ask(Audience::Scope("zh".into()), vec![]).await, Some(5));
    assert_eq!(ask(Audience::All, vec![]).await, None, "a server that gives no days");
    ask(Audience::Scope(String::new()), vec![]).await;
    let asked = mac.service.lock().unwrap().estimates.clone();
    assert_eq!(asked.iter().map(|a| a["waiting"].as_u64().unwrap()).collect::<Vec<_>>(), [99, 98, 0, 99, 99]);
    assert_eq!(asked[0]["audience"], serde_json::json!({ "type": "all" }));
    assert_eq!(asked[1]["audience"]["type"], "except");
}

#[tokio::test]
async fn a_letter_waits_for_the_site_and_is_refused_by_name_while_it_does_not_answer() {
    let mac = Mac::with_99().await;
    mac.site_is(PublishVerdictState::UnreachableHere);
    let sent = mac.send(Audience::All, Duration::from_secs(1)).await;
    assert_eq!((sent.unwrap_err().as_str(), mac.letters()), ("readers_not_online", vec![]));

    let answers = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        mac.site_is(PublishVerdictState::Live);
    };
    let (sent, ()) = tokio::join!(mac.send(Audience::All, LONG), answers);
    assert_eq!((sent.unwrap().recipient_count, mac.letters()), (99, vec![99]));
}
