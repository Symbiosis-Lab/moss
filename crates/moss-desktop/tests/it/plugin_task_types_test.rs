//! Integration tests for the foundational PanelTask types.
//!
//! Mirrors the unit tests in `src/plugins/types.rs` for the same enums but
//! runs as a separate binary — proves these public types are reachable from
//! outside the crate, and gives a reliable green signal even when other
//! `#[cfg(test)]` blocks in the lib are temporarily broken at the baseline.

use moss::plugins::types::{PluginHook, TriggerContext};

#[test]
fn plugin_hook_serializes_all_variants_lowercase() {
    let cases = [
        (PluginHook::Publish, "\"publish\""),
        (PluginHook::Deploy, "\"deploy\""),
        (PluginHook::Syndicate, "\"syndicate\""),
        (PluginHook::Process, "\"process\""),
    ];
    for (hook, expected) in cases {
        let json = serde_json::to_string(&hook).expect("serialize");
        assert_eq!(json, expected, "serialize {hook:?}");
        let parsed: PluginHook = serde_json::from_str(expected).expect("deserialize");
        assert_eq!(parsed, hook, "deserialize {expected}");
    }
}

#[test]
fn trigger_context_serializes_all_variants_snake_case() {
    let cases = [
        (TriggerContext::OnboardingFlow, "\"onboarding_flow\""),
        (TriggerContext::SettingsManual, "\"settings_manual\""),
        (TriggerContext::Background, "\"background\""),
        (TriggerContext::ManualOne, "\"manual_one\""),
    ];
    for (ctx, expected) in cases {
        let json = serde_json::to_string(&ctx).expect("serialize");
        assert_eq!(json, expected, "serialize {ctx:?}");
        let parsed: TriggerContext = serde_json::from_str(expected).expect("deserialize");
        assert_eq!(parsed, ctx, "deserialize {expected}");
    }
}

/// Verify the crate-root re-export so consumers can `use moss::PluginHook`
/// without dragging in the plugins module surface (the contract for the
/// new `tasks.rs` module).
#[test]
fn lib_root_re_exports_panel_task_enums() {
    let _hook: moss::PluginHook = moss::PluginHook::Process;
    let _ctx: moss::TriggerContext = moss::TriggerContext::OnboardingFlow;
}
