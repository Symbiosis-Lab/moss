use super::*;
use crate::infra::app_config::SHIPPED_IDENTIFIER as SHIPPED;

#[test]
fn a_duplicate_report_returns_no_transition_and_leaves_current_unchanged() {
    let state = CadenceState::new();
    // Already Live at construction — a duplicate "live" visibilitychange
    // fire (WebKit sends these on some occlusion transitions) must not
    // reset the since-clock or log a transition that never happened.
    assert_eq!(state.set_window_visible(true), None);
    assert_eq!(state.current(), Cadence::Live);
}

#[test]
fn a_real_change_reports_elapsed_and_updates_current() {
    let state = CadenceState::new();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let t = state.set_window_visible(false).expect("hiding the only viewer is a genuine transition");
    assert!(t.previous_lasted >= std::time::Duration::from_millis(5));
    assert_eq!(state.current(), Cadence::Background);
}

#[tokio::test]
async fn a_receiver_observes_a_later_set() {
    let state = CadenceState::new();
    let mut rx = state.receiver();
    state.set_window_visible(false);
    rx.changed().await.expect("sender is still alive");
    assert_eq!(*rx.borrow(), Cadence::Background);
}

#[test]
fn a_browser_viewer_keeps_a_hidden_window_live() {
    let state = CadenceState::new();
    state.set_window_visible(false);
    assert_eq!(state.current(), Cadence::Background);

    // A browser attaches to the preview's event stream: someone is looking.
    state.set_browser_watching(true);
    assert_eq!(state.current(), Cadence::Live);
    // The window showing and hiding again changes nothing while it watches.
    assert_eq!(state.set_window_visible(true), None);
    assert_eq!(state.set_window_visible(false), None);
    assert_eq!(state.current(), Cadence::Live);

    // The last browser leaves: nobody is.
    state.set_browser_watching(false);
    assert_eq!(state.current(), Cadence::Background);
}

#[test]
fn a_pinned_state_stays_live_with_nobody_looking() {
    let state = CadenceState { pinned_live: true, ..CadenceState::new() };
    assert_eq!(state.set_window_visible(false), None);
    assert_eq!(state.current(), Cadence::Live);
}

#[test]
fn the_pin_is_never_honoured_by_a_shipped_build() {
    // Release profile under the shipped identifier: a user's app.
    assert!(!pin_live_honoured(Some("live"), SHIPPED, false));
    // A local release launcher's own identifier, or any debug build.
    assert!(pin_live_honoured(Some("live"), "host.moss.publisher.wt0123456789ab", false));
    assert!(pin_live_honoured(Some("live"), SHIPPED, true));
    assert!(!pin_live_honoured(Some("background"), "host.moss.publisher.bench", false));
    assert!(!pin_live_honoured(None, "host.moss.publisher.bench", false));
}

#[test]
fn the_app_manages_the_env_aware_state() {
    // No Tauri harness runs `register_shared_states` (tauri's `test` feature
    // is off), so read its source: a plain `CadenceState::new()` there drops
    // the pin, and every bench sample taken with the window hidden reads as
    // 0 builds.
    let lib = include_str!("../lib.rs");
    let body = lib.split("fn register_shared_states(").nth(1).expect("register_shared_states exists");
    let body = &body[..body.find("\n}\n").expect("its body ends")];
    assert!(
        body.contains("CadenceState::from_env(&app.config().identifier)"),
        "register_shared_states must manage CadenceState::from_env, or MOSS_WATCH_CADENCE does nothing"
    );
}

fn activity(streams: usize) -> moss_build::ops::serve::events::ViewerActivity {
    moss_build::ops::serve::events::ViewerActivity {
        last_activity: Some(tokio::time::Instant::now().into_std()),
        streams,
    }
}

/// Following a viewer signal the test drives, on a paused clock, from a
/// hidden window.
fn hidden_and_following() -> (
    std::sync::Arc<CadenceState>,
    tokio::sync::watch::Sender<moss_build::ops::serve::events::ViewerActivity>,
) {
    let state = std::sync::Arc::new(CadenceState::new());
    state.set_window_visible(false);
    let (tx, rx) = tokio::sync::watch::channel(moss_build::ops::serve::events::ViewerActivity {
        last_activity: None,
        streams: 0,
    });
    tokio::spawn({
        let state = state.clone();
        async move { follow_activity(&state, rx).await }
    });
    (state, tx)
}

async fn settle() {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_load_keeps_a_browser_watching_for_a_minute_of_quiet() {
    let (state, tx) = hidden_and_following();
    settle().await;
    assert_eq!(state.current(), Cadence::Background);

    tx.send(activity(0)).unwrap();
    settle().await;
    assert_eq!(state.current(), Cadence::Live, "a page load is someone looking");

    tokio::time::sleep(VIEWER_LINGER - std::time::Duration::from_secs(1)).await;
    settle().await;
    assert_eq!(state.current(), Cadence::Live, "still within the linger");

    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    settle().await;
    assert_eq!(state.current(), Cadence::Background, "a minute of quiet with no stream is nobody looking");
}

#[tokio::test(start_paused = true)]
async fn an_open_stream_keeps_a_browser_watching_however_quiet() {
    let (state, tx) = hidden_and_following();
    tx.send(activity(1)).unwrap();
    tokio::time::sleep(VIEWER_LINGER * 5).await;
    settle().await;
    assert_eq!(state.current(), Cadence::Live, "an open event stream is someone looking");

    // The stream closes: closing is activity, so the linger starts from it.
    tx.send(activity(0)).unwrap();
    tokio::time::sleep(VIEWER_LINGER + std::time::Duration::from_secs(1)).await;
    settle().await;
    assert_eq!(state.current(), Cadence::Background);
}
