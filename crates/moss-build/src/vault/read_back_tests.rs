use super::*;
use mockito::{Matcher, Server, ServerGuard};
use serde_json::json;
use tempfile::TempDir;

/// A fake seta answering `path` for `since`, with the page's records.
async fn page(server: &mut ServerGuard, path: &str, since: u64, body: Value) -> mockito::Mock {
    server
        .mock("GET", path)
        .match_query(Matcher::UrlEncoded("since".into(), since.to_string()))
        .with_header("content-type", "application/json")
        .with_body(body.to_string())
        .create_async()
        .await
}

/// A seta whose site has no request form entries.
async fn no_requests(server: &mut ServerGuard) {
    server.mock("GET", Matcher::Regex("^/api/sites/s1/form-entries".into())).with_header("content-type", "application/json")
        .with_body(r#"{"records":[],"cursor":0,"more":false}"#).create_async().await;
}

fn client(server: &ServerGuard) -> MossSetaClient {
    let identity = crate::identity::Identity::generate().unwrap();
    MossSetaClient::with_identity_and_url(&identity, &server.url())
}

async fn pull_parts(seta: &MossSetaClient, root: &Path, parts: &[Part]) -> Vec<usize> {
    let commerce = Some(seta.clone());
    let sources = Sources { seta, commerce, site_id: "s1", newest: None };
    pull(&sources, root, parts).await.into_iter().map(|(p, r)| r.unwrap_or_else(|e| panic!("{}: {e}", p.name()))).collect()
}

fn lines(root: &Path, rel: &str) -> Vec<Value> {
    read_lines(&root.join(rel)).unwrap()
}

/// The server's second answer re-sends what the folder already holds, as a
/// server with a stale cursor would: the folder still gains nothing.
async fn twice(server: &mut ServerGuard, path: &str, key: &str, records: Value) {
    let last = records.as_array().unwrap().last().unwrap()[key].as_u64().unwrap();
    page(server, path, 0, json!({"records": records, "cursor": last, "more": false})).await;
    page(server, path, last, json!({"records": records, "cursor": last, "more": false})).await;
}

#[tokio::test]
async fn a_subscriber_event_reaches_the_folder_once() {
    let mut server = Server::new_async().await;
    let consent = json!({"seq": 1, "eventId": "e1", "kind": "consent", "email": "a@example.org", "fact": {"type": "subscribed"}});
    twice(&mut server, "/api/sites/s1/subscriber-events", "seq", json!([consent])).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Newsletter]).await, [1]);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Newsletter]).await, [0]);
    assert_eq!(lines(dir.path(), SUBSCRIBER.file), [consent]);
}

#[tokio::test]
async fn a_form_entry_reaches_its_scope_view_once() {
    let mut server = Server::new_async().await;
    no_requests(&mut server).await;
    let entry = json!({"seq": 4, "recordedAt": 1700000000, "email": "b@example.org",
        "fact": {"type": "response_submitted", "scope": "rsvp", "answers": {"guests": 2, "note": "a, b", "topics": ["Print", "Web"]}}});
    twice(&mut server, "/api/sites/s1/subscriber-events", "seq", json!([entry])).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [1]);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [0]);
    let csv = fs::read_to_string(dir.path().join(".moss/data/forms/rsvp.csv")).unwrap();
    assert_eq!(csv, "recordedAt,email,guests,note,topics\n1700000000,b@example.org,2,\"a, b\",Print; Web\n");
}

#[tokio::test]
async fn a_comment_and_its_later_approval_reach_the_folder_once() {
    let mut server = Server::new_async().await;
    let path = "/api/sites/s1/comment-records";
    let held = json!({"id": 7, "email": "c@example.org", "content": "hi", "pending": true});
    page(&mut server, path, 0, json!({"records": [held], "cursor": 7, "more": false, "answers": []})).await;
    let asked = server
        .mock("GET", path)
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("since".into(), "7".into()),
            Matcher::UrlEncoded("pending".into(), "7".into()),
        ]))
        .with_body(json!({"records": [], "cursor": 7, "more": false, "answers": [{"id": 7, "state": "approved"}]}).to_string())
        .expect(1)
        .create_async()
        .await;
    let quiet = page(&mut server, path, 7, json!({"records": [], "cursor": 7, "more": false, "answers": []})).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Comments]).await, [1]);
    pull_parts(&seta, dir.path(), &[Part::Comments]).await;
    pull_parts(&seta, dir.path(), &[Part::Comments]).await;
    assert_eq!(lines(dir.path(), COMMENTS.file), [held]);
    assert_eq!(lines(dir.path(), COMMENT_ANSWERS), [json!({"id": 7, "state": "approved"})]);
    asked.assert_async().await;
    drop(quiet);
}

#[tokio::test]
async fn a_booking_change_reaches_the_folder_once() {
    let mut server = Server::new_async().await;
    let booking = json!({"changeSeq": 3, "id": "b1", "status": "confirmed", "stripePaymentIntentId": "pi_1"});
    twice(&mut server, "/sites/s1/bookings", "changeSeq", json!([booking])).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Bookings]).await, [1]);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Bookings]).await, [0]);
    assert_eq!(lines(dir.path(), BOOKINGS.file), [booking]);
}

#[tokio::test]
async fn a_site_commerce_does_not_know_has_no_bookings() {
    let mut server = Server::new_async().await;
    server.mock("GET", "/sites/s1/bookings").match_query(Matcher::Any).with_status(404).with_body(r#"{"error":"unknown_site"}"#).create_async().await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Bookings]).await, [0]);
}

#[tokio::test]
async fn an_analytics_event_reaches_the_folder_once() {
    let mut server = Server::new_async().await;
    let view = json!({"id": 9, "ts": 1, "path": "/", "visitor": "v"});
    let path = "/api/sites/s1/events";
    page(&mut server, path, 0, json!({"events": [view], "cursor": 9, "more": false})).await;
    page(&mut server, path, 9, json!({"events": [view], "cursor": 9, "more": false})).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    // Where an older moss kept its place in the stream.
    let old_cursor = dir.path().join(".moss/data/events-cursor.json");
    fs::create_dir_all(old_cursor.parent().unwrap()).unwrap();
    fs::write(&old_cursor, r#"{"cursor":3}"#).unwrap();

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Analytics]).await, [1]);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Analytics]).await, [0]);
    assert_eq!(lines(dir.path(), ANALYTICS.file), [view]);
    assert!(old_cursor.exists());
}

/// A crash cut the last line short: the pull asks again from the last whole
/// line, so nothing is lost and nothing is held twice.
#[tokio::test]
async fn a_line_cut_short_is_fetched_again_and_never_doubled() {
    let mut server = Server::new_async().await;
    let (one, two) = (json!({"seq": 1, "eventId": "e1"}), json!({"seq": 2, "eventId": "e2"}));
    page(&mut server, "/api/sites/s1/subscriber-events", 1, json!({"records": [two], "cursor": 2, "more": false})).await;
    let dir = TempDir::new().unwrap();
    let file = dir.path().join(SUBSCRIBER.file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("{one}\n{{\"seq\":2,\"eve")).unwrap();

    assert_eq!(pull_parts(&client(&server), dir.path(), &[Part::Newsletter]).await, [1]);
    assert_eq!(lines(dir.path(), SUBSCRIBER.file), [one, two]);
}

#[tokio::test]
async fn a_404_that_is_not_an_unknown_site_is_an_error() {
    let mut server = Server::new_async().await;
    server.mock("GET", "/sites/s1/bookings").match_query(Matcher::Any).with_status(404).with_body("Not Found").create_async().await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    let sources = Sources { seta: &seta, commerce: Some(seta.clone()), site_id: "s1", newest: None };
    assert!(pull(&sources, dir.path(), &[Part::Bookings]).await[0].1.is_err());
}

/// The cursor comes from the end of the stream alone: a head that is not even
/// text, longer than the first window, is never read, and a last line longer
/// than the window is still found whole.
#[test]
fn the_cursor_is_read_from_the_tail_alone() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("s.jsonl");
    let mut bytes = vec![0xFF; 10_000];
    bytes.push(b'\n');
    bytes.extend(format!("{}\n", json!({"seq": 5, "pad": "x".repeat(9_000)})).as_bytes());
    bytes.extend(b"{\"seq\":6,\"cut");
    fs::write(&file, &bytes).unwrap();
    assert_eq!(tail_key(&file, "seq").unwrap(), 5);
    assert_eq!(tail_key(&dir.path().join("absent.jsonl"), "seq").unwrap(), 0);
}

async fn ask(server: &mut ServerGuard, since: &str, pending: String, body: Value) -> mockito::Mock {
    server
        .mock("GET", "/api/sites/s1/comment-records")
        .match_query(Matcher::AllOf(vec![Matcher::UrlEncoded("since".into(), since.into()), Matcher::UrlEncoded("pending".into(), pending)]))
        .with_body(body.to_string())
        .expect(1)
        .create_async()
        .await
}

/// seta reads every comment for each request, so a batch of pending ids rides
/// on a page the stream needs anyway, and a batch left over gets a request of
/// its own: two pages and three batches are three requests.
#[tokio::test]
async fn pending_batches_ride_on_the_stream_pages() {
    let mut server = Server::new_async().await;
    let dir = TempDir::new().unwrap();
    let held: Vec<Value> = (1..=401).map(|id| json!({"id": id, "pending": true})).collect();
    append_lines(&dir.path().join(COMMENTS.file), &held).unwrap();
    let batch = |ids: std::ops::RangeInclusive<u64>| ids.map(|id| id.to_string()).collect::<Vec<_>>().join(",");
    let quiet = |answer: u64| json!({"records": [], "cursor": 402, "more": false, "answers": [{"id": answer, "state": "deleted"}]});
    let asks = [
        ask(&mut server, "401", batch(1..=200), json!({"records": [{"id": 402}], "cursor": 402, "more": true, "answers": [{"id": 1, "state": "approved"}]})).await,
        ask(&mut server, "402", batch(201..=400), quiet(201)).await,
        ask(&mut server, "402", batch(401..=401), quiet(401)).await,
    ];

    assert_eq!(pull_parts(&client(&server), dir.path(), &[Part::Comments]).await, [1]);
    for asked in asks {
        asked.assert_async().await;
    }
    assert_eq!(lines(dir.path(), COMMENT_ANSWERS).len(), 3);
}

#[tokio::test]
async fn a_request_form_entry_reaches_the_folder_once() {
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    let entry = json!({"seq": 3, "form": "report", "page": "/add/", "receivedAt": 1700000000,
        "fields": ["program", "outcome", "topics"], "answers": {"program": "=HYPERLINK(\"x\")", "outcome": "\t=1+1", "topics": ["Culture", "Youth"]}});
    twice(&mut server, "/api/sites/s1/form-entries", "seq", json!([entry])).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [1]);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [0]);
    assert_eq!(lines(dir.path(), FORM_ENTRIES.file), [entry]);
    assert!(!dir.path().join(".moss/data/forms/report.csv").exists(), "a request form has no spreadsheet view");
}

#[test]
fn request_forms_reads_each_forms_answers_from_disk_under_the_readable_field_names() {
    let dir = TempDir::new().unwrap();
    let before = json!({"seq": 1, "form": "add", "page": "/a/", "receivedAt": 1700000000, "fields": ["e_mail_f_r_r_ckfragen", "stra_e"], "answers": {"e_mail_f_r_r_ckfragen": "a@example.org", "stra_e": "Hof"}});
    let after = json!({"seq": 2, "form": "add", "page": null, "receivedAt": 1700000100, "fields": ["e_mail_für_rückfragen", "straße"], "answers": {"e_mail_für_rückfragen": "b@example.org"}});
    let report = json!({"seq": 3, "form": "report", "page": "/add/", "receivedAt": 1700000200, "fields": ["topics"], "answers": {"topics": ["Culture", "Youth"]}});
    hold(dir.path(), &FORM_ENTRIES, &[before, after, report]);

    let forms = request_forms(dir.path()).unwrap();
    let names: Vec<&str> = forms.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["add", "report"]);
    assert_eq!(forms[0].fields, ["e_mail_für_rückfragen", "straße"]);
    fn answers(e: &RequestEntry) -> Vec<(&str, String)> { e.answers.iter().map(|(k, v)| (k.as_str(), v.join("|"))).collect() }
    assert_eq!(answers(&forms[0].entries[0]), [("e_mail_für_rückfragen", "a@example.org".into()), ("straße", "Hof".into())]);
    assert_eq!(answers(&forms[0].entries[1]), [("e_mail_für_rückfragen", "b@example.org".into()), ("straße", String::new())]);
    assert_eq!((forms[0].entries[1].seq, forms[0].entries[1].received_at, &forms[0].entries[1].page), (2, 1700000100, &None));
    assert_eq!(forms[1].entries[0].answers["topics"], ["Culture", "Youth"]);
}

#[test]
fn a_field_stored_with_its_label_is_a_column_beside_old_bare_names_and_a_new_label_is_not_a_new_column() {
    let dir = TempDir::new().unwrap();
    let old = json!({"seq": 1, "form": "add", "page": "/a/", "receivedAt": 1, "fields": ["program"], "answers": {"program": "Old"}});
    let new = json!({"seq": 2, "form": "add", "page": "/a/", "receivedAt": 2, "fields": [{"name": "program", "label": "Programme"}, {"name": "topics"}], "answers": {"program": "New", "topics": "T"}});
    let reworded = json!({"seq": 3, "form": "add", "page": "/a/", "receivedAt": 3, "fields": [{"name": "program", "label": "Which programme?"}], "answers": {"program": "Newer"}});
    hold(dir.path(), &FORM_ENTRIES, &[old, new, reworded]);

    let add = &request_forms(dir.path()).unwrap()[0];
    assert_eq!(add.fields, ["program", "topics"]);
    assert_eq!(add.labels["program"], "Which programme?");
    assert_eq!(add.labels["topics"], "topics");
    let programs: Vec<&str> = add.entries.iter().map(|e| e.answers["program"][0].as_str()).collect();
    assert_eq!(programs, ["Old", "New", "Newer"]);
}

#[tokio::test]
async fn a_subscribe_answer_under_an_ascii_only_name_shares_the_column_of_its_readable_name() {
    let mut server = Server::new_async().await;
    no_requests(&mut server).await;
    let entry = |seq: u64, question: &str| json!({"seq": seq, "recordedAt": seq, "email": "b@example.org",
        "fact": {"type": "response_submitted", "scope": "rsvp", "answers": {question: "ja"}}});
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [entry(1, "gr_e"), entry(2, "grüße")], "cursor": 2, "more": false})).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));

    pull_parts(&seta, dir.path(), &[Part::Forms]).await;
    let csv = fs::read_to_string(dir.path().join(".moss/data/forms/rsvp.csv")).unwrap();
    assert_eq!(csv, "recordedAt,email,grüße\n1,b@example.org,ja\n2,b@example.org,ja\n");
}

#[tokio::test]
async fn a_seta_without_request_forms_has_no_entries() {
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    server.mock("GET", Matcher::Regex("^/api/sites/s1/form-entries".into())).with_status(404).with_body("404 Not Found").create_async().await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [0]);
}

/// A pull that brings no form entry leaves the view as the owner left it, and
/// one that brings an entry rewrites only its own scope's file: each write is a
/// change the folder syncs.
#[tokio::test]
async fn the_forms_view_is_written_only_when_it_changes() {
    let mut server = Server::new_async().await;
    no_requests(&mut server).await;
    let path = "/api/sites/s1/subscriber-events";
    let entry = |seq: u64, scope: &str| json!({"seq": seq, "email": "e@example.org", "fact": {"type": "response_submitted", "scope": scope, "answers": {"q": seq}}});
    let consent = json!({"seq": 4, "fact": {"type": "subscribed"}});
    page(&mut server, path, 0, json!({"records": [entry(1, "a"), entry(2, "b")], "cursor": 2, "more": false})).await;
    page(&mut server, path, 2, json!({"records": [consent], "cursor": 4, "more": false})).await;
    page(&mut server, path, 4, json!({"records": [entry(5, "a")], "cursor": 5, "more": false})).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    let view = |scope: &str| dir.path().join(FORMS_DIR).join(format!("{scope}.csv"));
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    let age = |scope: &str| fs::metadata(view(scope)).unwrap().modified().unwrap();
    let make_old = |scope: &str| File::options().write(true).open(view(scope)).unwrap().set_modified(long_ago).unwrap();

    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [2]);
    fs::write(view("a"), "sorted by hand\n").unwrap();
    make_old("b");
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Newsletter, Part::Forms]).await, [1, 0]);
    assert_eq!(fs::read_to_string(view("a")).unwrap(), "sorted by hand\n");
    assert_eq!(age("b"), long_ago);
    assert_eq!(pull_parts(&seta, dir.path(), &[Part::Forms]).await, [1]);
    assert_eq!(fs::read_to_string(view("a")).unwrap(), "recordedAt,email,q\n,e@example.org,1\n,e@example.org,5\n");
    assert_eq!(age("b"), long_ago);
}

/// The comment streams hold commenters' emails: they stay out of the watched
/// folder that comment plugins read.
#[test]
fn the_comment_streams_are_not_watched() {
    assert!(!crate::moss_paths::is_watchable_rel(COMMENTS.file));
    assert!(!crate::moss_paths::is_watchable_rel(COMMENT_ANSWERS));
}

#[tokio::test]
async fn pages_are_read_to_the_end() {
    let mut server = Server::new_async().await;
    let path = "/api/sites/s1/subscriber-events";
    page(&mut server, path, 0, json!({"records": [{"seq": 1}], "cursor": 1, "more": true})).await;
    page(&mut server, path, 1, json!({"records": [{"seq": 2}], "cursor": 2, "more": false})).await;
    let dir = TempDir::new().unwrap();
    assert_eq!(pull_parts(&client(&server), dir.path(), &[Part::Newsletter]).await, [2]);
}

#[test]
fn every_part_has_its_name() {
    for part in Part::ALL {
        assert_eq!(Part::parse(part.name()), Some(part));
    }
    assert_eq!(Part::parse("subscribers"), None);
}

#[test]
fn commerce_is_asked_only_for_a_folder_that_offers_bookings() {
    let identity = crate::identity::Identity::generate().unwrap();
    let seta = MossSetaClient::with_identity_and_url(&identity, "http://127.0.0.1:9");
    let env = crate::config::environment::HostingEnvironment::Production;
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".moss")).unwrap();
    let config = dir.path().join(".moss/config.toml");

    fs::write(&config, "[channels.email]\n").unwrap();
    assert!(Sources::new(&seta, &env, "s1", dir.path()).commerce.is_none());

    fs::write(&config, "[services.booking]\ntimezone = \"UTC\"\n").unwrap();
    assert!(Sources::new(&seta, &env, "s1", dir.path()).commerce.is_some());
}

/// A seta answering `path` with an empty page, expecting exactly `times` requests.
async fn asked(server: &mut ServerGuard, path: &str, times: usize, body: &str) -> mockito::Mock {
    server.mock("GET", Matcher::Regex(format!("^{path}"))).with_header("content-type", "application/json")
        .with_body(body).expect(times).create_async().await
}

const EMPTY: &str = r#"{"records":[],"cursor":0,"more":false}"#;

async fn pull_after_commit(seta: &MossSetaClient, root: &Path, parts: &[Part], newest: Option<Value>) {
    let newest = newest.map(|n| serde_json::from_value(n).unwrap());
    let sources = Sources { seta, commerce: None, site_id: "s1", newest };
    for (part, pulled) in pull(&sources, root, parts).await {
        pulled.unwrap_or_else(|e| panic!("{}: {e}", part.name()));
    }
}

fn hold(root: &Path, stream: &Stream, records: &[Value]) {
    append_lines(&root.join(stream.file), records).unwrap();
}

#[tokio::test]
async fn a_stream_the_commit_names_at_its_tail_is_not_asked() {
    let mut server = Server::new_async().await;
    let none = asked(&mut server, "/api/sites/s1/subscriber-events", 0, EMPTY).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    hold(dir.path(), &SUBSCRIBER, &[json!({"seq": 3, "fact": {"type": "subscribed"}})]);

    pull_after_commit(&seta, dir.path(), &[Part::Newsletter], Some(json!({"newsletter": 3}))).await;

    none.assert_async().await;
}

#[tokio::test]
async fn a_stream_whose_head_is_past_its_tail_or_unnamed_is_paged_as_before() {
    let mut server = Server::new_async().await;
    let once_each = asked(&mut server, "/api/sites/s1/subscriber-events", 2, EMPTY).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    hold(dir.path(), &SUBSCRIBER, &[json!({"seq": 3, "fact": {"type": "subscribed"}})]);

    pull_after_commit(&seta, dir.path(), &[Part::Newsletter], Some(json!({"newsletter": 4}))).await;
    pull_after_commit(&seta, dir.path(), &[Part::Newsletter], Some(json!({"forms": 0}))).await;

    once_each.assert_async().await;
}

#[tokio::test]
async fn request_entries_that_moved_alone_cost_one_request() {
    let mut server = Server::new_async().await;
    let subscribers = asked(&mut server, "/api/sites/s1/subscriber-events", 0, EMPTY).await;
    let entries = asked(&mut server, "/api/sites/s1/form-entries", 1, EMPTY).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    hold(dir.path(), &SUBSCRIBER, &[json!({"seq": 3, "fact": {"type": "subscribed"}})]);

    pull_after_commit(&seta, dir.path(), &[Part::Forms], Some(json!({"newsletter": 3, "forms": 1}))).await;

    subscribers.assert_async().await;
    entries.assert_async().await;
}

#[tokio::test]
async fn an_unanswered_pending_comment_at_the_head_is_still_asked_once() {
    let mut server = Server::new_async().await;
    let comments = asked(&mut server, "/api/sites/s1/comment-records", 1, r#"{"records":[],"cursor":5,"more":false,"answers":[]}"#).await;
    let (dir, seta) = (TempDir::new().unwrap(), client(&server));
    hold(dir.path(), &COMMENTS, &[json!({"id": 5, "pending": true})]);

    pull_after_commit(&seta, dir.path(), &[Part::Comments], Some(json!({"comments": 5}))).await;

    comments.assert_async().await;
}

/// A site with one request form, "melden", on its home page.
fn melden_site(config: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    let form = "---\ntitle: Melden\n---\n\n:::form {#melden next=/danke/}\n- Organisation *\n- Quelle *\n- Was {type=textarea}\n- Email {type=email}\n:::\n";
    fs::write(dir.path().join("index.md"), form).unwrap();
    if !config.is_empty() {
        fs::create_dir_all(dir.path().join(".moss")).unwrap();
        fs::write(dir.path().join(".moss/config.toml"), config).unwrap();
    }
    dir
}

fn melden_entry(seq: u64, organisation: &str, quelle: &str, was: &str) -> Value {
    json!({"seq": seq, "form": "melden", "page": "/", "receivedAt": 1700000000, "fields": [
        {"name":"organisation","type":"text"}, {"name":"quelle","type":"text"},
        {"name":"was","type":"textarea"}, {"name":"email","type":"email"}],
        "answers": {"organisation": organisation, "quelle": quelle, "was": was, "email": "kontakt@example.org"}})
}

async fn pull_melden(dir: &TempDir, entries: Vec<Value>) -> Vec<usize> {
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    twice(&mut server, "/api/sites/s1/form-entries", "seq", json!(entries)).await;
    pull_parts(&client(&server), dir.path(), &[Part::Forms]).await
}

fn md_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".md")).collect()).unwrap_or_default();
    names.sort();
    names
}

const TITLED: &str = "[forms.melden]\npublish_fields = [\"organisation\", \"quelle\", \"was\"]\ntitle = \"organisation\"\n";

#[tokio::test]
async fn a_pulled_entry_arrives_as_a_page_in_the_inbox_without_its_email() {
    let dir = melden_site(TITLED);
    pull_melden(&dir, vec![melden_entry(7, "Jugendhaus Nord", "https://www.example.org/a/", "Beratung\nfuer alle")]).await;

    let inbox = dir.path().join("Inbox");
    assert_eq!(md_files(&inbox), ["2023-11-14-jugendhaus-nord.md"]);
    let page = fs::read_to_string(inbox.join("2023-11-14-jugendhaus-nord.md")).unwrap();
    assert_eq!(page, "---\norganisation: \"Jugendhaus Nord\"\nquelle: \"https://www.example.org/a/\"\ntitle: \"Jugendhaus Nord\"\nentry: 7\n---\n\nBeratung\nfuer alle\n");
    assert!(!page.contains("kontakt@example.org"));
    assert!(fs::read_to_string(dir.path().join(FORM_ENTRIES.file)).unwrap().contains("kontakt@example.org"));
}

#[tokio::test]
async fn a_second_pull_does_not_write_the_entry_again_and_a_file_is_never_overwritten() {
    let dir = melden_site(TITLED);
    let entry = melden_entry(1, "Haus A", "a.example", "x");
    pull_melden(&dir, vec![entry.clone()]).await;
    let file = dir.path().join("Inbox/2023-11-14-haus-a.md");
    fs::write(&file, "edited by a person").unwrap();
    pull_melden(&dir, vec![entry]).await;
    assert_eq!(fs::read_to_string(&file).unwrap(), "edited by a person");
    assert_eq!(md_files(&dir.path().join("Inbox")).len(), 1);

    // A new entry that would take the same name gets the next free one.
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    page(&mut server, "/api/sites/s1/form-entries", 1, json!({"records": [melden_entry(2, "Haus A", "b.example", "y")], "cursor": 2, "more": false})).await;
    pull_parts(&client(&server), dir.path(), &[Part::Forms]).await;
    assert_eq!(md_files(&dir.path().join("Inbox")), ["2023-11-14-haus-a-2.md", "2023-11-14-haus-a.md"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "edited by a person");
}

#[tokio::test]
async fn a_second_entry_with_the_same_key_gets_no_page() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"organisation\"]\nkey = [\"organisation\", \"quelle\"]\n");
    let entries = vec![
        melden_entry(1, "Haus A", "https://www.example.org/a/", "x"),
        melden_entry(2, " HAUS a ", "http://example.org/a", "again"),
        melden_entry(3, "Haus A", "example.org/other", "different source"),
    ];
    pull_melden(&dir, entries).await;
    let pages: Vec<String> = md_files(&dir.path().join("Inbox")).iter().map(|n| fs::read_to_string(dir.path().join("Inbox").join(n)).unwrap()).collect();
    assert_eq!(pages.len(), 2, "{pages:?}");
    assert!(pages.iter().any(|p| p.contains("entry: 1")) && pages.iter().any(|p| p.contains("entry: 3")));
    assert_eq!(lines(dir.path(), FORM_ENTRIES.file).len(), 3, "the log keeps every record");
}

#[tokio::test]
async fn a_label_can_deduplicate_but_cannot_name_a_page() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"organisation\"]\nkey = [\"Organisation\", \"Quelle *\"]\n");
    pull_melden(&dir, vec![melden_entry(1, "Haus A", "example.org/a", "x"), melden_entry(2, "Haus A", "example.org/a", "again")]).await;
    assert_eq!(md_files(&dir.path().join("Inbox")), ["2023-11-14-entry-1.md"]);
}

/// A question with a letter outside ASCII has no ASCII name that matches its stored one.
#[tokio::test]
async fn a_key_written_as_a_question_outside_ascii_refuses_the_same_entry() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"was\"]\nkey = [\"Straße *\"]\n");
    fs::write(dir.path().join("index.md"), ":::form {#melden next=/danke/}\n- Straße *\n- Was\n:::\n").unwrap();
    let entry = |seq: u64, was: &str| json!({"seq": seq, "form": "melden", "page": "/", "receivedAt": 1700000000, "fields": [{"name":"straße","type":"text"}, {"name":"was","type":"text"}], "answers": {"straße": "Hauptstraße 1", "was": was}});
    pull_melden(&dir, vec![entry(1, "x"), entry(2, "again")]).await;
    assert_eq!(md_files(&dir.path().join("Inbox")).len(), 1);
}

#[tokio::test]
async fn the_first_pull_declares_the_inbox_and_makes_its_folders() {
    let dir = melden_site(TITLED);
    pull_melden(&dir, vec![melden_entry(1, "Haus A", "a", "x")]).await;
    let config = fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
    assert!(config.contains("inbox = \"Inbox\"") && config.contains("held = \"On hold\"") && config.contains("rejected = \"Rejected\""), "{config}");
    assert!(config.contains("title = \"organisation\""), "{config}");
    assert!(dir.path().join("Inbox/On hold").is_dir() && dir.path().join("Inbox/Rejected").is_dir());

    // A folder already named like the inbox, in any capitals, is not taken over.
    for taken in ["Inbox", "inbox"] {
        let other = melden_site(TITLED);
        fs::create_dir_all(other.path().join(taken)).unwrap();
        pull_melden(&other, vec![melden_entry(1, "Haus A", "a", "x")]).await;
        assert!(fs::read_to_string(other.path().join(".moss/config.toml")).unwrap().contains("inbox = \"Inbox-2\""), "{taken}");
        assert_eq!(md_files(&other.path().join("Inbox-2")).len(), 1);
    }

    // No entry, no declaration.
    let quiet = melden_site("");
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    no_requests(&mut server).await;
    pull_parts(&client(&server), quiet.path(), &[Part::Forms]).await;
    assert!(!quiet.path().join(".moss/config.toml").exists() && !quiet.path().join("Inbox").exists());
}

#[tokio::test]
async fn visitor_text_comes_out_as_text_and_a_held_entry_goes_to_on_hold() {
    let dir = melden_site(TITLED);
    let mut held = melden_entry(2, "Haus B", "b", "ok");
    held["held"] = json!(true);
    let hostile = melden_entry(1, "<b>Haus</b> & \"Co\"", "b", "<script>x()</script>\n:::form {#x}\n  ::: more\nplain");
    pull_melden(&dir, vec![hostile, held]).await;

    let inbox = dir.path().join("Inbox");
    let page = fs::read_to_string(inbox.join("2023-11-14-b-haus-b-and-co.md")).unwrap();
    assert!(page.contains("organisation: \"&lt;b&gt;Haus&lt;/b&gt; &amp; \\\"Co\\\"\""), "{page}");
    assert!(page.contains("&lt;script&gt;x()&lt;/script&gt;") && !page.contains("<script>"), "{page}");
    assert!(page.lines().all(|l| !l.trim_start().starts_with(":::")), "{page}");
    let on_hold = fs::read_to_string(inbox.join("On hold/2023-11-14-haus-b.md")).unwrap();
    assert!(on_hold.contains("reason: \"held by the spam check\""), "{on_hold}");
}

#[tokio::test]
async fn an_entry_of_a_form_the_site_does_not_declare_gets_no_page() {
    let dir = TempDir::new().unwrap();
    pull_melden(&dir, vec![melden_entry(1, "Haus A", "a", "x")]).await;
    assert!(!dir.path().join(".moss/config.toml").exists() && !dir.path().join("Inbox").exists());
    assert_eq!(lines(dir.path(), FORM_ENTRIES.file).len(), 1);
}

#[tokio::test]
async fn an_entry_whose_filing_failed_is_filed_on_the_next_pull_with_nothing_new() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"was\"]\ninbox = \"Eingang\"\n");
    // A file where the inbox folder should be makes the first filing fail.
    fs::write(dir.path().join("Eingang"), "").unwrap();
    let entries = vec![melden_entry(3, "Haus A", "a", "x")];
    let mut server = Server::new_async().await;
    page(&mut server, "/api/sites/s1/subscriber-events", 0, json!({"records": [], "cursor": 0, "more": false})).await;
    twice(&mut server, "/api/sites/s1/form-entries", "seq", json!(entries)).await;
    let seta = client(&server);
    let sources = Sources { seta: &seta, commerce: None, site_id: "s1", newest: None };
    let failed = pull(&sources, dir.path(), &[Part::Forms]).await;
    let error = failed.into_iter().find_map(|(_, r)| r.err()).expect("the filing error is reported").to_string();
    assert!(error.contains("Not a directory"), "{error}");
    assert_eq!(lines(dir.path(), FORM_ENTRIES.file).len(), 1);

    fs::remove_file(dir.path().join("Eingang")).unwrap();
    pull_melden(&dir, entries).await;
    assert_eq!(md_files(&dir.path().join("Eingang")), ["2023-11-14-entry-3.md"]);
}

#[tokio::test]
async fn a_page_a_person_deleted_is_not_filed_again() {
    let dir = melden_site(TITLED);
    let entries = vec![melden_entry(4, "Haus A", "a", "x")];
    pull_melden(&dir, entries.clone()).await;
    fs::remove_file(dir.path().join("Inbox/2023-11-14-haus-a.md")).unwrap();
    pull_melden(&dir, entries).await;
    assert!(md_files(&dir.path().join("Inbox")).is_empty());
}

#[tokio::test]
async fn a_key_of_an_email_field_never_names_the_file() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"organisation\"]\nkey = [\"email\"]\n");
    pull_melden(&dir, vec![melden_entry(5, "Haus A", "a", "x")]).await;
    assert_eq!(md_files(&dir.path().join("Inbox")), ["2023-11-14-entry-5.md"]);
}

#[test]
fn a_filed_mark_still_in_the_cloud_stops_filing_rather_than_starting_over() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"organisation\"]\nkey = [\"title\"]\n");
    let log = dir.path().join(FORM_ENTRIES.file);
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "").unwrap();
    let mark = dir.path().join(".moss/data/forms/filed");
    std::fs::write(&mark, "5").unwrap();
    let _cloud = crate::build::icloud::pretend::evicted(&mark);
    assert!(super::inbox::file_entries(dir.path()).is_err());
}

#[test]
fn no_selection_or_an_invalid_selection_consumes_the_entry_without_a_page() {
    for config in ["", "[]", "true", r#"["organisation", 1]"#, r#"["organisation","unknown"]"#,
        r#"["Organisation"]"#, r#"["email"]"#, r#"["organisation","organisation"]"#] {
        let setting = if config.is_empty() { String::new() } else { format!("publish_fields = {config}") };
        let dir = melden_site(&format!("[forms.melden]\ninbox = \"Inbox\"\n{setting}\n"));
        let root = dir.path();
        let entry = melden_entry(7, "private-7", "private-source", "private-body");
        hold(root, &FORM_ENTRIES, &[entry.clone()]);
        inbox::file_entries(root).unwrap();
        assert_eq!(lines(root, FORM_ENTRIES.file), [entry]);
        assert_eq!(fs::read_to_string(root.join(".moss/data/forms/filed")).unwrap(), "7");
        fs::write(root.join(".moss/config.toml"), TITLED).unwrap();
        inbox::file_entries(root).unwrap();
        assert!(md_files(&root.join("Inbox")).is_empty(), "{config}");
    }
}

#[test]
fn only_a_unique_typed_id_can_disclose_an_answer() {
    for fields in [
        json!(["organisation"]), json!([{"name":"organisation","label":"Old"}]),
        json!([{"name":"organisation","type":"undefined"}]),
        json!([{"name":"organisation","type":"email"}]), json!([{"name":"organisation","type":"tel"}]),
        json!([{"name":"organisation","type":"text","other_of":"topics"}]),
        json!([{"name":"organisation","type":"text"},{"name":"organisation","type":"text"}]),
        json!([{"name":"old_id","type":"text"}]),
    ] {
        let dir = melden_site("[forms.melden]\npublish_fields = [\"organisation\"]\n");
        let mut entry = melden_entry(1, "private-1", "", "");
        entry["fields"] = fields.clone();
        hold(dir.path(), &FORM_ENTRIES, &[entry]);
        inbox::file_entries(dir.path()).unwrap();
        assert!(md_files(&dir.path().join("Inbox")).is_empty(), "{fields}");
    }
}

#[test]
fn a_conflicting_form_or_an_other_box_collision_cannot_authorize_disclosure() {
    for form in [
        ":::form {#melden next=/ok/}\n- Organisation {type=email}\n:::\n",
        ":::form {#melden next=/ok/}\n- Topics\n  - [ ] A\n  - [ ] Other\n    - Details\n- Topics other {name=topics_other}\n:::\n",
    ] {
        let dir = melden_site(TITLED);
        let mut entry = melden_entry(1, "private-1", "", "");
        if form.contains("topics_other") {
            fs::write(dir.path().join(".moss/config.toml"), "[forms.melden]\npublish_fields = [\"topics_other\"]").unwrap();
            entry["fields"] = json!([{"name":"topics_other","type":"text"}]);
            entry["answers"] = json!({"topics_other":"private-1"});
            fs::write(dir.path().join("index.md"), form).unwrap();
        } else {
            fs::write(dir.path().join("second.md"), form).unwrap();
        }
        hold(dir.path(), &FORM_ENTRIES, &[entry]);
        inbox::file_entries(dir.path()).unwrap();
        assert!(md_files(&dir.path().join("Inbox")).is_empty());
    }
}

#[test]
fn a_failed_read_or_corrupt_cursor_does_not_lose_or_replay_an_entry() {
    let dir = melden_site("[forms.melden");
    let root = dir.path();
    hold(root, &FORM_ENTRIES, &[melden_entry(8, "Example", "a", "b")]);
    let mark = root.join(".moss/data/forms/filed");
    assert!(inbox::file_entries(root).is_err());
    fs::write(root.join(".moss/config.toml"), TITLED).unwrap();
    {
        let _cloud = crate::build::icloud::pretend::evicted(&root.join("index.md"));
        assert!(inbox::file_entries(root).is_err());
    }
    assert!(!mark.exists());
    inbox::file_entries(root).unwrap();
    let file = root.join("Inbox/2023-11-14-example.md");
    fs::rename(file, root.join("moved.md")).unwrap();
    fs::write(&mark, "bad").unwrap();
    assert!(inbox::file_entries(root).is_err());
    assert!(md_files(&root.join("Inbox")).is_empty());
}

#[test]
fn private_aliases_never_supply_a_missing_public_answer() {
    let dir = melden_site("[forms.melden]\npublish_fields = [\"straße\"]\ntitle = \"straße\"\n");
    fs::write(dir.path().join("index.md"), ":::form {#melden next=/ok/}\n- Straße\n- Old {name=stra_e}\n:::\n").unwrap();
    let entry = json!({"seq":1,"form":"melden","receivedAt":1700000000,
        "fields":[{"name":"straße","type":"text"},{"name":"stra_e","type":"text"}],
        "answers":{"stra_e":"privatealias3412"}});
    hold(dir.path(), &FORM_ENTRIES, &[entry]);
    inbox::file_entries(dir.path()).unwrap();
    assert_eq!(md_files(&dir.path().join("Inbox")), ["2023-11-14-entry-1.md"]);
    let page = fs::read_to_string(dir.path().join("Inbox/2023-11-14-entry-1.md")).unwrap();
    assert!(!page.contains("privatealias3412"));
}

#[test]
fn a_filing_path_cannot_leave_the_declared_inbox() {
    for written in ["Inbox/../Out", "../Inbox", ".", "", "In\\\\box"] {
        let dir = melden_site(&format!("{TITLED}inbox = \"{written}\"\n"));
        hold(dir.path(), &FORM_ENTRIES, &[melden_entry(9, "Example", "a", "b")]);
        assert!(inbox::file_entries(dir.path()).unwrap_err().contains("Invalid form folder"), "{written}");
        assert!(!dir.path().join("Out").exists() && !dir.path().join("Inbox").exists(), "{written}");
        assert!(!dir.path().join(".moss/data/forms/filed").exists(), "{written}");
    }
}

#[test]
fn an_inbox_may_be_written_as_the_scan_reads_it() {
    for (written, folder) in [("Inbox/", "Inbox"), ("./Inbox", "Inbox"), ("Boi\u{302}te", "Bo\u{ee}te")] {
        let dir = melden_site(&format!("{TITLED}inbox = \"{written}\"\nheld = \"Later/\"\n"));
        hold(dir.path(), &FORM_ENTRIES, &[melden_entry(9, "Example", "a", "b")]);
        inbox::file_entries(dir.path()).unwrap();
        assert_eq!(md_files(&dir.path().join(folder)).len(), 1, "{written}");
        assert!(dir.path().join(folder).join("Later").is_dir(), "{written}");
    }
}

#[test]
fn repeated_ids_and_page_control_aliases_are_not_disclosable() {
    for (name, fields) in [("public_name", "- One {name=public_name}\n- Two {name=public_name}"),
        ("source_url", "- URL {name=source_url}"), ("also", "- Other {name=also}"), ("weight", "- Rank {name=weight}")] {
        let dir = melden_site(&format!("[forms.melden]\npublish_fields = [\"{name}\"]\n"));
        fs::write(dir.path().join("index.md"), format!(":::form {{#melden next=/ok/}}\n{fields}\n:::\n")).unwrap();
        let entry = json!({"seq":1,"form":"melden","fields":[{"name":name,"type":"text"}],"answers":{(name):"private478"}});
        hold(dir.path(), &FORM_ENTRIES, &[entry]);
        inbox::file_entries(dir.path()).unwrap();
        assert!(md_files(&dir.path().join("Inbox")).is_empty(), "{name}");
    }
}

#[tokio::test]
async fn first_archive_page_survives_a_restart_or_a_failed_next_fetch() {
    let path = "/api/sites/s1/form-entries";
    for restart in [true, false] {
        let dir = melden_site(TITLED);
        let root = dir.path();
        let first = melden_entry(7, "First", "a", "b");
        if restart {
            // Simulate exit immediately after appending, before filing starts.
            append_lines(&root.join(FORM_ENTRIES.file), &[first.clone()]).unwrap();
        } else {
            let mut server = Server::new_async().await;
            page(&mut server, path, 0, json!({"records":[first], "cursor":7, "more":true})).await;
            let failed = server.mock("GET", path).match_query(Matcher::UrlEncoded("since".into(), "7".into()))
                .with_status(403).with_body("Forbidden").create_async().await;
            let seta = client(&server);
            let sources = Sources { seta: &seta, commerce: None, site_id: "s1", newest: None };
            assert!(pull_requests(&sources, root).await.is_err());
            failed.assert_async().await;
        }
        let mark = root.join(".moss/data/forms/filed");
        assert!(!mark.exists());
        assert_eq!(lines(root, FORM_ENTRIES.file), [first]);
        assert!(md_files(&root.join("Inbox")).is_empty());

        let mut server = Server::new_async().await;
        page(&mut server, path, 7, json!({"records":[], "cursor":7, "more":false})).await;
        let seta = client(&server);
        let sources = Sources { seta: &seta, commerce: None, site_id: "s1", newest: None };
        assert_eq!(pull_requests(&sources, root).await.unwrap(), 0);
        assert_eq!(fs::read_to_string(&mark).unwrap(), "7");
        assert_eq!(md_files(&root.join("Inbox")), ["2023-11-14-first.md"]);
    }
}

/// One pull of request forms that brings `records`, asked for from `since`.
async fn pull_entries(root: &Path, since: u64, records: Vec<Value>) {
    let mut server = Server::new_async().await;
    let cursor = records.iter().filter_map(|r| key_of(r, "seq")).max().unwrap_or(since);
    page(&mut server, "/api/sites/s1/form-entries", since, json!({"records": records, "cursor": cursor, "more": false})).await;
    let seta = client(&server);
    pull_requests(&Sources { seta: &seta, commerce: None, site_id: "s1", newest: None }, root).await.unwrap();
}

#[tokio::test]
async fn a_line_cut_short_by_a_crash_does_not_stop_later_entries() {
    let dir = melden_site(TITLED);
    let root = dir.path();
    let log = root.join(FORM_ENTRIES.file);
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    fs::write(&log, r#"{"seq":7,"form":"melden","answers":{"was":"cut"#).unwrap();
    pull_entries(root, 0, vec![melden_entry(7, "First", "a", "b"), melden_entry(8, "Second", "c", "d")]).await;
    assert_eq!(md_files(&root.join("Inbox")), ["2023-11-14-first.md", "2023-11-14-second.md"]);
}

#[tokio::test]
async fn an_archive_from_before_the_filed_mark_keeps_filing() {
    let dir = melden_site(TITLED);
    let root = dir.path();
    let mut untyped = melden_entry(7, "Old", "a", "b");
    untyped["fields"] = json!([{"name": "organisation", "label": "Organisation"}]);
    append_lines(&root.join(FORM_ENTRIES.file), &[untyped]).unwrap();
    pull_entries(root, 7, vec![melden_entry(8, "New", "c", "d")]).await;
    assert_eq!(md_files(&root.join("Inbox")), ["2023-11-14-new.md"]);
    assert_eq!(fs::read_to_string(root.join(".moss/data/forms/filed")).unwrap(), "8");
}

#[tokio::test]
async fn a_page_written_before_its_mark_is_not_written_twice() {
    let dir = melden_site(TITLED);
    let root = dir.path();
    let mark = root.join(".moss/data/forms/filed");
    pull_entries(root, 0, vec![melden_entry(7, "First", "a", "b")]).await;
    fs::write(&mark, "0").unwrap();
    pull_entries(root, 7, vec![]).await;
    assert_eq!(md_files(&root.join("Inbox")), ["2023-11-14-first.md"]);
    assert_eq!(fs::read_to_string(&mark).unwrap(), "7");
}
