//! Native binaries a plugin may run or depend on: executing one, finding one,
//! and downloading the tools the app can fetch when the user asks.
//!
//! Extracted verbatim from `plugins/runtime.rs` when the two seams
//! were made app-optional — `runtime.rs` sits on the `prod_lines_per_file` ratchet, and the
//! rule is to extract before landing rather than take an accept.
//!
//! This file holds the app side: the commands the app
//! exposes over IPC. The headless bodies the QuickJS engine calls live in the
//! crossing files — `download::execute_binary_blocking_impl` and
//! `portable::resolve_git_path_impl`.
//!
//! No `execute_binary` IPC command lives here any more. It existed for one
//! caller, the webview plugin engine's shared realm, and every other webview was
//! refused; with that engine retired, native execution is reachable
//! only through the QuickJS engine's grant-gated arm, which enforces its
//! grants per plugin instead of per window. The streaming branch went with it — the
//! engine never passed a stream id, so it had been dead since the engine switch.

use crate::build::assets::binary_resolver::{self as resolver, Tool};

// ============================================================================
// Binary Resolution
// ============================================================================

/// Resolve the path to a usable git binary. Finds an existing install only;
/// downloading is `download_tool`, which runs when the user asks for it.
#[tauri::command]
#[specta::specta]
pub async fn resolve_git_path() -> Result<String, String> {
    super::portable::resolve_git_path_impl().await
}

/// Download a tool (`"ffmpeg"` or `"git"`) into the app's binary store.
#[tauri::command]
#[specta::specta]
pub async fn download_tool(tool: String) -> Result<(), String> {
    let tool = Tool::from_name(&tool).ok_or_else(|| "unknown tool".to_string())?;
    tokio::task::spawn_blocking(move || resolver::download_tool(tool, None))
        .await
        .map_err(|e| format!("Task failed: {}", e))?
}
