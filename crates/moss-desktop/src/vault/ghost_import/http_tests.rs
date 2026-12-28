use super::*;

#[test]
fn ghost_reader_scope_requires_a_single_active_publication_newsletter() {
    use serde_json::json;
    let letter = json!({"id":"n1","status":"active"});
    let members = vec![json!({"email":"synthetic@example.com","newsletters":[{"id":"n1"}]})];
    let saved = |letters: Value| reader_export(&json!({"db":[{"data":{"newsletters":letters}}]}), members.clone());
    let one = saved(json!([letter]));
    assert_eq!(one["members"], json!(members));
    assert_eq!(one["moss_single_newsletter_id"], "n1");
    for letters in [Value::Null, json!([]), json!([letter, {"id":"n2","status":"active"}]), json!([{"id":"n1","status":"archived"}])] {
        assert!(saved(letters)["moss_single_newsletter_id"].is_null());
    }
}

#[tokio::test]
async fn restricts_credentials_to_origin_and_never_follows_redirects() {
    let mut server = mockito::Server::new_async().await;
    let mut sink = mockito::Server::new_async().await;
    let leaked = sink.mock("GET", "/steal").with_status(200).expect(0).create_async().await;
    let location = format!("{}/steal", sink.url()); // allow:webview-url a mockito server
    let origin = server.url();
    let admin = Admin::new(url::Url::parse(&format!("{origin}/ghost/")).unwrap(), "test-cookie").unwrap();
    let redirect = server.mock("GET", "/ghost/api/admin/db/")
        .match_header("origin", origin.as_str()).match_header("cookie", "ghost-admin-api-session=test-cookie")
        .with_status(302).with_header("location", &location).create_async().await;
    assert!(admin.request(Method::GET, "api/admin/db/").await.unwrap_err().contains("redirected"));
    redirect.assert_async().await;
    leaked.assert_async().await;
    assert!(admin.request(Method::GET, "https://foreign.invalid/ghost/api/admin/db/").await.unwrap_err().contains("outside"));
    assert!(admin.request(Method::GET, "/outside").await.unwrap_err().contains("outside"));
    let logout = server.mock("DELETE", "/ghost/api/admin/session/")
        .match_header("origin", origin.as_str()).match_header("cookie", "ghost-admin-api-session=test-cookie")
        .with_status(204).create_async().await;
    admin.logout().await.unwrap();
    logout.assert_async().await;
}

#[cfg(unix)]
pub(crate) async fn fixtures(server: &mut mockito::ServerGuard, members_status: usize) -> Vec<mockito::Mock> {
    fixtures_without(server, members_status, None).await
}

#[cfg(unix)]
async fn fixtures_without(server: &mut mockito::ServerGuard, members_status: usize, list: Option<&str>) -> Vec<mockito::Mock> {
    let mut mocks = vec![];
    for (path, status, body) in [
        ("/ghost/api/admin/db/", 200, r#"{"db":[{"data":{"posts":[],"settings":[]}}]}"#),
        ("/ghost/api/admin/members/?limit=100&order=id%20asc&include=newsletters,labels", members_status, r#"{"members":[{"id":"one","email":"fixture@example.test","email_suppression":true}],"meta":{"pagination":{"total":1,"next":null}}}"#),
        ("/ghost/api/admin/redirects/download/", 200, "[]"),
        ("/ghost/api/admin/settings/routes/yaml/", 200, "routes: {}"),
        ("/ghost/api/admin/comments/?limit=100&order=id%20asc", 200, r#"{"comments":[{"id":"one"}],"meta":{"pagination":{"total":2,"next":2}}}"#),
        ("/ghost/api/admin/comments/?limit=100&order=id%20asc&filter=id:%3E%27one%27", 200, r#"{"comments":[{"id":"two"}],"meta":{"pagination":{"total":1,"next":null}}}"#),
        ("/ghost/api/admin/themes/", 200, r#"{"themes":[{"name":"casper","active":true}]}"#),
        ("/ghost/api/admin/themes/casper/download/", 200, "theme zip fixture"),
    ] {
        if list.is_some_and(|list| path.contains(&format!("/{list}/"))) { continue; }
        mocks.push(server.mock("GET", path).with_status(status).with_body(body).create_async().await);
    }
    mocks
}

#[cfg(unix)]
#[tokio::test]
async fn exports_all_comment_pages_and_editor_content_without_members() {
    let mut server = mockito::Server::new_async().await;
    let mocks = fixtures(&mut server, 403).await;
    let admin = Admin::new(url::Url::parse(&format!("{}/ghost/", server.url())).unwrap(), "test").unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut bundle = Bundle::create(root.path()).unwrap();
    admin.fetch(&mut bundle, &server.url()).await.unwrap();
    assert!(bundle.missing.contains(&"members.json"));
    assert!(!bundle.path().join("members.json").exists());
    let comments: Value = serde_json::from_slice(&std::fs::read(bundle.path().join("comments.json")).unwrap()).unwrap();
    assert_eq!(comments["comments"].as_array().unwrap().len(), 2);
    assert!(bundle.path().join("themes/casper.zip").exists());
    for mock in mocks { mock.assert_async().await; }
}

/// A Ghost list as Ghost answers it: at most `cap` rows an answer, `limit`,
/// `page`, `order=id asc` and `filter=id:>'…'` honoured, newest first otherwise.
/// `change` edits the list after each answer, as readers joining and leaving do.
async fn fake_list(server: &mut mockito::ServerGuard, key: &'static str, ids: Vec<usize>, cap: usize,
    change: impl Fn(usize, &mut Vec<usize>) + Send + Sync + 'static) -> mockito::Mock {
    let state = std::sync::Mutex::new((0, ids));
    server.mock("GET", mockito::Matcher::Regex(format!("^/ghost/api/admin/{key}/")))
        .with_body_from_request(move |request| {
            let url = url::Url::parse(&format!("http://ghost.test{}", request.path_and_query())).unwrap();
            let asked = |name: &str| url.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
            let mut state = state.lock().unwrap();
            let (answers, ids) = &mut *state;
            let after = asked("filter").map(|filter| filter.strip_prefix("id:>'").unwrap().strip_suffix('\'').unwrap().to_owned());
            let mut rows: Vec<String> = ids.iter().map(|id| row_id(*id)).filter(|id| after.as_ref().is_none_or(|after| id > after)).collect();
            rows.sort();
            if asked("order").as_deref() != Some("id asc") { rows.reverse(); }
            let total = rows.len();
            let limit = asked("limit").unwrap().parse().unwrap_or(usize::MAX).min(cap);
            let page = asked("page").map_or(1, |page| page.parse::<usize>().unwrap());
            let rows: Vec<Value> = rows.into_iter().skip((page - 1).saturating_mul(limit)).take(limit)
                .map(|id| serde_json::json!({ "id": id, "email": format!("{id}@example.test") })).collect();
            let next = (page.saturating_mul(limit) < total).then_some(page + 1);
            *answers += 1;
            change(*answers, ids);
            serde_json::to_vec(&serde_json::json!({ key: rows, "meta": { "pagination": { "total": total, "next": next } } })).unwrap()
        }).expect_at_least(1).create_async().await
}

fn row_id(id: usize) -> String { format!("{id:024x}") }

/// The ids one export saved for a list, in ascending order; a doubled row stays doubled.
#[cfg(unix)]
async fn exported(key: &'static str, ids: Vec<usize>, cap: usize,
    change: impl Fn(usize, &mut Vec<usize>) + Send + Sync + 'static) -> Result<Vec<String>, String> {
    let mut server = mockito::Server::new_async().await;
    let _mocks = fixtures_without(&mut server, 403, Some(key)).await;
    let list = fake_list(&mut server, key, ids, cap, change).await;
    let admin = Admin::new(url::Url::parse(&format!("{}/ghost/", server.url())).unwrap(), "test").unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut bundle = Bundle::create(root.path()).unwrap();
    admin.fetch(&mut bundle, &server.url()).await?;
    list.assert_async().await;
    let saved: Value = serde_json::from_slice(&std::fs::read(bundle.path().join(format!("{key}.json"))).unwrap()).unwrap();
    let mut ids: Vec<String> = saved[key].as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap().to_owned()).collect();
    ids.sort();
    Ok(ids)
}

#[cfg(unix)]
#[tokio::test]
async fn every_member_is_exported_whether_or_not_ghost_caps_an_answer() {
    let everyone: Vec<String> = (0..3002).map(row_id).collect();
    for cap in [100, 15, usize::MAX] {
        let saved = exported("members", (0..3002).collect(), cap, |_, _| {}).await;
        assert!(saved.as_ref() == Ok(&everyone), "cap {cap}: {:?}", saved.map(|ids| ids.len()));
    }
    for count in [0, 1, 100, 200] {
        assert_eq!(exported("members", (0..count).collect(), 100, |_, _| {}).await.unwrap().len(), count);
    }
}

/// One leaves and one joins between answers, so the total never moves.
#[cfg(unix)]
#[tokio::test]
async fn a_row_that_comes_or_goes_while_a_list_is_read_loses_and_doubles_no_other() {
    for key in ["members", "comments"] {
        let saved = exported(key, (1000..1300).collect(), 100, |answers, ids| if answers <= 2 {
            ids.retain(|id| *id != 1000 + answers && *id != 1300 - answers);
            ids.extend([1300 + answers * 2, 1301 + answers * 2]);
        }).await.unwrap();
        for id in 1003..1298 {
            assert_eq!(saved.iter().filter(|saved| **saved == row_id(id)).count(), 1, "{key} {id}");
        }
        assert!(saved.windows(2).all(|pair| pair[0] != pair[1]), "{key}");
    }
}

#[tokio::test]
async fn a_list_that_does_not_add_up_is_refused() {
    use serde_json::json;
    let row = |id: usize| json!({ "id": row_id(id) });
    for (why, answer) in [
        ("the filter is ignored", json!({"members":[row(1)],"meta":{"pagination":{"total":2}}})),
        ("rows are missing", json!({"members":[],"meta":{"pagination":{"total":2}}})),
        ("no total", json!({"members":[]})),
        ("out of order", json!({"members":[row(2),row(1)],"meta":{"pagination":{"total":2}}})),
        ("an id that is no id", json!({"members":[{"id":"a'+id:<'z"}],"meta":{"pagination":{"total":2}}})),
        ("no list", json!({"errors":[]})),
    ] {
        let mut server = mockito::Server::new_async().await;
        let _mock = server.mock("GET", mockito::Matcher::Any).with_body(answer.to_string()).create_async().await;
        let admin = Admin::new(url::Url::parse(&format!("{}/ghost/", server.url())).unwrap(), "test").unwrap();
        assert!(admin.list("members", "", Refusal::TooLarge, Refusal::ReadersIncomplete).await.is_err(), "{why}");
    }
}

/// Answers each GET from a table of (url, status, Location); records the order.
async fn resolve(start: &str, answers: &[(&str, u16, Option<&str>)]) -> (Result<url::Url, String>, Vec<String>) {
    let asked = std::sync::Mutex::new(vec![]);
    let result = resolve_admin_with(url::Url::parse(start).unwrap(), |url| {
        asked.lock().unwrap().push(url.to_string());
        let answer = answers.iter().find(|(at, _, _)| *at == url.as_str())
            .map(|(_, status, location)| (StatusCode::from_u16(*status).unwrap(), location.map(str::to_owned)))
            .ok_or_else(|| format!("unexpected request to {url}"));
        async move { answer }
    }).await;
    (result, asked.into_inner().unwrap())
}

#[tokio::test]
async fn the_admin_is_the_site_itself_when_it_answers_there() {
    let (admin, asked) = resolve("https://writer.example/ghost/", &[("https://writer.example/ghost/", 200, None)]).await;
    assert_eq!(admin.unwrap().as_str(), "https://writer.example/ghost/");
    assert_eq!(asked, ["https://writer.example/ghost/"]);
}

#[tokio::test]
async fn one_redirect_to_an_https_ghost_admin_is_followed_and_checked() {
    let (admin, asked) = resolve("https://writer.example/ghost/", &[
        ("https://writer.example/ghost/", 302, Some("https://writer.ghost.io/ghost/?r=1")),
        ("https://writer.ghost.io/ghost/", 200, None),
    ]).await;
    assert_eq!(admin.unwrap().as_str(), "https://writer.ghost.io/ghost/");
    assert_eq!(asked, ["https://writer.example/ghost/", "https://writer.ghost.io/ghost/"]);
}

#[tokio::test]
async fn a_bare_domain_reaches_its_admin_through_www() {
    let (admin, asked) = resolve("https://embracevariety.com/ghost/", &[
        ("https://embracevariety.com/ghost/", 301, Some("https://www.embracevariety.com/ghost/")),
        ("https://www.embracevariety.com/ghost/", 302, Some("https://embrace-variety.ghost.io/ghost/")),
        ("https://embrace-variety.ghost.io/ghost/", 200, None),
    ]).await;
    assert_eq!(admin.unwrap().as_str(), "https://embrace-variety.ghost.io/ghost/");
    assert_eq!(asked.len(), 3);
}

#[tokio::test]
async fn a_redirect_loop_ends() {
    let (admin, asked) = resolve("https://a.example/ghost/", &[
        ("https://a.example/ghost/", 301, Some("https://b.example/ghost/")),
        ("https://b.example/ghost/", 301, Some("https://a.example/ghost/")),
    ]).await;
    assert!(admin.is_err());
    assert_eq!(asked.len(), 4);
}

/// Each refusal is tried as the first hop and as the second.
#[tokio::test]
async fn an_admin_redirect_is_refused_unless_https_and_ghost() {
    for location in [
        "http://writer.ghost.io/ghost/",
        "https://writer.ghost.io/signin/",
        "https://writer.ghost.io/ghost/admin",
        "https://user@writer.ghost.io/ghost/",
        "https://169.254.169.254/ghost/",
    ] {
        for start in ["https://www.writer.example/ghost/", "https://writer.example/ghost/"] {
            let (admin, asked) = resolve(start, &[
                ("https://writer.example/ghost/", 301, Some("https://www.writer.example/ghost/")),
                ("https://www.writer.example/ghost/", 302, Some(location)),
            ]).await;
            assert!(admin.is_err(), "accepted a redirect to {location} from {start}");
            assert_eq!(asked.last().unwrap(), "https://www.writer.example/ghost/", "asked {location}");
        }
    }
}
