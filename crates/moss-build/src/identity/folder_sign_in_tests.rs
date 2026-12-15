use super::*;
use crate::identity::verify_email::verify_email_tests::{Folder, Seta};

const TICK: Duration = Duration::from_millis(10);
const LIMIT: Duration = Duration::from_secs(5);
const LIVE: (&str, &str) = ("200 OK", r#"{"generation_id":null}"#);
const NOT_OWNER: (&str, &str) = ("403 Forbidden", r#"{"error":"Not authorized for this site"}"#);

async fn run_in(folder: &Folder, email: Option<&str>, name: Option<&str>) -> Result<String, String> {
    sign_in(folder.dir.path(), email, name, TICK, LIMIT).await
}

fn with_site(folder: &Folder) {
    crate::vault::deployment_state::record_site_id(&folder.dir.path().to_string_lossy(), "my-site").unwrap();
}

fn view(folder: &Folder) -> crate::config::deployment::DomainDeploymentConfig {
    crate::build::site_config::get_domain_config(&folder.dir.path().to_string_lossy()).unwrap()
}


/// A folder with no site: the link, then the name, and still no host.
#[tokio::test]
async fn a_new_folder_signs_in_and_chooses_no_host() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    let refused = run_in(&folder, None, Some("my-site")).await.unwrap_err();
    assert!(refused.contains("--email"), "{refused}");
    assert_eq!(seta.count("POST"), 0, "nothing was asked for");

    assert_eq!(run_in(&folder, Some("me@example.com"), Some("my-site")).await.as_deref(), Ok("my-site"));
    let now = view(&folder);
    assert_eq!((now.site_id.as_deref(), now.deploy_method), (Some("my-site"), None));
}

/// The link was opened before, and the command stopped before the name.
#[tokio::test]
async fn a_known_key_goes_straight_to_the_name() {
    let seta = Seta::start(0, "verified").await;
    *seta.account.lock().unwrap() = Some("me@example.com");
    let folder = Folder::new(&seta);
    assert_eq!(run_in(&folder, None, Some("my-site")).await.as_deref(), Ok("my-site"));
    assert_eq!(seta.count("POST /auth/request"), 0, "no second mail");
}

#[tokio::test]
async fn another_address_than_the_keys_signs_in_with_a_key_of_its_own() {
    let seta = Seta::start(1, "verified").await;
    *seta.account.lock().unwrap() = Some("old@example.com");
    let folder = Folder::new(&seta);
    let before = folder.pubkey();
    run_in(&folder, Some("me@example.com"), Some("my-site")).await.unwrap();
    assert_ne!(folder.pubkey(), before);
}

#[tokio::test]
async fn a_signed_in_folder_is_asked_nothing_and_gets_no_second_name() {
    let seta = Seta::start(0, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    seta.reply_to_generation(LIVE.0, LIVE.1);
    assert_eq!(run_in(&folder, None, None).await.as_deref(), Ok("my-site"));
    seta.reply_to_generation(LIVE.0, LIVE.1);
    assert!(run_in(&folder, None, Some("other")).await.unwrap_err().contains("needs its own folder"));
    assert_eq!(seta.count("POST"), 0);
}

/// The folder's site is another key's: the link signs a new key in to the
/// same site, and no site is registered.
#[tokio::test]
async fn a_folder_whose_key_is_not_its_sites_signs_in_again() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    let before = folder.pubkey();
    seta.reply_to_generation(NOT_OWNER.0, NOT_OWNER.1);
    seta.reply_to_generation(LIVE.0, LIVE.1);
    assert_eq!(run_in(&folder, Some("me@example.com"), None).await.as_deref(), Ok("my-site"));
    assert_ne!(folder.pubkey(), before);
    assert_eq!(seta.sign_in_bodies()[0]["site_id"], "my-site");
    assert_eq!(seta.count_exact("POST /api/sites"), 0);
}

#[tokio::test]
async fn a_wrong_account_is_refused_and_the_right_one_then_signs_in() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    for reply in [NOT_OWNER, NOT_OWNER, NOT_OWNER, LIVE] {
        seta.reply_to_generation(reply.0, reply.1);
    }
    let refused = run_in(&folder, Some("wrong@example.com"), None).await.unwrap_err();
    assert!(refused.contains("belongs to another account"), "{refused}");
    assert_eq!(run_in(&folder, Some("me@example.com"), None).await.as_deref(), Ok("my-site"));
}

/// A git clone has the site and no key.
#[tokio::test]
async fn a_clone_without_its_key_signs_in_to_its_site() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    std::fs::remove_file(folder.dir.path().join(".moss/identity/secret-key")).unwrap();
    seta.reply_to_generation(LIVE.0, LIVE.1);
    assert_eq!(run_in(&folder, Some("me@example.com"), None).await.as_deref(), Ok("my-site"));
    assert_eq!(seta.count_exact("POST /api/sites"), 0);
}

/// A published folder synced to another computer, without the publishing
/// computer's state.toml or key, signs in to its own site and registers none.
#[tokio::test]
async fn a_synced_copy_without_its_publish_record_keeps_its_site() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    let outcome = crate::vault::deployment_state::PublishOutcome {
        url: "https://my-site.example".into(),
        deployed_at: "2026-12-14T00:00:00Z".into(),
        generation_id: Some("g1".into()),
        ..Default::default()
    };
    crate::vault::deployment_state::record_publish(&folder.dir.path().to_string_lossy(), "moss:my-site", outcome).unwrap();
    std::fs::remove_file(folder.dir.path().join(".moss/state.toml")).unwrap();
    std::fs::remove_file(folder.dir.path().join(".moss/identity/secret-key")).unwrap();

    assert_eq!(folder_sign_in(folder.dir.path()).await.unwrap().site, FolderSite::NotOurs("my-site".into()));
    seta.reply_to_generation(LIVE.0, LIVE.1);
    assert_eq!(run_in(&folder, Some("me@example.com"), None).await.as_deref(), Ok("my-site"));
    assert_eq!(seta.count_exact("POST /api/sites"), 0);
}

/// The service has no such site: the same name is registered again.
#[tokio::test]
async fn a_site_the_service_lost_is_registered_again() {
    let seta = Seta::start(0, "verified").await;
    *seta.account.lock().unwrap() = Some("me@example.com");
    let folder = Folder::new(&seta);
    with_site(&folder);
    seta.reply_to_generation("404 Not Found", r#"{"error":"Site not found"}"#);
    assert_eq!(run_in(&folder, None, None).await.as_deref(), Ok("my-site"));
    assert_eq!(seta.count_exact("POST /api/sites"), 1);
}

/// No answer of the service's own retires a good key or asks for mail.
#[tokio::test]
async fn a_folder_keeps_its_key_while_moss_does_not_answer() {
    let seta = Seta::start(1, "verified").await;
    let folder = Folder::new(&seta);
    with_site(&folder);
    let before = folder.pubkey();
    let html = "<html><body>Sign in to the hotel's network</body></html>";
    for status in ["404 Not Found", "403 Forbidden", "502 Bad Gateway"] {
        seta.reply_to_generation(status, html);
        assert!(run_in(&folder, Some("me@example.com"), None).await.is_err(), "{status}");
        assert_eq!(folder.pubkey(), before, "{status}");
    }
    assert_eq!(seta.count("POST"), 0);
}
