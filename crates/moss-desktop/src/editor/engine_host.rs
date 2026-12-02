//! The desktop as a host of moss-build's command table: the commands a
//! browser reaches over HTTP, run in-process against the open folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use moss_build::commands::rename_undo::RenameUndoStore;
use moss_build::commands::CommandHost;
use moss_build::editor::filesystem::PublishDateMemo;
use moss_build::editor::resolve::asset_resolver::EditorScope;
use moss_build::types::events::MossEvent;
use tauri::{AppHandle, Manager};

use crate::state::AppState;

pub(crate) struct DesktopHost<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    root: PathBuf,
    /// The window that asked, whose "Saving …" status a save shows in.
    window: crate::tasks::WindowId,
}

impl<'a> DesktopHost<'a> {
    /// A host for `cmd` sent by the UI in `window`, on the open folder (a
    /// site, or a loose document's folder). The commands that read only the
    /// file they are given run with no folder open; the rest refuse with the
    /// no-project error.
    pub(crate) fn for_ui(app: &'a AppHandle, cmd: &str, window: crate::tasks::WindowId) -> Result<Self, String> {
        let state = app.state::<AppState>().inner();
        let root = if moss_build::commands::RUN_WITHOUT_FOLDER.contains(&cmd) {
            state.editor_root().unwrap_or_default()
        } else {
            state.require_editor_root()?
        };
        Ok(DesktopHost { app, state, root, window })
    }
}

/// Hand a change a command made to the folder's rebuild worker. A loose
/// document's folder is not built, so only a site asks.
pub(crate) fn ask_for_rebuild(scope: EditorScope, app: Option<&AppHandle>, root: &Path, change: moss_build::commands::Change<'_>) {
    if scope == EditorScope::Site && app.is_none_or(|app| crate::preview::takeover::local_guard(app, root).is_some()) {
        crate::build_shell::watch::hand_off(app, root, change);
    }
}

/// Run one engine command for moss's own UI: the app's twin of the browser's
/// HTTP carrier, so a command reaches the same table from either.
#[tauri::command]
#[specta::specta]
pub async fn engine_invoke(
    app: AppHandle,
    webview: tauri::Webview,
    cmd: String,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let host = DesktopHost::for_ui(&app, &cmd, crate::tasks::WindowId::from(webview.label().to_string()))?;
    answer(&cmd, moss_build::commands::dispatch(&host, &cmd, args).await)
}

fn answer(cmd: &str, out: Option<moss_build::commands::CommandResult>) -> Result<serde_json::Value, String> {
    use moss_build::commands::CommandError;
    match out {
        Some(Ok(value)) => Ok(value),
        Some(Err(CommandError::Failed(e))) => Err(e),
        Some(Err(CommandError::BadArgs(e))) => Err(format!("`{cmd}` was sent arguments it cannot read: {e}")),
        None => Err(format!("`{cmd}` is not an engine command")),
    }
}

impl CommandHost for DesktopHost<'_> {
    fn root(&self) -> &Path {
        &self.root
    }

    /// None with no folder open: then the table runs only the commands that
    /// read the file they are given, and takes their path as given.
    fn folder(&self) -> Option<&Path> {
        (!self.root.as_os_str().is_empty()).then_some(self.root.as_path())
    }

    fn scope(&self) -> EditorScope {
        self.state.editor_scope()
    }

    fn rename_undo(&self) -> &RenameUndoStore {
        &self.state.rename_undo
    }

    fn publish_dates(&self) -> &PublishDateMemo {
        &self.state.publish_dates
    }

    fn announce_moves(&self, pairs: &[(String, String)]) {
        crate::build_shell::watch::announced::announce_renames(&self.root, pairs.to_vec());
    }

    fn withdraw_moves(&self, pairs: &[(String, String)]) {
        crate::build_shell::watch::announced::forget_renames(&self.root, pairs);
    }

    fn changed(&self, change: moss_build::commands::Change<'_>) {
        ask_for_rebuild(self.scope(), Some(self.app), &self.root, change);
    }

    /// The live plugin runtime's schema once it has loaded.
    fn editor_schema(&self) -> moss_core::schema::ContentSchema {
        let plugins = self.app.state::<Arc<crate::plugins::manager::ManagerCache>>();
        super::commands::resolve_schema(self.state, &plugins)
    }

    fn served_dir(&self) -> PathBuf {
        crate::build_shell::resolve_served_dir(self.app, &self.root)
    }

    fn preview_origin(&self) -> Option<String> {
        crate::build_shell::resolve_preview_server_port(self.app, &self.root.to_string_lossy()).map(|port| format!("http://localhost:{port}"))
    }

    fn publish(&self, event: &MossEvent) {
        crate::events::emit_moss_event(self.app, event.clone());
    }

    fn saving(
        &self,
        file_path: &str,
        save: &mut dyn FnMut() -> Result<moss_build::editor::content::SaveResult, String>,
    ) -> Result<moss_build::editor::content::SaveResult, String> {
        let registry = self.app.state::<Arc<crate::tasks::TaskRegistry>>();
        super::commands::save_with_task(&registry, self.window.clone(), file_path, save)
    }
}

#[cfg(test)]
mod tests {
    use super::answer;
    use moss_build::commands::rename_undo::RenameUndoStore;
    use moss_build::commands::{CommandError, CommandHost};
    use moss_build::editor::filesystem::PublishDateMemo;
    use moss_build::types::events::MossEvent;
    use serde_json::json;
    use std::path::{Path, PathBuf};

    /// A folder the table confines to, without the app around it.
    struct Folder {
        root: PathBuf,
        undo: RenameUndoStore,
        dates: PublishDateMemo,
    }

    impl CommandHost for Folder {
        fn root(&self) -> &Path {
            &self.root
        }
        fn rename_undo(&self) -> &RenameUndoStore {
            &self.undo
        }
        fn publish_dates(&self) -> &PublishDateMemo {
            &self.dates
        }
        fn served_dir(&self) -> PathBuf {
            self.root.join(".moss")
        }
        fn preview_origin(&self) -> Option<String> {
            None
        }
        fn publish(&self, _: &MossEvent) {}
        fn changed(&self, _: moss_build::commands::Change<'_>) {}
    }

    #[tokio::test]
    async fn a_path_out_of_the_folder_is_refused_for_a_read_and_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.md"), "---\ntitle: A\n---\nin").unwrap();
        std::fs::write(dir.path().join("outside.md"), "---\ntitle: Out\n---\nout").unwrap();
        let host = Folder { root: root.clone(), undo: RenameUndoStore::default(), dates: PublishDateMemo::default() };
        let run = |cmd: &'static str, args: serde_json::Value| moss_build::commands::dispatch(&host, cmd, args);

        assert!(matches!(run("parse_frontmatter", json!({ "filePath": "a.md" })).await, Some(Ok(_))));
        match run("parse_frontmatter", json!({ "filePath": "../outside.md" })).await {
            Some(Err(CommandError::Failed(_))) => {}
            other => panic!("a read out of the folder is refused, got {other:?}"),
        }
        match run("create_folder", json!({ "parentDir": "..", "name": "escaped" })).await {
            Some(Err(CommandError::Failed(_))) => {}
            other => panic!("a write out of the folder is refused, got {other:?}"),
        }
        assert!(!dir.path().join("escaped").exists(), "nothing was written beside the folder");
    }


    #[test]
    fn an_engine_answer_reaches_the_ui_as_the_command_gave_it_and_a_miss_names_the_command() {
        assert_eq!(answer("page_facts", Some(Ok(serde_json::json!({ "auto": {} })))), Ok(serde_json::json!({ "auto": {} })));
        assert_eq!(answer("page_facts", Some(Err(CommandError::Failed("No project open".into())))), Err("No project open".into()));
        assert!(answer("page_facts", Some(Err(CommandError::BadArgs("missing field".into())))).unwrap_err().contains("page_facts"));
        assert_eq!(answer("reveal_entry", None), Err("`reveal_entry` is not an engine command".into()));
    }
}
