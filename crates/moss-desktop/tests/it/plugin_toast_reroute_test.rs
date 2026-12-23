//! A plugin's toast calls (`show-toast`, `show-toast-update`,
//! `show-toast-dismiss`) become events the feedback router delivers.
//!
//! Verifies that the pure conversion functions translate moss-api SDK payloads
//! into `MossEvent::ShowToast` / `ShowToastUpdate` with the right severity,
//! ack flag, and id, and that all three reach the router and no broadcast.

use moss::plugins::tauri_app_host::{
    parse_plugin_show_toast, parse_plugin_show_toast_update, parse_plugin_toast_dismiss,
};
use moss::events::MossEvent;
use moss::advisory::Severity;

// ─────────────────────────────────────────────────────────────────────────────
// show-toast → ShowToast
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn show_toast_success_variant_maps_to_ack() {
    // variant="success" → ToastPayload::ack (ack=true, success-styled)
    let json = r#"{"message":"Deployed!","variant":"success"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert!(payload.ack, "success variant must produce ack=true");
            assert_eq!(payload.what, "Deployed!");
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_error_variant_maps_to_blocking_advisory() {
    let json = r#"{"message":"Deploy failed!","variant":"error"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert!(!payload.ack, "error variant must not be an ack");
            assert_eq!(payload.severity, Severity::Blocking);
            assert_eq!(payload.what, "Deploy failed!");
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_warning_variant_maps_to_needs_action() {
    let json = r#"{"message":"Check DNS","variant":"warning"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert!(!payload.ack);
            assert_eq!(payload.severity, Severity::NeedsAction);
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_info_variant_maps_to_shipped_degraded() {
    let json = r#"{"message":"Processing...","variant":"info"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert!(!payload.ack);
            assert_eq!(payload.severity, Severity::ShippedDegraded);
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_no_variant_defaults_to_info() {
    // No variant field → same as "info" → ShippedDegraded
    let json = r#"{"message":"Hello"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert_eq!(payload.severity, Severity::ShippedDegraded);
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_with_duration_sets_duration() {
    let json = r#"{"message":"Hi","variant":"info","duration":5000}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert_eq!(payload.duration, Some(5000));
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_with_persistent_flag() {
    let json = r#"{"message":"Ongoing","variant":"info","persistent":true}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert_eq!(payload.persistent, Some(true));
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_with_id_is_preserved() {
    let json = r#"{"message":"Deploying...","variant":"info","id":"deploy-progress"}"#;
    let event = parse_plugin_show_toast(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToast(payload) => {
            assert_eq!(payload.id.as_deref(), Some("deploy-progress"));
        }
        other => panic!("expected ShowToast, got {other:?}"),
    }
}

#[test]
fn show_toast_missing_message_returns_none() {
    // Missing `message` field → None (caller falls back to panel emit)
    let json = r#"{"variant":"info"}"#;
    assert!(parse_plugin_show_toast(Some(json)).is_none());
}

#[test]
fn show_toast_malformed_json_returns_none() {
    assert!(parse_plugin_show_toast(Some("not json {")).is_none());
}

#[test]
fn show_toast_none_payload_returns_none() {
    assert!(parse_plugin_show_toast(None).is_none());
}

// ─────────────────────────────────────────────────────────────────────────────
// show-toast-update → ShowToastUpdate
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn show_toast_update_maps_to_show_toast_update_event() {
    let json = r#"{"id":"deploy-progress","message":"Pushing to remote...","variant":"info"}"#;
    let event = parse_plugin_show_toast_update(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToastUpdate(payload) => {
            assert_eq!(payload.id.as_deref(), Some("deploy-progress"));
            assert_eq!(payload.what, "Pushing to remote...");
        }
        other => panic!("expected ShowToastUpdate, got {other:?}"),
    }
}

#[test]
fn show_toast_update_success_variant_is_ack() {
    let json = r#"{"id":"deploy-progress","message":"Done!","variant":"success"}"#;
    let event = parse_plugin_show_toast_update(Some(json)).expect("expected Some");
    match event {
        MossEvent::ShowToastUpdate(payload) => {
            assert!(payload.ack, "success update must produce ack=true");
        }
        other => panic!("expected ShowToastUpdate, got {other:?}"),
    }
}

#[test]
fn show_toast_update_none_payload_returns_none() {
    assert!(parse_plugin_show_toast_update(None).is_none());
}

// ─────────────────────────────────────────────────────────────────────────────
// show-toast-dismiss, and where all three go
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn show_toast_dismiss_names_the_toast_to_remove() {
    assert_eq!(parse_plugin_toast_dismiss(Some(r#"{"id":"deploy"}"#)).as_deref(), Some("deploy"));
    assert!(parse_plugin_toast_dismiss(Some("{}")).is_none());
    assert!(parse_plugin_toast_dismiss(Some("not json {")).is_none());
    assert!(parse_plugin_toast_dismiss(None).is_none());
}

/// A plugin's toast is shown, patched and removed on the one surface the
/// feedback router chose. A broadcast would draw a copy in every listening
/// webview and none in the editor panel, and a broadcast dismiss would miss a
/// toast the router had shown there.
#[test]
fn plugin_toasts_go_through_the_feedback_router() {
    let src = include_str!("../../src/plugins/tauri_app_host.rs");
    let start = src.find("fn emit_plugin_event(").expect("emit_plugin_event exists");
    let body = &src[start..start + src[start..].find("\n    }\n").expect("fn end")];

    assert!(body.contains("present_workspace_toast(app, event)"), "show + update are routed:\n{body}");
    assert!(body.contains("dismiss_workspace_toast(app, &id)"), "dismiss is routed:\n{body}");
    assert!(!body.contains("emit_moss_event"), "a plugin toast must never be broadcast:\n{body}");
}
