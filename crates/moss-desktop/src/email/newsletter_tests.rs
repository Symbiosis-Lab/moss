use super::*;
use crate::identity::Identity;

const BASE: &str = "/api/sites/site-1/newsletter";

/// A folder whose `[channels.email]` already holds a reply-to, so a write that
/// drops the channel's other keys shows.
fn folder(service_line: &str) -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    std::fs::write(
        tmp.path().join(".moss/config.toml"),
        format!("[channels.email]\nreply_to = \"me@example.com\"\n{service_line}"),
    )
    .unwrap();
    tmp
}

fn path(tmp: &tempfile::TempDir) -> String {
    tmp.path().to_string_lossy().into_owned()
}

/// Runs `call` against a seta that answers `method BASE+route` with `status` and `body`.
async fn against<T, F, Fut>(method: &str, route: &str, status: usize, body: &str, call: F) -> T
where
    F: FnOnce(EmailClient) -> Fut,
    Fut: std::future::Future<Output = T>,
{
    sent(method, route, mockito::Matcher::Any, status, body, call).await
}

/// As [`against`], answering only a request whose body is `request`.
async fn sent<T, F, Fut>(method: &str, route: &str, request: mockito::Matcher, status: usize, body: &str, call: F) -> T
where
    F: FnOnce(EmailClient) -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock(method, format!("{BASE}{route}").as_str())
        .match_body(request)
        .with_status(status)
        .with_header("content-type", "application/json")
        .with_body(body)
        .create_async()
        .await;
    std::env::set_var("MOSS_SETA_URL", server.url());
    let identity = Identity::generate().expect("generate test identity");
    let client = EmailClient::new("site-1".into(), &identity, &crate::domain::types::HostingEnvironment::Production);
    let out = call(client).await;
    std::env::remove_var("MOSS_SETA_URL");
    mock.assert_async().await;
    out
}

#[tokio::test]
async fn disconnect_removes_the_line_only_after_seta_forgets() {
    let tmp = folder("provider = \"sendgrid\"\n");
    let p = path(&tmp);
    let refused = against("DELETE", "/connection", 502, "<html></html>", |c| {
        let p = p.clone();
        async move { disconnect_with(&c, &p).await }
    })
    .await;
    assert!(refused.is_err());
    assert_eq!(named_provider(&p).unwrap().as_deref(), Some("sendgrid"));

    let done = against("DELETE", "/connection", 200, r#"{"removed":true}"#, |c| {
        let p = p.clone();
        async move { disconnect_with(&c, &p).await }
    })
    .await;
    assert_eq!(done, Ok(()));
    assert_eq!(named_provider(&p).unwrap(), None);
    let config = std::fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap();
    assert!(config.contains("reply_to = \"me@example.com\""), "{config}");
}

#[tokio::test]
async fn status_joins_the_line_and_seta_s_record() {
    let tmp = folder("provider = \"sendgrid\"\n");
    let p = path(&tmp);
    // seta's answer as sent: `waiting` beside `refused` is a flag; the count is in `counts`.
    let body = r#"{"destination":null,"refused":null,"waiting":true,
        "connection":{"state":"connected","pausedFor":"service","fromMoss":{"since":1,"about":"sender"},"sender":null,"senders":[],
          "canSend":true,"account":"news@example.com","list":"Readers"},
        "counts":{"waiting":3,"failed":0},"credentialReady":true,"credentialSavedAt":null,"deliveries":[],"groupSuppressions":[]}"#;
    let status = against("GET", "/status", 200, body, |c| {
        let p = p.clone();
        async move { read_status(Some(&c), &p).await }
    })
    .await
    .unwrap();
    assert_eq!(status.service.as_deref(), Some("sendgrid"));
    let seta = status.seta.expect("seta answered");
    assert_eq!(seta.waiting, 3);
    let connection = seta.connection.expect("connected");
    assert_eq!((connection.state, connection.paused_for, connection.can_send), (ConnectionState::Connected, Some(Pause::Service), true));
    assert_eq!(connection.from_moss, Some(FromMoss { about: Some(FromMossAbout::Sender) }));
}

#[tokio::test]
async fn status_without_seta_is_the_line_alone() {
    let tmp = folder("");
    let status = read_status(None, &path(&tmp)).await.unwrap();
    assert_eq!(status, NewsletterStatus { service: None, seta: None });
}

#[tokio::test]
async fn the_line_names_a_plugin_or_nothing() {
    let tmp = folder("");
    let p = path(&tmp);
    assert!(newsletter_set_service(p.clone(), Some("Send Grid".into())).await.is_err());
    assert_eq!(named_provider(&p).unwrap(), None);
    newsletter_set_service(p.clone(), Some("sendgrid".into())).await.unwrap();
    assert_eq!(named_provider(&p).unwrap().as_deref(), Some("sendgrid"));
    newsletter_set_service(p.clone(), None).await.unwrap();
    assert_eq!(named_provider(&p).unwrap(), None);
}
