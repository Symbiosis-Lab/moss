use super::*;
use moss_build::nested_roots;
use serde_json::json;

fn domain_report() -> nested_roots::NestedRootsReport {
    nested_roots::NestedRootsReport {
        root: "/u/Drive".to_string(),
        root_class: nested_roots::RootClass::CloudProviderRoot {
            provider: "Google Drive".to_string(),
        },
        nested: vec![
            nested_roots::NestedRootInfo {
                rel_path: "a/blog".to_string(),
                abs_path: "/u/Drive/a/blog".to_string(),
                name: "blog".to_string(),
                published: Some(true),
                site_id: Some("site-1".to_string()),
                data_in: None,
            },
            nested_roots::NestedRootInfo {
                rel_path: "b/notes".to_string(),
                abs_path: "/u/Drive/b/notes".to_string(),
                name: "notes".to_string(),
                published: None,
                site_id: None,
                data_in: None,
            },
        ],
        truncated: true,
        dirs_visited: 321,
        moss_copies: Vec::new(),
        root_listing_complete: true,
    }
}

// ---- the wire serializes to exactly the seam's shape (seam.ts twins) ----

#[test]
fn owned_prompt_serializes_to_the_seams_shape() {
    let prompt = ThresholdPrompt::owned(
        &domain_report(),
        suggested_site(&domain_report(), Some(crate::system::nested_site_guard::SiteSuggestion::Nested(0))),
        7,
    );
    assert_eq!(
        serde_json::to_value(&prompt).unwrap(),
        json!({
            "token": 7,
            "kind": "owned",
            "report": {
                "root": "/u/Drive",
                "root_class": { "kind": "cloud_provider_root", "provider": "Google Drive" },
                "nested": [
                    {
                        "rel_path": "a/blog",
                        "abs_path": "/u/Drive/a/blog",
                        "name": "blog",
                        "published": true,
                        "site_id": "site-1"
                    },
                    {
                        "rel_path": "b/notes",
                        "abs_path": "/u/Drive/b/notes",
                        "name": "notes",
                        "published": null,
                        "site_id": null
                    }
                ],
                "truncated": true,
                "dirs_visited": 321
            },
            "suggestion": { "kind": "nested", "abs_path": "/u/Drive/a/blog" }
        }),
    );
}

#[test]
fn unowned_prompt_carries_no_suggestion() {
    let mut report = domain_report();
    report.root_class = nested_roots::RootClass::Normal;
    let prompt = ThresholdPrompt::unowned(&report, 3);
    let value = serde_json::to_value(&prompt).unwrap();
    assert_eq!(value["kind"], json!("unowned"));
    assert_eq!(value["token"], json!(3));
    assert_eq!(value["suggestion"], json!(null));
    assert_eq!(value["report"]["root_class"], json!({ "kind": "normal" }));
}

#[test]
fn every_root_class_shape_matches_the_seam() {
    let wire: RootClass = (&nested_roots::RootClass::SystemSpecial("Desktop".into())).into();
    assert_eq!(
        serde_json::to_value(&wire).unwrap(),
        json!({ "kind": "system_special", "which": "Desktop" }),
    );
    let wire: RootClass = (&nested_roots::RootClass::HomeDir).into();
    assert_eq!(serde_json::to_value(&wire).unwrap(), json!({ "kind": "home_dir" }));
    let wire: RootClass = (&nested_roots::RootClass::FilesystemRoot).into();
    assert_eq!(serde_json::to_value(&wire).unwrap(), json!({ "kind": "filesystem_root" }));
}

#[test]
fn an_outer_suggestion_and_the_decision_round_trip() {
    let prompt = ThresholdPrompt::owned(
        &domain_report(),
        suggested_site(&domain_report(), Some(crate::system::nested_site_guard::SiteSuggestion::Outer)),
        1,
    );
    assert_eq!(
        serde_json::to_value(&prompt).unwrap()["suggestion"],
        json!({ "kind": "outer" }),
    );

    // What the screen sends back parses into the wire decision.
    let d: GuardDecision =
        serde_json::from_value(json!({ "kind": "open_nested", "abs_path": "/u/Drive/a/blog" }))
            .unwrap();
    assert_eq!(d, GuardDecision::OpenNested { abs_path: "/u/Drive/a/blog".into() });
    let d: GuardDecision = serde_json::from_value(json!({ "kind": "open_here" })).unwrap();
    assert_eq!(d, GuardDecision::OpenHere);
    let d: GuardDecision = serde_json::from_value(json!({ "kind": "cancel" })).unwrap();
    assert_eq!(d, GuardDecision::Cancel);
}

#[test]
fn a_suggestion_index_the_report_cannot_name_becomes_none() {
    let prompt = ThresholdPrompt::owned(
        &domain_report(),
        suggested_site(&domain_report(), Some(crate::system::nested_site_guard::SiteSuggestion::Nested(9))),
        1,
    );
    assert_eq!(prompt.suggestion, None);
}

// ---- the rendezvous: command → oneshot, and the lifecycle guarantees ----

/// The pending slot is process-global (one guard runs per open); the tests
/// below each own it for their duration so the parallel runner cannot
/// interleave them. A tokio mutex, because several of them hold the guard
/// across `.await` (clippy: await_holding_lock) and a panicking test must
/// not poison the slot for the rest.
static SLOT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const FAST: Duration = Duration::from_millis(5);

#[tokio::test]
async fn a_submitted_decision_reaches_the_awaiting_guard() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let rx = register_pending(token);
    submit_decision_inner(GuardDecision::OpenHere, token).unwrap();
    let decision = await_decision(rx, || true, FAST).await;
    clear_pending(token);
    assert_eq!(decision, GuardDecision::OpenHere);
}

#[tokio::test]
async fn a_dead_window_resolves_to_cancel_never_a_hang() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let rx = register_pending(token);
    let decision = await_decision(rx, || false, FAST).await;
    clear_pending(token);
    assert_eq!(decision, GuardDecision::Cancel);
}

#[tokio::test]
async fn a_superseded_prompt_resolves_to_cancel() {
    let _slot = SLOT.lock().await;
    let stale_token = mint_token();
    let stale = register_pending(stale_token);
    let fresh_token = mint_token();
    let _fresh = register_pending(fresh_token); // replacing drops the stale sender
    let decision = await_decision(stale, || true, FAST).await;
    clear_pending(fresh_token);
    assert_eq!(decision, GuardDecision::Cancel);
}

#[tokio::test]
async fn a_superseding_pass_survives_its_predecessors_cleanup() {
    // The user opened a second folder while pass A's question was up. A's
    // teardown (clear_pending) runs AFTER B parked its question — it must
    // not drop B's sender, and B's answer must resolve B's await.
    let _slot = SLOT.lock().await;
    let token_a = mint_token();
    let rx_a = register_pending(token_a);
    let token_b = mint_token();
    let rx_b = register_pending(token_b);

    // A's late cleanup: scoped to its own generation, a no-op against B.
    clear_pending(token_a);

    // B's question is still parked and answerable.
    submit_decision_inner(GuardDecision::OpenHere, token_b).unwrap();
    assert_eq!(await_decision(rx_b, || true, FAST).await, GuardDecision::OpenHere);
    // And A resolved to Cancel when B superseded it — never a hang.
    assert_eq!(await_decision(rx_a, || true, FAST).await, GuardDecision::Cancel);
    clear_pending(token_b);
}

#[tokio::test]
async fn an_older_pass_cannot_displace_a_newer_question() {
    let _slot = SLOT.lock().await;
    let token_old = mint_token();
    let token_new = mint_token();
    let _rx_new = register_pending(token_new);
    // The out-of-order older registration loses instantly...
    let rx_old = register_pending(token_old);
    assert_eq!(await_decision(rx_old, || true, FAST).await, GuardDecision::Cancel);
    // ...and the newer question is still the one that answers.
    submit_decision_inner(GuardDecision::Cancel, token_new).unwrap();
    clear_pending(token_new);
}

#[tokio::test]
async fn a_decision_quoting_a_stale_token_is_refused() {
    let _slot = SLOT.lock().await;
    let token_a = mint_token();
    let _rx_a = register_pending(token_a);
    let token_b = mint_token();
    let rx_b = register_pending(token_b);

    // A click on prompt A's button landing after B took the slot: refused,
    // and B's question is untouched.
    let refused = submit_decision_inner(GuardDecision::OpenHere, token_a);
    assert_eq!(refused, Err(ERR_STALE.to_string()));

    submit_decision_inner(GuardDecision::Cancel, token_b).unwrap();
    assert_eq!(await_decision(rx_b, || true, FAST).await, GuardDecision::Cancel);
    clear_pending(token_b);
}

#[test]
fn a_decision_nobody_awaits_is_refused() {
    let _slot = SLOT.blocking_lock();
    let token = mint_token();
    clear_pending(token); // ensure empty regardless of prior state
    assert_eq!(
        submit_decision_inner(GuardDecision::Cancel, token),
        Err(ERR_NOT_AWAITING.to_string()),
    );
}

#[test]
fn only_the_preview_webview_may_answer() {
    assert!(refuse_wrong_caller("preview").is_ok());
    assert!(refuse_wrong_caller("plugin-runtime").is_err());
    assert!(refuse_wrong_caller("action-panel").is_err());
    assert!(refuse_wrong_caller("main").is_err());
}

// ---- the ack handshake: a webview handle is not a mounted listener ----

#[tokio::test]
async fn an_acked_prompt_proceeds_to_await_the_decision() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let _rx = register_pending(token);
    // The transport's ack (label already checked by the command wrapper).
    {
        let mut slot = PENDING.lock().unwrap();
        slot.as_mut().unwrap().acked = true;
    }
    assert!(await_ack(token, || (), || true, Duration::from_secs(1), FAST).await);
    clear_pending(token);
}

#[tokio::test]
async fn an_unacked_prompt_times_out_to_the_dialog_fallback() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let _rx = register_pending(token);
    assert!(!await_ack(token, || (), || true, Duration::from_millis(20), FAST).await);
    clear_pending(token);
}

#[tokio::test]
async fn a_listener_that_mounts_late_is_asked_again() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let _rx = register_pending(token);
    let asks = std::cell::Cell::new(0);
    let ask = || {
        asks.set(asks.get() + 1);
        // The first two go out before anyone listens.
        if asks.get() == 3 {
            PENDING.lock().unwrap().as_mut().unwrap().acked = true;
        }
    };
    assert!(await_ack(token, ask, || true, Duration::from_secs(1), FAST).await);
    assert_eq!(asks.get(), 3, "an acked prompt is not asked again");
    clear_pending(token);
}

#[tokio::test]
async fn a_decision_arriving_before_the_ack_counts_as_shown() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let rx = register_pending(token);
    submit_decision_inner(GuardDecision::Cancel, token).unwrap();
    // Slot consumed → the question was answered; ack is moot.
    assert!(await_ack(token, || (), || true, Duration::from_secs(1), FAST).await);
    assert_eq!(await_decision(rx, || true, FAST).await, GuardDecision::Cancel);
}

#[tokio::test]
async fn a_dead_surface_fails_the_ack_wait() {
    let _slot = SLOT.lock().await;
    let token = mint_token();
    let _rx = register_pending(token);
    assert!(!await_ack(token, || (), || false, Duration::from_secs(5), FAST).await);
    clear_pending(token);
}
