//! The one [`AppHost`] implementation — the engine's app-only half over a real
//! `tauri::AppHandle`. Stays app-side when the engine crosses into moss-build;
//! the trait it implements travels with the engine.
//!
//! The emit-routing helpers at the bottom moved here from
//! `engine/tauri_bridge.rs`, which now holds only the pure-rquickjs half.

use moss_core::untrusted_text::{bounded, MAX_NAME, MAX_SENTENCE};
use moss_build::engine::app_host::{FillError, ListenerId};
use moss_build::engine::host_fns::HostState;
use moss_build::plugins::adapter_host::AdapterHost;
use moss_build::plugins::manager::ManagerCache;
use crate::plugins::engine::app_host::AppHost;
use tauri::AppHandle;

pub struct TauriAppHost(pub AppHandle);

/// The record the plugin manager and its engine adapter share when a desktop
/// is attached: the state is the app's managed singletons — the same
/// registries the Tauri commands write — and the reporter is the typed bus.
/// The no-desktop record is [`AdapterHost::headless`], which needs nothing
/// from here.
pub fn adapter_host_for(app: &AppHandle) -> AdapterHost {
    AdapterHost {
        state: host_state_from_app(app),
        app: Some(std::sync::Arc::new(TauriAppHost(app.clone()))),
        reporter: crate::events::tier2_reporter(Some(app)),
        spawner: std::sync::Arc::new(crate::events::TauriSpawner),
    }
}

/// The cache `register_shared_states` manages: one manager per project, each
/// built over the desktop host so the registries it stamps are the app's.
pub fn new_manager_cache(handle: AppHandle) -> std::sync::Arc<ManagerCache> {
    std::sync::Arc::new(ManagerCache::new(move || adapter_host_for(&handle)))
}

/// The app's one [`ManagerCache`], managed at `register_shared_states`. Every
/// command that needs a project's manager asks here and gets the same
/// `Arc`, so no caller ever spells the managed-state lookup or a lock.
/// Infallible on purpose: `register_shared_states` is the first thing
/// `setup` runs, so nothing can ask before it, and Tauri's own panic on a
/// missing state is the honest signal for a startup-order bug.
pub fn managers(app: &AppHandle) -> std::sync::Arc<ManagerCache> {
    use tauri::Manager;
    app.state::<std::sync::Arc<ManagerCache>>().inner().clone()
}

/// The app's three managed singletons as one `HostState` — the manager's
/// engine adapter and the `report_plugin_task_lifecycle_command` route both
/// build it here, so the two routes cannot disagree on which registries a
/// report stamps.
pub fn host_state_from_app(app: &AppHandle) -> HostState {
    use tauri::Manager;
    HostState {
        tasks: app.state::<std::sync::Arc<crate::tasks::TaskRegistry>>().inner().clone(),
        task_handles: app
            .state::<std::sync::Arc<crate::plugins::runtime::PluginTaskHandleStore>>()
            .inner()
            .clone(),
        hooks: app.state::<crate::plugins::commands::PluginHookState>().inner().clone(),
    }
}

impl TauriAppHost {
    /// The panel's title bar: the plugin's own words if it chose any, else the
    /// name moss knows it by.
    ///
    /// Both panel seams route through here so the bound is written once. The
    /// `or_else` half needs none — `plugin_panel_title` reads the manifest
    /// through `plugin_human_name`, which is already bounded — but the half a
    /// plugin passes at call time has never been near a manifest.
    fn panel_title(&self, chosen: Option<String>, plugin: Option<String>) -> Option<String> {
        chosen
            .map(|t| bounded(&t, MAX_NAME))
            .or_else(|| crate::plugins::runtime::plugin_panel_title(&self.0, plugin))
    }
}

#[async_trait::async_trait]
impl AppHost for TauriAppHost {
    async fn get_plugin_cookies(
        &self,
        plugin: &str,
        project_path: &str,
    ) -> Result<String, String> {
        let cookies =
            crate::plugins::cookie_store::read_plugin_cookies(&self.0, plugin, project_path)
                .await?;
        serde_json::to_string(&cookies).map_err(|e| e.to_string())
    }

    async fn set_plugin_cookies(
        &self,
        plugin: &str,
        project_path: &str,
        cookies: serde_json::Value,
    ) -> Result<(), String> {
        let cookies: Vec<crate::plugins::commands::CookieInput> =
            serde_json::from_value(cookies).map_err(|e| format!("bad cookies: {e}"))?;
        crate::plugins::cookie_store::write_plugin_cookies(&self.0, plugin, project_path, cookies)
            .await
    }

    async fn clear_plugin_cookies(
        &self,
        plugin: &str,
        project_path: &str,
    ) -> Result<(), String> {
        crate::plugins::cookie_store::clear_plugin_cookies(&self.0, plugin, project_path).await
    }

    async fn open_action_panel(
        &self,
        url: Option<String>,
        title: Option<String>,
        reveal: moss_build::engine::app_host::PanelReveal,
        plugin: Option<String>,
    ) -> Result<(), String> {
        // The caller's id lives on THIS seam and nowhere else — the command is
        // reachable from every webview, so it cannot be trusted with a name.
        let title = self.panel_title(title, plugin.clone());
        crate::plugins::runtime::open_action_panel_for(self.0.clone(), url, title, reveal, plugin).await
    }

    async fn set_action_panel_html(
        &self,
        html: String,
        title: Option<String>,
        plugin: Option<String>,
    ) -> Result<(), String> {
        // `plugin` is trustworthy here — the engine resolved it structurally
        // (`host.plugin`), not from an IPC argument — so, unlike
        // `open_action_panel` above, it is threaded through as the stored
        // page's recorded owner, not just consumed for the title. See
        // `set_action_panel_html_impl`'s doc.
        let owning_plugin = plugin.clone();
        let title = self.panel_title(title, plugin);
        crate::plugins::runtime::set_action_panel_html_impl(self.0.clone(), html, title, owning_plugin).await
    }

    async fn prompt_credential(
        &self,
        plugin: &str,
        project_path: &str,
        key: &str,
        detail: Option<String>,
    ) -> Result<Option<String>, String> {
        // Undeclared key: erase and answer nothing. moss draws a credential
        // field only where the manifest supplied its words.
        let Some((plugin_name, label, help_url)) =
            crate::plugins::commands::credential_prompt::declared_credential(project_path, plugin, key)
        else {
            return Ok(None);
        };
        Ok(crate::plugins::commands::credential_prompt::ask(
            &self.0,
            plugin,
            plugin_name,
            key.to_string(),
            label,
            help_url,
            detail.map(|d| bounded(&d, MAX_SENTENCE)),
        )
        .await)
    }

    async fn close_action_panel(&self, plugin: Option<String>) -> Result<(), String> {
        crate::plugins::runtime::close_slot(self.0.clone(), plugin.as_deref()).await
    }

    /// Keep the signed-in page in view and let the shell count down over it
    /// to closing it; with no panel open there is nothing to close.
    async fn close_signed_in_page(&self) -> Result<(), String> {
        if let Some(panel) = crate::plugins::runtime::browser::hold_browser_panel(&self.0) {
            crate::events::emit_moss_event_to(&self.0, "main", crate::events::MossEvent::SignInClosing { panel });
        }
        Ok(())
    }

    async fn open_system_browser(&self, url: String) -> Result<(), String> {
        crate::plugins::runtime::open_system_browser(self.0.clone(), url).await
    }

    async fn return_to_editor(&self) -> Result<(), String> {
        crate::onboarding::return_to_editor(self.0.clone())
    }

    async fn fill_browser_panel(
        &self,
        plugin: &str,
        project_path: &str,
        fill: serde_json::Value,
    ) -> Result<serde_json::Value, FillError> {
        let fill = serde_json::from_value(fill).map_err(|e| FillError::NotRun(format!("bad fill: {e}")))?;
        crate::plugins::runtime::browser::fill_panel_for_plugin(self.0.clone(), project_path, plugin, fill).await
    }

    fn listen(&self, name: String, handler: Box<dyn Fn(&str) + Send + Sync + 'static>) -> ListenerId {
        use tauri::Listener;
        self.0.listen(name, move |event| handler(event.payload()))
    }

    fn unlisten(&self, id: ListenerId) {
        use tauri::Listener;
        self.0.unlisten(id);
    }

    fn emit_plugin_event(&self, name: &str, json: Option<String>) {
        let app = &self.0;
        match name {
            // A plugin's toast is about the open folder: the feedback router
            // shows it in that folder's window, on the surface the user sees.
            // Malformed payloads fall back to the panel so they are never
            // silently dropped.
            "show-toast" | "show-toast-update" => {
                let parse = if name == "show-toast" { parse_plugin_show_toast } else { parse_plugin_show_toast_update };
                match parse(json.as_deref()) {
                    Some(event) => crate::system::feedback_router::present_workspace_toast(app, event),
                    None => {
                        let _ = emit_to_panel(app, name, json);
                    }
                }
            }
            "show-toast-dismiss" => match parse_plugin_toast_dismiss(json.as_deref()) {
                Some(id) => crate::system::feedback_router::dismiss_workspace_toast(app, &id),
                None => {
                    let _ = emit_to_panel(app, name, json);
                }
            },
            // Default: custom plugin events target the browser panel
            // (github:auth-state → the device-flow HTML).
            _ => {
                let _ = emit_to_panel(app, name, json);
            }
        }
    }
}

/// Targeted emit to the browser-panel/login webview (`emit_to`, never broadcast).
//
// Plugin-opened pages (set_action_panel_html login
// pages, external URLs) live in the ephemeral `browser-panel`, not the
// editor-only `action-panel` — engine events must target the label the
// listening document actually lives in (github auth.ts:505 destructures
// these payloads in the login page).
pub fn emit_to_panel(app: &AppHandle, name: &str, json: Option<String>) -> Result<(), String> {
    use tauri::Emitter;
    app.emit_to(
        crate::plugins::commands::BROWSER_PANEL_LABEL,
        name,
        emit_payload_value(json),
    )
    .map_err(|e| e.to_string())
}

// ─── Plugin show-toast* → typed MossEvent bus ──────────────────────

/// Map a moss-api SDK `ToastVariant` string to the appropriate `ToastPayload`.
///
/// - `"success"` → `ToastPayload::ack(message)` (success-styled, ack=true)
/// - `"error"`   → advisory with Severity::Blocking
/// - `"warning"` → advisory with Severity::NeedsAction
/// - `"info"` / anything else → advisory with Severity::ShippedDegraded
///
/// Pure function — no I/O, fully testable.
pub fn plugin_toast_payload(
    message: String,
    variant: Option<&str>,
    duration: Option<i64>,
    persistent: Option<bool>,
    dismissible: Option<bool>,
    id: Option<String>,
    actions: Option<Vec<crate::system::utils::ToastAction>>,
) -> crate::system::utils::ToastPayload {
    use crate::advisory::Severity;
    use crate::system::utils::ToastPayload;

    let mut payload = match variant.unwrap_or("info") {
        "success" => ToastPayload::ack(message),
        "error"   => ToastPayload::advisory(message, Severity::Blocking),
        "warning" => ToastPayload::advisory(message, Severity::NeedsAction),
        _         => ToastPayload::advisory(message, Severity::ShippedDegraded),
    };
    if let Some(ms) = duration {
        payload = payload.with_duration(ms);
    }
    if persistent == Some(true) {
        payload = payload.persistent();
    }
    if let Some(d) = dismissible {
        payload.dismissible = Some(d);
    }
    if let Some(i) = id {
        payload = payload.with_id(i);
    }
    payload.actions = actions;
    payload
}

/// Parse a `show-toast` JSON payload from the plugin SDK and return the
/// corresponding `MossEvent`.
///
/// Returns `None` for malformed payloads (missing `message` field) — the
/// caller falls back to the action-panel emit so the event is never silently
/// dropped.
pub fn parse_plugin_show_toast(json: Option<&str>) -> Option<crate::events::MossEvent> {
    let v: serde_json::Value = json
        .and_then(|s| serde_json::from_str(s).ok())?;

    // A toast is moss's own chrome; the plugin only supplies the words inside
    // it. Bounded and stripped here, at the one place the payload is parsed,
    // rather than at the toast manager — a second entry point would otherwise
    // have to remember.
    let message = bounded(v.get("message")?.as_str()?, MAX_SENTENCE);
    let variant = v.get("variant").and_then(|x| x.as_str());
    let duration = v.get("duration").and_then(|x| x.as_i64());
    let persistent = v.get("persistent").and_then(|x| x.as_bool());
    let dismissible = v.get("dismissible").and_then(|x| x.as_bool());
    let id = v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string());
    // actions: [{label, url}] — the SDK uses `url` (opens a browser link);
    // ToastAction on the Rust side uses `event` (frontend event name). Map
    // url → a special "open-url:<url>" event convention that the toast-manager
    // can interpret, or store the url as the event value for forwarding.
    let actions = v.get("actions").and_then(|a| a.as_array()).map(|arr| {
        arr.iter().filter_map(|item| {
            let label = bounded(item.get("label")?.as_str()?, MAX_NAME);
            // SDK ToastAction has `url`; Rust ToastAction uses `event`.
            // Encode the URL as the event string so the frontend can open it.
            let event = item.get("url")?.as_str()
                .map(|u| format!("open-url:{}", u))
                .unwrap_or_default();
            Some(crate::system::utils::ToastAction::new(label, event))
        }).collect::<Vec<_>>()
    });

    let payload = plugin_toast_payload(message, variant, duration, persistent, dismissible, id, actions);
    Some(crate::events::MossEvent::ShowToast(payload))
}

/// Parse a `show-toast-update` JSON payload from the plugin SDK.
/// Returns `None` for malformed payloads.
pub fn parse_plugin_show_toast_update(json: Option<&str>) -> Option<crate::events::MossEvent> {
    let v: serde_json::Value = json
        .and_then(|s| serde_json::from_str(s).ok())?;

    let message = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let variant = v.get("variant").and_then(|x| x.as_str());
    let duration = v.get("duration").and_then(|x| x.as_i64());
    let persistent = v.get("persistent").and_then(|x| x.as_bool());
    let dismissible = v.get("dismissible").and_then(|x| x.as_bool());
    let id = v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string());

    let payload = plugin_toast_payload(message, variant, duration, persistent, dismissible, id, None);
    Some(crate::events::MossEvent::ShowToastUpdate(payload))
}

/// The toast id a plugin's `show-toast-dismiss` payload (`{ id }`) names.
pub fn parse_plugin_toast_dismiss(json: Option<&str>) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json?).ok()?;
    Some(v.get("id")?.as_str()?.to_string())
}

/// The engine's stringified emit payload → the `serde_json::Value` handed to
/// `emit_to`, so JS listeners receive an OBJECT payload (webview parity).
/// Emitting the Rust `String` directly would serialize as a JSON *string* and
/// `const { phase, error } = e.payload` (github auth.ts:505) reads undefined.
/// Invalid JSON falls back to a String payload; `None` → `Null`.
fn emit_payload_value(json: Option<String>) -> serde_json::Value {
    json.as_deref()
        .map(|s| {
            serde_json::from_str(s).unwrap_or_else(|_| serde_json::Value::String(s.to_string()))
        })
        .unwrap_or(serde_json::Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Object JSON must emit as an OBJECT Value (not a String) so
    /// action-panel listeners can destructure `e.payload` (github auth.ts:505).
    #[test]
    fn emit_payload_value_parses_object_json_to_object() {
        let v = emit_payload_value(Some(r#"{"phase":"polling","error":null}"#.to_string()));
        assert_eq!(v, serde_json::json!({ "phase": "polling", "error": null }));
    }

    /// Invalid JSON falls back to a String payload (never panics,
    /// never drops the emit).
    #[test]
    fn emit_payload_value_falls_back_to_string_on_invalid_json() {
        let v = emit_payload_value(Some("not json {".to_string()));
        assert_eq!(v, serde_json::Value::String("not json {".to_string()));
    }

    /// A payload-less emit is Null.
    #[test]
    fn emit_payload_value_none_is_null() {
        assert_eq!(emit_payload_value(None), serde_json::Value::Null);
    }
}
