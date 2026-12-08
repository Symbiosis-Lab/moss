use super::*;

#[test]
fn address_uses_the_real_host_and_removes_credentials_query_and_fragment() {
    let a = address("https://trusted.example:pw@evil.example:8443/login?token=secret#code").unwrap();
    assert_eq!(a.host, "evil.example:8443");
    assert_eq!(a.display, "https://evil.example:8443/login");
    assert!(a.secure);
    assert!(!address("http://www.example.org/").unwrap().secure);
    assert!(address("moss-plugin://local/123").is_none());
    assert!(address("about:blank").is_none());
}

#[test]
fn iframe_and_failed_provisional_requests_preserve_the_displayed_document_until_commit() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    assert!(identity.commit(1, "https://a.test/"));
    // on_navigation has no frame discriminator. An iframe request and a
    // failed top-level provisional request both run this path without commit.
    let (revision, token) = (identity.revision, identity.read_token());
    for _ in ["iframe", "failed provisional"] {
        assert!(identity.accepts_navigation(1));
        // A favicon read in flight across a subframe request stays valid.
        assert_eq!((identity.revision, identity.read_token()), (revision, token));
        assert!(identity.is_current(1, "https://a.test/"));
        let displayed = address(identity.committed.as_deref().unwrap()).unwrap();
        assert_eq!(displayed.display, "https://a.test/");
        assert!(displayed.secure);
    }
    assert!(identity.commit(1, "http://b.test/"));
    assert!(!identity.is_current(1, "https://a.test/"));
    assert!(identity.is_current(1, "http://b.test/"));
    assert!(!address(identity.committed.as_deref().unwrap()).unwrap().secure);
    identity.reset(true);
    identity.instance = 2;
    assert!(!identity.accepts_navigation(1));
    assert!(!identity.commit(1, "http://b.test/"));
    assert!(identity.committed.is_none());
}

#[test]
fn favicon_is_an_image_location_only() {
    let page = "https://accounts.example.org/login";
    assert_eq!(favicon(r#""https://cdn.example/icon.png""#, page).as_deref(), Some("https://cdn.example/icon.png"));
    for value in [r#"{"host":"trusted.example","secure":true}"#, r#""javascript:alert(1)""#, r#""file:///etc/passwd""#,
        r#""http://cdn.example/icon.png""#] {
        assert!(favicon(value, page).is_none(), "{value}");
    }
}

#[test]
fn another_origins_favicon_may_not_point_at_this_machine_or_its_network() {
    let page = "https://accounts.example.org/login";
    for value in ["http://127.0.0.1/x.ico", "https://192.168.1.1/x.ico", "https://10.0.0.8/x.ico", "https://100.100.1.1/x.ico", "https://169.254.169.254/x",
        "https://localhost:8080/x.ico", "https://router.local/x.ico", "https://[::1]/x.ico", "https://[fd00::1]/x.ico",
        "https://[::ffff:10.0.0.1]/x.ico"] {
        assert!(favicon(&format!("{value:?}"), page).is_none(), "{value}");
    }
    let local = "http://localhost:4000/";
    assert_eq!(favicon(r#""http://localhost:4000/favicon.ico""#, local).as_deref(), Some("http://localhost:4000/favicon.ico"));
    assert_eq!(favicon(r#""https://cdn.example/icon.png""#, local).as_deref(), Some("https://cdn.example/icon.png"));
}

#[test]
fn a_native_server_redirect_is_authoritative_without_a_navigation_action_callback() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    identity.accepts_navigation(1);
    assert!(identity.commit(1, "https://accounts.example.org/login"));
    assert!(identity.is_current(1, "https://accounts.example.org/login"));
}

#[test]
fn opening_a_loading_panel_refuses_the_hidden_documents_late_events() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    identity.commit(1, "https://old.example/");
    identity.reset(false);
    assert!(!identity.accepts_navigation(1));
    assert!(!identity.commit(1, "https://old.example/"));
    assert!(identity.committed.is_none());
}

#[test]
fn same_document_native_url_refreshes_the_sanitized_address() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    identity.commit(1, "https://accounts.example.org/login");
    let token = identity.read_token().unwrap();
    assert!(identity.refresh_same_document(token, Some("https://accounts.example.org/settings?token=secret#private")));
    let displayed = address(identity.committed.as_deref().unwrap()).unwrap();
    assert_eq!(displayed.host, "accounts.example.org");
    assert_eq!(displayed.display, "https://accounts.example.org/settings");
    assert!(displayed.secure);
    assert!(identity.revision > token.1);
    let token = identity.read_token().unwrap();
    assert!(!identity.refresh_same_document(token, Some("https://accounts.example.org/settings?token=secret#private")));
    assert_eq!(identity.read_token(), Some(token));
}

#[test]
fn native_reads_require_a_live_committed_http_document() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    assert!(identity.read_token().is_none());
    identity.commit(1, "moss-plugin://local/123");
    assert!(identity.read_token().is_none());
    identity.commit(1, "https://a.test/");
    let token = identity.read_token().unwrap();
    identity.reset(false);
    assert!(identity.read_token().is_none());
    assert!(!identity.refresh_same_document(token, Some("https://a.test/late")));
}

#[test]
fn native_refresh_rejects_loading_nil_malformed_and_cross_origin_urls() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    identity.commit(1, "https://a.test/current");
    let token = identity.read_token().unwrap();
    // The native adapter returns None while loading or when WKWebView.URL is nil.
    for candidate in [None, Some("bad url"), Some("https://b.test/path"),
        Some("http://a.test/path"), Some("https://a.test:8443/path"), Some("about:blank"),
        Some("blob:https://a.test/id")] {
        assert!(!identity.refresh_same_document(token, candidate));
        assert!(identity.is_current(1, "https://a.test/current"));
        assert_eq!(identity.read_token(), Some(token));
    }
}

#[test]
fn stale_native_reads_cannot_replace_a_commit_or_new_instance() {
    let mut identity = Identity::new();
    identity.instance = 1;
    identity.reset(true);
    identity.commit(1, "https://a.test/first");
    let token = identity.read_token().unwrap();
    identity.commit(1, "https://a.test/second");
    assert!(!identity.refresh_same_document(token, Some("https://a.test/stale")));
    assert!(identity.is_current(1, "https://a.test/second"));
    let token = identity.read_token().unwrap();
    identity.instance = 2;
    assert!(!identity.refresh_same_document(token, Some("https://a.test/stale")));
    assert!(!identity.commit(1, "https://old.test/"));
}

/// Seen is what a shut of the copy tells moss: a page that showed once,
/// even between parks, is seen; the next plugin's page starts unseen.
#[test]
fn a_page_that_showed_once_is_seen_until_another_plugin_takes_the_panel() {
    use super::super::{PanelLoad, PanelRecord};
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: Identity::new(), watch: 0, filled: None, seen: false };
    let _ = record.hand_to(Some("alpha".into()), Some("alpha"), |_| {});
    record.change_load(|s| s.begin_parked_navigation(1));
    record.change_load(|s| s.fill_started());
    assert!(!record.hand_to(None, None, |_| {}).seen, "shut while parked");

    let _ = record.hand_to(Some("alpha".into()), Some("alpha"), |_| {});
    record.change_load(|s| s.begin_parked_navigation(2));
    record.change_load(|s| s.fill_ended(None));
    record.change_load(|s| s.begin_parked_navigation(3));
    let own = record.hand_to(Some("alpha".into()), Some("alpha"), |_| {});
    assert!(own.seen && own.ends().is_none(), "its own page change keeps it");
    assert!(record.hand_to(None, None, |_| {}).seen, "shown before it parked again");

    let _ = record.hand_to(Some("beta".into()), Some("beta"), |_| {});
    assert!(!record.hand_to(None, None, |_| {}).seen, "the next plugin starts unseen");
}

/// Skip of a channel whose page is not the open one answers seen, so its draft
/// is never filled again over what the person may have read.
#[test]
fn a_skipped_channel_is_not_answered_by_another_channels_page() {
    use super::super::{PanelLoad, PanelRecord};
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: Identity::new(), watch: 0, filled: None, seen: false };
    let _ = record.hand_to(Some("alpha".into()), Some("alpha"), |_| {});
    assert!(!record.seen_of("alpha"), "alpha's own page never showed");
    assert!(record.seen_of("beta"), "beta is skipped while alpha's page is up");
}
