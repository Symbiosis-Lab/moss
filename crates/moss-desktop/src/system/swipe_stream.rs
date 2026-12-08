//! `preview_swipe_phase_stream` — native scroll-wheel phases for the
//! preview's trackpad swipe-navigation gesture.
//!
//! DOM `wheel` events expose no NSEventPhase/momentumPhase, so the shell
//! cannot reliably detect gesture start, finger lift (the commit decision
//! point), or momentum coasting from JS. On macOS this command installs an
//! observe-only NSEvent monitor (platform/macos/swipe_phases.rs) and streams
//! phase metadata into the given channel; on other platforms it returns an
//! error and the shell falls back to wheel-heuristic detection inside the
//! preview iframe bridge.

/// One scroll-wheel event's phase metadata, as the shell tracker consumes it.
/// See platform/macos/swipe_phases.rs for field semantics and the traffic
/// shaping (precise-delta only; momentum forwards transitions, not deltas).
#[derive(Clone, Debug, serde::Serialize, specta::Type)]
pub struct SwipePhaseEvent {
    pub delta_x: f64,
    pub delta_y: f64,
    /// "began" | "changed" | "ended" | "cancelled" | "maybegin" | "stationary" | "none"
    pub phase: String,
    /// "began" | "changed" | "ended" | "cancelled" | "none"
    pub momentum_phase: String,
    /// Window points, bottom-left origin (NSEvent locationInWindow).
    pub location_x: f64,
    pub location_y: f64,
    /// NSEvent timestamp in milliseconds (seconds-since-boot * 1000).
    pub timestamp_ms: f64,
    /// The user's "Swipe between pages" system preference.
    pub swipe_tracking_enabled: bool,
    pub direction_inverted_from_device: bool,
}

#[tauri::command]
#[specta::specta]
pub fn preview_swipe_phase_stream(
    app: tauri::AppHandle,
    on_event: tauri::ipc::Channel<SwipePhaseEvent>,
) -> Result<(), String> {
    // Platform seam (platform.rs): the neutral free fn exists on every OS;
    // non-macOS implementations return Err and the shell falls back to the
    // bridge's wheel-heuristic path.
    crate::platform::start_swipe_phase_stream(&app, move |event| {
        let _ = on_event.send(event);
    })
}
