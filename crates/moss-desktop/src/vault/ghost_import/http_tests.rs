use super::*;

#[test]
fn ghost_reader_scope_requires_a_complete_list_and_single_active_publication_newsletter() {
    use serde_json::json;
    let letter = json!({"id":"n1","status":"active"});
    let mut list = json!({"members":[{"email":"synthetic@example.com","newsletters":[{"id":"n1"}]}],
        "meta":{"pagination":{"total":1,"next":null}}, "moss_single_newsletter_id":"forged"});
    let saved = |letters: Value, list: &Value| {
        let db = json!({"db":[{"data":{"newsletters":letters}}]});
        serde_json::from_slice::<Value>(&reader_export(&db, &serde_json::to_vec(list).unwrap()).unwrap()).unwrap()
    };
    let one = saved(json!([letter]), &list);
    assert_eq!(one["members"], list["members"]);
    assert_eq!(one["moss_single_newsletter_id"], "n1");
    for letters in [Value::Null, json!([]), json!([letter, {"id":"n2","status":"active"}]), json!([{"id":"n1","status":"archived"}])] {
        assert!(saved(letters, &list)["moss_single_newsletter_id"].is_null());
    }
    for page in [json!({"total":1,"next":2}), json!({"total":2,"next":null}), json!({"total":1})] {
        list["meta"]["pagination"] = page;
        assert!(reader_export(&Value::Null, &serde_json::to_vec(&list).unwrap()).is_err());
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
    let mut mocks = vec![];
    for (path, status, body) in [
        ("/ghost/api/admin/db/", 200, r#"{"db":[{"data":{"posts":[],"settings":[]}}]}"#),
        ("/ghost/api/admin/members/?include=newsletters,labels&limit=all", members_status, r#"{"members":[{"email":"fixture@example.test","email_suppression":true}],"meta":{"pagination":{"total":1,"next":null}}}"#),
        ("/ghost/api/admin/redirects/download/", 200, "[]"),
        ("/ghost/api/admin/settings/routes/yaml/", 200, "routes: {}"),
        ("/ghost/api/admin/comments/?limit=100&page=1", 200, r#"{"comments":[{"id":"one"}],"meta":{"pagination":{"next":2}}}"#),
        ("/ghost/api/admin/comments/?limit=100&page=2", 200, r#"{"comments":[{"id":"two"}],"meta":{"pagination":{"next":null}}}"#),
        ("/ghost/api/admin/themes/", 200, r#"{"themes":[{"name":"casper","active":true}]}"#),
        ("/ghost/api/admin/themes/casper/download/", 200, "theme zip fixture"),
    ] {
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
