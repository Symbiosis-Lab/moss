    use super::*;

    #[test]
    fn the_line_draws_and_listens_to_nothing_inside_a_web_page() {
        for editor_only in ["__moss_edge", "__moss_divider_input", "relay_divider_pointer"] {
            assert!(panel_scripts().iter().all(|s| !s.contains(editor_only)), "{editor_only}");
        }
    }

    #[test]
    fn reload_keys_are_cancelled_only_where_webview2_reloads_on_them() {
        assert!(panel_scripts().contains(&URL_OBSERVER_SCRIPT), "Matters still needs its navigation observer");
        assert_eq!(panel_scripts().contains(&RELOAD_KEYS_SCRIPT), cfg!(target_os = "windows"));
    }

    #[test]
    fn moss_plugin_id_from_url_extracts_id_only_for_plugin_scheme() {
        let plugin = url::Url::parse("moss-plugin://local/abc123").unwrap();
        assert_eq!(moss_plugin_id_from_url(&plugin), Some("abc123".to_string()));
        // Non-plugin URLs (Matters/OAuth login, web) → None.
        let web = url::Url::parse("https://matters.town/login").unwrap();
        assert_eq!(moss_plugin_id_from_url(&web), None);
    }

    #[test]
    fn derive_panel_title_capitalizes_first_host_label() {
        assert_eq!(derive_panel_title("https://matters.town/drafts/x", None), "Matters");
    }

    #[test]
    fn derive_panel_title_explicit_title_wins() {
        assert_eq!(
            derive_panel_title("https://matters.town/", Some("Sign in".to_string())),
            "Sign in"
        );
    }

    #[test]
    fn derive_panel_title_never_says_local() {
        // The scheme's host is moss's own HTML store, not a name for anything.
        assert_eq!(derive_panel_title("moss-plugin://local/abc123", None), "Plugin");
    }

    #[test]
    fn derive_panel_title_falls_back_to_plugin() {
        assert_eq!(derive_panel_title("not a url", None), "Plugin");
    }

#[test]
fn login_owner_survives_retry_and_resets_on_replacement_and_teardown() {
    let mut record = PanelRecord {
        load: PanelLoad::Absent, url: None, title: None, login: None, identity: chrome::Identity::new(), watch: 0,
        filled: None,
    };
    record.open(Some("https://writer.example/ghost/".into()), None, Some(LoginKind::Ghost));
    assert!(record.snapshot(400.0).is_none());
    // The loading cover owns the slot before the webview exists.
    record.load.begin_navigation(1);
    let open = record.snapshot(400.0).unwrap();
    assert_eq!(open.state, BrowserDisplay::Loading);
    let open = open.panel;
    assert_eq!(open.login, Some(LoginKind::Ghost));
    assert_eq!(open.cover, None);
    assert!(open.shows_plugin_titlebar && open.hides_edit && open.is_below_titlebar);
    assert!(record.load.reveal(1, true));
    let shown = record.snapshot(475.0).unwrap();
    assert_eq!(shown.state, BrowserDisplay::Ready);
    assert_eq!(shown.panel.width, 475.0);
    // Retry uses the same owned chrome after Ghost navigates to its dashboard.
    record.url = Some("https://writer.example/ghost/#/dashboard".into());
    record.load.begin_navigation(2);
    let retry = record.snapshot(400.0).unwrap();
    assert_eq!(retry.panel.login, Some(LoginKind::Ghost));
    assert!(record.load.fail());
    assert_eq!(record.snapshot(400.0).unwrap().state, BrowserDisplay::Failed);
    record.open(Some("https://matters.town/login".into()), None, Some(LoginKind::Matters));
    assert_eq!(record.chrome().1, Some(LoginKind::Matters));
    record.open(Some("https://example.org/".into()), Some("Example".into()), None);
    assert_eq!(record.chrome(), ("Example".into(), None));
    record.open(Some("https://writer.example/ghost/".into()), None, Some(LoginKind::Ghost));
    record.close();
    assert!(record.snapshot(400.0).is_none());
    assert_eq!(record.chrome(), ("Plugin".into(), None));
    assert!(record.url.is_none());
    record.open(None, Some("Loading".into()), None);
    assert_eq!(record.chrome(), ("Loading".into(), None));
}

fn domains(d: &[&str]) -> Vec<String> { d.iter().map(|s| s.to_string()).collect() }

#[test]
fn a_fill_runs_only_on_an_https_page_of_the_plugins_domains() {
    let x = domains(&["x.com"]);
    assert!(on_plugin_domain("https://x.com/compose/articles/edit/1", &x));
    assert!(on_plugin_domain("https://mobile.x.com/compose/articles", &x));
    assert!(!on_plugin_domain("https://notx.com/compose", &x), "a lookalike host is not a subdomain");
    assert!(!on_plugin_domain("https://x.com.example.net/", &x));
    assert!(!on_plugin_domain("http://x.com/compose", &x), "never over plain http");
    assert!(!on_plugin_domain("moss-plugin://substack/handoff.html", &x));
    assert!(!on_plugin_domain("not a url", &x));
    assert!(on_plugin_domain("https://writer.substack.com/publish/post/9", &domains(&["linkedin.com", "substack.com"])));
}

#[test]
fn a_fill_with_no_page_of_the_plugins_put_nothing_in() {
    let x = domains(&["x.com"]);
    for page in [None, Some("https://accounts.example.net/login")] {
        assert_eq!(no_editor(page, &x).expect("no script runs")["result"], "no-editor", "{page:?}");
    }
    assert!(no_editor(Some("https://x.com/compose/articles/edit/1"), &x).is_none());
}

#[test]
fn a_fill_refused_before_its_script_says_it_never_ran() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().to_str().unwrap();
    let plugin = dir.path().join(".moss/plugins/zeta");
    let refused = |here| matches!(fillable_domains(here, project, "zeta"), Err(FillError::NotRun(_)));
    assert!(refused(true), "a plugin that does not load");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("manifest.json"), r#"{"name":"zeta","version":"1.0.0","domain":"zeta.example.net","entry":"main.js","contributes":{}}"#).unwrap();
    std::fs::write(plugin.join("main.js"), "").unwrap();
    assert!(refused(false), "a platform with no fill");
    assert_eq!(fillable_domains(true, project, "zeta").unwrap(), ["zeta.example.net"]);
}

#[test]
fn the_deadline_grows_with_the_pictures_and_has_a_ceiling() {
    let fill = |parts: serde_json::Value| -> EditorFill { serde_json::from_value(serde_json::json!({ "editor": { "body": ".e" }, "parts": parts })).unwrap() };
    let picture = serde_json::json!({ "picture": { "url": "u", "name": "n", "type": "image/png", "base64": "" } });
    let text = fill(serde_json::json!([{ "html": "<p>a</p>" }]));
    let mut pictures = fill(serde_json::json!([{ "html": "a" }, picture.clone(), picture.clone()]));
    pictures.picture_ms = Some(1000);
    pictures.timeout_ms = Some(500);
    assert_eq!(deadline(&text), std::time::Duration::from_millis(20_000 + 3_000 + 15_000 + 10_000));
    assert_eq!(deadline(&pictures), std::time::Duration::from_millis(500 + 2 * 1000 + 3 * 3_000 + 15_000 + 10_000));
    let mut covered = fill(serde_json::json!([{ "html": "<p>a</p>" }]));
    covered.cover = Some(serde_json::from_value(serde_json::json!({ "open": "#o", "field": "#f", "done": ".d", "picture": picture["picture"] })).unwrap());
    assert_eq!(deadline(&covered), deadline(&text), "the cover's steps are timed on their own");
    let huge = fill(serde_json::Value::Array(vec![picture; 500]));
    assert_eq!(deadline(&huge), std::time::Duration::from_secs(15 * 60));
}

#[test]
fn moss_api_s_fill_reads_as_typed_and_goes_to_the_script_as_it_came() {
    let sent = serde_json::json!({
        "editor": { "body": ".b", "title": "textarea", "upload": "input[type=file]" },
        "title": "T",
        "parts": [{ "html": "<p>a</p>" }, { "picture": { "url": "https://s/p.png", "name": "p.png", "type": "image/png", "base64": "AA==" } }],
        "rules": { "headings": "two-levels", "tables": "rows", "code": "paragraphs" },
        "more": true,
        "cover": { "open": "text:Upload from computer", "field": "#f", "confirm": "text:Next", "done": ".c",
            "picture": { "url": "https://s/c.png", "name": "c.png", "type": "image/png", "base64": "AA==" } },
    });
    let fill: EditorFill = serde_json::from_value(sent.clone()).unwrap();
    assert_eq!(serde_json::to_value(&fill).unwrap(), sent);
    assert!(serde_json::from_value::<EditorFill>(serde_json::json!({ "editor": {}, "parts": [] })).is_err(), "an editor needs its body");
}

#[test]
fn ghost_deadline_never_reveals_a_missing_document() {
    let mut record = shown_for("test", 7);
    for requested in [false, true] {
        record.open(Some("https://writer.example/ghost/".into()), None, Some(LoginKind::Ghost));
        record.load.begin_navigation(10);
        record.identity.requested = requested;
        assert_eq!(record.on_deadline(7, 10), Deadline::Retry { requested });
        assert!(record.load.is_failed());
        assert_eq!(record.on_deadline(7, 10), Deadline::Ignore);
    }
}

#[test]
fn a_slow_ghost_document_survives_the_probe_and_deadline() {
    let mut record = shown_for("test", 7);
    let url = "https://writer.example/ghost/";
    record.open(Some(url.into()), None, Some(LoginKind::Ghost));
    record.load.begin_navigation(1);
    let probe = record.pending_login().unwrap();
    assert!(record.identity.commit(7, url));
    assert!(!record.fail_pending(probe));
    assert_eq!(record.on_deadline(7, 1), Deadline::Show);
    assert!(record.load.is_shown());
    assert!(!record.fail_pending(probe));
}

#[test]
fn same_address_retry_and_close_supersede_old_login_results() {
    let mut record = shown_for("test", u64::MAX);
    let url = "https://writer.example/ghost/";
    record.open(Some(url.into()), None, Some(LoginKind::Ghost));
    record.load.begin_navigation(1);
    let probe = record.pending_login().unwrap();
    assert!(record.fail_pending(probe));
    let page = record.identity.page();
    let (retried, (instance, _)) = record.restart_ghost(page).unwrap();
    assert_eq!(retried.as_str(), url);
    assert!(record.restart_ghost(page).is_none());
    record.load.begin_navigation(2);
    assert!(!record.fail_pending(probe));
    assert!(!record.identity.commit(u64::MAX, url));
    assert_eq!(record.on_deadline(u64::MAX, 2), Deadline::Ignore);
    assert_eq!(record.on_deadline(instance, 1), Deadline::Ignore);
    let next = record.pending_login().unwrap();
    record.close();
    assert!(!record.fail_pending(next));
    assert_eq!(record.on_deadline(instance, 2), Deadline::Ignore);
}

/// The probe starts before the deadline and can answer after it: its reason
/// replaces the general message, until Retry makes that answer an old one.
#[test]
fn a_probe_that_outlasts_the_deadline_still_says_why() {
    for (login, url) in [(LoginKind::Matters, "https://matters.town/login"), (LoginKind::Ghost, "https://writer.example/ghost/")] {
        let mut record = shown_for("test", 7);
        record.open(Some(url.into()), None, Some(login));
        record.load.begin_navigation(1);
        let probe = record.pending_login().unwrap();
        assert_eq!(record.on_deadline(7, 1), Deadline::Retry { requested: false });
        assert!(record.fail_pending(probe), "the same navigation is still the failed one");
        assert!(record.load.is_failed());

        record.load.begin_navigation(2);
        assert!(!record.fail_pending(probe), "an answer about the attempt before");
        assert_eq!(record.load, PanelLoad::Loading { navigation: Some(2) });
    }
}

#[test]
fn a_deadline_after_the_probes_answer_leaves_its_reason_up() {
    let mut record = shown_for("test", 7);
    record.open(Some("https://matters.town/login".into()), None, Some(LoginKind::Matters));
    record.load.begin_navigation(1);
    let probe = record.pending_login().unwrap();
    assert!(record.fail_pending(probe));
    assert_eq!(record.on_deadline(7, 1), Deadline::Ignore);
}

#[test]
fn a_slow_matters_page_and_a_late_probe_answer_end_on_the_page_in_either_order() {
    let url = "https://matters.town/login";
    for answer_first in [true, false] {
        let mut record = shown_for("test", 7);
        record.open(Some(url.into()), None, Some(LoginKind::Matters));
        record.load.begin_navigation(1);
        let probe = record.pending_login().unwrap();
        record.on_deadline(7, 1);
        if answer_first { assert!(record.fail_pending(probe)); }
        assert!(!record.refuses_late_page());
        assert!(record.identity.commit(7, url));
        assert!(record.load.arrive_late());
        if !answer_first { assert!(!record.fail_pending(probe), "the page is there"); }
        assert!(record.load.is_shown());
    }
}

/// A channel's first connection is refused, times out or is offline: the
/// webview reports nothing, so all three reach the deadline with no page.
#[test]
fn a_channel_page_that_never_comes_fails_and_can_be_loaded_again() {
    let mut record = shown_for("substack", 7);
    record.load.begin_navigation(1);
    record.identity.requested = true;
    assert_eq!(record.on_deadline(7, 1), Deadline::Retry { requested: true });
    assert!(record.load.is_failed());
    assert!(!record.load.is_shown(), "Reload would reload a webview that has no page");
    assert!(record.failed_for("substack"), "Sign in loads it again");
    assert!(!record.failed_for("linkedin"));

    record.load.begin_navigation(2);
    assert!(!record.failed_for("substack"), "a load under way is left alone");
    assert!(record.identity.commit(7, "https://example.social/editor"));
    assert!(record.load.reveal(2, true));
}

#[test]
fn a_page_that_comes_after_the_failure_replaces_it_unless_it_is_ghosts_sign_in() {
    let mut record = shown_for("substack", 7);
    record.load.begin_navigation(1);
    record.on_deadline(7, 1);
    assert!(!record.refuses_late_page());
    assert!(record.load.arrive_late());
    assert!(record.load.is_shown());
    assert!(!record.load.arrive_late(), "a page already up is not shown twice");

    record.open(Some("https://writer.example/ghost/".into()), None, Some(LoginKind::Ghost));
    record.load.begin_navigation(2);
    record.on_deadline(7, 2);
    assert!(record.refuses_late_page());
}

#[test]
fn a_draft_whose_page_never_comes_fails_though_a_fill_ran() {
    for fill_ends_first in [true, false] {
        let mut record = shown_for("substack", 7);
        record.load.begin_parked_navigation(1);
        record.load.fill_started();
        if fill_ends_first { assert!(record.fill_missed()); }
        assert!(!record.load.is_shown(), "nothing to show yet");
        assert_eq!(record.on_park_deadline(1), Deadline::Retry { requested: false });
        assert!(record.load.is_failed());
        assert!(!record.fill_missed());
        assert!(!record.load.fill_ended(None), "the fill's end does not show it");
        assert_eq!(record.on_park_deadline(1), Deadline::Ignore);
    }
}

#[test]
fn a_draft_whose_page_comes_during_or_after_a_fill_is_shown() {
    let url = "https://example.social/editor";
    let mut during = shown_for("substack", 7);
    during.load.begin_parked_navigation(1);
    during.load.fill_started();
    assert!(during.identity.commit(7, url));
    assert_eq!(during.on_park_deadline(1), Deadline::Ignore, "the fill ends by its own deadline");
    assert!(!during.fill_missed());
    assert!(during.load.fill_ended(None));

    let mut after = shown_for("substack", 7);
    after.load.begin_parked_navigation(1);
    after.load.fill_started();
    assert!(after.fill_missed());
    assert!(after.identity.commit(7, url));
    let mut unfinished = PanelRecord { load: after.load, ..shown_for("substack", 7) };
    assert!(after.load.reveal(1, true), "no fill is left to wait for");
    assert_eq!(after.on_park_deadline(1), Deadline::Ignore);
    assert!(unfinished.identity.commit(7, url));
    assert_eq!(unfinished.on_park_deadline(1), Deadline::Show, "a page still loading is shown as it is");
}

/// A change of fragment alone commits nothing: no message may cover that page.
#[test]
fn a_page_opened_at_another_place_in_itself_is_not_a_missing_page() {
    let mut record = shown_for("substack", 7);
    assert!(record.identity.commit(7, "https://example.social/editor#a"));
    record.open_in_place("https://example.social/editor#b".into(), None, None);
    record.load.begin_navigation(1);
    assert_eq!(record.on_deadline(7, 1), Deadline::Show);

    for next in ["https://example.social/editor", "https://example.social/other#b"] {
        record.open_in_place(next.into(), None, None);
        record.load.begin_navigation(2);
        assert_eq!(record.on_deadline(7, 2), Deadline::Retry { requested: false }, "{next} is loaded anew");
    }
}

#[test]
fn failed_ghost_recreation_closes_like_a_slot_without_a_child() {
    let mut record = shown_for("test", 7);
    record.open(Some("https://example.org/ghost/".into()), None, Some(LoginKind::Ghost));
    let (_, attempt) = record.restart_ghost(record.identity.page()).unwrap();
    record.load.begin_navigation(3);
    assert!(!record.abandon_retry((attempt.0 + 1, attempt.1)));
    assert!(record.abandon_retry(attempt));
    assert_eq!(record.load, PanelLoad::Loading { navigation: None });
    assert_eq!(record.on_deadline(attempt.0, 3), Deadline::Ignore);
    let site = url::Url::parse("https://example.org/").unwrap();
    let transfer = record.transfer_ghost(&site.origin()).unwrap();
    assert_eq!(attempt.0, transfer.0);
    assert!(!record.abandon_retry(attempt));
}

#[test]
fn ghost_transfer_retires_login_and_cannot_replace_another_panel() {
    let mut record = shown_for("test", 7);
    let site = url::Url::parse("https://writer.example/ghost/").unwrap();
    record.open(Some(site.to_string()), None, Some(LoginKind::Ghost));
    let before = record.identity.page();
    assert!(record.transfer_ghost(&url::Url::parse("https://other.example/").unwrap().origin()).is_err());
    assert_eq!(record.identity.page(), before);
    let page = record.transfer_ghost(&site.origin()).unwrap();
    assert_ne!(page, before);
    let snapshot = record.snapshot(400.).unwrap();
    assert_eq!(snapshot.state, BrowserDisplay::Loading);
    assert_eq!(snapshot.panel.login, None);
    assert_eq!(snapshot.panel.title, "Ghost");
    assert!(record.transfer_ghost(&site.origin()).is_err());
    assert!(record.retire_page(before).is_none());
    record.open(Some(site.to_string()), None, Some(LoginKind::Ghost));
    assert!(record.retire_page(page).is_none());
    let replacement = record.transfer_ghost(&site.origin()).unwrap();
    assert!(record.retire_page(replacement).is_some());
    assert!(record.snapshot(400.).is_none());
}

fn shown_for(plugin: &str, instance: u64) -> PanelRecord {
    let mut record = PanelRecord { load: PanelLoad::Absent, url: None, login: None, title: None, identity: chrome::Identity::new(), watch: 0, filled: None };
    let _ = record.hand_to(Some(plugin.into()), Some(plugin), |r| r.open(Some("https://example.social/editor".into()), None, None));
    record.identity.instance = instance;
    record
}

/// A page opened over a channel's waiting page ends that channel's copy; a
/// plugin navigating its own page keeps its copy.
#[test]
fn opening_over_another_channels_page_ends_its_copy() {
    let mut record = shown_for("substack", 7);
    let next = |r: &mut PanelRecord| r.open(Some("https://example.social/next".into()), None, None);
    let left = record.hand_to(Some("linkedin".into()), Some("linkedin"), next);
    assert_eq!(left.ends(), Some("substack"), "linkedin opened over substack's waiting page");
    assert_eq!(record.opener_at(7), Some(Some("linkedin".into())), "the panel is linkedin's now");
    assert_eq!(record.hand_to(Some("linkedin".into()), Some("linkedin"), next).ends(), None, "linkedin navigated its own page");
    assert_eq!(record.hand_to(None, None, next).ends(), Some("linkedin"), "moss opened a page of its own over it");
}

/// Skip closes the skipped channel's page only: the next one's may be up already.
#[test]
fn a_skip_closes_only_its_own_channels_page() {
    let mut record = shown_for("substack", 7);
    assert!(record.close_of("linkedin").is_none());
    assert_eq!(record.opener().as_deref(), Some("substack"), "substack's page stays");
    assert_eq!(record.close_of("substack").expect("its page is up").ends(), None, "the run goes on");
    assert_eq!(record.opener(), None);
}

/// The sign-in countdown closes its panel as the plugin whose page it is, so
/// that plugin's copy keeps running.
#[test]
fn the_sign_in_countdown_keeps_its_plugins_copy() {
    let mut record = shown_for("x", 7);
    let closer = record.opener_at(7).expect("the counted panel is still open");
    assert_eq!(record.hand_to(None, closer.as_deref(), PanelRecord::close).ends(), None, "x's own sign-in page closed");
    assert_eq!(shown_for("x", 8).opener_at(7), None, "a panel opened during the count is another one");
}


fn closing(ends: Option<&str>, live: bool) -> Vec<String> {
    let log = std::cell::RefCell::new(Vec::new());
    let note = |what: &str| log.borrow_mut().push(what.to_string());
    close_in_order(
        ends,
        |p| { note(&format!("shut {p}")); live },
        || note("hears"),
        || note("webview closed"),
        |p| note(&format!("freed {p}")),
    );
    log.into_inner()
}

/// A person's close shuts the copy before its plugin hears it, and frees the send only once the webview is gone: the walk of `destroy_left`, driven through the helper it calls (no window is made here).
#[test]
fn a_close_by_anyone_shuts_the_copy_first_and_frees_the_send_last() {
    assert_eq!(closing(Some("x"), true), ["shut x", "hears", "webview closed", "freed x"]);
}

/// The opener closing its own page, as the send does after a post, shuts and frees nothing; a copy already over is not freed twice.
#[test]
fn the_openers_own_close_and_a_finished_copy_leave_the_send_alone() {
    assert_eq!(closing(None, true), ["hears", "webview closed"]);
    assert_eq!(closing(Some("x"), false), ["shut x", "hears", "webview closed"]);
}
