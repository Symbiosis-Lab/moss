//! The engine's command table: every command a moss UI sends to the engine,
//! written once as a typed function.
//!
//! A command is `async fn(&dyn CommandHost, Args) -> Result<Out, String>`,
//! where `Args` is a camelCase struct, the same JSON object every transport
//! carries. Transports (the HTTP carrier, an in-process host) differ only in
//! the [`CommandHost`] they supply, never in the command body.
//!
//! The three tiers below are the trust classes a transport may expose:
//! public reads, reads that need the session credential, and writes. A
//! command is in exactly one.

use std::future::Future;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::editor::resolve::asset_resolver::EditorScope;
use crate::build::scan::path_collision::logical_path;
use crate::types::events::MossEvent;
use rename_undo::RenameUndoStore;

pub mod derivations;
pub mod fields;
pub mod files;
pub mod lists;
pub mod reads;
pub mod rename_undo;
pub mod templates;
pub mod versions;

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "commands/save_tests.rs"]
mod save_tests;

/// What a command needs from whoever runs it.
pub trait CommandHost: Send + Sync {
    /// The open folder.
    fn root(&self) -> &Path;

    /// The folder every caller path is confined to; `None` only while no
    /// folder is open, when the tiers run nothing but [`RUN_WITHOUT_FOLDER`].
    fn folder(&self) -> Option<&Path> {
        Some(self.root())
    }

    /// Whether caller paths into the folder's `.moss/` are refused. moss keeps
    /// its own state there (the carrier token, the site's signing key, build
    /// output), which a caller over the network must never reach.
    fn refuses_moss_dir(&self) -> bool {
        false
    }

    fn scope(&self) -> EditorScope {
        EditorScope::Site
    }

    fn rename_undo(&self) -> &RenameUndoStore;

    /// The publish dates the folder's tree walks have read, kept between walks.
    fn publish_dates(&self) -> &crate::editor::filesystem::PublishDateMemo;

    /// Root-relative page moves a command is about to make, for a host whose
    /// watcher would otherwise read them as a delete and a create.
    fn announce_moves(&self, _pairs: &[(String, String)]) {}

    /// Moves announced by [`Self::announce_moves`] that did not happen.
    fn withdraw_moves(&self, _pairs: &[(String, String)]) {}

    /// A command changed the folder's files. The host asks the folder's
    /// rebuild worker for the build the watcher's event would ask for
    /// (`ops::watch::hand_off` does exactly that), never builds inline, and
    /// does nothing when no worker runs. A change of no file is told too;
    /// `ops::watch::request_for` answers none for it.
    /// Required, so a host with its own rebuild bookkeeping cannot skip it by
    /// accident.
    fn changed(&self, change: Change<'_>);

    /// The schema the editor checks frontmatter against. A host with a live
    /// plugin runtime answers from it; the default reads a site's installed
    /// plugins and config from disk, and a loose document gets the built-in one.
    fn editor_schema(&self) -> moss_core::schema::ContentSchema {
        match self.scope() {
            EditorScope::Site => crate::editor::validation::schema_on_disk(self.root()),
            EditorScope::Folder => crate::editor::validation::compose_schema(&[], &Default::default()),
        }
    }

    /// Where the preview is serving the folder's current build from.
    fn served_dir(&self) -> PathBuf;

    /// The loopback origin of the preview server of that build (`http://localhost:8080`), read live; `None` while none runs.
    fn preview_origin(&self) -> Option<String>;

    /// Tell the folder's listeners what a command did.
    fn publish(&self, event: &MossEvent);

    /// Run the write `save_editor_content` makes to `file_path`, for a host
    /// that shows saving as a status of its own. `save` may panic; a host that
    /// holds state across it catches the unwind.
    fn saving(
        &self,
        _file_path: &str,
        save: &mut dyn FnMut() -> Result<crate::editor::content::SaveResult, String>,
    ) -> Result<crate::editor::content::SaveResult, String> {
        save()
    }
}

/// Commands that read only the file they are given, so a host may run them
/// with no folder open.
pub const RUN_WITHOUT_FOLDER: &[&str] = &["scan_shortcodes", "parse_frontmatter", "get_file_info", "compute_heading_state"];

/// Run `cmd` from whichever tier holds it, for an in-process host whose caller
/// is moss's own UI and so passes every trust class. `None` when no tier does.
pub async fn dispatch(host: &dyn CommandHost, cmd: &str, args: Value) -> Option<CommandResult> {
    if public_read::COMMANDS.contains(&cmd) {
        public_read::dispatch(host, cmd, args).await
    } else if session_read::COMMANDS.contains(&cmd) {
        session_read::dispatch(host, cmd, args).await
    } else {
        write::dispatch(host, cmd, args).await
    }
}

/// A path a caller names. Its only way to a real path is [`resolve`], so no
/// command and no host can skip the confinement.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize, specta::Type)]
#[serde(transparent)]
pub struct VaultPath(String);

impl VaultPath {
    /// The path as the caller wrote it, for messages and path arithmetic
    /// that never touches the filesystem.
    pub fn as_written(&self) -> &str {
        &self.0
    }
}

impl From<&str> for VaultPath {
    fn from(s: &str) -> Self {
        VaultPath(s.to_string())
    }
}

impl From<String> for VaultPath {
    fn from(s: String) -> Self {
        VaultPath(s)
    }
}

/// A caller's path as a real one. With a folder open, a relative path joins
/// onto it and [`crate::vault::fs::validate_entry_path`] refuses `..` segments
/// and symlinks out of it; a path that does not exist yet (a rename target)
/// travels as written. With none open, only the commands that read the file
/// they are given run, and the path is taken as given.
pub(crate) fn resolve(host: &dyn CommandHost, path: &VaultPath) -> Result<PathBuf, String> {
    resolve_unless(host, path, crate::build::scan::classify::is_moss_internal)
}

/// [`resolve`] for the commands that open and save one document, which an
/// access list is. Commands that move, copy or delete a file use [`resolve`]:
/// a list is renamed and deleted by name, where the pages it is for are checked.
pub(crate) fn resolve_document(host: &dyn CommandHost, path: &VaultPath) -> Result<PathBuf, String> {
    use crate::{build::scan::classify::is_moss_internal, config::lists::is_list_file};
    resolve_unless(host, path, |relative| is_moss_internal(relative) && !is_list_file(relative))
}

fn resolve_unless(host: &dyn CommandHost, path: &VaultPath, refused: fn(&Path) -> bool) -> Result<PathBuf, String> {
    let Some(root) = host.folder() else {
        return Ok(PathBuf::from(path.as_written()));
    };
    let joined = root.join(path.as_written());
    let lexical = crate::vault::fs::validate_entry_path(root, &joined.to_string_lossy())?;
    let resolved = lexical.canonicalize().unwrap_or(lexical);
    if host.refuses_moss_dir() {
        refuse_where(root, &resolved, path.as_written(), refused)?;
    }
    Ok(resolved)
}

/// Refuses `path` when it lies in moss's own files.
pub(crate) fn refuse_moss_internal(root: &Path, path: &Path, as_written: &str) -> Result<(), String> {
    refuse_where(root, path, as_written, crate::build::scan::classify::is_moss_internal)
}

/// Judges `path` on where it really leads: a symlinked folder is followed even
/// for a file not created yet.
fn refuse_where(root: &Path, path: &Path, as_written: &str, refused: fn(&Path) -> bool) -> Result<(), String> {
    let canonical = crate::vault::fs::canonicalize_allowing_missing(root, path)?;
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let relative = canonical.strip_prefix(&canonical_root).unwrap_or(&canonical);
    if refused(relative) {
        return Err(format!("'{as_written}' is one of moss's own files"));
    }
    Ok(())
}

fn lossy(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The open folder when it is a site; a loose document's folder is not one, so
/// a command that answers with site facts (URLs, terms, roles) refuses there.
fn site_root(host: &dyn CommandHost) -> Result<&Path, String> {
    match host.scope() {
        EditorScope::Site => Ok(host.root()),
        EditorScope::Folder => Err(crate::vault::paths::NO_PROJECT_OPEN.to_string()),
    }
}

/// The site root and `path` relative to it. A host may resolve to the
/// canonical spelling of a symlinked root, so both spellings are tried.
fn site_relative<'h>(host: &'h dyn CommandHost, path: &VaultPath) -> Result<(&'h Path, String), String> {
    let root = site_root(host)?;
    let abs = resolve(host, path)?;
    let rel = abs
        .strip_prefix(root.canonicalize().as_deref().unwrap_or(root))
        .or_else(|_| abs.strip_prefix(root))
        .map_err(|_| format!("File '{}' is not inside project '{}'", path.as_written(), root.display()))?;
    Ok((root, logical_path(rel)))
}

/// A change to the folder's files that a command made itself.
#[derive(Debug, Clone, Copy)]
pub enum Change<'a> {
    /// File moves, root-relative `(old, new)`. The pages among them were
    /// announced with [`CommandHost::announce_moves`].
    Moved(&'a [(String, String)]),
    /// New files, absolute.
    Created(&'a [String]),
    /// A file the editor saved, absolute.
    Wrote(&'a Path),
}

impl Change<'_> {
    /// The change in a log line's words.
    pub fn what(&self) -> &'static str {
        match self {
            Change::Moved(_) => "move",
            Change::Created(_) => "new file",
            Change::Wrote(_) => "save",
        }
    }
}

/// Run `apply` with the page moves among `moves` announced to the host first
/// and withdrawn if it fails. Once made, every move is told to the host: a
/// picture a page names by file name alone moves without a page being rewritten.
fn with_moves_announced<T>(
    host: &dyn CommandHost,
    moves: &[(String, String)],
    apply: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let pairs = crate::editor::ref_scan::page_file_pairs(moves);
    host.announce_moves(&pairs);
    let out = apply();
    match out {
        Ok(_) => host.changed(Change::Moved(moves)),
        Err(_) => host.withdraw_moves(&pairs),
    }
    out
}

/// Run one command for an in-process host, with its arguments already typed.
/// A panic inside the command answers as an error, as it does on every path.
pub async fn call<'h, A, T, Fut>(
    host: &'h dyn CommandHost,
    command: impl FnOnce(&'h dyn CommandHost, A) -> Fut,
    args: A,
) -> Result<T, String>
where
    Fut: Future<Output = Result<T, String>> + 'h,
{
    let name = name_of(&command);
    contained(name, command(host, args)).await.and_then(|out| out)
}

/// A command function's own name, for messages.
fn name_of<F>(_: &F) -> &'static str {
    std::any::type_name::<F>().rsplit("::").next().unwrap_or("command")
}

/// The one panic boundary every path into a command goes through: a
/// panicking command answers as an error instead of unwinding into its host.
async fn contained<T>(name: &str, run: impl Future<Output = T>) -> Result<T, String> {
    use futures::FutureExt;
    std::panic::AssertUnwindSafe(run).catch_unwind().await.map_err(|payload| {
        let msg = crate::editor::content::panic_message_from_payload(&*payload);
        log::error!("Engine command `{name}` panicked: {msg}");
        format!("Internal error in `{name}`: {msg}")
    })
}

/// Why a command did not answer: its arguments did not parse (the caller's
/// fault) or the command itself failed.
#[derive(Debug)]
pub enum CommandError {
    BadArgs(String),
    Failed(String),
}

pub type CommandResult = Result<Value, CommandError>;

async fn run<'h, A, T, Fut>(
    host: &'h dyn CommandHost,
    args: Value,
    command: impl FnOnce(&'h dyn CommandHost, A) -> Fut,
) -> CommandResult
where
    A: DeserializeOwned,
    T: serde::Serialize,
    Fut: Future<Output = Result<T, String>> + 'h,
{
    // A command without arguments may be sent no body at all.
    let args = if args.is_null() { Value::Object(Default::default()) } else { args };
    let args: A = serde_json::from_value(args).map_err(|e| CommandError::BadArgs(e.to_string()))?;
    let out = call(host, command, args).await.map_err(CommandError::Failed)?;
    serde_json::to_value(out).map_err(|e| CommandError::Failed(format!("serialize result: {e}")))
}

macro_rules! tier {
    ($(#[$m:meta])* $tier:ident { $($cmd:ident => $f:path),+ $(,)? }) => {
        $(#[$m])*
        pub mod $tier {
            use super::*;

            pub const COMMANDS: &[&str] = &[$(stringify!($cmd)),+];

            /// `None` when `cmd` is not in this tier.
            pub async fn dispatch(host: &dyn CommandHost, cmd: &str, args: Value) -> Option<CommandResult> {
                if !COMMANDS.contains(&cmd) {
                    return None;
                }
                if host.folder().is_none() && !RUN_WITHOUT_FOLDER.contains(&cmd) {
                    return Some(Err(CommandError::Failed(crate::vault::paths::NO_PROJECT_OPEN.to_string())));
                }
                match cmd {
                    $(stringify!($cmd) => Some(run(host, args, $f).await),)+
                    _ => None,
                }
            }

            /// Parse `args` with `cmd`'s own argument type, running nothing.
            #[cfg(test)]
            pub(crate) fn parse(cmd: &str, args: Value) -> Option<Result<(), String>> {
                match cmd {
                    $(stringify!($cmd) => Some(parses_for(&$f, args)),)+
                    _ => None,
                }
            }

            /// This tier's name and each command with its argument and answer types.
            #[cfg(test)]
            pub(crate) fn signatures(types: &mut specta::TypeMap) -> (&'static str, Vec<Signature>) {
                let commands = vec![$({
                    let (args, out) = signature_of(&$f, types);
                    (stringify!($cmd), args, out)
                }),+];
                (stringify!($tier), commands)
            }
        }
    };
}

#[cfg(test)]
type Signature = (&'static str, specta::DataType, specta::DataType);

#[cfg(test)]
fn signature_of<'h, A: specta::Type, T: specta::Type, Fut>(
    _command: &impl FnOnce(&'h dyn CommandHost, A) -> Fut,
    types: &mut specta::TypeMap,
) -> (specta::DataType, specta::DataType)
where
    Fut: Future<Output = Result<T, String>> + 'h,
{
    (A::reference(types, &[]).inner, T::reference(types, &[]).inner)
}

#[cfg(test)]
fn parses_for<'h, A: DeserializeOwned, Fut>(
    _command: &impl FnOnce(&'h dyn CommandHost, A) -> Fut,
    args: Value,
) -> Result<(), String> {
    serde_json::from_value::<A>(args).map(|_| ()).map_err(|e| e.to_string())
}

tier! {
    /// Reads that expose nothing beyond what the published site shows.
    public_read {
        scan_shortcodes => reads::scan_shortcodes,
        editor_resolve_asset => reads::editor_resolve_asset,
        editor_resolve_references => reads::editor_resolve_references,
        set_image_width => reads::set_image_width,
        frame_area => reads::frame_area,
    }
}

tier! {
    /// Reads that expose the whole folder (its tree, every source's role, its
    /// history), so they need the session credential.
    session_read {
        editor_bootstrap => reads::editor_bootstrap,
        parse_frontmatter => reads::parse_frontmatter,
        list_directory => reads::list_directory,
        list_tree => reads::list_tree,
        get_file_info => reads::get_file_info,
        compute_heading_state => reads::compute_heading_state,
        describe_source_role => reads::describe_source_role,
        page_facts => reads::page_facts,
        page_comments => reads::page_comments,
        resolve_url_for_file => reads::resolve_url_for_file,
        built_page => reads::built_page,
        validate_content => reads::validate_content,
        get_publish_preflight => reads::get_publish_preflight,
        list_vault_terms => reads::list_vault_terms,
        get_cloud_unavailable_files => reads::get_cloud_unavailable_files,
        list_versions => versions::list_versions,
        read_version => versions::read_version,
        reveal_history_store => versions::reveal_history_store,
        resolve_attachment_dir => reads::resolve_attachment_dir,
        resolve_page_source => reads::resolve_page_source,
        editor_reference_card => reads::editor_reference_card,
        wikilink_completions => reads::wikilink_completions,
        asset_ref_for_path => reads::asset_ref_for_path,
        list_section_folders => reads::list_section_folders,
        resolve_url_for_folder => reads::resolve_url_for_folder,
        page_destination => files::page_destination,
        resolve_expected_url_for_file => reads::resolve_expected_url_for_file,
        resolve_asset_url_for_file => reads::resolve_asset_url_for_file,
        get_all_pages => reads::get_all_pages,
        read_source_text => reads::read_source_text,
        list_templates => templates::list_templates,
        site_languages => templates::site_languages,
        page_translations => templates::page_translations,
        derivation_state => derivations::derivation_state,
        read_lists => lists::read_lists,
        check_list => lists::check_list,
    }
}

tier! {
    /// Commands that write into the folder, and those that can fetch or run
    /// its plugins (a deriver), which no read may do.
    write {
        create_files => files::create_files,
        create_folder => files::create_folder,
        delete_entry => files::delete_entry,
        delete_entries => files::delete_entries,
        duplicate_entry => files::duplicate_entry,
        rename_entry_with_refs => files::rename_entry_with_refs,
        create_for_page => files::create_for_page,
        move_entries => files::move_entries,
        scan_references_for_delete => files::scan_references_for_delete,
        clean_references_and_delete => files::clean_references_and_delete,
        undo_rename => files::undo_rename,
        save_editor_content => files::save_editor_content,
        restore_version => versions::restore_version,
        save_version => versions::save_version,
        write_editor_file_binary => files::write_editor_file_binary,
        expand_derived => reads::expand_derived,
        set_folder_derivation => derivations::set_folder_derivation,
        declare_field => fields::declare_field,
        publish_copy_as_page => fields::publish_copy_as_page,
        create_list => lists::create_list,
        rename_list => lists::rename_list,
        delete_list => lists::delete_list,
        create_template => templates::create_template,
        rename_template => templates::rename_template,
        delete_template => templates::delete_template,
        set_template_folder => templates::set_template_folder,
        instantiate_template => templates::instantiate_template,
        create_translation => templates::create_translation,
    }
}

/// A command that takes no arguments. Extra keys a caller sends are ignored.
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct NoArgs {}
