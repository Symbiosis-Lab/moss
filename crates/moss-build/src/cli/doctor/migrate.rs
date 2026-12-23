//! `moss migrate` — rewrite what `moss doctor --surface` finds, with the
//! author's say-so.
//!
//! Nothing is written without `--apply`; a run without it prints the change
//! as a diff. With `--apply`, a version of the site is saved first, as
//! `moss versions --save` does, so `moss versions --restore` undoes the run.
//! Only frontmatter lines the change names are touched (see
//! `moss_core::frontmatter::edit_fields`).
//!
//! Two kinds of rewrite, told apart by whether the site looks different after:
//!
//! - A rewrite that should change nothing a reader sees runs on its own, and
//!   only once the site has been built from a scratch copy with and without
//!   it to the same output. Today that is a `translationKey` the page's path
//!   already implies (`translation_keys.rs`).
//! - Lifting a classed div into a declared field (`--lift`, `lift.rs`)
//!   changes the page on purpose — moss draws the field instead — so it is
//!   asked for one class at a time and never runs on its own. So is moving
//!   an import's source address out of `syndicated:` into `origin:`
//!   (`--import-sources`, `import_sources.rs`): the page stops showing it as
//!   a copy.
//!
//! The run without `--lift` also undoes what a release changed on purpose,
//! so the site keeps the look it had: `series: true` where a folder's order
//! alone drew previous and next links (`series.rs`), and bare `:::` lines that
//! close nothing deleted (`stray_fences.rs`). It writes a block opener in the
//! form that replaced it (`old_forms.rs`), which builds the same, and the older
//! spellings of the ordering field (`weight:`, `sort: weight`) as `order`
//! (`order.rs`), which builds the same, and gives a country map without
//! `shapes:` the borders moss drew while it carried its own (`borders.rs`).

use std::path::{Path, PathBuf};

use crate::vault_root::{resolve_input, VaultRoot};

mod borders;
mod import_sources;
mod landscape;
mod lift;
mod list;
mod old_forms;
mod order;
mod properties;
mod series;
mod stray_fences;
mod translation_keys;

/// One file's text before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Site-relative path with forward slashes.
    pub path: String,
    pub before: String,
    pub after: String,
}

/// A page left as written, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: String,
    /// The line the reason is about, when there is one.
    pub line: Option<usize>,
    pub reason: String,
}

const CONFIG: &str = ".moss/config.toml";

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    folder: Option<String>,
    apply: bool,
    json: bool,
    list: bool,
    properties: bool,
    lift: Option<String>,
    field: Option<String>,
    place: Option<String>,
    import_sources: Option<String>,
}

/// What a usage error prints, as the command's other errors do.
fn usage_error(message: &str, json: bool) -> i32 {
    if json {
        println!("{}", serde_json::json!({ "error": message }));
    } else {
        eprintln!("error: {message}\n\n{}", usage());
    }
    2
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |flag: &str| it.next().filter(|v| !v.starts_with("--")).cloned().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--apply" => out.apply = true,
            "--json" => out.json = true,
            "--properties" => out.properties = true,
            "--list" => out.list = true,
            "--lift" => out.lift = Some(value("--lift")?.trim_start_matches('.').to_string()),
            "--as" => out.field = Some(value("--as")?),
            "--place" => out.place = Some(value("--place")?),
            "--import-sources" => out.import_sources = Some(value("--import-sources")?),
            "--dry-run" => return Err("unknown flag --dry-run: without --apply, moss migrate writes nothing".to_string()),
            flag if flag.starts_with('-') => return Err(format!("unknown flag {flag}")),
            folder if out.folder.is_none() => out.folder = Some(folder.to_string()),
            extra => return Err(format!("unexpected argument {extra}")),
        }
    }
    if out.properties && (out.list || out.lift.is_some() || out.import_sources.is_some()) {
        return Err("--properties takes only a folder, --apply and --json".to_string());
    }
    if out.list && (out.apply || out.lift.is_some() || out.field.is_some() || out.place.is_some() || out.import_sources.is_some()) {
        return Err("--list is a run of its own, with only a folder and --json".to_string());
    }
    if out.lift.is_some() != out.field.is_some() {
        return Err("--lift <class> and --as <field> go together".to_string());
    }
    if out.place.is_some() && out.lift.is_none() {
        return Err("--place goes with --lift".to_string());
    }
    if out.import_sources.is_some() && (out.lift.is_some() || out.field.is_some() || out.place.is_some()) {
        return Err("--import-sources is a run of its own, without --lift, --as or --place".to_string());
    }
    if out.lift.is_some() && out.place.is_none() {
        return Err("--lift needs --place: where moss draws the field (eyebrow, subtitle, key-figure or facts), or none to keep it in the frontmatter only".to_string());
    }
    Ok(out)
}

/// The command's forms, as `moss describe` lists them and `--help` prints them.
pub(crate) const ARGS: &str = "[<folder>] [--apply] [--json] | [<folder>] --properties [--apply] [--json] | [<folder>] --list [--json] | [<folder>] --lift <class> --as <field> --place <place> [--apply] [--json] | [<folder>] --import-sources <list.json> [--apply] [--json]";

fn usage() -> String {
    let forms: Vec<String> = ARGS.split(" | ").map(|form| format!("moss migrate {form}")).collect();
    format!("Usage: {}\n\n{}", forms.join("\n       "), HELP)
}

const HELP: &str = "Rewrites what `moss doctor --surface` finds. Without --apply it prints the
change as a diff and writes nothing; with --apply it saves a version of the
site first (undo with `moss versions --restore`), then writes.

--properties converts only [fields] and [terms] in .moss/config.toml into
[properties] and [types]. The converted site requires moss 0.15.35 or later.

--list prints the retired names the folder still uses (today, in the theme's
style.css): each with its id, how many times it appears, the release that
retired it and what replaces it, or that nothing does. It reads files only.

With no rewrite selected, it removes a `translationKey` that the page's path already
implies, and only when building the site with and without it gives the same
output.

It compares the built site only: the scratch builds run the site's plugins as
a build does, but a tool that reads translationKey from the files themselves is
not checked, and a page renamed later pairs by key and not by path.

It keeps what moss 0.15.30 changed on purpose looking as it did: a folder
ordered by order: or a sort: list, whose home page sets no series:, gets
`series: true`, so its pages keep their previous and next links; and a bare
`:::` line that closes nothing is deleted (it once turned the paragraph above
it into a definition list).

It also gives a place-typed kind without one `landscape = \"detail\"` and
copies moss's place-map pack into .moss/maps/, so the site's maps stay as they
are once moss stops carrying the pack.

A country map without `shapes:` gets the borders moss drew while it carried its
own: they are downloaded once from moss's public repository into .moss/maps/,
and `shapes:` names them. Offline, that page is left as written.

--lift <class> --as <field> moves each `::: {.class}` div holding one paragraph
of plain text into the page's frontmatter as <field>, declares <field> in
.moss/config.toml if it is not, and lists the pages it left as written.
--place says where moss draws the field instead: eyebrow, subtitle, key-figure
or facts, or none to keep it in the frontmatter only. It sets the field's place
for the whole site, so none also removes a place the field already has.

--import-sources <list.json> reads a JSON array of addresses a page was
imported from. Imports made before `origin:` existed wrote that address into
`syndicated:`, so moss treats it as a copy. Each page whose
`syndicated:` holds one listed address gets it as `origin:` instead; its
other entries stay. A page is left as written when it already names a
different origin, holds two listed addresses, shares one with another page,
or when moss itself posted a copy to that address.";

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", usage());
        return 0;
    }
    let json = args.iter().any(|a| a == "--json");
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(e) => return usage_error(&e, json),
    };
    let folder = args.folder.as_ref().map_or_else(|| std::env::current_dir().unwrap_or_default(), resolve_input);
    if !folder.join(".moss").is_dir() {
        return fail(&format!("not a moss site (no .moss folder): {}", folder.display()), args.json);
    }
    if let Err(msg) = crate::cli::site_guard::guard_cli_open(&folder.to_string_lossy(), "migrate") {
        return fail(&msg, args.json);
    }
    if args.list {
        return match list::found(&folder) {
            Ok(found) => {
                if args.json {
                    println!("{}", list::to_json(&found));
                } else {
                    print!("{}", list::to_text(&found));
                }
                0
            }
            Err(e) => fail(&e, args.json),
        };
    }
    match migrate(&folder, &args) {
        Ok(report) => {
            if args.json {
                println!("{}", report.to_json());
            } else {
                print!("{}", report.to_text());
            }
            0
        }
        Err(e) => fail(&e, args.json),
    }
}

fn fail(message: &str, json: bool) -> i32 {
    if json {
        println!("{}", serde_json::json!({ "error": message }));
    } else {
        eprintln!("error: {message}");
    }
    1
}

/// Whether the rewrites were checked against a build, and how it came out.
#[derive(Debug, PartialEq, Eq)]
enum Check {
    /// Lifts change the page on purpose; nothing to compare.
    NotNeeded,
    SameOutput,
    DifferentOutput,
}

#[derive(Debug)]
struct Report {
    changes: Vec<FileChange>,
    skipped: Vec<Skipped>,
    notes: Vec<String>,
    check: Check,
    /// The version saved before writing, when `--apply` wrote.
    saved: Option<String>,
    applied: bool,
    /// moss's place-map pack is (to be) copied into `.moss/maps/`.
    pack: bool,
    /// Files of borders (to be) written into `.moss/maps/`, with their bytes once fetched.
    borders: Vec<(&'static borders::Borders, Vec<u8>)>,
}

fn migrate(folder: &Path, args: &Args) -> Result<Report, String> {
    migrate_with(folder, args, &borders::download)
}

fn migrate_with(folder: &Path, args: &Args, fetch: borders::Fetch) -> Result<Report, String> {
    let mut report = plan(folder, args, args.apply.then_some(fetch))?;
    if !(args.apply && report.writable()) {
        return Ok(report);
    }
    let root = VaultRoot::resolve(folder);
    let label = match (&args.lift, &args.import_sources) {
        (Some(class), _) => format!("Before moss migrate --lift .{class}"),
        (None, Some(_)) => "Before moss migrate --import-sources".to_string(),
        (None, None) => "Before moss migrate".to_string(),
    };
    let (id, _) = crate::deploy::history::cli::save_version(&root, Some(label)).map_err(|e| format!("{e} — nothing was changed"))?;
    let store = crate::deploy::history::HistoryStore::in_vault(folder);
    for change in &report.changes {
        let new_file = change.before.is_empty() && !folder.join(&change.path).exists();
        if new_file {
            continue;
        }
        match store.read_version(&id, &change.path) {
            Ok(kept) if kept == change.before.as_bytes() => {}
            Ok(_) => return Err(format!("version {id} holds a different {} — nothing was changed", change.path)),
            Err(e) => return Err(format!("version {id} cannot give back {}: {e} — nothing was changed", change.path)),
        }
    }
    report.saved = Some(id);
    borders::install(folder, &report.borders).map_err(|e| format!("the borders could not be written into .moss/maps/: {e} — no page was changed"))?;
    write_all(folder, &mut report.changes, &mut report.skipped);
    if report.pack {
        let stored = crate::infra::packs::get(crate::infra::packs::Pack::PlaceMap).map_err(|e| e.to_string());
        match stored.and_then(|stored| crate::build::place_map::install_landscape(&crate::moss_paths::MossPaths::new(folder), stored).map_err(|e| e.to_string())) {
            Ok(wrote) => report.pack = wrote,
            Err(e) => {
                report.pack = false;
                report.skipped.push(Skipped { path: ".moss/maps/".to_string(), line: None, reason: format!("could not be written: {e}") });
            }
        }
    }
    report.applied = true;
    Ok(report)
}

/// What a run would change, without writing anything. `fetch` is what gets a
/// missing file of borders, when the run is to write it.
fn plan(folder: &Path, args: &Args, fetch: Option<borders::Fetch>) -> Result<Report, String> {
    let config_text = match std::fs::read_to_string(folder.join(CONFIG)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("could not read {CONFIG}: {e}")),
    };

    if args.properties {
        let after = properties::plan(&config_text).map_err(|reason| format!("{CONFIG}: {reason} — nothing was changed"))?;
        let changes = after.map(|after| FileChange { path: CONFIG.to_string(), before: config_text, after }).into_iter().collect();
        return Ok(Report { changes, skipped: vec![], notes: vec![], check: Check::NotNeeded, saved: None, applied: false, pack: false, borders: vec![] });
    }
    let pages: Vec<(String, String)> = super::markdown_files(folder)
        .into_iter()
        .filter_map(|p| Some((super::surface::site_relative(folder, &p), std::fs::read_to_string(&p).ok()?)))
        .collect();
    if let Some(list) = &args.import_sources {
        return plan_import_sources(folder, &pages, list);
    }
    let mut notes = Vec::new();
    let mut border_files = Vec::new();
    let (changes, skipped, check) = match (&args.lift, &args.field) {
        (Some(class), Some(field)) => {
            let config = crate::config::ConfigFile::parse(&config_text)?;
            if crate::build::terms::declared_name_list_fields(&config).contains(field) {
                return Err(format!("Cannot lift text into `{field}` because it supplies names for listing pages"));
            }
            let (decls, _) = config.field_decls();
            let place = match args.place.as_deref().ok_or("--lift needs --place")? {
                "none" => None,
                name => Some(moss_core::fields::parse_place(name).ok_or_else(|| {
                    format!("unknown place \"{name}\"; one of: {}, none", moss_core::fields::place_names().join(", "))
                })?),
            };
            let lang = crate::build::site_config::get_site_lang(&folder.to_string_lossy()).ok().flatten();
            let lang = crate::i18n::Language::from_code(lang.as_deref().unwrap_or("en")).unwrap_or(crate::i18n::Language::En);
            let format = moss_core::fields::PageFormat {
                lang: lang.as_bcp47_attr(),
                decimal: moss_core::fields::text::decimal_mark(lang),
            };
            let request = lift::LiftRequest { class, field, place };
            let plan = lift::plan(&request, &pages, &config_text, &decls, format)?;
            if plan.unstyled > 0 {
                notes.push(format!(
                    "On {} the div was wholly in italics or bold; the value drops it, so set the style on [data-field=\"{field}\"] in the theme.",
                    if plan.unstyled == 1 { "1 page".to_string() } else { format!("{} pages", plan.unstyled) }
                ));
            }
            let mut changes = plan.pages;
            if let Some(after) = plan.config {
                changes.push(FileChange { path: CONFIG.to_string(), before: config_text.clone(), after });
            }
            if !changes.is_empty() && theme_mentions(folder, class) {
                notes.push(format!(
                    "The theme still styles .{class}. Once the pages no longer carry it, restyle the field with [data-field=\"{field}\"]; `moss doctor --surface` lists rules that match nothing."
                ));
            }
            (changes, plan.skipped, Check::NotNeeded)
        }
        _ => {
            let (mut changes, mut skipped) = translation_keys::redundant(&pages);
            // Only a page that orders a folder can unlink one, so this must cover every
            // input of `linked_by_order`: an order, a sort, or a cascade carrying either.
            let orders = pages.iter().any(|(_, text)| {
                let fm = moss_core::frontmatter::typed(text);
                fm.order.is_some() || fm.sort.is_some() || fm.cascade.is_some()
            });
            let scratch = if orders || !changes.is_empty() { Some(ScratchBuild::of(folder)?) } else { None };
            let check = match &scratch {
                Some(scratch) if !changes.is_empty() => {
                    if scratch.builds_the_same_with(&changes)? { Check::SameOutput } else { Check::DifferentOutput }
                }
                _ => Check::NotNeeded,
            };
            if check == Check::DifferentOutput {
                changes.clear();
                notes.push("Removing the translationKey lines the paths already imply would change the built site, so they stay as written.".to_string());
            } else if !changes.is_empty() {
                notes.push("A tool that reads translationKey from the files themselves is not part of this check, and a page renamed later pairs by key and not by path.".to_string());
            }
            let (series, series_skipped) = series::plan(&texts_after(&pages, &changes), scratch.as_ref().map_or(&[], |s| s.before.unlinked_folders()));
            if !series.is_empty() {
                notes.push("`series: true` links the pages of these folders to the previous and next page, as moss did before 0.15.30; write `series: false` where the pages are not read in order.".to_string());
            }
            fold(&mut changes, series);
            skipped.extend(series_skipped);
            let fences = stray_fences::plan(&texts_after(&pages, &changes));
            fold(&mut changes, fences);
            let openers = old_forms::plan(&texts_after(&pages, &changes));
            fold(&mut changes, openers);
            let (order, order_skipped) = order::plan(&texts_after(&pages, &changes));
            fold(&mut changes, order);
            skipped.extend(order_skipped);
            let maps = borders::plan(folder, &texts_after(&pages, &changes), fetch);
            fold(&mut changes, maps.changes);
            skipped.extend(maps.skipped);
            notes.extend(maps.files.iter().map(|(file, _)| format!("Adds {}.", file.describe())));
            border_files = maps.files;
            (changes, skipped, check)
        }
    };

    let mut report = Report { changes, skipped, notes, check, saved: None, applied: false, pack: false, borders: border_files };
    if args.lift.is_none() {
        let landscape_config = landscape::plan(&config_text)?;
        let order_config = order::plan_config(landscape_config.as_deref().unwrap_or(&config_text))?.or(landscape_config);
        let scroll_config = order::plan_header_scroll(order_config.as_deref().unwrap_or(&config_text))?.or(order_config);
        let new_config = order::plan_publish_source(scroll_config.as_deref().unwrap_or(&config_text))?.or(scroll_config);
        report.pack = landscape::needs_pack(folder, new_config.as_deref().unwrap_or(&config_text));
        if let Some(after) = new_config {
            report.changes.push(FileChange { path: CONFIG.to_string(), before: config_text, after });
        }
        if report.pack {
            report.notes.push("Copies moss's place-map pack into .moss/maps/.".to_string());
        }
    }
    // A rule may rewrite a file to the text it already had; that is no change.
    report.changes.retain(|c| c.before != c.after);
    Ok(report)
}

/// `pages` with each text a planned change leaves.
fn texts_after(pages: &[(String, String)], changes: &[FileChange]) -> Vec<(String, String)> {
    pages
        .iter()
        .map(|(path, text)| (path.clone(), changes.iter().find(|c| &c.path == path).map_or_else(|| text.clone(), |c| c.after.clone())))
        .collect()
}

/// Fold `more`, planned on [`texts_after`] `changes`, into `changes`: one change per file.
fn fold(changes: &mut Vec<FileChange>, more: Vec<FileChange>) {
    for change in more {
        match changes.iter_mut().find(|c| c.path == change.path) {
            Some(earlier) => earlier.after = change.after,
            None => changes.push(change),
        }
    }
}

fn plan_import_sources(folder: &Path, pages: &[(String, String)], list: &str) -> Result<Report, String> {
    let plan = import_sources::plan(pages, &import_sources::load(list)?, &import_sources::copy_addresses(folder));
    let notes = if plan.unmatched.is_empty() { Vec::new() } else { vec![format!("No page's syndicated: holds {}.", plan.unmatched.join(", "))] };
    Ok(Report { changes: plan.changes, skipped: plan.skipped, notes, check: Check::NotNeeded, saved: None, applied: false, pack: false, borders: Vec::new() })
}

/// Write every change whose file still holds the text it was planned from,
/// the config first. A file that changed in the meantime, or that cannot be
/// written, is left as it was and listed as skipped; `changes` keeps what
/// was written.
fn write_all(folder: &Path, changes: &mut Vec<FileChange>, skipped: &mut Vec<Skipped>) {
    changes.sort_by_key(|c| c.path != CONFIG);
    let mut written = Vec::new();
    for change in changes.drain(..) {
        let path = folder.join(&change.path);
        let now = std::fs::read_to_string(&path).unwrap_or_default();
        if now != change.before {
            skipped.push(Skipped { path: change.path, line: None, reason: "the file changed while moss was working".to_string() });
            continue;
        }
        let write = || {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // allow:raw_write the author's source file, rewritten at their request
            std::fs::write(&path, &change.after)
        };
        match write() {
            Ok(()) => written.push(change),
            Err(e) => skipped.push(Skipped { path: change.path, line: None, reason: format!("could not be written: {e}") }),
        }
    }
    *changes = written;
}

/// A scratch copy of the site and its build as it is, which every rule reads
/// the build's decisions from without writing in the folder.
struct ScratchBuild {
    dir: tempfile::TempDir,
    root: VaultRoot,
    before: crate::build::manifest::SealedManifest,
}

impl ScratchBuild {
    fn of(folder: &Path) -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|e| format!("could not make a scratch copy: {e}"))?;
        copy_site(folder, dir.path())?;
        let root = VaultRoot::resolve(dir.path());
        let before = headless_build_sealed(&root).map_err(|e| format!("could not build the scratch copy as it is: {e}"))?;
        Ok(ScratchBuild { dir, root, before })
    }

    /// Whether the copy builds to the same output with `changes` written.
    fn builds_the_same_with(&self, changes: &[FileChange]) -> Result<bool, String> {
        for change in changes {
            // allow:raw_write a scratch copy in the system temp folder
            std::fs::write(self.dir.path().join(&change.path), &change.after).map_err(|e| format!("could not write the scratch copy: {e}"))?;
        }
        let after = headless_build_sealed(&self.root).map_err(|e| format!("could not build the scratch copy with the changes: {e}"))?;
        Ok(after.generation_id() == self.before.generation_id())
    }
}

/// A real headless build of `root` and the manifest it sealed, with the setup
/// a fresh CLI process owes first: the headless logger, the plugin admission
/// check, and a runtime of its own.
pub(super) fn headless_build_sealed(root: &VaultRoot) -> Result<crate::build::manifest::SealedManifest, String> {
    crate::build::cli_output::install_headless_logger();
    crate::plugins::install::registry_client::enforce::install_headless_for_running_app(false);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("failed to start runtime: {e}"))?;
    // The copy's own notes and progress are not the author's to read here; errors still show.
    let _quiet = crate::build::cli_output::quiet();
    let level = log::max_level();
    log::set_max_level(log::LevelFilter::Error);
    let sealed = runtime.block_on(crate::deploy::one_shot::build_sealed_now(root));
    log::set_max_level(level);
    sealed
}

/// The site's files, without its build output, version history and git
/// store. A symlink is copied as a symlink.
fn copy_site(from: &Path, to: &Path) -> Result<(), String> {
    let skip = |rel: &Path| [".git", ".moss/build.nosync", ".moss/build", ".moss/history"].iter().any(|s| rel == Path::new(s));
    for entry in walkdir::WalkDir::new(from).into_iter().filter_entry(|e| !skip(e.path().strip_prefix(from).unwrap_or(e.path()))) {
        let entry = entry.map_err(|e| format!("could not copy the site: {e}"))?;
        let dest: PathBuf = to.join(entry.path().strip_prefix(from).unwrap_or(entry.path()));
        let result = if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest)
        } else if entry.file_type().is_file() {
            // allow:raw_write a scratch copy in the system temp folder
            std::fs::copy(entry.path(), &dest).map(|_| ())
        } else if entry.path_is_symlink() {
            copy_symlink(entry.path(), &dest)
        } else {
            Ok(())
        };
        result.map_err(|e| format!("could not copy {} to a scratch folder: {e}", entry.path().display()))?;
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(link: &Path, dest: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(link)?, dest)
}

#[cfg(not(unix))]
fn copy_symlink(link: &Path, dest: &Path) -> std::io::Result<()> {
    // allow:raw_write a scratch copy in the system temp folder
    std::fs::copy(link, dest).map(|_| ())
}

fn theme_mentions(folder: &Path, class: &str) -> bool {
    walkdir::WalkDir::new(folder.join(".moss").join("theme"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("css"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .any(|css| crate::cli::describe::css_query::mentions(&css, &format!(".{class}")))
}

impl Report {
    fn writable(&self) -> bool {
        !self.changes.is_empty() || self.pack
    }

    fn to_text(&self) -> String {
        let mut out = String::new();
        for change in &self.changes {
            out.push_str(&format!("--- {0}\n+++ {0}\n{1}", change.path, diff(&change.before, &change.after)));
        }
        if !self.skipped.is_empty() {
            out.push_str("\nLeft as written:\n");
            for s in &self.skipped {
                let loc = s.line.map_or_else(|| s.path.clone(), |line| format!("{}:{line}", s.path));
                out.push_str(&format!("  {loc}  {}\n", s.reason));
            }
        }
        for note in &self.notes {
            out.push_str(&format!("\n{note}\n"));
        }
        let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
        out.push('\n');
        out.push_str(&match (&self.saved, self.changes.len() + usize::from(self.pack) + self.borders.len(), &self.check) {
            (_, 0, _) if self.skipped.is_empty() && self.notes.is_empty() => "Nothing to rewrite.\n".to_string(),
            (Some(id), n, _) if self.applied => format!(
                "Wrote {}. A version of the site from before was saved as {id}; undo with `moss versions --restore --at {id} --yes`.\n",
                files(n)
            ),
            (_, 0, _) => "Nothing to rewrite.\n".to_string(),
            (_, n, check) => format!(
                "{}This would write {}. Nothing was written; run again with --apply to write it.\n",
                if *check == Check::SameOutput { "The site builds to the same output with these changes. " } else { "" },
                files(n)
            ),
        });
        out
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "changes": self.changes.iter().map(|c| serde_json::json!({ "path": c.path, "diff": diff(&c.before, &c.after) })).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(|s| serde_json::json!({ "path": s.path, "line": s.line, "reason": s.reason })).collect::<Vec<_>>(),
            "notes": self.notes,
            "same_output": match self.check { Check::NotNeeded => serde_json::Value::Null, Check::SameOutput => true.into(), Check::DifferentOutput => false.into() },
            "applied": self.applied,
            "pack": self.pack,
            "borders": self.borders.iter().map(|(file, _)| serde_json::json!({ "path": file.path(), "from": file.url() })).collect::<Vec<_>>(),
            "saved_version": self.saved,
        })
    }
}

/// Above this many cells, the differing middle of a diff is shown whole as
/// removed and added rather than matched line by line.
const MAX_DIFF_CELLS: usize = 4_000_000;

/// A line diff of `before` and `after` in unified-diff hunks with one line of
/// context.
fn diff(before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    if a == b {
        return if before == after { String::new() } else { "@@ line endings or the final newline change @@\n".to_string() };
    }
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    // Longest common subsequence of the differing middle; all zeros when it is too large to match.
    let matched = (am.len() + 1) * (bm.len() + 1) <= MAX_DIFF_CELLS;
    let mut lcs = vec![vec![0u32; if matched { bm.len() + 1 } else { 1 }]; if matched { am.len() + 1 } else { 1 }];
    if matched {
        for i in (0..am.len()).rev() {
            for j in (0..bm.len()).rev() {
                lcs[i][j] = if am[i] == bm[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
            }
        }
    }
    let at = |i: usize, j: usize| if matched { lcs[i][j] } else { 0 };
    // (old line, tag, text), the tag ' ', '-' or '+'.
    let mut ops: Vec<(usize, char, &str)> = a[..prefix].iter().enumerate().map(|(i, l)| (i, ' ', *l)).collect();
    let (mut i, mut j) = (0, 0);
    while i < am.len() || j < bm.len() {
        if matched && i < am.len() && j < bm.len() && am[i] == bm[j] {
            ops.push((prefix + i, ' ', am[i]));
            i += 1;
            j += 1;
        } else if j < bm.len() && (i == am.len() || at(i, j + 1) > at(i + 1, j)) {
            ops.push((prefix + i, '+', bm[j]));
            j += 1;
        } else {
            ops.push((prefix + i, '-', am[i]));
            i += 1;
        }
    }
    ops.extend(a[a.len() - suffix..].iter().enumerate().map(|(k, l)| (a.len() - suffix + k, ' ', *l)));

    let changed: Vec<usize> = ops.iter().enumerate().filter(|(_, op)| op.1 != ' ').map(|(k, _)| k).collect();
    let mut out = String::new();
    let mut k = 0;
    while k < changed.len() {
        let from = changed[k].saturating_sub(1);
        let mut to = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= to + 3 {
            k += 1;
            to = changed[k];
        }
        let to = (to + 1).min(ops.len() - 1);
        out.push_str(&format!("@@ line {} @@\n", ops[from].0 + 1));
        for op in &ops[from..=to] {
            out.push_str(&format!("{}{}\n", op.1, op.2));
        }
        k += 1;
    }
    out
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
