//! Native confirm dialogs that callers can await.

/// Two-button confirm; `true` = the OK/custom action. A closed channel
/// counts as cancel.
pub async fn ask(
    app: &tauri::AppHandle,
    title: &str,
    body: &str,
    ok_label: &str,
    cancel_label: &str,
) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            ok_label.to_string(),
            cancel_label.to_string(),
        ))
        .show(move |ok| {
            let _ = tx.send(ok);
        });
    rx.await.unwrap_or(false)
}
