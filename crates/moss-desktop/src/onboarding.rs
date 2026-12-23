//! Onboarding flows — Tauri command surface for the folder-mode cards
//! (Start writing, Starter, URL, Plugin).
//!
//!   - `onboarding_start_writing`: creates `<folder>/<folderName>.md` with a
//!     `home: true` frontmatter marker (idempotent — opens the existing file if
//!     already present) and returns its absolute path for the CM6 editor mount.
//!   - The Starter card's cards, posters, previews and "Use this starter"'s download
//!     live in [`starters`], the one owner of what each starter is doing;
//!     putting the downloaded site into the folder is `place_site`'s, here
//!     beside "Start writing", the other way an empty folder gets content.

pub mod starters;

use std::path::PathBuf;


// ── Start writing ──────────────────────────────────────────────────────────

/// Refuse a "Start writing" target moss should never scaffold into.
///
/// The command plants `home: true` site content into whatever folder it is
/// handed, and it is reachable over IPC with an arbitrary path — invoked
/// against the wrong one it silently seeds site scaffolding there (e.g.
/// a user's Google Drive root). The intended caller
/// (`folder-mode-handlers.ts`) only ever passes the OPEN folder's root, which
/// the open path has already built (so `.moss/` exists) and already ran the
/// nested-site guard over — so a legitimate call loses nothing here. Three
/// refusals, checked before any write:
///   - no `.moss/` at the folder: not an opened moss site, not ours to seed;
///   - a moss site nested below: two stacked roots is the nested-site
///     guard's question (`system::nested_site_guard`), never a silent write;
///   - a truncated scan: "cannot verify" never degrades to "verified clean".
fn guard_start_writing_root(folder: &std::path::Path) -> Result<(), String> {
    use moss_build::nested_roots::{owns_moss, scan_below, ScanLimits};
    if !owns_moss(folder) {
        return Err(format!(
            "onboarding: '{}' is not a moss site (no .moss/ directory) — open it in moss first",
            folder.display()
        ));
    }
    let home = dirs::home_dir();
    let report = scan_below(folder, home.as_deref(), &ScanLimits::default());
    if let Some(nested) = report.nested.first() {
        return Err(format!(
            "onboarding: '{}' contains a moss site of its own at '{}' — refusing to scaffold around it",
            folder.display(),
            nested.rel_path
        ));
    }
    if report.truncated {
        return Err(format!(
            "onboarding: '{}' is too large to check for nested moss sites ({} folders scanned) — refusing to scaffold",
            folder.display(),
            report.dirs_visited
        ));
    }
    Ok(())
}

/// Tauri command body for "Start writing".
///
/// Pure helper so the integration tests can call it without a Tauri runtime.
/// Creates `<folder>/<folderName>.md` with a `home: true` frontmatter marker
/// when missing; returns the absolute path (existing or just-created).
/// Idempotent — if the self-named file is already there we open it instead of
/// overwriting. Guarded: the
/// folder must be an existing moss vault root with nothing nested below it
/// (`guard_start_writing_root`) before a single byte is written.
pub fn start_writing_in(root: &crate::vault::paths::VaultRoot) -> Result<PathBuf, String> {
    let folder = root.path();
    if !folder.is_dir() {
        return Err(format!(
            "onboarding: folder does not exist: {}",
            folder.display()
        ));
    }
    guard_start_writing_root(folder)?;
    // `"index"` survives ONLY for the pathological `/` root: a dot-path
    // (`Path::new(".").file_name()` is `None`) must not fall back to
    // `index.md` where the folder's self-named home belongs.
    let name = root.name_opt().unwrap_or("index");
    let path = folder.join(format!("{name}.md"));
    if !path.exists() {
        std::fs::write(&path, "---\nhome: true\n---\n")
            .map_err(|e| format!("onboarding: failed to create {}: {}", path.display(), e))?;
    }
    Ok(path)
}

#[tauri::command]
#[specta::specta]
pub fn onboarding_start_writing(folder_path: String) -> Result<String, String> {
    let path = start_writing_in(&crate::vault::paths::VaultRoot::resolve(&folder_path))?;
    Ok(path.to_string_lossy().to_string())
}

// ── Use this starter: a starter's site into the empty folder ───────────────
//
// [`starters`] fetches the starter's source zip; this puts it in the folder.

/// A starter only goes into an empty folder. `.moss/`, other dotfiles and OS
/// metadata (`Icon\r`, `Thumbs.db`) do not count: the build ignores them too.
fn refuse_non_empty(folder: &std::path::Path) -> Result<(), String> {
    use moss_build::build::scan::classify::is_os_metadata_file;
    let entries = std::fs::read_dir(folder).map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
    match entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| !is_os_metadata_file(n)) {
        Some(name) => Err(format!("{} is not empty (it holds {name:?}); a starter goes only into an empty folder", folder.display())),
        None => Ok(()),
    }
}

/// Put the `site/` of the starter archive at `zip` into `folder`, which must
/// still be empty, and return its home file.
///
/// The archive unpacks into a staging directory inside `folder/.moss/` (the
/// same volume, so every move is a rename), then `site/`'s children move in
/// one by one, in name order. Nothing is ever overwritten: a name that
/// appeared in the folder meanwhile stops the moves, every move already made
/// is undone, and the folder is left as it was, `.moss/` included.
///
/// `.moss/` is the one name both sides have. The folder's holds what moss
/// wrote when it opened the folder (the generated `.gitignore`, build
/// output), and perhaps a config someone wrote by hand; the starter's holds
/// its config, theme and notes. The starter's are merged in. A file already
/// there with the same bytes as the starter's is dropped (it waits in staging
/// until the placement succeeds, so an undo can put it back); any other is
/// kept beside the starter's as `<name>.before-starter`, so nothing written
/// there is lost.
fn place_site(zip: &std::path::Path, folder: &std::path::Path, max_entries: usize, max_bytes: u64) -> Result<PathBuf, String> {
    let moss = folder.join(".moss");
    let made_moss = !moss.exists();
    std::fs::create_dir_all(&moss).map_err(|e| format!("cannot create {}: {e}", moss.display()))?;
    let staging = moss.join(staging_dir_name());
    let placed = moss_build::plugins::install::zip_extract::extract_zip_capped(zip, &staging, max_entries, max_bytes)
        .and_then(|()| {
            let site = staging.join("site");
            if !site.is_dir() {
                return Err("the starter has no site/ folder".to_string());
            }
            // Again, right before the moves: the download took a while.
            refuse_non_empty(folder)?;
            let mut moves = Moves { done: Vec::new(), displaced: staging.join("displaced") };
            let placed = moves
                .promote(&site, folder, false)
                .and_then(|n| if n == 0 { Err("the starter's site/ folder is empty".to_string()) } else { Ok(()) })
                .and_then(|()| moss_build::vault::deployment_state::forget_site(&folder.to_string_lossy()))
                .and_then(|()| home_file(folder).ok_or_else(|| "the starter has no home page".to_string()));
            if placed.is_err() {
                moves.undo();
            }
            placed
        });
    let _ = std::fs::remove_dir_all(&staging);
    if made_moss {
        // Only if empty: a starter that brought its own `.moss/` keeps it.
        let _ = std::fs::remove_dir(&moss);
    }
    placed
}

/// The folder's home file as the build elects it: a root `.md` marked
/// `home: true` first, then the filename rules.
fn home_file(folder: &std::path::Path) -> Option<PathBuf> {
    let names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let marked: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| n.to_ascii_lowercase().ends_with(".md"))
        .filter(|n| moss_build::build::scan::scan::file_has_home_marker(&folder.join(n)))
        .collect();
    let folder_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    moss_core::home::detect_home_file_in_folder_marked(&names, &folder_name, &marked).map(|n| folder.join(n))
}

/// A probably-unique staging directory name: nanosecond time plus the process
/// id, enough for "clicked twice within a nanosecond".
fn staging_dir_name() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("staging-{}-{}", std::process::id(), now)
}

/// The renames one placement made, oldest first, so a failure can undo them.
struct Moves {
    done: Vec<(PathBuf, PathBuf)>,
    /// Where a file in `.moss/` with the starter's own bytes waits while the starter's replaces it.
    displaced: PathBuf,
}

impl Moves {
    /// Move each child of `from` into `to` without overwriting, and return how
    /// many moved. `.moss/` merges (`merge` below it): a directory both sides
    /// have is merged, and a file already there is moved out of the way first,
    /// into staging when it matches the starter's, else beside it
    /// ([`kept_aside`]). Anywhere else a name already in `to` stops the moves.
    fn promote(&mut self, from: &std::path::Path, to: &std::path::Path, merge: bool) -> Result<usize, String> {
        let mut names: Vec<std::ffi::OsString> = std::fs::read_dir(from)
            .map_err(|e| format!("cannot read {}: {e}", from.display()))?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        names.sort();
        for name in &names {
            let (src, dst) = (from.join(name), to.join(name));
            let merge = merge || name == ".moss";
            if merge && dst.symlink_metadata().is_ok() {
                if src.is_dir() && dst.is_dir() {
                    self.promote(&src, &dst, true)?;
                    continue;
                }
                let aside = if same_bytes(&src, &dst) {
                    std::fs::create_dir_all(&self.displaced).map_err(|e| format!("cannot stage: {e}"))?;
                    self.displaced.join(self.done.len().to_string())
                } else {
                    kept_aside(&dst)
                };
                self.rename(&dst, &aside)?;
            }
            self.rename(&src, &dst)?;
        }
        Ok(names.len())
    }

    fn rename(&mut self, from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
        moss_build::platform::rename_exclusive(from, to).map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!("{} appeared in the folder; nothing was overwritten", to.display()),
            _ => format!("cannot move {} to {}: {e}", from.display(), to.display()),
        })?;
        self.done.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    /// Put everything back, newest move first.
    fn undo(&mut self) {
        for (from, to) in self.done.drain(..).rev() {
            if let Err(e) = std::fs::rename(&to, &from) {
                log::warn!("starter: could not move {} back to {}: {e}", to.display(), from.display());
            }
        }
    }
}

/// Whether `a` and `b` are both plain files with the same bytes.
fn same_bytes(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.symlink_metadata(), b.symlink_metadata()) {
        (Ok(x), Ok(y)) if x.is_file() && y.is_file() && x.len() == y.len() => {
            matches!((std::fs::read(a), std::fs::read(b)), (Ok(p), Ok(q)) if p == q)
        }
        _ => false,
    }
}

/// The first free name beside `path` to keep it under once a starter's file
/// takes its place: `<name>.before-starter`, then `<name>.before-starter-2`, ...
fn kept_aside(path: &std::path::Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| path.with_file_name(if n == 1 { format!("{name}.before-starter") } else { format!("{name}.before-starter-{n}") }))
        .find(|p| p.symlink_metadata().is_err())
        .expect("an unbounded range has a free name")
}

// ── URL: forwarded to scraper (the binding is in commands; just a re-export) ─

// `scrape_website` already exists and is registered in `lib.rs`. The
// frontend calls it directly from the URL-card handler; the only Rust
// change for the URL card is the PanelTask wrapping that lives entirely
// on the frontend side (subscribes to `scrape-progress` and translates
// to PanelTask events on the existing `TaskRegistry` via Tauri).

// ── Plugin drill-down: cross-webview routing ──────────────────────────────

/// Ask the app shell (main webview) to open the plugin catalog.
///
/// Tauri webviews are isolated `Window` instances. A `window.dispatchEvent`
/// from the editor webview's JS never reaches a listener in the main
/// webview: a `CustomEvent` sent that way is silently dropped.
/// The supported cross-webview path is `app.emit_to("main", …)`, mirrored
/// here on the typed bus via `MossEvent::OpenPluginsView`.
///
/// The frontend listener (`onMossEvent("OpenPluginsView", …)` in `app.ts`)
/// opens the settings modal at the `channels` section, on its channels.
///
/// Never `app.emit()` broadcast: the init IIFE runs in ALL webviews, so
/// use `emit_to()` only. We bypass `emit_moss_event`
/// (which calls `emit()` broadcast) and call `emit_to` directly with the
/// same `MOSS_EVENT_CHANNEL` constant.
#[tauri::command]
#[specta::specta]
pub fn open_plugins_view(
    app: tauri::AppHandle,
    folder_path: String,
) -> Result<(), String> {
    use tauri::Emitter;
    let event = crate::events::MossEvent::OpenPluginsView { folder_path };
    app.emit_to("main", crate::events::MOSS_EVENT_CHANNEL, &event)
        .map_err(|e| format!("emit_to(main) failed: {e}"))?;
    Ok(())
}

/// Ask the app shell to restore the editor in the action panel after a login
/// flow cancel/failure. Called by the matters plugin when `promptLogin()`
/// returns false on an import path (binding / prompt_login route). The shell
/// clears its onboarding latch and re-mounts the editor (empty-folder cards).
///
/// Routed via `emit_to("main", …)` — NOT broadcast. Same rationale as
/// `open_plugins_view` above: webview isolation prevents `emit()` from
/// reaching the main shell's listener.
#[tauri::command]
#[specta::specta]
pub fn return_to_editor(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    let event = crate::events::MossEvent::ReturnToEditor;
    app.emit_to("main", crate::events::MOSS_EVENT_CHANNEL, &event)
        .map_err(|e| format!("emit_to(main) failed: {e}"))?;
    Ok(())
}

// ── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "onboarding_tests.rs"]
mod tests;

