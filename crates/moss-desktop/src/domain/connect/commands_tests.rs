//! Where the one-click setup link comes from, and what Connect leaves in the folder.

use super::*;

const HOST: &str = "example.com";
const SIGNED: &str = "https://dash.cloudflare.com/v2/domainTemplates/providers/mosspub.com/services/website/apply?domain=example.com&sig=abc";
const PATIENT: Duration = Duration::from_secs(5);

async fn seta_offering_a_link() -> (mockito::ServerGuard, mockito::Mock) {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("GET", "/api/domains/example.com/connect")
        .with_header("content-type", "application/json")
        .with_body(format!(r#"{{"supported":true,"provider":"Cloudflare","url":"{SIGNED}"}}"#))
        .create_async()
        .await;
    (server, mock)
}

fn on_moss() -> Result<Option<String>, String> {
    Ok(Some("moss".to_string()))
}

fn signed_in(server: &mockito::ServerGuard) -> impl FnOnce() -> Result<MossSetaClient, String> {
    let url = server.url();
    move || {
        let identity = crate::identity::Identity::generate().expect("generate identity");
        Ok(MossSetaClient::with_identity_and_url(&identity, &url))
    }
}

#[tokio::test]
async fn moss_hosting_offers_the_link_seta_signed() {
    let (server, mock) = seta_offering_a_link().await;

    let url = setup_link(on_moss(), HOST, PATIENT, signed_in(&server)).await;

    mock.assert_async().await;
    assert_eq!(url, Ok(Some(SIGNED.to_string())));
}

/// seta refuses the link route for a domain it sold, so the route is not
/// called for one. The same domain owned from elsewhere (the control) is
/// offered the link.
#[tokio::test]
async fn a_domain_moss_sold_is_never_asked_for_a_setup_link() {
    for (source, offered) in [("moss", false), ("external", true)] {
        let mut server = mockito::Server::new_async().await;
        let link = server
            .mock("GET", "/api/domains/example.com/connect")
            .with_header("content-type", "application/json")
            .with_body(format!(r#"{{"supported":true,"provider":"Cloudflare","url":"{SIGNED}"}}"#))
            .expect(if offered { 2 } else { 0 })
            .create_async()
            .await;
        let owned = format!(r#"{{"domains":[{{"host":"example.com","source":"{source}"}}]}}"#);
        answer(&mut server, "GET", "/api/domains/owned", 200, &owned).await;

        for host in [HOST, "www.example.com"] {
            let url = setup_link(on_moss(), host, PATIENT, signed_in(&server)).await;
            assert_eq!(url, Ok(offered.then(|| SIGNED.to_string())), "{source} {host}");
        }
        // `www.` folds into the apex on the server, so both asks reach one route.
        link.assert_async().await;
    }
}

/// The template writes moss's records. Offered on a site another host serves,
/// approving it would point the domain away from that site. Signing in writes
/// a key into the folder, so it must not happen for such a folder either.
#[tokio::test]
async fn another_host_is_never_offered_moss_template_and_is_not_signed_in() {
    for deploy_method in [Some("github".to_string()), None] {
        let sign_in = || -> Result<MossSetaClient, String> { panic!("signed in for {deploy_method:?}") };
        assert_eq!(setup_link(Ok(deploy_method.clone()), HOST, PATIENT, sign_in).await, Ok(None));
    }
}

/// Not `Ok(None)`: that would take a link off the screen on one slow answer.
#[tokio::test]
async fn a_slow_seta_is_no_answer_rather_than_no_link() {
    let (server, _mock) = seta_offering_a_link().await;

    let answer = setup_link(on_moss(), HOST, Duration::ZERO, signed_in(&server)).await;

    assert!(answer.is_err(), "{answer:?}");
}

#[tokio::test]
async fn a_failed_sign_in_is_no_answer_rather_than_no_link() {
    let sign_in = || Err("no identity".to_string());

    let answer = setup_link(on_moss(), HOST, PATIENT, sign_in).await;

    assert_eq!(answer, Err("no identity".to_string()));
}

/// Not `Ok(None)`: settings that could not be read do not say the folder left moss.
#[tokio::test]
async fn unreadable_settings_are_no_answer_and_do_not_sign_in() {
    let sign_in = || -> Result<MossSetaClient, String> { panic!("signed in") };

    let answer = setup_link(Err("unreadable".to_string()), HOST, PATIENT, sign_in).await;

    assert_eq!(answer, Err("unreadable".to_string()));
}

fn folder_on(deploy_method: &str, domain: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
    let published = moss_build::config::deployment::DomainDeploymentConfig {
        site_id: Some("s1".into()),
        ..Default::default()
    };
    moss_build::vault::deployment_state::save_domain_config(path, &published).unwrap();
    moss_build::vault::deployment_state::record_site_id(path, "s1").unwrap();
    if deploy_method != "moss" {
        std::fs::write(dir.path().join(".moss/config.toml"), format!("[hooks]\ndeploy = \"{deploy_method}\"\n")).unwrap();
    }
    if let Some(d) = domain {
        record_domain(path, d).unwrap();
    }
    dir
}

fn address(dir: &tempfile::TempDir) -> Option<String> {
    get_domain_config(dir.path().to_str().unwrap()).unwrap().domain
}

async fn answer(server: &mut mockito::ServerGuard, method: &str, path: &str, code: usize, body: &str) -> mockito::Mock {
    server.mock(method, path).with_status(code).with_header("content-type", "application/json").with_body(body).create_async().await
}

async fn seta_with(source: &str, cdn: &str) -> mockito::ServerGuard {
    let mut server = mockito::Server::new_async().await;
    let owned = format!(r#"{{"domains":[{{"host":"example.com","source":"{source}","assigned_to":{{"id":"s1"}}}}]}}"#);
    answer(&mut server, "POST", "/api/sites/s1/domains", 201, r#"{"domain":"example.com","siteId":"s1"}"#).await;
    answer(&mut server, "PUT", "/api/domains/example.com/assign", 200, "{}").await;
    answer(&mut server, "GET", "/api/domains/owned", 200, &owned).await;
    answer(&mut server, "GET", "/api/domains/example.com/cdn", 200, cdn).await;
    server
}

const PENDING: &str = r#"{"cdn_status":"pending_dcv","records":[{"type":"CNAME","subdomain":"www","value":"sites.mosspub.com"}]}"#;

#[tokio::test]
async fn connect_and_assign_write_the_domain_into_the_folder() {
    let server = seta_with("external", PENDING).await;
    let client = signed_in(&server)().unwrap();
    for before in [None, Some("old.example")] {
        let dir = folder_on("moss", before);
        connect_folder(&client, dir.path(), HOST).await.unwrap();
        assert_eq!(address(&dir).as_deref(), Some(HOST));

        let dir = folder_on("moss", before);
        crate::domain::commands::assign_to_folder(&client, dir.path(), HOST).await.unwrap();
        assert_eq!(address(&dir).as_deref(), Some(HOST));
    }
}

#[tokio::test]
async fn a_domain_is_connected_even_when_acceleration_cannot_start() {
    let mut server = seta_with("external", r#"{"cdn_status":"disabled","records":[]}"#).await;
    let start = answer(&mut server, "POST", "/api/domains/example.com/cdn", 502, r#"{"error":"boom"}"#).await;
    let dir = folder_on("moss", None);
    let linked = connect_folder(&signed_in(&server)().unwrap(), dir.path(), HOST).await.unwrap();
    assert!(linked.acceleration_failed);
    start.assert_async().await;
    assert_eq!(address(&dir).as_deref(), Some(HOST));
}

/// Acceleration would point `www` at moss's edge, away from the site.
#[tokio::test]
async fn a_folder_another_host_publishes_asks_moss_server_for_nothing() {
    let mut server = seta_with("external", PENDING).await;
    let link = server.mock("POST", mockito::Matcher::Any).expect(0).create_async().await;
    let dir = folder_on("github", None);
    connect_folder(&signed_in(&server)().unwrap(), dir.path(), "www.Example.com").await.unwrap();
    link.assert_async().await;
    assert_eq!(address(&dir).as_deref(), Some(HOST));
}

/// Another host serves any name it is told; only moss's server needs a registered domain.
#[tokio::test]
async fn a_folder_github_publishes_takes_a_subdomain() {
    let mut server = seta_with("external", PENDING).await;
    let link = server.mock("POST", mockito::Matcher::Any).expect(0).create_async().await;
    let dir = folder_on("github", None);
    connect_folder(&signed_in(&server)().unwrap(), dir.path(), "Blog.Example.com.").await.unwrap();
    link.assert_async().await;
    assert_eq!(address(&dir).as_deref(), Some("blog.example.com"));
}

#[cfg(unix)]
#[tokio::test]
async fn only_a_domain_the_server_linked_is_called_linked_when_the_folder_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let server = seta_with("external", PENDING).await;
    let client = signed_in(&server)().unwrap();
    let said = |r: Result<(), String>| r.unwrap_err().starts_with("domain linked, but failed to record it locally: ");
    for (host, linked) in [("moss", true), ("github", false)] {
        let dir = folder_on(host, None);
        let locked = |mode| std::fs::set_permissions(dir.path().join(".moss"), std::fs::Permissions::from_mode(mode)).unwrap();
        locked(0o555);
        let connected = connect_folder(&client, dir.path(), HOST).await.map(drop);
        let assigned = crate::domain::commands::assign_to_folder(&client, dir.path(), HOST).await;
        locked(0o755);
        assert_eq!((said(connected), said(assigned)), (linked, true), "{host}");
    }
}

#[tokio::test]
async fn the_owner_of_the_dns_gets_the_whole_table_and_a_bought_domain_none() {
    for (source, managed, names) in [("external", false, vec!["@", "www"]), ("moss", true, vec![])] {
        let server = seta_with(source, PENDING).await;
        let client = signed_in(&server)().unwrap();
        for host in [HOST, "www.example.com"] {
            let hosted = hosted_domain(&client, host).await.unwrap();
            assert_eq!(hosted.managed, managed);
            assert_eq!(hosted.records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), names);
        }
    }
}

#[tokio::test]
async fn records_the_server_could_not_read_are_no_table() {
    let server = seta_with("external", r#"{"cdn_status":"active","records":[]}"#).await;
    let hosted = hosted_domain(&signed_in(&server)().unwrap(), HOST).await.unwrap();
    assert_eq!(hosted.records, []);
}
