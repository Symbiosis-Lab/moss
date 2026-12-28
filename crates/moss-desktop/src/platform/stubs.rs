//! The bodies Windows and Linux share for capabilities only macOS has;
//! `windows.rs` and `other.rs` re-export them.

pub fn apply_dock_visibility(_visible: bool) -> Result<bool, String> {
    Ok(false)
}

/// Best-effort cookie clear: the cross-platform per-cookie `delete_cookie` loop
/// (deletes non-server cookies only — server httpOnly cookies survive, the
/// limitation the macOS `WKWebsiteDataStore` path fixes). moss is macOS-primary.
pub fn clear_cookies_for_domains(
    app: &tauri::AppHandle,
    domains: &[String],
) -> Result<(), String> {
    crate::plugins::cookie_store::clear_cookies_delete_loop(app, domains)
}

/// No NSServices equivalent on this platform.
pub fn register_services(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}

/// No Services registry on this platform — nothing to re-scan.
pub fn refresh_services_registration() {}

/// No AppKit terminate delegate on this platform.
pub fn install_terminate_delegate(_app: &tauri::AppHandle) {}

/// moss's own menu bar, whose Select All needs this, is macOS-only.
pub fn send_select_all_to_first_responder() -> bool {
    false
}

/// The divider drag stays on the shell's relayed moves here.
pub fn install_divider_drag(_app: &tauri::AppHandle) {}

pub fn divider_drag_phase(_app: &tauri::AppHandle, _phase: crate::events::DividerPointerPhase) {}

/// No zone over a web page here yet: its side of the line takes no press.
pub fn place_divider_grab(_app: &tauri::AppHandle, _zone: Option<crate::system::utils::LogicalFrame>) {}

pub fn divider_shell_write_goes_through(_commit: bool) -> bool {
    true
}

/// Native swipe phase stream is a macOS (NSEvent) capability; elsewhere the
/// shell falls back to the bridge's wheel-heuristic detector.
pub fn start_swipe_phase_stream(
    _app: &tauri::AppHandle,
    _sink: impl Fn(crate::system::swipe_stream::SwipePhaseEvent) + Send + Sync + 'static,
) -> Result<(), String> {
    Err("native swipe phase stream is macOS-only".to_string())
}

/// No panel probe on this platform: report "present" so the folder-picker
/// verify-then-wait never fail-fasts a dialog it cannot observe.
pub fn open_panel_on_screen() -> bool {
    true
}

/// No process-info source on this platform; the heartbeat reports these as unknown.
pub fn physical_memory_mb() -> u64 {
    0
}

pub fn os_version() -> String {
    "unknown".into()
}

pub fn thermal_state() -> &'static str {
    "unknown"
}

pub fn low_power_mode() -> bool {
    false
}

/// No dataless fail-fast policy to opt out of: Linux sync clients mostly use
/// FUSE, and Windows has no equivalent of macOS's `setiopolicy_np`, so
/// OneDrive/Dropbox Files-On-Demand reads block, then succeed.
pub fn set_dataless_fail_fast() -> bool {
    false
}

/// Nothing to opt in to: without a fail-fast policy nothing blocks a read, and
/// Windows Cloud Filter placeholders hydrate on a real read already. The
/// prefetch worker's ordinary read is the whole mechanism.
pub fn materialize_on_this_thread() -> bool {
    false
}

/// No native window-button cluster on this platform — the chrome reconciler's
/// traffic-light path is macOS-only (see platform/macos/traffic_lights.rs).
pub fn adopt_traffic_lights(
    _container_ptr: usize,
    _button_ptrs: [usize; 3],
    _view_frame: (f64, f64, f64, f64),
    _slot_frames: [(f64, f64, f64, f64); 3],
) -> crate::platform::TrafficLightAdoption {
    crate::platform::TrafficLightAdoption::default()
}

/// No native window-button cluster on this platform — nothing to hand back.
pub fn release_traffic_lights(_container_ptr: usize, _button_ptrs: [usize; 3]) {}

/// Not available on this platform — the caller falls back to reading the file.
///
/// Linux sync clients present ordinary files, and Windows placeholders are
/// hydrated by the ordinary read the caller falls back to; there is no
/// coordination API to route through.
pub fn materialize_whole_file(_path: &std::path::Path) -> Result<(), String> {
    Err("file coordination is macOS-only".to_string())
}

/// The starter picker's start print needs a native webview snapshot, which only
/// macOS implements; the frontend crossfades instead and never asks.
pub fn snapshot_preview_rect(_app: &tauri::AppHandle, _rect: crate::platform::SnapshotRect) -> Result<Vec<u8>, String> {
    Err("snapshot_preview_rect is only implemented on macOS".to_string())
}

/// Run `body` as an async function of `job` in webview `label`; only macOS has the call.
pub fn call_async_script(_app: &tauri::AppHandle, _label: &str, _body: &str, _job: &str, _timeout: std::time::Duration) -> Result<String, String> {
    Err("filling an editor in the panel is only available on macOS".to_string())
}

/// Only macOS probes a webview's content process; elsewhere the preview
/// watchdog has nothing to watch.
pub fn probe_webview_liveness(
    _app: &tauri::AppHandle,
    _label: &str,
    _probe: std::sync::Arc<crate::platform::LivenessProbe>,
    _seq: u64,
) -> bool {
    false
}

/// Bookmarks are macOS-only; a site here is known by its path alone.
pub fn make_bookmark(_path: &std::path::Path) -> Option<Vec<u8>> {
    None
}

pub fn resolve_bookmark(_data: &[u8]) -> Option<crate::platform::ResolvedBookmark> {
    None
}

/// Links dragged onto the launcher are read on macOS only.
pub fn dragged_link() -> Option<String> {
    None
}

pub fn isolate_page_from_user_fonts(_native: &tauri::webview::PlatformWebview) {}

/// No out-of-sight state that keeps a page running, and no native click yet:
/// the caller hides the page and clicks with a script.
/// A page out of sight would stall here, so a panel asked to show after its
/// fill shows on load.
pub fn webview_parks() -> bool { false }

pub fn park_webview(_native: &tauri::webview::PlatformWebview, _parked: bool) {}

pub fn click_webview(_native: &tauri::webview::PlatformWebview, _x: f64, _y: f64) {}

pub fn drag_webview(_native: &tauri::webview::PlatformWebview, _drag: super::FileDrag) {}
