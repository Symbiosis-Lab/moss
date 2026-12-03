//! Where the one-click setup link comes from.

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
