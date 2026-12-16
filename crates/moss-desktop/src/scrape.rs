//! The Tauri surface over the import engine.
//!
//! The engine is `moss_build::vault::import`, shared with `moss-cli`'s
//! `moss import`. This surface recognises a source,
//! prepares its destination and turns an `AppHandle` into import progress.

use moss_build::vault::import::{self as engine, ImportOptions, SourceKind};
pub use moss_build::vault::import::scrape::run::{ScrapeProgress, ScrapeResult};
use tauri::AppHandle;

/// Imports running now, each stopped by its task's id: the progress row's
/// stop button and a quit use the same token, so the pages already fetched are
/// still written.
pub(crate) mod running {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use std::time::Duration;

    use moss_build::vault::import::CancellationToken;

    use crate::tasks::TaskId;

    static RUNNING: LazyLock<Mutex<HashMap<TaskId, CancellationToken>>> = LazyLock::new(Default::default);

    /// Keeps an import stoppable until it is dropped.
    pub(super) struct Running(TaskId);

    impl Running {
        pub(super) fn new(task: TaskId, token: CancellationToken) -> Self {
            RUNNING.lock().unwrap().insert(task, token);
            Self(task)
        }
    }

    impl Drop for Running {
        fn drop(&mut self) { RUNNING.lock().unwrap().remove(&self.0); }
    }

    /// Stops the import `task` runs, which then writes what it fetched. False when
    /// `task` is not a running import.
    pub(crate) fn stop(task: TaskId) -> bool {
        RUNNING.lock().unwrap().get(&task).map(CancellationToken::cancel).is_some()
    }

    /// Stops every running import and waits, at most `limit`, for each to write.
    pub(crate) async fn stop_all(limit: Duration) {
        RUNNING.lock().unwrap().values().for_each(CancellationToken::cancel);
        let _ = tokio::time::timeout(limit, async {
            while !RUNNING.lock().unwrap().is_empty() { tokio::time::sleep(Duration::from_millis(50)).await; }
        }).await;
    }
}

/// Why the recogniser refused a source.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportRefusal {
    /// A private address a link filled in, which the person has not given.
    FromLink,
    /// Anything else, in the engine's words.
    Failed { message: String },
}

impl From<String> for ImportRefusal {
    fn from(message: String) -> Self { Self::Failed { message } }
}

/// Why an import stopped. `reported` when its task already said so in the
/// progress panel, which leaves the door nothing to show.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct ImportError {
    pub message: String,
    pub reported: bool,
}

impl From<String> for ImportError {
    fn from(message: String) -> Self { Self { message, reported: false } }
}

impl From<&str> for ImportError {
    fn from(message: &str) -> Self { message.to_owned().into() }
}

/// The engine's refusal of a private address that is not the person's own site.
const NOT_GIVEN: &str = "other than the one you gave";

/// What a source is, as the door shows it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ImportSource {
    pub kind: SourceKind,
    pub host: Option<String>,
    pub title: Option<String>,
    /// Ghost's admin address, where the sign-in opens; set for a Ghost website only.
    pub admin: Option<String>,
    /// The site is on the person's own network.
    pub local: bool,
}

/// The http(s) address `source` is, if it is one rather than a file path.
fn address(source: &str) -> Option<url::Url> {
    url::Url::parse(source.trim()).ok().filter(|url| matches!(url.scheme(), "http" | "https"))
}

/// The person's own site for the engine: the address they typed, pasted or
/// edited (`typed`), never one a link filled in or a file named. A site at a
/// private address is imported only when it is the one they gave.
pub(crate) fn own_site(source: &str, typed: bool) -> Option<String> {
    address(source).filter(|_| typed).map(|_| source.trim().to_owned())
}

/// What a door may hand the engine, checked without the network: an absolute
/// file path, or an http(s) address with no sign-in details that is not on
/// this machine or its link-local network.
pub(crate) fn admit_source(source: &str) -> Result<(), String> {
    if std::path::Path::new(source.trim()).is_absolute() {
        return Ok(());
    }
    let url = address(source).ok_or("Enter a website address or choose a file.")?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Use a website address without sign-in details.".into());
    }
    engine::scrape::run::refuse_unsafe_scrape_url(url.as_str())
}

/// What the import task is titled after: the address's host, or the file's name.
fn source_name(source: &str) -> String {
    match address(source) {
        Some(url) => url.host_str().unwrap_or_default().to_string(),
        None => std::path::Path::new(source.trim()).file_name()
            .map_or_else(|| "file".into(), |name| name.to_string_lossy().into_owned()),
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportTarget {
    Folder { path: String },
    NewFolder { path: String },
}

/// The recogniser is separate so an import door can show the source, and
/// refuse one it cannot import, before the person chooses to bring it in. It
/// does not create a destination. For Ghost it also finds the admin's address.
#[tauri::command]
#[specta::specta]
pub async fn recognise_import_source(source: String, typed: bool) -> Result<ImportSource, ImportRefusal> {
    admit_source(&source)?;
    let found = engine::recognise_source(&source, own_site(&source, typed).as_deref()).await.map_err(|message| {
        if !typed && message.contains(NOT_GIVEN) { ImportRefusal::FromLink } else { message.into() }
    })?;
    let admin = match found.kind {
        SourceKind::Ghost if address(&source).is_some() => {
            Some(crate::vault::ghost_import::resolve_admin(&source).await?.to_string())
        }
        _ => None,
    };
    Ok(ImportSource { kind: found.kind, host: found.host, title: found.title, admin, local: found.local })
}

/// Prepare a destination and finish opening its window before import begins.
/// A source the engine cannot import is refused before creating anything.
#[tauri::command]
#[specta::specta]
pub async fn prepare_import_target(
    app: AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    source: String,
    target: ImportTarget,
) -> Result<String, String> {
    use tauri::Manager;
    admit_source(&source)?;
    let folder = match target {
        ImportTarget::Folder { path } => {
            crate::vault::fs::validate_entry_path(&state.require_project_path()?, &path)?
        }
        ImportTarget::NewFolder { path } => {
            let home = app.path().home_dir().map_err(|e| e.to_string())?;
            prepare_new_import_folder(std::path::Path::new(&path), &home)?
        }
    };
    let path = folder.to_string_lossy().into_owned();
    crate::system::build_with_preview_window(&app, &path, None).await?;
    Ok(path)
}

fn prepare_new_import_folder(
    folder: &std::path::Path,
    home: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    if !folder.is_absolute() || folder.components().any(|part| part == std::path::Component::ParentDir) {
        return Err("Choose an absolute path without parent traversal for the new folder.".into());
    }
    crate::startup::launcher_commands::new_site_target(folder, home)
        .map_err(|_| "Choose a new empty folder outside an existing site.".to_string())?;
    std::fs::create_dir_all(folder).map_err(|e| format!("Could not make the folder: {e}"))?;
    std::fs::canonicalize(folder).map_err(|e| format!("Could not resolve the folder: {e}"))
}

/// Imports `source` into a folder of the open site, its progress drawn as a
/// row in the preview's progress panel. `recursive` is the whole site, which
/// only a new site folder asks for; an open folder takes the one page.
#[tauri::command]
#[specta::specta]
pub async fn start_native_import_task(
    app: AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    source: String,
    target: ImportTarget,
    recursive: bool,
    typed: bool,
) -> Result<ScrapeResult, ImportError> {
    use tauri::Manager;
    admit_source(&source)?;
    let ImportTarget::Folder { path: output_dir } = target else {
        return Err("Prepare the new folder before starting the import.".into());
    };
    // `output_dir` is otherwise a bare `PathBuf::from(String)` handed straight
    // to the scrape engine as a write target — confine it to the vault with
    // the same guard the editor's own file commands use (traversal + root
    // containment + canonical-form recheck against symlink escape).
    let project_root = state.require_project_path()?;
    let confined_output_dir = crate::vault::fs::validate_entry_path(&project_root, &output_dir)?;
    let registry = app.state::<std::sync::Arc<crate::tasks::TaskRegistry>>().inner().clone();
    let data = app.path().app_data_dir().map_err(|_| "Private import storage is unavailable.")?;
    let cache = app.path().app_cache_dir().map_err(|_| "Private import cache is unavailable.")?;
    let name = source_name(&source);
    let output_dir = confined_output_dir.to_string_lossy().to_string();
    let readers = Readers { project: &project_root, data: &data, cache: &cache };
    let (result, kept) = import_keeping_readers(source, typed, output_dir, recursive, readers, &name, registry, "main".into()).await;
    if kept {
        crate::vault::ghost_browser::announce_waiting_readers(&app, &data, &project_root);
    }
    result
}

/// Where an import may keep a local Ghost export's readers, never in the folder.
pub(crate) struct Readers<'a> {
    pub project: &'a std::path::Path,
    pub data: &'a std::path::Path,
    pub cache: &'a std::path::Path,
}

/// Runs an import with the folder's reader handoff as the engine's private
/// directory, so readers a local Ghost export carries become the folder's
/// waiting list when it succeeds, and says whether they did. Where a list is
/// already waiting, no private storage exists or the import fails, they are
/// deleted when it returns.
pub(crate) async fn import_keeping_readers(
    source: String,
    typed: bool,
    output_dir: String,
    recursive: bool,
    at: Readers<'_>,
    name: &str,
    registry: std::sync::Arc<crate::tasks::TaskRegistry>,
    window_id: crate::tasks::WindowId,
) -> (Result<ScrapeResult, ImportError>, bool) {
    use crate::vault::ghost_import::bundle;
    let readers = match bundle::preserve_members(at.data, at.project).or_else(|_| bundle::discarded_readers(at.cache)) {
        Ok(readers) => readers,
        Err(error) => return (Err(error.into()), false),
    };
    let options = ImportOptions { recursive, private_members_dir: Some(readers.directory().to_owned()), own_site: own_site(&source, typed), ..Default::default() };
    let result = run_import_with_registry(source, output_dir, options, name, registry, window_id).await;
    let kept = readers.settle(&result);
    (result, kept)
}

/// What the import's row says while it runs: where from, and how many pages so
/// far, out of how many when the site's sitemap says.
fn import_progress_message(name: &str, pages: usize, total: Option<usize>) -> String {
    use crate::infra::app_advisory::fmt;
    let count = pages.to_string();
    match (pages, total) {
        (0, _) => fmt("import_from_host", &[("host", name)]),
        (_, Some(total)) if total >= pages => fmt("import_from_host_pages_of", &[("host", name), ("count", &count), ("total", &total.to_string())]),
        (1, _) => fmt("import_from_host_pages_one", &[("host", name)]),
        _ => fmt("import_from_host_pages_many", &[("host", name), ("count", &count)]),
    }
}

/// What the finished row says when the import did not bring the whole site:
/// it was stopped, or the page cap cut it short.
fn import_receipt(scrape: &ScrapeResult) -> Option<String> {
    use crate::infra::app_advisory::fmt;
    let count = scrape.total_pages.to_string();
    if scrape.stopped { Some(fmt("import_stopped", &[("count", &count)])) }
    else if scrape.capped { Some(fmt("import_capped", &[("count", &count)])) }
    else { None }
}

/// Ends the import's row as cancelled when the import is dropped unfinished
/// (its folder closed under it), so the row does not wait out the panel's
/// quiet window.
struct CancelUnlessDone(std::sync::Arc<crate::tasks::TaskHandle>, bool);

impl Drop for CancelUnlessDone {
    fn drop(&mut self) {
        if !self.1 { self.0.cancelled(); }
    }
}

/// Runs an import as a top-level preview task with no title, the one wire the
/// progress panel draws unbidden with its message. The task's failure is the
/// panel's notice, so its error comes back `reported`. Takes a `TaskRegistry`
/// so tests can capture the wires. `name` is what the person chose, which for
/// a signed-in Ghost import is the site, not its private staging.
pub(crate) async fn run_import_with_registry(
    source: String,
    output_dir: String,
    options: ImportOptions,
    name: &str,
    registry: std::sync::Arc<crate::tasks::TaskRegistry>,
    window_id: crate::tasks::WindowId,
) -> Result<ScrapeResult, ImportError> {
    use crate::tasks::{TaskKind, TaskScope, TaskTone};

    let handle = std::sync::Arc::new(registry.spawn(window_id, TaskScope::Preview, TaskKind::Import, TaskTone::Ambient));
    handle.progress(None, Some(import_progress_message(name, 0, None)));
    let mut unfinished = CancelUnlessDone(handle.clone(), false);
    let _stoppable = running::Running::new(handle.id, options.cancel.clone());
    let ticks = (handle.clone(), name.to_owned());
    let output_dir = std::path::PathBuf::from(output_dir);
    let result = engine::import_source(&source, &output_dir, options, move |tick| {
        ticks.0.progress(None, Some(import_progress_message(&ticks.1, tick.pages_scraped, tick.pages_total)));
    })
    .await
    .map(|imported| imported.scrape);
    unfinished.1 = true;

    match result {
        // The door words the result from the counts the command returns.
        Ok(scrape) => {
            handle.succeeded(import_receipt(&scrape));
            Ok(scrape)
        }
        Err(message) => {
            handle.failed(message.clone(), /*recoverable=*/ false);
            Err(ImportError { message, reported: true })
        }
    }
}

#[cfg(test)]
#[path = "scrape_tests.rs"]
mod tests;
