use super::*;

// ── the build-liveness whitelist ─────────────────────────────

#[test]
fn build_progress_events_count_as_liveness() {
    for kind in BUILD_LIVENESS_KINDS {
        let payload = format!(r#"{{"kind":"{kind}","payload":{{"percent":40}}}}"#);
        assert!(
            is_build_liveness_event(&payload),
            "{kind} proves the build is alive"
        );
    }
}

/// Only build-progress kinds certify liveness; any other event kind, a panel task update, or non-JSON does not.
#[test]
fn a_non_build_event_does_not_count_as_liveness() {
    assert!(!is_build_liveness_event(r#"{"kind":"ActionPanelLoaded"}"#));
    assert!(!is_build_liveness_event(r#"{"kind":"PanelTaskUpdate","payload":{}}"#));
    assert!(!is_build_liveness_event("not json at all"));
    assert!(!is_build_liveness_event("{}"));
}
