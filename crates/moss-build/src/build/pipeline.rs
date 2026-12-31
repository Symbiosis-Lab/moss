//! Build orchestration for static site generation.
//!
//! `run()` / `build()` is the single entry point for all build paths (CLI and
//! GUI). Behavioral differences between preview/build/watch/no-plugins live in
//! the `Config` passed in, never in branches here.
//!
//! ## Two-Phase Build
//!
//! **Blocking phase (~1s)**: scan, markdown→HTML, document setup (language,
//! slugs, navigation), HTML/CSS/JS emission, RSS/sitemap/robots.txt. It
//! completes before the browser opens; the user sees the page immediately.
//!
//! **Background phase (async)**: asset copying, video conversion, media
//! collection pages, hash persistence, and the seal/materialize step below.
//! Progress reaches the UI via `emit_tier2(PipelineEvent::BackgroundProgress)`.
//!
//! ## Zero-Flicker Staging → Generations
//!
//! There is no `site/` directory any more. A build writes annotated HTML
//! (`data-source-line` for editor↔preview scroll sync) into
//! `.moss/build.nosync/staging/`, and deployment-ready output lives in immutable
//! `.moss/build.nosync/generations/<id>/` directories behind the `current` symlink:
//!
//! 1. Build to `staging/`                    (server still serves `current`)
//! 2. Switch server pointer to `staging/`    (instant — preview shows new content)
//! 3. Seal + materialize to `generations/`   (`ship_phase` strips the
//!    `data-source-*` annotations from `.html` during this copy)
//! 4. Atomically swap the `current` symlink  (deployment-ready, zero-flicker)
//! 5. Sweep `staging/` of entries the sealed manifest no longer names
//!    (`sweep_staging`) — `staging/` itself is deliberately never deleted; it
//!    persists between rebuilds so mtime+size checks can skip unchanged
//!    bytes. A one-shot CLI build gets no next build to sweep on, so its exit
//!    path runs the same removal once, immediately, in its seal tail.
//!
//! The server rests on `staging/` (annotated) while a preview session is live;
//! `current` is always clean production HTML. Background workers write their
//! binary outputs (videos, images) into `staging_dir` only —
//! `materialize_and_promote` propagates the stage into the generation after
//! the seal, so there is no second destination to write during the build.
//!
//! ## File-Tree → Page-Tree Mapping
//!
//! All output paths must flow through `resolve_path_with_overrides()` (defined
//! in `page_map.rs`) before being used for disk writes, hash keys, or event paths.
//! This maps filesystem directory names to their url-overridden equivalents
//! (e.g., "视频/clip.mp4" → "video/clip.mp4").
//!
//! The mapping is carried from the blocking phase to the background phase via
//! `BackgroundContext::dir_overrides`. Each background function reads it:
//!
//! ```text
//! source_path (file-tree)
//!     │
//!     ├─ [read source]  →  use raw source_path (for fs::read, fs::copy SOURCE)
//!     │
//!     └─ [write output]  →  resolve_path_with_overrides()  →  mapped_path
//!                              ├── staging_dir.join(mapped)     // disk output
//!                              ├── hashes.video_outputs key     // stale cleanup
//!                              ├── AssetReady event path        // preview swap
//!                              └── AssetRegistry key            // placeholder lookup
//! ```

use crate::build::scan::path_collision::{logical_path, on_disk};
use crate::moss_paths::MossPaths;
use crate::build::enhance::ResolvedSlots;
use crate::{build::types::ParsedDocument, types::{content::{ProjectStructure, SiteHashes}, runtime::SiteDirectoryState, services::BuildServices}};
use std::fs;
use std::path::Path;

use super::media::pipeline::{
    compute_expected_dirs, copy_dir_recursive, stage_copy, stage_write,
    remove_stale_dirs, remove_stale_files, remove_stale_html,
};
use crate::build::background::BackgroundHandle;
use crate::build::render::generate_blocking_content_for_build;
use crate::build::manifest::PendingManifest;
use crate::build::outcome::BuildStopped;
use super::progress::PipelineEvent;
use crate::advisory::{Action, Advisory, Scope, Severity};
use super::image::dispatch_image_conversions;
use super::video::{cleanup_legacy_video_cache, dispatch_video_conversions};

/// Per-notebook synchronous I/O timeout (seconds).
///
/// Bounds how long any one notebook's blocking filesystem operations
/// (`fs::read_to_string`, `fs::copy`, `extract_asset_dependencies`) may stall
/// the build thread before the pipeline gives up and moves on. The default
/// (30s) is generous enough to allow Dropbox CloudStorage / iCloud
/// rehydration of a single moderate-sized .ipynb (~MBs), and tight enough
/// that one stuck file does not freeze the entire build. On timeout the
/// notebook is skipped and a warning is logged; the next rebuild retries.
///
/// Promoted to a module-level const so future work — e.g. a configurable
/// build-timeout setting or surfacing the timeout in a `PipelineEvent::Warning`
/// — has a single named knob to reach for. See investigation 2026-05-16
/// (a site's deploy stuck at "Generating pages... (1 / 2)") and the corresponding
/// arch review note recommending this lift.
const NOTEBOOK_IO_TIMEOUT_SECS: u64 = 30;

/// Heuristic detection: does this absolute path live under a known cloud-sync
/// mount?
///
/// Cloud-sync clients (Dropbox, OneDrive, Google Drive, iCloud) can block
/// synchronous I/O — `fs::read_to_string`, `fs::copy`, directory walks — for
/// arbitrary durations while reconciling state or rehydrating a dehydrated
/// (cloud-only) file. Builds whose source folder sits under one of these
/// mounts are at elevated risk of stalling; the notebook processing loop logs
/// a one-time warning when this returns `true` so a hung build's stderr makes
/// the cause obvious.
///
/// The check is a substring match — fast, no allocations beyond what `Path`
/// would do, and tolerant of how the user's home directory is spelled.
/// Patterns covered:
///
/// - `~/Library/CloudStorage/...` — consolidated macOS cloud-mount root,
///   post macOS 12.3 (Dropbox, OneDrive, Google Drive land here).
/// - `com~apple~CloudDocs` — iCloud Drive's filesystem name segment.
/// - `~/Dropbox`, `~/Dropbox (Personal/Work/etc)` — legacy pre-CloudStorage
///   Dropbox layout, still present on machines that never migrated.
/// - `/Volumes/GoogleDrive*` — Google Drive's File Stream mount on macOS
///   (pre-CloudStorage / for users still on the standalone client).
/// - `~/OneDrive*` — Windows-style OneDrive folder.
/// The prefix list itself now lives with the nested-root detector
/// (`crate::nested_roots`), which needs it crate-side; this stays the
/// app-tree spelling so 40+ call sites keep their import.
pub(crate) fn is_cloud_storage_path(source_path: &str) -> bool {
    crate::nested_roots::is_cloud_storage_path(source_path)
}

/// The extensions the home election can actually elect, mirroring
/// `moss_core::home::detect_home_file_in_folder`.
///
/// Deliberately *not* [`is_markdown_path`]. The two sets only overlap:
/// `.markdown`/`.mdown`/`.mkd` are pages but can never win the election, and
/// `index.pages`/`index.docx` win it at Priority 3 without being markdown at
/// all. Using the markdown set here let an evicted Pages home page through the
/// gate silently.
fn is_home_candidate_path(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "pages" | "docx" | "doc"))
}

/// Did this build publish a home page it made up?
///
/// **Not** `index.html.is_file()`. The render pass always writes one — the real
/// home document if it parsed, an auto-index of whatever pages were readable if
/// it did not, and the empty-folder onboarding artifact if nothing parsed at all
/// (`render/blocking.rs`: the `documents.is_empty()` →
/// `synthesize_empty_homepage` push, then the unconditional write). So the file's
/// presence answers "will the user see a 404", and that is not the question the
/// cloud gate asks. The question is whether what they see is *their* home page.
///
/// Both eviction forms reach this through `evicted_paths`, which is why the home
/// election is re-run here instead of read off `project_structure.homepage_file`:
///
/// - **Sonoma+** leaves the real name in the walk, so the scan already elected
///   the evicted file and `homepage_file` names it.
/// - **macOS 12–13** replaces the file with a hidden `.name.icloud` sibling, so
///   the real name never reached the scan at all and `homepage_file` names the
///   *runner-up* — a page the user never nominated as their home.
///
/// Re-running the election over (what the scan elected ∪ the evicted root
/// candidates) answers both with one rule: if a name that is still in the cloud
/// outranks what we published, the published home page is a substitute.
/// The last promoted generation may keep a requested page usable while a
/// newer attempt carries it forward. Its route must exist, not merely a
/// generation pointer for another page.
fn previous_route_present(
    requirement: &crate::system::folder_session::PreviewRequirement,
    previous: &crate::types::content::SiteHashes,
    current_dir: &Path,
    evidence: &std::collections::BTreeMap<String, super::cloud_ledger::InputEntry>,
) -> bool {
    use crate::system::folder_session::PreviewSource;
    let output = previous.files.keys()
        .find(|key| crate::build::served_path::served_address(key) == requirement.url_path);
    output.is_some_and(|key| {
        let source_matches = match &requirement.source {
            PreviewSource::File(source) => previous.source_to_output.get(source).is_some_and(|mapped| mapped == key),
            PreviewSource::Generated => !previous.source_to_output.values().any(|mapped| mapped == key),
            // The old route counts once this attempt's evidence proves its
            // mapped source. An old generated page can share this URL with a
            // newly authored source still in the cloud: the route alone
            // proves no owner.
            PreviewSource::Unresolved => matches!(
                crate::build::manifest::proven_unresolved_source(&previous.source_to_output, evidence, Some(key)),
                Some(PreviewSource::File(_))),
        };
        // `hashes.json` is advertised before materialization. A failed or
        // superseded promotion can leave it ahead of `current`, so verify the
        // immutable route's bytes before using that manifest as proof.
        let matches_current = previous.files.get(key).is_some_and(|entry| {
            let (mode, hash) = crate::types::content::parse_entry(entry);
            mode == crate::types::content::MODE_FILE && std::fs::read(current_dir.join(key))
                .is_ok_and(|bytes| format!("{:016x}", xxhash_rust::xxh3::xxh3_64(&bytes)) == hash)
        });
        source_matches && matches_current
            // `current` holds shipped bytes, which the root transform leaves as
            // they are. Under a mount its references carry the prefix, so this
            // answers no and the preview waits for the stage instead.
            && crate::build::manifest::required_page_outputs_present(&previous.files, key, current_dir, &Default::default())
    })
}

/// Promote the current page and shared configuration before background work.
/// The renderer's later reads can promote newly discovered transclusions.
fn request_preview_inputs(
    root: &Path,
    requirement: Option<&crate::system::folder_session::PreviewRequirement>,
) {
    use crate::system::folder_session::PreviewSource;
    if let Some(crate::system::folder_session::PreviewRequirement { source: PreviewSource::File(source), .. }) = requirement {
        let focused = on_disk(root, source);
        if crate::build::icloud::is_still_in_the_cloud(&focused) {
            crate::build::cloud_readiness::request_download_foreground(&focused);
        }
    }
    for shared in [root.join(".moss/config.toml"), root.join(".moss/places.toml"), root.join(".moss/theme/style.css"), root.join(".moss/theme/script.js")] {
        if crate::build::icloud::is_still_in_the_cloud(&shared) {
            crate::build::cloud_readiness::request_download_foreground(&shared);
        }
    }
}

fn emit_initial_build_complete(services: Option<&BuildServices>, site_path: Option<&Path>) {
    let (Some(svc), Some(site_path)) = (services, site_path) else {
        return;
    };
    svc.reporter.stage_ready(site_path);
}

fn home_page_is_a_substitute(project_structure: &ProjectStructure, folder_path: &str) -> bool {
    let root = Path::new(folder_path);

    // The user said which page is home, and that page is here and published.
    // Nothing in the cloud can outrank an explicit marker — it beats every
    // filename rule in `detect_home_file_in_folder_marked` — so re-running the
    // filename election below would only let an evicted also-ran displace a home
    // page that is entirely fine. Reading the marker costs a bounded head read
    // of a file this build just rendered, so it is already local.
    if let Some(elected) = project_structure.homepage_file.as_deref() {
        if crate::build::scan::scan::file_has_home_marker(&on_disk(root, elected)) {
            return false;
        }
    }

    // Root-level home candidates only. A nested page can never win the home
    // election, and an evicted image or video is not a reason to tell the user
    // their site has not arrived.
    let evicted_root: Vec<String> = project_structure
        .evicted_paths
        .iter()
        .filter(|p| is_home_candidate_path(p))
        .filter_map(|p| p.strip_prefix(root).ok())
        .map(logical_path)
        .filter(|rel| !rel.contains('/'))
        .collect();
    if evicted_root.is_empty() {
        return false;
    }

    let mut candidates: Vec<&str> = evicted_root.iter().map(|s| s.as_str()).collect();
    if let Some(elected) = project_structure.homepage_file.as_deref() {
        candidates.push(elected);
    }
    let folder_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    // Filename rules only. The one marker that can be read was already honoured
    // by the short-circuit at the top; an evicted file cannot be read for its
    // own marker, so there is nothing further to consult here.
    moss_core::home::detect_home_file_in_folder(&candidates, &folder_name)
        .is_some_and(|winner| evicted_root.iter().any(|e| e == winner))
}

/// Read a notebook for its title / manifest entry, distinguishing "not there"
/// from "not down yet".
///
/// Both callers previously used a bare `.ok()`, which silently produced a
/// viewer with no title and a JupyterLite manifest missing the notebook — a
/// degraded page with nothing anywhere recording why, and no download asked
/// for, so it stayed degraded until the user happened to touch the file.
/// Asking is what makes it self-healing: the supervisor sees the arrival and
/// rebuilds.
fn read_notebook_sibling(source: &std::path::Path, evidence: &super::cloud_ledger::InputEvidence) -> Option<String> {
    evidence.require(source, super::cloud_ledger::InputRole::PageContent);
    if crate::build::icloud::is_evicted(source) {
        evidence.pending(source);
        crate::build::cloud_readiness::request_download(source);
        crate::build::cli_output::log_note!("notebook {} is still in the cloud — building without it", source.display());
        return None;
    }
    match fs::read_to_string(source) {
        Ok(text) => {
            evidence.read_bytes(source, text.as_bytes());
            Some(text)
        },
        Err(e) if crate::build::icloud::is_offline_not_absent(source, &e) => {
            evidence.pending(source);
            crate::build::cloud_readiness::request_download(source);
            crate::build::cli_output::log_note!("notebook {} is unreadable but not gone — building without it", source.display());
            None
        }
        Err(e) => {
            if crate::build::icloud::is_definitely_absent(source, &e) {
                evidence.absent(source);
            } else {
                evidence.read_error(source, e.to_string());
            }
            None
        },
    }
}

/// One output moss wrote during notebook processing, and the hash of the bytes
/// it wrote — the digest `PendingManifest::register` would have computed.
///
/// The `ServedPath` rather than a `String` is the point: the producer already
/// knows whether it wrote a verbatim third-party JupyterLite asset or a
/// slug-normalized page, so carrying the constructed type forward means the
/// registration site never has to guess it back from a `jupyter/` prefix.
type NotebookReceipt = (crate::build::served_path::ServedPath, String);

/// Process notebook files in the background: download JupyterLite assets if not
/// cached, copy them to the output, and generate viewer HTML pages.
///
/// Follows the same pattern as `run_video_conversion()`:
/// - Runs after the preview opens (background phase)
/// - Emits progress events for the UI
///
/// # JupyterLite Lazy Download
///
/// JupyterLite (~20MB WASM + JS + CSS) is only downloaded when notebooks are
/// first encountered. Once cached at `~/.moss/assets/jupyterlite-<archive-digest>/content/`, subsequent
/// builds reuse the cached copy. This is triggered here (not during scan) so
/// the scan phase stays fast and network-free.
///
/// # Output Layout
///
/// ```text
/// <output>/
///   jupyter/           ← JupyterLite assets (shared across all notebooks)
///     notebooks/       ← Notebook viewer interface
///     lab/             ← Full JupyterLab interface
///     ...
///   notebooks/
///     analysis.ipynb   ← Original notebook (for JupyterLite to load)
///     analysis.html    ← Viewer page with JupyterLite iframe
/// ```
fn run_notebook_processing(
    services: Option<&BuildServices>,
    notebook_files: &[crate::types::content::FileInfo],
    source_path: &str,
    staging_dir: &std::path::Path,
    cancel_flag: Option<&std::sync::atomic::AtomicBool>,
    evidence: &super::cloud_ledger::InputEvidence,
    robots_tag: Option<String>,
    color_scheme: crate::build::page::color_scheme::ColorScheme,
    dir_overrides: &std::collections::HashMap<String, String>,
    file_policy: &crate::build::scan::members::FilePolicy,
) -> Vec<NotebookReceipt> {
    use crate::build::assets::asset_resolver::resolve_asset_directory;
    use crate::build::notebook::{collect_notebooks, generate_contents_manifest, generate_viewer_html_with_content, jupyterlite_asset_config, patch_jupyterlite_config, CONTENTS_ALL_JSON_FILE};

    let items = collect_notebooks(notebook_files);
    if items.is_empty() {
        return Vec::new();
    }
    // Register before any asset-resolution fallback can leave the function.
    // A skipped notebook must remain an unresolved input of this attempt.
    for item in &items {
        evidence.require(&std::path::Path::new(source_path).join(&item.source_path), super::cloud_ledger::InputRole::PageContent);
    }

    // (Pre-Track A this called `svc.notebook_cancellation.start_new_conversion()`
    // to clear the legacy AtomicBool flag at the start of each batch. The
    // flag is gone — folder-switch cancel now flows through
    // `FolderSession::cancel`, and the bridge in the caller seeds a fresh
    // local AtomicBool per call. No reset needed.)

    // Check cancellation before starting (cancel_flag is bridged from
    // FolderSession::cancel; only fires if the session was already cancelled
    // before this batch began).
    if cancel_flag.map_or(false, |f| f.load(std::sync::atomic::Ordering::SeqCst)) {
        log::info!("Notebook processing cancelled before start");
        return Vec::new();
    }

    let total = items.len() as u32;
    let reporter = services.map_or(crate::build::ports::reporter::discarding(), |s| s.reporter.as_ref());
    // `map_or(true, …)`, not `reporter.is_terminal()`: no services at all is
    // also headless, and `discarding()` cannot say so — see `HeadlessReporter`.
    let is_headless = services.map_or(true, |s| s.reporter.is_terminal());

    if is_headless {
        crate::cli_eprintln!("Processing {} notebook(s)...", total);
    }

    // Step 1: Resolve JupyterLite assets (download if not cached)
    let config = jupyterlite_asset_config();

    // Progress callback for download (emit events for GUI)
    let progress_callback: Option<Box<crate::build::assets::download::DownloadProgress>> = services
        .map(|svc| svc.reporter.clone())
        .filter(|r| r.shell_listening())
        .map(|reporter| {
            let f: Box<crate::build::assets::download::DownloadProgress> =
                Box::new(move |bytes_downloaded: u64, total_bytes: Option<u64>| {
                    reporter.download_progress("jupyterlite", bytes_downloaded, total_bytes);
                });
            f
        });

    // Check cancellation before potentially slow download
    if cancel_flag.map_or(false, |f| f.load(std::sync::atomic::Ordering::SeqCst)) {
        log::info!("Notebook processing cancelled before JupyterLite download");
        return Vec::new();
    }

    let jl_assets = match resolve_asset_directory(
        &config,
        progress_callback.as_deref(),
    ) {
        Ok(path) => path,
        Err(e) => {
            log::info!("JupyterLite assets not available: {}. Notebooks will be copied without viewer.", e);
            if is_headless {
                crate::cli_eprintln!("Warning: JupyterLite not available: {}", e);
            }
            // Fallback: copy .ipynb files as-is without JupyterLite
            let mut fallback_paths = Vec::new();
            for item in &items {
                let source = on_disk(std::path::Path::new(source_path), &item.source_path);
                // .unwrap(): source_path comes from the notebook scanner which
                // produces relative paths under the source folder — known valid.
                let out_path = crate::build::served_path::ServedPath::from_source(&item.source_path).unwrap();
                match stage_copy(&source, &out_path, staging_dir) {
                    Ok(hash) => {
                        // Hash the bytes actually copied into staging using
                        // the same source-evidence hash as other notebook reads.
                        match std::fs::read(staging_dir.join(out_path.as_str())) {
                            Ok(bytes) if crate::build::assets::paths::compute_binary_hash(&bytes) == hash =>
                                evidence.read_bytes(&source, &bytes),
                            Ok(_) => evidence.read_error(&source, "notebook changed during copy".into()),
                            Err(e) => evidence.read_error(&source, e.to_string()),
                        }
                        fallback_paths.push((out_path, hash));
                    }
                    Err(e) => {
                        evidence.read_error(&source, e.clone());
                        log::info!("Failed to copy notebook {}: {}", item.source_path, e);
                    }
                }
            }
            return fallback_paths;
        }
    };

    // Step 2: Copy JupyterLite assets to output/jupyter/
    // IMPORTANT: Must happen BEFORE creating jupyter/files/ subdirectory,
    // otherwise the existence check sees the partial directory and skips the copy.
    let jupyter_output = staging_dir.join("jupyter");
    let mut bundle_receipts = match copy_dir_recursive(&jl_assets, &jupyter_output) {
        Ok(receipts) => receipts,
        Err(e) => {
            log::info!("Failed to copy JupyterLite assets: {}", e);
            return Vec::new();
        }
    };
    log::info!("Copied JupyterLite assets to {}", jupyter_output.display());

    // Point the bundle at /jupyter/ (its shipped "./" resolves against the
    // page, not JupyterLite's root) and at the contents index written below.
    //
    // Read the SOURCE bundle, not the copy in the stage. Reading the staged
    // copy back was an `if let Ok`, so a cloud-evicted destination silently
    // skipped the rewrite and shipped a JupyterLite whose baseUrl still said
    // "./" — a broken viewer, reported as a successful build.
    let jl_config = jupyter_output.join("jupyter-lite.json");
    if let Ok(config_str) = fs::read_to_string(jl_assets.join("jupyter-lite.json")) {
        if let Some(json) = patch_jupyterlite_config(&config_str) {
            if crate::build::io_utils::write_output(&jl_config, json.as_bytes()).is_ok() {
                // This build rewrote the file the bundle copy had just placed,
                // so its receipt replaces the one `copy_dir_recursive` returned.
                let rewritten = crate::build::assets::paths::compute_binary_hash(json.as_bytes());
                if let Some(slot) = bundle_receipts
                    .iter_mut()
                    .find(|(rel, _)| rel == "jupyter-lite.json")
                {
                    slot.1 = rewritten;
                }
            }
        }
    }

    // Step 3: Process each notebook
    // Notebooks are copied to two locations:
    // 1. Their natural path in the output (e.g., /resources/analysis.ipynb) — for direct access
    // 2. /jupyter/files/<filename> — where JupyterLite looks for notebook files
    let jupyter_files_dir = staging_dir.join("jupyter").join("files");
    let _ = crate::build::io_utils::create_output_dir_all(&jupyter_files_dir);

    // The manifest lists what moss wrote, and only that. Every entry here is a
    // receipt from a write this build performed — never a walk of the
    // destination, which laundered whatever a sync client had left in
    // `staging/jupyter/` into the manifest as moss's own output.
    let mut generated_paths: Vec<NotebookReceipt> = bundle_receipts
        .into_iter()
        .map(|(rel, hash)| {
            (
                crate::build::served_path::ServedPath::for_jupyterlite_asset(
                    std::path::Path::new(&format!("jupyter/{rel}")),
                ),
                hash,
            )
        })
        .collect();

    // Detect cloud-storage paths (see `is_cloud_storage_path`). Logged once
    // before the loop so a hung build's `moss build` stderr makes the cause
    // obvious.
    let is_cloud_storage = is_cloud_storage_path(source_path);
    if is_cloud_storage && !items.is_empty() {
        log::info!(
            "Notebook processing on cloud-storage path ({} items): {}. \
             Synchronous I/O may block if the cloud-sync client (Dropbox/\
             OneDrive/Google Drive/iCloud) is reconciling or files are \
             dehydrated. Watch for the per-notebook progress events below \
             to identify any file that hangs.",
            items.len(),
            source_path
        );
    }

    // Per-notebook I/O outcome — exactly one of three states. Carries enough
    // for the caller to (a) decide whether to continue accumulating
    // `generated_paths` and (b) surface a user-visible warning when the
    // build silently skipped a file.
    enum IoOutcome {
        /// Worker thread returned successfully.
        Done(Vec<NotebookReceipt>),
        /// Worker thread returned an error (e.g. `fs::copy` failed because
        /// the cloud-sync client deleted the file out from under us).
        Errored(String),
        /// Worker thread is still running after the timeout. The notebook
        /// is skipped on this build; the next rebuild retries.
        TimedOut,
    }

    // Per-notebook I/O timeout: cloud-storage paths (Dropbox CloudStorage,
    // iCloud) can stall `fs::read_to_string` and `fs::copy` indefinitely
    // while the sync client hydrates a file, which would otherwise freeze the
    // whole build on one notebook.
    fn with_io_timeout<F>(item_path: &str, f: F) -> IoOutcome
    where
        F: FnOnce() -> Result<Vec<NotebookReceipt>, String> + Send + 'static,
    {
        let budget = std::time::Duration::from_secs(NOTEBOOK_IO_TIMEOUT_SECS);
        match crate::system::deadline::wait_at_most(budget, f) {
            Some(Ok(paths)) => IoOutcome::Done(paths),
            Some(Err(e)) => {
                log::info!(
                    "[notebook] I/O for '{}' returned an error: {}; continuing",
                    item_path, e
                );
                IoOutcome::Errored(e)
            }
            None => {
                crate::build::cli_output::log_note!(
                    "[notebook] I/O for '{}' timed out after {}s. Likely cloud-storage \
                     dehydration (Dropbox CloudStorage / iCloud). The notebook is \
                     skipped on this build; the next rebuild will retry. Worker \
                     thread is detached and will exit when the OS unblocks.",
                    item_path, NOTEBOOK_IO_TIMEOUT_SECS
                );
                IoOutcome::TimedOut
            }
        }
    }

    for (i, item) in items.iter().enumerate() {
        // Check cancellation before each notebook
        if cancel_flag.map_or(false, |f| f.load(std::sync::atomic::Ordering::SeqCst)) {
            log::info!("Notebook processing cancelled after {}/{} notebooks", i, total);
            break;
        }

        // Emit a START-of-iteration progress event so the UI advances *before*
        // any I/O fires. Without this, a hang inside `dual_copy` or
        // `fs::read_to_string` (common when the source is on Dropbox FUSE or
        // similar dehydration-prone cloud storage) leaves the progress panel
        // frozen on the *previous* notebook's "done" message with no
        // indication of which file is stuck. See investigation 2026-05-16
        // (a site's deploy stuck at "Generating pages... (1 / 2)").
        reporter.report(&PipelineEvent::BackgroundProgress {
            task: "notebooks".to_string(),
            current: i as u32,
            total,
            message: crate::infra::app_advisory::fmt("processing_notebook", &[("n", &(i + 1).to_string()), ("total", &total.to_string()), ("name", &item.source_path)]),
            completed: false,
            advisories: vec![],
        });

        // Per-notebook I/O is wrapped in `with_io_timeout` so a stuck
        // syscall (Dropbox FUSE, iCloud rehydration) bounds the build's
        // wait. The closure captures owned PathBuf clones of the
        // staging/canonical dirs because the detached worker thread may
        // outlive this iteration's borrow.
        let source = on_disk(std::path::Path::new(source_path), &item.source_path);
        let item_source_path = item.source_path.clone();
        let staging_owned = staging_dir.to_path_buf();
        let evidence_for_copy = evidence.clone();
        let robots_tag = robots_tag.clone();
        let Ok(ipynb_out) = crate::build::notebook::copy_path(&item.source_path, dir_overrides) else { continue };
        let Ok(viewer_relative) = crate::build::notebook::viewer_of(ipynb_out.as_str()) else { continue };
        let notebook_paths = with_io_timeout(&item.source_path, move || {
            let mut produced = Vec::new();
            let hash = stage_copy(&source, &ipynb_out, &staging_owned)
                .map_err(|e| format!("Failed to copy notebook: {}", e))?;
            produced.push((ipynb_out, hash));

            // Also copy to /jupyter/files/ so JupyterLite can load it
            let notebook_filename = std::path::Path::new(&item_source_path)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| item_source_path.clone());
            let jl_files_path = crate::build::served_path::ServedPath::from_source(
                &format!("jupyter/files/{}", notebook_filename),
            ).unwrap();
            // Best-effort, as before — but a copy that failed now leaves no
            // receipt, so the manifest cannot promise a file that is not there.
            if let Ok(hash) = stage_copy(&source, &jl_files_path, &staging_owned) {
                produced.push((jl_files_path, hash));
            }

            // Generate viewer HTML alongside the .ipynb.
            // Read notebook content to extract title from metadata or first heading.
            let notebook_content = read_notebook_sibling(&source, &evidence_for_copy);
            let viewer_html = generate_viewer_html_with_content(
                &notebook_filename,
                "/jupyter",
                notebook_content.as_deref(),
                robots_tag.as_deref(),
                color_scheme,
            );
            match stage_write(&viewer_html, &viewer_relative, &staging_owned) {
                Ok(hash) => produced.push((viewer_relative, hash)),
                Err(e) => log::info!("Failed to write viewer HTML: {}", e),
            }
            Ok(produced)
        });
        match notebook_paths {
            IoOutcome::Done(paths) => generated_paths.extend(paths),
            IoOutcome::TimedOut => {
                // The detached reader may succeed after this build has already
                // skipped its receipts. Keep that late success from clearing
                // the exact attempt's unresolved-input evidence.
                evidence.read_error(&std::path::Path::new(source_path).join(&item.source_path), "notebook processing timed out".into());
                // Surface the skip to the UI as a warning attached to the
                // notebooks progress channel. Without this, the user sees a
                // notebook silently skipped (the log line is invisible from
                // the app) and assumes the build succeeded fully. The
                // BackgroundProgress event's `warnings` array is consumed by
                // the frontend's toast surface, so the user gets one toast
                // per timed-out notebook with the filename to investigate.
                reporter.report(&PipelineEvent::BackgroundProgress {
                    task: "notebooks".to_string(),
                    current: (i + 1) as u32,
                    total,
                    message: crate::infra::app_advisory::fmt("skipped_notebook", &[("n", &(i + 1).to_string()), ("total", &total.to_string()), ("secs", &NOTEBOOK_IO_TIMEOUT_SECS.to_string()), ("name", &item.source_path)]),
                    completed: i + 1 == items.len(),
                    advisories: vec![Advisory::for_source(
                        Scope::File,
                        Severity::ShippedDegraded,
                        &item.source_path,
                        crate::infra::app_advisory::fmt("notebook_skip_advisory", &[("secs", &NOTEBOOK_IO_TIMEOUT_SECS.to_string())]),
                        Action::None,
                    )],
                });
                continue;
            }
            IoOutcome::Errored(_) => {
                evidence.read_error(&std::path::Path::new(source_path).join(&item.source_path), "notebook processing failed".into());
                // Error already logged inside with_io_timeout. Don't surface
                // as a UI warning yet — errored I/O is often transient (file
                // deleted mid-build by cloud-sync) and noisy to toast. Future
                // work could distinguish "errored once" from "errored across
                // consecutive builds" and toast only the latter.
                continue;
            }
        }

        if is_headless {
            crate::cli_eprintln!("[{}/{}] Done: {}", i + 1, total, item.source_path);
        }

        // Emit progress
        reporter.report(&PipelineEvent::BackgroundProgress {
            task: "notebooks".to_string(),
            current: (i + 1) as u32,
            total,
            message: crate::infra::app_advisory::fmt("processing_notebook_short", &[("n", &(i + 1).to_string()), ("total", &total.to_string())]),
            completed: i + 1 == items.len(),
            advisories: vec![],
        });
    }

    // Step 3.5: Copy sibling data files to /jupyter/files/
    // Allows notebooks to load data via pd.read_csv('data.csv') or np.loadtxt('data.csv').
    // Data files are any non-.ipynb, non-.md files in the same directory as a notebook.
    let mut data_filenames: Vec<String> = Vec::new();
    {
        let mut seen_dirs = std::collections::HashSet::new();
        for item in &items {
            let source_file = on_disk(std::path::Path::new(source_path), &item.source_path);
            if let Some(parent) = source_file.parent() {
                if seen_dirs.insert(parent.to_path_buf()) {
                    if let Ok(entries) = fs::read_dir(parent) {
                        for entry in entries.filter_map(|e| e.ok()) {
                            let path = entry.path();
                            if !path.is_file() { continue; }
                            let ext = path.extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            // Skip notebooks, markdown, and hidden files (.DS_Store, .gitignore, etc.)
                            if ext == "ipynb" || crate::build::scan::classify::is_page_source(&ext) { continue; }
                            if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                                if fname.starts_with('.') { continue; }
                                // A notebook reads the files everyone may.
                                let rel = std::path::Path::new(&item.source_path).with_file_name(fname);
                                if !crate::build::scan::members::file_access(file_policy, &crate::build::scan::path_collision::logical_path(&rel)).is_public() {
                                    crate::build::cli_output::log_note!("{} cannot read {fname}, which is for members: anyone can open the files a notebook reads.", item.source_path);
                                    continue;
                                }
                                // .unwrap(): hardcoded prefix "jupyter/files/" + fname from disk — known valid.
                                let jl_path = crate::build::served_path::ServedPath::from_source(
                                    &format!("jupyter/files/{}", fname),
                                ).unwrap();
                                if let Ok(hash) = stage_copy(&path, &jl_path, staging_dir) {
                                    generated_paths.push((jl_path, hash));
                                    data_filenames.push(fname.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Step 4: Generate JupyterLite contents manifest (api/contents/all.json)
    // Without this, JupyterLite cannot discover notebooks in the files/ directory.
    {
        let mut filenames: Vec<&str> = Vec::new();
        let mut contents: Vec<String> = Vec::new();
        for item in &items {
            let source = on_disk(std::path::Path::new(source_path), &item.source_path);
            if let Some(content) = read_notebook_sibling(&source, evidence) {
                let fname = std::path::Path::new(&item.source_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&item.source_path);
                filenames.push(fname);
                contents.push(content);
            }
        }
        let content_refs: Vec<&str> = contents.iter().map(|s| s.as_str()).collect();
        let data_refs: Vec<&str> = data_filenames.iter().map(|s| s.as_str()).collect();
        let manifest = generate_contents_manifest(&filenames, &content_refs, &data_refs);
        // .unwrap(): literal prefix + the same basename the bundle config
        // names, so the file written and the file fetched cannot drift.
        let manifest_path = crate::build::served_path::ServedPath::from_source(
            &format!("jupyter/api/contents/{CONTENTS_ALL_JSON_FILE}"),
        )
        .unwrap();
        match stage_write(&manifest, &manifest_path, staging_dir) {
            Ok(hash) => generated_paths.push((manifest_path, hash)),
            Err(e) => log::info!("Failed to write JupyterLite contents manifest: {}", e),
        }
    }

    if is_headless {
        crate::cli_eprintln!(
            "Notebook processing complete ({} notebook{})",
            total,
            if total == 1 { "" } else { "s" }
        );
    }

    log::info!(
        "Notebook processing complete: {} notebook(s) with JupyterLite",
        total
    );

    generated_paths
}

/// Build a static site from source folder.
///
/// This is the single source of truth for the build process. Both CLI and GUI
/// call this function, ensuring consistent behavior across all entry points.
///
/// ## Zero-Flicker Staging Pattern
///
/// To prevent preview flicker during rebuilds, we use a staging directory and
/// dynamically switch the server's directory pointer:
///
/// 1. Build to `.moss/build.nosync/staging/`         (server still serves `current` generation)
/// 2. Switch server pointer to `staging/`     (instant - preview shows new content)
/// 3. Seal + materialize to `generations/`    (immutable frozen generation created)
/// 4. Atomically swap `current` symlink       (deployment-ready, zero-flicker)
/// 5. Delete `staging/`                       (cleanup via RAII guard)
///
/// The `current` symlink is the single source of truth for deployment while
/// the preview never shows 404s or blank pages.
///
/// ## DetachedRegistry Integration
///
/// We track build at the `build()` function level (not deeper) because:
/// 1. This is the single entry point for all build
/// 2. Tracking at a higher level provides cleaner semantics
/// 3. The tracker is for window close decisions, not detailed progress
///
/// # Arguments
/// * `folder_path` - Path to the source folder
/// * `site_dir_state` - Optional state for zero-flicker directory switching
/// * `progress_sender` - Optional channel for progress updates (None for CLI)
/// * `preview_port` - Asked, at completion time, what port is serving this
///   folder — see [`crate::build::ports::LivePortResolver`]
/// * `app_handle` - Optional Tauri app handle for emitting events (None for CLI/tests)
///
/// # Returns
/// * `Ok((bool, Option<BackgroundHandle>))` - Whether the site is empty and the background
///   materialization handle. The handle's `await_completion()` returns the `SealedManifest`
///   once all background workers (video, image, media) have finished. Callers that need to
///   deploy should store the handle until deploy time rather than dropping it immediately.
/// * `Err(BuildStopped)` - Why the build stopped, verdict included.
///
/// # Note
/// Generator plugin support is handled at the build.rs orchestration layer.
/// This function only runs the internal generator.
/// Outcome of [`run`].
///
/// `PipelineRunOutput` keeps the build result pieces in caller priority:
/// - `is_empty`: whether the site has no content files
/// - `bg_handle`: optional materialization barrier for background-phase outputs
/// - `build_documents`: parsed page slice used for native/plugin slot generation
/// - `content_hashes`: in-memory `SiteHashes` clone used by the watcher.
/// - `cancelled`: `true` for an abandoned build, never for a real completion.
///   The other fields hold whatever that build got as far as computing before
///   the folder closed — they describe no site the user is looking at, so
///   callers must neither read `is_empty` as an "empty site" signal nor emit
///   the completion progress event this result would otherwise trigger.
/// - `home_ready`: whether this build actually produced a home page for the
///   preview to serve. See the field's own doc — it decides whether the user
///   sees the site or a "waiting for cloud sync" screen.
pub struct PipelineRunOutput {
    pub is_empty: bool,
    pub bg_handle: Option<BackgroundHandle>,
    pub build_documents: std::sync::Arc<Vec<ParsedDocument>>,
    pub content_hashes: SiteHashes,
    /// Missing authored asset evidence from this exact build. Empty is the
    /// completed clean answer and is meaningful.
    pub missing_references: Vec<crate::build::types::ReferenceOccurrence>,
    /// Pictures from other sites in this build, for the publish to probe.
    pub remote_pictures: Vec<crate::build::types::ReferenceOccurrence>,
    /// Structural inputs this attempt still needs before its generation can
    /// replace the durable baseline.
    pub unresolved_inputs: Vec<String>,
    pub cancelled: bool,
    /// Whether the build left a home page in the directory the preview serves.
    ///
    /// Read from the staged output rather than predicted from the source
    /// scan, because a prediction is a second opinion that can disagree with
    /// the build — and when the two disagree the user gets either a waiting
    /// screen over a site that built fine, or a live preview of a 404. The
    /// build's output is the same thing the preview server will read, so it
    /// cannot drift from it.
    ///
    /// `false` on an empty site too: there is genuinely nothing to show. The
    /// caller distinguishes the cases via `is_empty`.
    pub home_ready: bool,
    /// Whether this build's focused output may replace the preview. The seal
    /// tail separately checks complete-generation evidence before changing
    /// the durable manifest or `current` generation.
    pub publishable: bool,
    /// This build gave way to a fresh walk it queued
    /// (`ops::watch::worker::gives_way`); its seal is withheld.
    pub gave_way: bool,
    /// Whether the preview reloads for this build (`watch::RefreshPlan::announce`);
    /// `None` when it was not shown.
    pub reloads: Option<bool>,
    /// The render `lifecycle::show_render` minted for this build, which the
    /// seal tail hands to `lifecycle::promote`. `None` for a build that
    /// stopped before it rendered.
    pub(crate) render: Option<crate::build::lifecycle::Render>,
    /// The derived-text blocks this render showed without text: files still
    /// being read (a publish waits them out) and files whose read failed.
    pub unready_derivations: crate::system::derive::site::UnreadyReport,
    /// The cross-process build lock this build rendered under, still held.
    /// Taking it again from this process before this is dropped blocks forever.
    pub folder_lock: crate::infra::folder_lock::Held,
    /// When this build took `folder_lock`, in wall-clock nanos: its place in
    /// the cross-process promotion order
    /// (`infra::folder_lock::last_promoted_epoch`).
    pub locked_at_nanos: u64,
}

/// Resolves all native/plugin slot content after marked HTML and article-map
/// have been generated, but before stage is shipped, hashed for preview diffing,
/// or sealed for deploy.
///
/// The `&str` is the site's resolved language code and the `Option<bool>`
/// is the site-wide `[site] comments` default, both handed DOWN rather than
/// re-derived — each is one fact a second read could tell twice, disagreeing.
/// The input ledger is the build's own, for the inputs slots read.
pub type SlotResolver = Box<
    dyn FnOnce(&[ParsedDocument], &str, Option<bool>, Option<&crate::build::cloud_ledger::InputEvidence>) -> Result<ResolvedSlots, String> + Send + 'static,
>;

/// [`run_leased`] for a caller that holds no cache-write lease — tests and
/// hosts driving the pipeline directly. `build::run_pipeline` takes one and
/// calls [`run_leased`].
#[allow(clippy::too_many_arguments)]
pub fn run(
    root: &crate::vault::paths::VaultRoot,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    preview_port: &crate::build::ports::LivePortResolver,
    services: Option<&BuildServices>,
    slot_resolver: Option<SlotResolver>,
    project_structure: &ProjectStructure,
    site_url_override: Option<String>,
    incremental: crate::build::render::IncrementalGates,
    search_freshness: crate::build::feeds::search_lane::Freshness,
    cache_keys: &crate::build::ports::CacheKeyInputs,
) -> Result<PipelineRunOutput, BuildStopped> {
    run_leased(root, site_dir_state, progress_sender, preview_port, services, slot_resolver, project_structure, site_url_override, incremental, search_freshness, cache_keys, None, None, crate::build::watch::RefreshRequest { rename_pairs: Vec::new(), events: crate::build::null_sink() }, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_leased(
    root: &crate::vault::paths::VaultRoot,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    preview_port: &crate::build::ports::LivePortResolver,
    services: Option<&BuildServices>,
    slot_resolver: Option<SlotResolver>,
    project_structure: &ProjectStructure,
    site_url_override: Option<String>,
    // Resolved at the entry point (`IncrementalGates::for_build`), so the
    // render phase never reads the trigger or the environment itself.
    incremental: crate::build::render::IncrementalGates,
    search_freshness: crate::build::feeds::search_lane::Freshness,
    cache_keys: &crate::build::ports::CacheKeyInputs,
    // The plugins' derivations for this build, `None` when plugins are off or
    // none declares one.
    derived: Option<std::sync::Arc<crate::system::derive::site::DerivedSite>>,
    // The caller's `lifecycle::CacheWriteLease`, carried into the background
    // handle so it drops when the workers have joined.
    cache_lease: Option<crate::build::lifecycle::CacheWriteLease>,
    refresh: crate::build::watch::RefreshRequest,
    // The last sealed manifest and the `.moss/` inputs the entry point
    // measured before reading them. `None` (callers other than
    // `run_pipeline`) reads the manifest here and seals one that proves
    // nothing to the next build.
    last_seal: Option<std::sync::Arc<crate::build::incremental_gates::LastSeal>>,
) -> Result<PipelineRunOutput, BuildStopped> {
    // The folder reads as busy for window close and publish while this
    // build runs, however it exits. No session in headless mode.
    let building = services.and_then(|s| s.session.as_ref()).map(|s| s.hold_ui_bound());

    let result = build_inner(root, site_dir_state, progress_sender, preview_port, services, slot_resolver, project_structure, site_url_override, incremental, search_freshness, cache_keys, derived, cache_lease, refresh, last_seal);

    drop(building);

    // The gate verdict is emitted from INSIDE `build_inner`, so any `?` before
    // it skips the gate and the user gets a raw errno where the waiting screen
    // belongs. This is the one place that can still speak, and
    // `is_deferred()` is unforgeable by `?` — see `build::outcome`.
    if let Err(ref stopped) = result {
        if stopped.is_deferred() {
            super::cloud_readiness::raise_gate_for_a_deferred_build(
                root.as_str(),
                project_structure.evicted_count,
                &project_structure.evicted_paths,
                services.map_or(crate::build::ports::reporter::discarding(), |s| s.reporter.as_ref()),
                stopped.message(),
            );
        }
    }

    // `is_deferred` has done its work by here; `is_discarded` has not — the
    // rebuild it asks for needs a resolver only `run_pipeline` can mint.
    result
}

/// `[services.booking]` as moss reads it, or nothing when an installed booking
/// plugin owns the table; the build then says so once.
fn core_booking(cfg: Option<&crate::config::ConfigFile>, plugins: &[crate::plugins::types::Plugin]) -> Option<Result<crate::config::services::booking::BookingService, String>> {
    let cfg = cfg?;
    if !crate::plugins::contributions::public_data::owns_service_table(plugins, "booking") {
        return crate::config::services::booking::read(cfg);
    }
    if cfg.section(&["services", "booking"]).is_some() {
        log::info!("[services.booking] is read by the booking plugin; moss's own booking reader is off");
    }
    None
}

/// Inner build function. `root` carries the folder path AND THE folder name (resolved once
/// at the entry point by `vault::paths`), so no consumer re-derives it. Separated so the
/// outer fn can manage DetachedRegistry state on all exit paths (both Ok and Err).
///
/// Returns `PipelineRunOutput`:
/// - `is_empty` — whether the site has no content files
/// - `bg_handle` — materialization barrier for background-phase outputs.
///   `None` when there are no background tasks (image_items, video_items, and
///   deferred are all absent). The caller should store the handle until deploy
///   time (Task 9), or await it inline for headless/CLI builds.
/// - `build_documents` — parsed page slice used for native/plugin slot generation
/// - `content_hashes` — the build's in-memory `SiteHashes` clone, used by the
///   watcher to decide refreshes without re-reading `hashes.json`.
fn build_inner(
    root: &crate::vault::paths::VaultRoot,
    site_dir_state: Option<&SiteDirectoryState>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    preview_port: &crate::build::ports::LivePortResolver,
    services: Option<&BuildServices>,
    slot_resolver: Option<SlotResolver>,
    project_structure: &ProjectStructure,
    site_url_override: Option<String>,
    incremental: crate::build::render::IncrementalGates,
    search_freshness: crate::build::feeds::search_lane::Freshness,
    cache_keys: &crate::build::ports::CacheKeyInputs,
    derived: Option<std::sync::Arc<crate::system::derive::site::DerivedSite>>,
    cache_lease: Option<crate::build::lifecycle::CacheWriteLease>,
    refresh: crate::build::watch::RefreshRequest,
    last_seal: Option<std::sync::Arc<crate::build::incremental_gates::LastSeal>>,
    // `BuildStopped`, not `String`: the gate verdict is emitted from inside this
    // function, so the error type must be able to say "not yet" for the caller
    // to raise the gate instead of reporting. See `build::outcome`.
) -> Result<PipelineRunOutput, BuildStopped> {
    let build_start = std::time::Instant::now();
    let folder_path = root.as_str(); // the PATH only; `root.name()` is the one name source
    let paths = MossPaths::new(root.path());
    let moss_dir = paths.root().to_path_buf();
    let cloud_reporter =
        services.map_or_else(crate::build::ports::reporter::discard_owned, |s| s.reporter.clone());

    // ProjectStructure is passed in from run_pipeline() — no redundant scan needed.
    // Emit cloud-sync progress if evicted files were detected during the scan.
    //
    // NOTE: The event is still named `icloud-sync` for backwards compatibility
    // with existing frontend listeners, but `SF_DATALESS` is set by every
    // macOS File Provider extension (iCloud, Dropbox, Google Drive, OneDrive,
    // Box), not just iCloud. We detect the provider from the project path so
    // the UI can render an accurate label.
    // This build's record of what it could not read starts empty. The gate is
    // the build's own output, recomputed fresh on every attempt — a file that
    // arrived since the last build must not still be counted against it.
    let input_evidence = super::cloud_ledger::InputEvidence::new(Path::new(folder_path));
    request_preview_inputs(
        root.path(),
        services.and_then(|s| s.session.as_ref()).and_then(|s| s.preview_requirement()).as_ref(),
    );
    for path in &project_structure.evicted_paths {
        if path.file_name().is_some_and(|name| name == "footer.md") {
            input_evidence.require(path, super::cloud_ledger::InputRole::Layout);
        } else if super::cloud_ledger::is_structural_source(path) {
            input_evidence.require(path, super::cloud_ledger::InputRole::PageMetadata);
        }
        input_evidence.pending(path);
    }

    let icloud_count = project_structure.evicted_count;
    // Detected unconditionally, not only when the scan found something.
    // `detect_from_path` matches the path against the known File Provider
    // roots — it is a string comparison, not a filesystem probe — and gating it
    // on `icloud_count > 0` meant a folder whose files were evicted AFTER the
    // scan reported its provider as "unknown", which the waiting screen renders
    // as "cloud" and which loses the pin tip naming the one fix the user can
    // actually apply.
    let cloud_provider = super::cloud_readiness::provider::detect_from_path(Path::new(folder_path));
    let provider_id = cloud_provider.map(|p| p.id()).unwrap_or("unknown"); // logs only

    // One emitter, called once, after the build knows its own answer.
    //
    // The previous design emitted from four places across the build — a
    // pre-build "downloading", two phases inside the blocking wait, and a
    // post-build "done" — and each one was a separate guess at what the user
    // should be looking at. They could and did disagree. This emits the
    // build's actual outcome, and nothing emits before it, so there is no
    // window in which the UI is acting on a guess.
    // `total` is passed in rather than read from `icloud_count` because the
    // scan count is only half the picture — see the `cloud_outstanding`
    // computation at the gate site for why the ledger is the other half.
    let emit_cloud_gate = |waiting: bool, evicted: &[std::path::PathBuf], total: usize| {
        if !cloud_reporter.shell_listening() {
            return;
        }
        // `is_still_in_the_cloud`, not `is_evicted`: a pre-Sonoma placeholder
        // leaves no file at the real path at all, so the plain eviction check
        // would count a file that has not arrived as arrived.
        let remaining = input_evidence.pending_count();
        // A total below `remaining` would render as "700 of 3 downloaded".
        let total = total.max(remaining);
        let phase = if waiting { "home_waiting" } else { "home_ready" };
        log::info!(
            "cloud-sync: build finished {} ({} of {} file(s) still in the cloud, provider: {})",
            if waiting { "WITHOUT a servable site" } else { "with a servable site" },
            remaining,
            total,
            provider_id
        );
        cloud_reporter.cloud_sync(&crate::build::ports::reporter::CloudSync {
            folder: folder_path,
            phase,
            provider: cloud_provider,
            total,
            downloaded: 0,
            remaining,
            // The build does not compute the blocking subset; its own gate
            // verdict is the answer to that question.
            blocking: None,
            unavailable: &[],
            unavailable_count: 0,
        });
    };

    if icloud_count > 0 {
        log::info!(
            "cloud-sync: {} evicted file(s) detected during scan (provider: {})",
            icloud_count,
            provider_id
        );
    }
    log::debug!(target: "timing", "[build] using pre-scanned structure ({} files, {} evicted): {:?}",
        project_structure.total_files, icloud_count, build_start.elapsed());

    // Send generating progress
    send_progress(progress_sender, "generating", &crate::infra::app_advisory::t("generating_site"), 50, false, None, None);

    let stage_dir = paths.staging_dir();

    // One-time migration: remove legacy path-based video cache.
    cleanup_legacy_video_cache(&moss_dir);

    // Step 0: where the preview rests while this build rewrites staging, and
    // whether this build may unlink from it. Both are `lifecycle`'s to decide:
    // it parks the preview on `current` only when that is no step back from
    // the render on screen, and a permit is the only licence to unlink below.
    let served_record = site_dir_state.map(|state| crate::build::lifecycle::adopt_server(&paths, &state.current_dir));
    let sweep_permit = crate::build::lifecycle::park_for_rebuild(
        &paths,
        cache_lease.is_some(),
        services.map(|s| s.cancellation.protected_outputs()).unwrap_or_default(),
    );
    crate::build::phase::record_value("parked_current", usize::from(sweep_permit.is_some()));
    let has_servable_generation = paths.has_servable_generation();

    // Step 1: Load previous hashes BEFORE building
    // CRITICAL: Must read hashes before generate_blocking_content() runs, because
    // the deferred phase writes new hashes to .moss/build.nosync/hashes.json after asset copying.
    // If we read after, we'd be comparing new hashes against themselves!
    let previous_hashes = match &last_seal {
        Some(seal) => normalized_previous(seal.manifest().cloned().unwrap_or_default()),
        None => load_previous_hashes(folder_path),
    };
    log::debug!(target: "timing", "[build] staging: load_hashes: {:?}", build_start.elapsed());
    let home_substituted = home_page_is_a_substitute(project_structure, folder_path);

    let initial_request = services
        .and_then(|s| s.session.as_ref())
        .and_then(|s| s.preview_requirement());
    let elected_home = crate::system::folder_session::PreviewRequirement {
        url_path: "/".into(),
        source: project_structure.homepage_file.as_ref()
            .map(|path| crate::system::folder_session::PreviewSource::File(path.clone()))
            .unwrap_or(crate::system::folder_session::PreviewSource::Generated),
        revision: 0,
    };
    let initial_route = initial_request.as_ref().unwrap_or(&elected_home);
    let prior_route = !(home_substituted && initial_route.url_path == "/")
        && previous_route_present(initial_route, &previous_hashes, &paths.current_ptr(), &input_evidence.snapshot());

    // An evicted home page used to block this thread here for up to
    // HOME_PAGE_DEADLINE, polling for it to materialize before the build could
    // start. On a vault with 724 dataless files that read as moss freezing at
    // startup, and the wait could not win anyway: macOS abandons a download
    // with no retry and no notification, so the poll had nothing to wait for.
    //
    // The build now simply runs. Whether the home page rendered is answered by
    // the one authority that cannot drift from what the preview will serve —
    // the build's own output — and reported as `home_ready` below. Evicted
    // files are deferred rather than waited on.
    //
    // The build does NOT hand the files over. The supervisor does, once per
    // sweep, from a walk of the whole vault — so a build doing it too would be
    // a second source of the same list, on every rebuild, including the
    // rebuilds the supervisor itself triggers as files arrive. Nothing would
    // break (the readers dedup), but "who names the files" would have two
    // answers, and only one of them knows what has already arrived.
    // One authority: `build_shell::watch::sweep`. The one exception stays where
    // it belongs — `read_page_source` asks for the specific file it just failed
    // to read, which is a fact only it knows.

    // Seal-persist-race-404 fix: acquire the folder's stage-write guard
    // BEFORE this build starts mutating `stage_dir`, and hold it through the
    // end of this build's own synchronous stage-writing span — which
    // extends through notebook processing below (NOT just remove_stale_html;
    // notebook processing also writes into `stage_dir` and must be covered
    // too). This is the other half of the mutual exclusion whose seal-tail
    // side lives in `build.rs::advertise_sealed` (`ship_phase` +
    // stale-file/dir cleanup) — see the doc comment on
    // `FolderSession::stage_write_lock`. Without it, this build's writes can
    // interleave with a PRIOR generation's still-running detached seal task
    // reading/deleting from this same `stage_dir`, corrupting the
    // generation that gets promoted to `current`.
    //
    // `blocking_lock_stage_write` is safe here because `build_inner` runs
    // exclusively on tokio's blocking pool (via `spawn_blocking` — see
    // `pipeline::run`'s callers in `build.rs`); `None` (headless/no
    // FolderSession, e.g. one-shot CLI builds) means no concurrent rebuild
    // is possible, so no guard is needed.
    //
    // Both waits are timed as `lock_wait`: a long one means another build, or
    // the previous build's seal tail (which takes the same guard in
    // `advertise_sealed`), is on this build's critical path.
    // Cross-PROCESS counterpart of `_stage_write_guard` below. Acquired
    // unconditionally, unlike `_stage_write_guard`: two separate processes
    // with no session between them are exactly the case this exists for.
    // Returned rather than dropped: how long it is held after the render is
    // the caller's to decide — see `infra::folder_lock`'s module doc.
    let folder_build_lock = crate::phase!("lock_wait", { crate::infra::folder_lock::acquire(root.path()) })?;
    // The stash and the staging dir are read under the lock, so no other
    // build can change them between this read and the show. The disk
    // baseline is not read here: it is `previous_hashes`, read above.
    let refresh = crate::build::watch::RefreshPlan::before_build(folder_path, &paths, refresh);
    // Minted under the lock, so that across processes the order of these
    // stamps is the order the builds rendered in, which is what the
    // materialize compares them by. Minted before the lock, a build could
    // wait out another's whole render and still carry the older stamp.
    // `MOSS_TEST_ADMISSION_NANOS` overrides this lock-time stamp (not an
    // admission time, despite its name) for `folder_build_lock_test.rs` only.
    let locked_at_nanos: u64 = std::env::var("MOSS_TEST_ADMISSION_NANOS").ok().and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0));
    let _stage_write_guard = services
        .and_then(|s| s.session.as_ref())
        .map(|s| crate::phase!("lock_wait", { s.blocking_lock_stage_write() }));
    // After both locks: a one-shot build keeps the folder's until its cards are drawn.
    let card_queue = crate::build::page::og_card::queue::CardQueue::of(services.and_then(|s| s.session.as_ref()));
    let painting = card_queue.hold();
    // A complete prior route can stay on immutable `current` while staging is
    // rewritten. Final readiness below decides whether to show the new stage.
    if prior_route {
        crate::build::lifecycle::protect_current_before_rebuild(&paths);
    }

    // Step 2: Ensure staging directory exists (persistent across rebuilds)
    // We keep staging/ between rebuilds so that mtime+size checks can skip
    // unchanged binary assets (videos, images) — avoids re-reading/writing 1GB+.
    crate::build::io_utils::create_output_dir_all(&stage_dir)
        .map_err(|e| format!("Failed to create staging directory: {}", e))?;

    // Step 2b: sweep the previous build's residue out of staging.
    crate::phase!("staging_sweep", { sweep_staging(&stage_dir, &previous_hashes, crate::build::lifecycle::unless_tail_swept(&paths, locked_at_nanos, sweep_permit.as_ref())) });

    // Step 3: Build to staging directory using internal generator
    //
    // ALWAYS annotate /stage with data-source-* (+ data-moss-preview). The preview
    // server rests on /stage (the zero-flicker dance below flips to it at build
    // completion), so click-to-source and scroll-sync need annotations on EVERY
    // build — not just start_server=true ones. The previous `server_port.is_some()` coupling
    // left /stage un-annotated on every watch rebuild (start_server=false) → click-to-source
    // died after the first edit (regression from the documented intent in 70e231d96).
    // `ship_phase` strips BOTH data-source-* and data-moss-preview when shipping
    // /stage→/site, so /site stays deploy-clean regardless. The preview port is
    // still used for the completion progress message (send_progress) — it is no
    // longer the annotation lever.
    let emit_source_lines = true;

    // The `.moss/` on-disk migrations that used to run here — the
    // `config.toml` schema bump and the legacy email-path rename — are now a
    // precondition the entry point satisfies via
    // `HostPorts::run_vault_migrations`, before anything reads the vault.
    // They write files the user owns, so they cannot travel into
    // the compiler crate; the config read below still runs no migrations of
    // its own and still depends on them having happened.

    // H-config (closed 2026-08-25): ONE read+parse of `.moss/config.toml`
    // feeds every `[site]` field below — this span used to be a dozen
    // independent parses of the same file. Still timed so it can be weighed
    // against the lock wait.
    let config_phase = crate::build::phase::PhaseTrace::start("config_reads");
    let config_path = paths.config();
    input_evidence.require(&config_path, super::cloud_ledger::InputRole::SharedConfig);
    let cfg = match crate::build::site_config::read_managed_toml_no_wait(&config_path) {
        Ok(Some(text)) => {
            input_evidence.read_bytes(&config_path, text.as_bytes());
            match crate::build::site_config::parse_as_scanned(&text, &project_structure.plain) {
                Ok(parsed) => Some(parsed),
                // Fatal, not a fallback to defaults: the withheld generation
                // would otherwise be reported as shipped.
                Err(error) => return Err(error.into()),
            }
        }
        Ok(None) => {
            input_evidence.absent(&config_path);
            None
        }
        Err(error) => {
            if super::icloud::is_still_in_the_cloud(&config_path) {
                input_evidence.pending(&config_path);
                crate::build::cli_output::log_note!("config.toml is still in the cloud — building without it: {error}");
            } else {
                input_evidence.read_error(&config_path, error.clone());
                crate::build::cli_output::log_warn_problem!("config.toml could not be read: {error}");
            }
            None
        }
    };
    crate::build::progress::report_moss_requirement(progress_sender, cfg.as_ref(), &paths.plugins_dir());
    let site_str =
        |field: &str| cfg.as_ref().and_then(|c| c.site_str(field)).map(str::to_string);
    let site_bool = |field: &str| cfg.as_ref().and_then(|c| c.site_bool(field));
    let header_scroll = crate::build::components::nav::HeaderScroll::from_config(site_str("header_scroll").as_deref());
    if header_scroll == crate::build::components::nav::HeaderScroll::Hide {
        crate::build::cli_output::log_warn_problem!(
            "[site].header_scroll = \"hide\" is now [site].floating_nav = true; `moss migrate` rewrites it"
        );
    }
    let header = crate::build::components::nav::HeaderMode::from_config(site_str("header").as_deref());
    let (floating_nav, header_scroll) =
        crate::build::components::nav::resolve_row(site_bool("floating_nav").unwrap_or(false), header_scroll, header);

    // ONE resolve for the whole build, off the ONE config parse above (see
    // `site_comments` just below too) — two ladders that could drift is how
    // this presented before, as English email chrome on a Chinese site.
    let crate::i18n::detect::SiteLang { code: site_lang, declared: site_lang_declared } = crate::i18n::detect::resolve_site_lang(
        cfg.as_ref().and_then(|c| c.site_lang()),
        project_structure.homepage_file.as_deref(),
        &project_structure.markdown_files,
        &project_structure.root_path,
    );
    let site_comments = site_bool("comments");
    // The kinds table, pulled out of the `SiteConfig` literal below so the
    // gazetteer's `parent` links can be attached to place-typed kinds before
    // the config is built — `derive_terms` itself never sees the gazetteer
    // (`build::terms::places::attach_parents`'s own module doc explains why
    // that keeps geography a thin layer on top of the term model rather than
    // a special case inside it).
    let mut kinds = crate::build::terms::term_kinds(
        cfg.as_ref().unwrap_or(&crate::config::ConfigFile::empty()),
        &site_lang,
    );
    let (mut field_decls, mut table_problems) = cfg.as_ref().map(|c| c.field_decls()).unwrap_or_default();
    field_decls.extend(moss_core::fields::moss_decls());
    let services_config = cfg.as_ref().and_then(|c| {
        crate::build::site_config::parse_services(c).map_err(|problem| table_problems.push(problem)).ok()
    });
    crate::build::progress::report_config_faults(progress_sender, cfg.as_ref(), &table_problems);
    for note in cfg.as_ref().map(|c| c.notes()).unwrap_or_default() {
        crate::build::cli_output::log_note!("{note}");
    }
    let seta = crate::build::site_config::SetaSite::read(folder_path);
    // A site with no `[services]` still gets the moss host's default.
    let forms = services_config.as_ref().unwrap_or(&Default::default()).forms_endpoint(seta.hosted());
    let places_toml_path = paths.places();
    input_evidence.require(&places_toml_path, super::cloud_ledger::InputRole::GeneratedData);
    let (places_toml_stat, places_read) =
        crate::build::stat::stat_then(&places_toml_path, crate::build::site_config::read_managed_toml_no_wait);
    let (gazetteer, places_content) = match places_read {
        Ok(Some(content)) => match toml::from_str::<toml::value::Table>(&content) {
            Ok(table) => {
                input_evidence.read_bytes(&places_toml_path, content.as_bytes());
                (crate::vault::places::parse_gazetteer(&table), Some(content))
            }
            Err(e) => {
                input_evidence.read_error(&places_toml_path, e.to_string());
                log::warn!("places.toml could not be parsed: {e}");
                (crate::vault::places::Gazetteer::default(), None)
            }
        },
        Ok(None) => {
            input_evidence.absent(&places_toml_path);
            (crate::vault::places::Gazetteer::default(), None)
        }
        Err(e) => {
            if super::icloud::is_still_in_the_cloud(&places_toml_path) {
                input_evidence.pending(&places_toml_path);
                crate::build::cli_output::log_note!("places.toml is still in the cloud — building without it: {e}");
            } else {
                input_evidence.read_error(&places_toml_path, e.clone());
                crate::build::cli_output::log_warn_problem!("places.toml could not be read: {e}");
            }
            (crate::vault::places::Gazetteer::default(), None)
        }
    };
    crate::build::terms::places::attach_parents(&mut kinds, &gazetteer);
    let map_layers = cfg
        .as_ref()
        .map(|c| c.map_layers())
        .transpose()
        .and_then(|layers| crate::config::map_layers::resolve_layers(layers.unwrap_or_default(), root.path(), &gazetteer))
        .map_err(BuildStopped::from)?;
    let place_maps = kinds
        .iter()
        .find(|kind| kind.is_place)
        .map(|kind| (kind.key.clone(), kind.parents.clone(), kind.explorer_enabled()))
        .map(|(namespace, parents, explorer)| {
            match crate::phase!("place_map_decode", { crate::build::place_map::PlaceMapContext::load(&paths, cfg.as_ref().and_then(crate::build::place_map::wanted_landscape).as_deref(), &input_evidence) }) {
                Ok(maps) => Ok({
                    // Pure function of the pack and the gazetteer (see its
                    // own doc), so known before any document is parsed —
                    // unlike the places-explorer data hash, which needs
                    // `derive_terms`'s finished output and is set later, in
                    // `generate_blocking_content_for_build`.
                    let layer_plans = crate::build::place_map::layer_warp::plan_layers(&map_layers, root.path(), &gazetteer);
                    let map_assets_hash = crate::phase!("place_map_hash", { crate::build::emit::place_map_assets::assets_hash_with_layers(&maps, &gazetteer, &map_layers, &layer_plans) });
                    Some(
                        crate::build::place_map::PlaceMapRenderContext::new(
                            maps,
                            gazetteer,
                            namespace,
                            crate::build::place_map::LocatorPlacement::from_config(site_str("locator").as_deref()),
                            parents,
                        )
                        .with_explorer(explorer)
                        .with_layers(map_layers)
                        .with_layer_plans(layer_plans)
                        .with_region_shapes(cfg.as_ref().map(|c| crate::build::place_map::region_shapes(c, root.path())).unwrap_or_default())
                        .with_map_assets_hash(map_assets_hash),
                    )
                }),
                Err(crate::build::place_map::DecodeError::Pack(error)) if !error.is_missing() => Err(BuildStopped::from(error)),
                Err(error) => {
                    log::info!("place-map data could not be decoded ({error:?}); omitting maps");
                    Ok(None)
                }
            }
        })
        .transpose()?
        .flatten();
    // Cloned before `place_maps` moves into `site_config.place_maps` below:
    // the place-map passes after the blocking render need it, by which point
    // `site_config` is long consumed.
    let place_maps_after_render = place_maps.clone();
    let place_kinds: Vec<crate::build::terms::TermKind> = kinds.iter().filter(|k| k.is_place).cloned().collect();
    // Default-on by key absence; see `site_config.math` below.
    let math = site_bool("math").unwrap_or(true);
    let colophon = site_bool("colophon").unwrap_or(true);
    // The listing styles read every declaration, and `site_config` takes
    // `field_decls` below, so the listing gets its own copy.
    let listing_field_decls = field_decls.clone();
    // Read site-level config from .moss/config.toml [site] section
    // Declarations are data, read even when plugin code is skipped, so a CI
    // build ships what the app's build does.
    let crate::plugins::discovery::Declaring { loaded: enabled_plugins, untrusted } = crate::plugins::discovery::plugins_declaring_for_build(folder_path);
    let (public_files, withheld) = crate::plugins::contributions::public_data::project(
        &enabled_plugins,
        cfg.as_ref().unwrap_or(&crate::config::ConfigFile::empty()),
        &crate::plugins::contributions::public_data::FillContext::for_folder(folder_path),
    );
    for sentence in withheld {
        crate::build::cli_output::log_warn_problem!(target: "plugin", "{sentence}");
    }
    // `archival` is the former name of `publish_source`.
    let publish_source = site_bool("publish_source").or_else(|| site_bool("archival")).unwrap_or(false)
        .then(|| crate::build::emit::source_copy::site_fields(&listing_field_decls, &cfg.as_ref().map(|c| c.terms_kinds()).unwrap_or_default()));
    let channels = cfg.as_ref().map(|c| c.channels()).unwrap_or_default();
    let site_config = crate::build::render::SiteConfig {
        lang: site_lang.clone(),
        lang_declared: site_lang_declared,
        typesetting: site_str("typesetting"),
        date_style: crate::build::render::config::date_style(site_str("date_style").as_deref()),
        content_width: site_str("content_width"),
        block_width: site_str("block_width"),
        sections: site_bool("sections"),
        children_count: cfg.as_ref().map(|c| c.children_count().to_vec()).unwrap_or_default(),
        comments: site_comments,
        // Default-on for everyone — new sites and pre-existing ones alike.
        // The v2→v3 migration is a no-op stamp (does not write the key);
        // absence-as-true means migrated and brand-new sites both get the
        // Pandoc-style implicit-figure rule. Only authors who explicitly
        // write `[site].implicit_figure = false` opt out. Sites that
        // migrated under the *previous* PR (since reverted) still carry
        // a literal `false` value — they remain opted out as a legacy
        // artifact; deleting that line opts back in.
        implicit_figure: site_bool("implicit_figure").unwrap_or(true),
        // Default-on by key absence. Deliberately NOT the
        // implicit_figure story above: nothing has ever written
        // `[site].math`, so there is no legacy value to preserve and no
        // migration involved — absence simply means "the author never
        // said", and the answer to that is yes. Explicit
        // `[site].math = false` is the only way to turn it off.
        math,
        // Default-on by key absence, same story as `math`: nothing has ever
        // written `[site].hard_line_breaks`, so absence means "the author
        // never said" — and the answer is Obsidian's, because that is where
        // the vault renders while being written. Explicit
        // `[site].hard_line_breaks = false` restores CommonMark.
        hard_line_breaks: site_bool("hard_line_breaks").unwrap_or(true),
        // Default-on by key absence, same story as `math`: nothing has ever
        // written `[site].link_preview`, so absence means "the author never
        // said" — and the answer is yes, the popup ships. Explicit
        // `[site].link_preview = false` turns it off.
        link_preview: site_bool("link_preview").unwrap_or(true),
        heading_anchors: site_bool("heading_anchors").unwrap_or(true),
        // Default-OFF by key absence: extra reading chrome is asked for, not
        // inherited.
        floating_nav,
        series_position: site_bool("series_position").unwrap_or(true),
        // Default-OFF, like `floating_nav`.
        selection_tools: site_bool("selection_tools").unwrap_or(false),
        // A page's own `comments: true` beats `[site].comments`, so the service
        // alone decides whether some page may offer Comment.
        selection_comments: services_config
            .as_ref()
            .is_some_and(|s| s.comments_on().is_some()),
        // Default-on by key absence, like `link_preview`: `[site].colophon = false`
        // is the only way to leave moss's credit out.
        colophon,
        color_scheme: crate::build::page::color_scheme::ColorScheme::from_config(site_str("color_scheme").as_deref()),
        colophon_credit: crate::build::render::credits::ColophonCredit::from_site(site_str("credit").as_deref(), colophon),
        header,
        header_scroll,
        share_cover: crate::build::page::cover::ShareCover::from_config(site_str("share_cover").as_deref(), site_bool("sharing_cards").unwrap_or(true))?,
        site_url_override,
        declared_redirects: cfg.as_ref().map(|c| c.declared_redirects()).unwrap_or_default(),
        ai: crate::build::feeds::robots::AiSettings::from_config(cfg.as_ref()),
        markdown_copies: crate::build::feeds::robots::AiSettings::publishes_markdown(cfg.as_ref()),
        publish_source,
        identity: crate::config::site_identity::SiteIdentity::from_config(cfg.as_ref(), &[enabled_plugins.as_slice(), untrusted.as_slice()].concat(), root.path()),
        // One switch: the per-site Services-tab toggle, absent key = off
        // (graduated out of `experimental.preview_features` 2026-08-31).
        // Resolved here into the ONE value the nav button
        // and the index emitter both read, so a button can never point at an
        // index that was never built.
        search: site_bool("search").unwrap_or(false),
        // Default-on by key absence, same story as `math`: nothing has ever
        // written `[terms]`, so absence means "the author never said" — and
        // the answer is yes, every name-list field gets term pages. Explicit
        // `[terms].author = false` / `[terms].tags = false`, or moving a
        // field into a declared `[terms.<key>]` kind, changes that.
        // `Language::from_code` is the same conversion `blocking.rs:451`
        // already performs on this same `site_lang` value. Computed above,
        // before this literal, so the gazetteer's `parent` links can be
        // attached first.
        term_kinds: kinds,
        term_nav: cfg.as_ref().map(|c| c.terms_nav()).unwrap_or_default(),
        field_decls,
        forms,
        seta,
        email_installed: cfg.as_ref().is_some_and(|c| c.hosted_email_channel() == Ok(true)),
        email_footer: channels.email_footer(),
        blocks: std::sync::Arc::new(crate::plugins::contributions::blocks::BlockPlan::from_plugins(&enabled_plugins)),
        public_data: public_files,
        booking: core_booking(cfg.as_ref(), &enabled_plugins),
        newsletter: crate::plugins::contributions::provider::for_build(cfg.as_ref(), folder_path),
        members: cfg.as_ref().map(crate::config::services::MembersConfig::read).transpose()?.unwrap_or_default(),
        comment_moderation: crate::build::features::comment::link_block::CommentModeration::for_build(folder_path, services_config.as_ref()),
        place_maps,
        incremental,
        derivations: derived.clone(),
        plugins_skipped: services.is_some_and(|s| s.plugins_skipped),
    };
    drop(config_phase);
    // Construct PendingManifest seeded with previous_hashes (carry-forward).
    // Passed to generate_blocking_content so Pattern A emits register via ctx.emit.
    // After the call, pending holds the accumulated site_hashes + blocking_keys;
    let mut pending = PendingManifest::for_build(previous_hashes.clone(), input_evidence.clone());
    // A carried page read its variables in an earlier build, so their record
    // stands; a full render reads every one again.
    let carried_env = previous_hashes.build_inputs.as_ref().filter(|_| incremental.render_skip).map(|inputs| inputs.env.clone());
    // A carrying build's record is only as complete as the one it carries from.
    let record = last_seal.as_ref().and_then(|seal| seal.record()).filter(|_| !incremental.render_skip || previous_hashes.build_inputs.is_some());
    pending.set_build_inputs(record, carried_env, last_seal.map_or(Default::default(), |seal| seal.problems_at_entry()));
    // Register exactly the bytes parsed above; a second read here could
    // certify different bytes from those that shaped the rendered pages.
    if let Some(content) = places_content.as_ref() {
        pending.register_page_source_hash(
            crate::build::manifest::PLACES_TOML_SOURCE_KEY.to_string(),
            crate::build::render::blocking::source_metadata(places_toml_stat, content.as_bytes()),
        );
    }
    // `documents` is the parsed page slice (production type `ParsedDocument`,
    // not the typed-AST `moss_core::ast::Document`). It is threaded back to
    // `build.rs` so native slot generation can read typed feature flags and
    // slot-only files without rescanning the filesystem.
    let exits_after_build = matches!(search_freshness, crate::build::feeds::search_lane::Freshness::Now);
    let build_instant = crate::build::inputs::build_instant();
    // Read again by the notebook viewers, after `site_config` is consumed.
    let site_ai = site_config.ai;
    let color_scheme = site_config.color_scheme;
    let (mut site_result, mut background_ctx, documents, carry_verification) = generate_blocking_content_for_build(root, project_structure, &stage_dir, services, progress_sender, emit_source_lines, site_config, &mut pending, exits_after_build, true, build_instant)?;
    let build_now = site_result.now;
    let build_day = crate::build::inputs::BuildDay { date: build_now.date(), zone: crate::build::inputs::site_zone(&documents).map(str::to_string) };
    let reused = (incremental.render_skip || incremental.parse_cache).then_some(previous_hashes.build_inputs.as_ref());
    if site_result.placeholders_deferred { crate::build::media::image::promise_settled_build(root.as_str()); }
    let complete = crate::build::inputs::complete(&project_structure.image_files, exits_after_build, reused) && !site_result.placeholders_deferred;
    pending.set_render_facts(build_day, complete);
    log::debug!(target: "timing", "[build] staging: generate_blocking_content: {:?}", build_start.elapsed());

    // Places-explorer data file (`_moss/places.<hash>.json`): the bytes the
    // render computed for the hash its pages name; `None` without a
    // place-typed term kind.
    if let Some(json) = site_result.places_data.take() {
        if let Err(e) = crate::build::place_map::places_data::emit(&json, &stage_dir, &mut pending) {
            log::info!("Failed to emit places-explorer data: {e}");
        }
    }

    // Step 3b: Resolve and inject slots into the rendered pages BEFORE hash
    // comparison, ship_phase, or manifest seal. The render above registers
    // marker-bearing bytes and leaves the pages for this phase to write, which
    // rewrites those entries so all downstream artifact boundaries see the
    // final HTML bytes.
    let mut resolved_slots = match slot_resolver {
        Some(resolve) => resolve(&documents, &site_lang, site_comments, pending.input_evidence().as_ref())?,
        None => ResolvedSlots::empty(),
    };
    crate::build::emit::listing_style::apply(&documents, project_structure, &site_result.term_index, &listing_field_decls, &stage_dir, &mut pending, &mut resolved_slots, build_now);
    crate::build::emit::source_copy::from_build(
        background_ctx.site_files.as_ref().and_then(|files| files.published_source()),
        crate::build::emit::source_copy::SiteFacts { structure: project_structure, documents: &documents, license: site_str("license") },
        &stage_dir,
        &mut pending,
    )
    .map_err(|e| format!("source copy: {e}"))?;
    // Injects slots (and plugin listings) over the stage, re-registers every page it
    // rewrote, and settles the `MOSS_INCREMENTAL_VERIFY=1` carry check. See `build::emit::slots`.
    let slot_batch = crate::build::emit::slots::apply_to_stage_and_manifest(
        &paths,
        &stage_dir,
        &resolved_slots,
        &mut pending,
        carry_verification,
    )?;

    let staged_html = crate::build::media::pipeline::stage_source_html(
        &background_ctx, &project_structure.html_files, &pending,
        progress_sender.unwrap_or(crate::build::ports::reporter::discarding()),
        services.and_then(|s| s.assets.clone()),
    );
    staged_html.apply_to(&mut pending);
    #[cfg(debug_assertions)]
    crate::build::emit::slots::assert_every_page_filled(&stage_dir, &resolved_slots, &pending);

    pending.set_builder_fingerprint(Some(cache_keys.builder.clone()));
    // Include every synchronous output and the builder fingerprint in change detection.
    site_result.hashes = pending.hashes_clone();

    // Step 4: Compare hashes to detect changes
    // For first builds (site_has_content == false), always proceed with copy.
    // For rebuilds, check modified/new/deleted files and the builder fingerprint.
    let builder_changed = match &previous_hashes.builder_fingerprint {
        Some(prev) => *prev != cache_keys.builder,
        None => true,
    };
    // The in-memory content hashes: the new side of this render's refresh
    // diff, and (returned in `PipelineRunOutput::content_hashes` and stashed)
    // the baseline of the next. Never re-read from hashes.json, which the
    // detached seal task writes later.
    let content_hashes_for_watch = site_result.hashes.clone();
    let missing_references_for_publish = site_result.missing_references.clone();
    let remote_pictures_for_publish = site_result.remote_pictures.clone();
    let (changed, new, deleted) = (
        site_result.hashes.get_changed_files(&previous_hashes),
        site_result.hashes.get_new_files(&previous_hashes),
        site_result.hashes.get_deleted_files(&previous_hashes),
    );
    let (html_deleted, stale_html) = crate::build::media::pipeline::html_deletions(
        &previous_hashes, &pending, project_structure, folder_path, &background_ctx.dir_overrides, &crate::system::build_records::records().late_redirects(folder_path));
    let has_output_changes = html_deleted || !has_servable_generation || builder_changed || !changed.is_empty() || !new.is_empty() || !deleted.is_empty();

    log::debug!(target: "timing", "[build] staging: hash_compare (changed={}): {:?}", has_output_changes, build_start.elapsed());
    if has_output_changes && has_servable_generation {
        let first = |paths: &[String]| paths.iter().take(5).cloned().collect::<Vec<_>>();
        log::debug!(
            "[build] output differs from the last build: builder {}, changed {} {:?}, new {} {:?}, deleted {} {:?}",
            builder_changed, changed.len(), first(&changed), new.len(), first(&new), deleted.len(), first(&deleted),
        );
    }

    crate::build::phase::record_value("output_unchanged", usize::from(!has_output_changes));
    // Not the scan's count, which includes the icon marker moss writes itself.
    let is_empty = crate::editor::resolve::takeover::site_is_empty(Path::new(folder_path));

    // The gate, decided and emitted BEFORE the "complete" progress event.
    //
    // Ordering is load-bearing, not tidiness. "complete" is what drives the
    // frontend to `renderStatus('ready')` and `loadPreview()`, so emitting the
    // gate after it would paint the substitute home page first and drop the
    // waiting screen over it a moment later — a flash of a site the user does
    // not have. Emitted here, the frontend never renders the wrong answer.
    let home_ready = crate::build::io_utils::output_present(&stage_dir.join("index.html")) && !home_substituted;
    // Raising the gate is a claim about the CLOUD, and `home_substituted` is
    // already exactly that claim: it is true only when a file still up there
    // outranks what we published. `icloud_count > 0` stays as the guard for the
    // other way to miss a home page — no `index.html` at all — because a site
    // that simply failed to produce one is not a cloud story, and the cloud
    // screen would be a lie.
    //
    // Lowering it keys off whether a gate is actually up, NOT off this build's
    // eviction count. The build that finally succeeds is usually the one where
    // nothing is evicted any more, so a symmetric condition would leave the
    // waiting screen up over a finished site forever.
    //
    // The last cancellation check before this build touches app-global state.
    //
    // `SiteDirectoryState` is shared across folders, so `switch_to` below
    // repoints the LIVE preview — whichever folder it currently belongs to. A
    // cloud-arrival rebuild of a large evicted vault runs for minutes; if the
    // user closes that folder and opens another meanwhile, the old build
    // finishing would silently serve folder A's site in folder B's window.
    //
    // Bailing here rather than mid-write is deliberate: everything above this
    // point wrote only into this build's own staging directory, which the next
    // build overwrites anyway.
    if services.and_then(|s| s.session.as_ref()).is_some_and(|s| s.cancel.is_cancelled()) {
        log::info!("[build] folder closed during the build — not switching the preview");
        return Ok(PipelineRunOutput {
            is_empty,
            bg_handle: None,
            build_documents: std::sync::Arc::new(documents),
            content_hashes: content_hashes_for_watch,
            missing_references: missing_references_for_publish,
            remote_pictures: remote_pictures_for_publish,
            unresolved_inputs: input_evidence.unresolved_structural(),
            cancelled: true,
            home_ready,
            // The folder is closed; nothing downstream should promote this
            // build's generation over whatever the user opens next.
            publishable: false,
            gave_way: false,
            reloads: None,
            render: None,
            unready_derivations: Default::default(),
            folder_lock: folder_build_lock,
            locked_at_nanos,
        });
    }

    // This attempt's observed pending inputs, including scan candidates and
    // read failures, determine the progress shown for this render.
    let cloud_outstanding = input_evidence.pending_count();

    let embed_graph = moss_core::dep_graph::DepGraph::default().with_embed_pairs(
        documents.iter().flat_map(|doc| doc.embed_deps.iter()
            .map(|(target, embedder)| (target.as_str(), embedder.as_str()))),
    );
    let preview_embeds = documents.iter().filter_map(|doc| doc.source_path.as_ref())
        .map(|source| (source.clone(), embed_graph.embed_closure(source).into_iter().collect()))
        .collect();
    pending.set_preview_dependencies(preview_embeds, place_maps_after_render.is_some());
    // Navigation may change while this render runs; only the current request
    // may decide which generation becomes visible.
    let current_request = services
        .and_then(|s| s.session.as_ref())
        .and_then(|s| s.preview_requirement());
    let request = current_request.as_ref().unwrap_or(&elected_home);
    let prior_route = !(home_substituted && request.url_path == "/")
        && previous_route_present(request, &previous_hashes, &paths.current_ptr(), &input_evidence.snapshot());
    // `Pending` means the page waits on a download. An attempt with nothing
    // pending and nothing evicted has none to wait for, so whatever the
    // request named, this stage is shown as it is (an unreadable page shows
    // as missing) instead of being held behind the cloud waiting screen.
    let in_the_cloud = cloud_outstanding > 0 || !project_structure.evicted_paths.is_empty();
    let focused_pending = in_the_cloud
        && matches!(pending.preview_readiness(request, &stage_dir), crate::build::manifest::PreviewReadiness::Pending);
    let waiting = focused_pending && !prior_route;
    if focused_pending && prior_route {
        crate::build::lifecycle::protect_current_before_rebuild(&paths);
    }
    // This flag describes the preview switch and watcher baseline. The seal
    // tail separately checks the complete generation's input evidence before
    // changing the durable build baseline or promoting `current`.
    // A build that gave way is withheld at seal too (`WithholdReason::GaveWay`).
    let gave_way = crate::ops::watch::worker::gives_way(folder_path, input_evidence.lost_a_page());
    let publishable = !focused_pending && !gave_way;
    if waiting {
        let source_kind = match &request.source {
            crate::system::folder_session::PreviewSource::Unresolved => "unresolved",
            crate::system::folder_session::PreviewSource::File(_) => "file",
            crate::system::folder_session::PreviewSource::Generated => "generated",
        };
        log::info!(
            "[diag] preview-wait: waiting url={} source={} prior_route={} pending_inputs={}",
            request.url_path, source_kind, prior_route, cloud_outstanding
        );
        super::cloud_readiness::mark_gated(folder_path);
        emit_cloud_gate(true, &project_structure.evicted_paths, cloud_outstanding);
    } else if super::cloud_readiness::take_gate(folder_path) {
        emit_cloud_gate(false, &project_structure.evicted_paths, cloud_outstanding);
    }

    crate::build::phase::record_value("served_staging", usize::from(publishable));
    let stale_keys: std::collections::HashSet<String> = stale_html.iter().map(|(key, _)| key.clone()).collect();
    if has_output_changes {
        let stale_html = crate::build::lifecycle::StaleHtml::licence(sweep_permit.as_ref(), publishable, Path::new(folder_path), stale_html);
        remove_stale_html(&stage_dir, &stale_html, pending.blocking_keys());
    }

    // Step 5: show this render, unless this build could not read its own
    // sources: showing it is the moment the user sees this build's output.
    let (render, announce) = crate::build::lifecycle::show_render(&paths, publishable);
    drop(served_record);
    drop(painting);
    let seq = render.seq();
    // A shown render tells the preview at once what it now serves; what the
    // background writes later is the seal tail's to announce.
    let reloads = publishable.then(|| {
        pending.note_shown();
        // A key the show names must already be bytes in staging: one registered
        // before it is written would be named early here and never by the tail.
        let restored = render.restored_output(&request.url_path, &content_hashes_for_watch);
        refresh.announce(&content_hashes_for_watch, &previous_hashes, |key| pending.is_registered(key) && { debug_assert!(stage_dir.join(key).exists(), "the show names {key}, which is not in staging yet"); true }, super::watch::still_served(&stage_dir, &stale_keys), seq, restored)
    });
    log::debug!(target: "timing", "[build] staging: switch_to_stage: {:?}", build_start.elapsed());

    // Asked HERE, not carried in: a build that started no server of its own
    // may have had one come up while it ran. See `ports::LivePortResolver`.
    send_progress(progress_sender, "complete", &crate::infra::app_advisory::t("build_complete"), 100, true, preview_port(), Some(is_empty));

    // The preview rests on staging/ after step 5: its HTML has the
    // data-source-line annotations scroll sync needs, which the clean HTML
    // under `current` lacks. 'initial-build-complete' names the directory
    // actually served: staging normally, the sealed generation when this
    // build was withheld.
    emit_initial_build_complete(services, announce.as_deref());
    crate::build::phase::record_value("render", seq as usize);

    // === BACKGROUND PHASE (spawn, don't block) ===
    // Background work runs after preview opens.
    // Notebook processing runs BEFORE background asset dispatch so its
    // generated paths are registered before stale cleanup could remove them.
    let notebook_files = std::mem::take(&mut background_ctx.notebook_files);
    if !notebook_files.is_empty() {
        // Cancellation flag: bridged from `FolderSession::cancel` to a local
        // AtomicBool so the existing notebook cancel-check signature is
        // preserved. In headless mode (no session) the flag stays false.
        let local_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some(s) = services.and_then(|s| s.session.as_ref()) {
            s.bridge_to_atomic(local_cancel.clone());
        }
        let cancel: Option<&std::sync::atomic::AtomicBool> = Some(&*local_cancel);
        let notebook_outputs = run_notebook_processing(
            services,
            &notebook_files,
            &background_ctx.source_path,
            &background_ctx.staging_dir,
            cancel,
            &input_evidence,
            site_ai.robots_tag(false),
            color_scheme,
            &background_ctx.dir_overrides,
            &background_ctx.file_policy,
        );
        // Register the receipts. `pending` is still alive here (constructed in
        // build_inner before generate_blocking_content and passed as &mut); the
        // coordinator takes ownership of it below.
        //
        // There is no read here. This loop used to `std::fs::read` every
        // registered output back to hash it — which is where a large vault
        // died: the walk above had laundered 382 Dropbox conflicted-copy twins
        // into the output list, the twins were cloud-evicted, and reading one
        // returns EDEADLK under the dataless fail-fast policy. That stop
        // classified as Report, so it was fatal, and because `build_folder`
        // applies `?` before `start_file_watching` there was no watcher left to
        // retry. Nothing under `.moss/build.nosync/` needs to be read to find out what
        // moss just wrote there: the writer already knew.
        for (out_path, hash) in &notebook_outputs {
            pending.register_hashed(out_path, hash, crate::build::manifest::HashBucket::NotebookOutputs);
        }

        // A cancelled run returns an empty vec, which the loop above would
        // otherwise seal as "this site has no notebooks any more" while the
        // bundle is still sitting in staging. See the method's doc.
        if local_cancel.load(std::sync::atomic::Ordering::SeqCst) {
            log::info!("Notebook run cancelled; carrying forward the previous notebook outputs");
            pending.carry_forward_notebook_outputs(&background_ctx.previous_hashes);
        }
    }

    // Adopt the search bundle, or read the pages a one-shot build indexes:
    // inside the stage-write span (it lays files into `stage_dir`, and no
    // `.html` is written after this) and before the seal. Mark-and-sweep —
    // skipping it deletes `_moss/pagefind/*` off the live site.
    let search_paths = MossPaths::new(std::path::Path::new(folder_path));
    let search_job = crate::build::feeds::search_lane::begin(
        &search_paths, &stage_dir, &mut pending, background_ctx.search_enabled, search_freshness).into_job();

    // Places explorer world/tile base-map SVGs; see that module's doc for
    // the gate and the cache. The context carries the gazetteer, so there is
    // no second `load_gazetteer` call here.
    let place_map_phase = crate::build::phase::PhaseTrace::start("place_map_emit");
    crate::build::emit::place_map_assets::emit_if_place_typed(
        place_maps_after_render.as_ref(),
        &paths,
        &stage_dir,
        &mut pending,
    );
    crate::build::emit::place_map_assets::emit_country_assets(&documents, &stage_dir, &mut pending);
    // `layers.json` beside them; nothing is written without `[map.layers]`.
    let used_places = place_maps_after_render.as_ref().map_or_else(Vec::new, |maps| crate::build::terms::places::used_places(&documents, &place_kinds, maps.gazetteer()));
    crate::build::emit::place_map_layers::emit_if_place_typed(
        place_maps_after_render.as_ref(),
        &used_places,
        &stage_dir,
        &mut pending,
    );
    // `labels.json`, in the SAME `_moss/map.<hash>/` directory the call
    // above just wrote the world/tile SVGs into — see that module's doc for
    // the gate. Data only: nothing yet reads this to draw a label.
    crate::build::emit::place_map_labels::emit_if_place_typed(
        place_maps_after_render.as_ref(),
        &site_lang,
        &documents,
        &stage_dir,
        &mut pending,
    );
    drop(place_map_phase);

    // Seal-persist-race-404 fix: release the stage-write guard now — this
    // build's own synchronous stage-writing span (generate_blocking_content
    // through the notebook-processing block just above, which itself writes
    // into `stage_dir` via `run_notebook_processing`)
    // is complete. Everything from here on (image/video/asset dispatch) is
    // genuinely-async background work, sequenced before THIS build's own
    // seal task (which awaits `await_completion` before touching
    // `stage_dir` again) — no other build's seal-tail can be in that window
    // yet. Releasing here (rather than holding through the background
    // phase) keeps the guard scoped to the fast synchronous path, matching
    // how quickly the watcher's `is_rebuilding` lock already releases today
    // (it covers this entire synchronous span, including notebook
    // processing, but not the detached background dispatch below).
    drop(_stage_write_guard);

    // Subscribe landing pages moved to generate_blocking_content.

    // === BackgroundHandle dispatch ===
    // Spawn all three background dispatches into a single BackgroundHandle.
    // The coordinator accumulates registrations from all three workers and
    // seals a SealedManifest when all workers complete. The handle is returned
    // to the caller, who stores it in AppState until deploy (Task 9).
    //
    // Carry-forward: pass `pending` (render-phase manifest) to the coordinator
    // so deferred-phase emits accumulate on top of render-phase state, producing
    // a single SealedManifest that covers both phases.

    // No gate: every build has at least the asset walk, so there is always a
    // worker and always a seal. The zero-worker branch that used to sit beside
    // this — reachable only when `deferred` was `None`, which
    // `generate_blocking_content` never produced — went with `DeferredWork`.
    // Search adds a worker only on a lane-less build's index (below).
    // Invariant: build_inner runs inside a Tokio runtime.
    // The legacy `tokio::runtime::Handle::try_current().is_ok()` fallback to
    // a synchronous dispatch path has been removed; existing tests that
    // exercise this code now run with `#[tokio::test]` (or are gated to the
    // no-background-work branch below).
    debug_assert!(
        tokio::runtime::Handle::try_current().is_ok(),
        "build_inner must run inside a tokio runtime; #[test] callers must \
         migrate to #[tokio::test]"
    );

    // Shared with the site-files worker; nothing changes a page after render.
    let documents = std::sync::Arc::new(documents);
    let bg_handle = {
        // Clone what we need before consuming background_ctx by video dispatch.
        let cards = crate::build::page::og_card::deferred::CardJob {
            requests: card_queue.plan(
                pending.render_id(),
                &background_ctx.carried_unsealed,
                std::mem::take(&mut background_ctx.og_requests),
            ),
            queue: card_queue,
            gate: services.map(|s| s.derived_work_gate()).unwrap_or_default(),
            output: background_ctx.staging_dir.clone(),
        };
        let site_files = background_ctx.site_files.take().and_then(|files| files.after_paint(&documents, &background_ctx.staging_dir, services.and_then(|s| s.session.clone())));
        let slot_batch = slot_batch.after_paint(services.and_then(|s| s.session.clone()));
        let og_session = services.and_then(|s| s.session.clone());
        let video_items_empty = background_ctx.video_items.is_empty();
        // The asset walk reads the same context the image and video workers do;
        // clone it here, before the video dispatch below consumes the original.
        let ctx_for_assets = background_ctx.clone();

        // The parent Build Job is not spawned
        // eagerly here — `collect_videos_for_conversion` returns every .mov
        // regardless of the transform cache, so a non-empty `video_items` is NOT
        // evidence of real work (a content-only rebuild on a video site cache-skips
        // every video). Instead the parent is minted LAZILY: the first media worker
        // that does real work (a conversion or an advisory) calls
        // `BuildServices::ensure_build_parent`, which spawns the parent once and
        // caches its id on the shared `build_parent` cell. A content-only rebuild
        // never reaches that → no parent → zero Jobs (invariant #6 / the heartbeat).
        //
        // The Build receipt's page count is every rendered document, the same
        // count the media-less receipt reports; `SiteResult.page_count` is narrower.
        if let Some(s) = services {
            s.page_count.store(documents.len(), std::sync::atomic::Ordering::Relaxed);
        }

        // Owned Arc<BuildServices> handles for the 'static worker closures.
        // `BuildServices::clone` is Arc-clone all the way down, so every handle
        // shares the SAME `build_parent` cell — whichever worker mints the
        // parent first is observed by the others and by the post-join barrier.
        let svc_arc_for_image: Option<std::sync::Arc<BuildServices>> =
            services.map(|s| std::sync::Arc::new(s.clone()));
        let svc_arc_for_video = svc_arc_for_image.clone();

        // The post-join barrier owns EVERY terminal receipt this build owes: the
        // (lazily-minted) parent Job's terminal state and the `BuildComplete`
        // event. A SINGLE point after every media worker joins — images-only,
        // images-finish-last and epoch-supersede all covered. Its Drop guard
        // cancels a leaked Running parent on any non-await path. Attached
        // whenever there are services at all; each half no-ops on its own when
        // its channel is absent (headless drives no Job and has no event sink).
        // Uses `background_ctx.start_time` so the receipts' span matches the
        // workers' `total_time_ms`.
        let terminal_barrier = crate::build::background::BuildTerminalBarrier::from_services(
            services,
            background_ctx.start_time,
        );
        // For the assets worker we need the reporter and the session
        // separately — copy_deferred_assets takes the reporter by ref.
        // Pass the AssetRegistry so static assets (audio/PDF/etc.)
        // are registered as Ready after copy, enabling editor hover-preview.
        let reporter_for_assets = services.map(|s| s.reporter.clone());
        let session_for_assets = services.and_then(|s| s.session.clone());
        let asset_registry_for_assets = services.and_then(|s| s.assets.clone());
        // Shared counter: the assets worker writes skipped_symlinks after
        // copy_deferred_assets; the video worker reads it when emitting BuildComplete.
        let skipped_symlinks_for_assets = services.map(|s| s.skipped_symlinks.clone());

        // Derived text the render left as a placeholder (adopt mode): read in
        // the background, then ask for a rebuild that renders it from the cache.
        let derive_job = derived.as_ref().and_then(|d| d.take_background_job(render.clone()));
        // The reads store into the object cache after this build's lease is
        // gone; their own keeps a cache GC off the blobs until the rebuild
        // has registered them.
        let derive_lease = derive_job.as_ref().map(|_| crate::build::lifecycle::detached_cache_lease(&paths));
        let reporter_for_derive = services.map(|s| s.reporter.clone());
        let session_for_derive = services.and_then(|s| s.session.clone());

        let register_workers = |tx: tokio::sync::mpsc::Sender<crate::build::coordinator::EmitMessage>,
                            workers: &mut tokio::task::JoinSet<Result<(), crate::build::background::BuildError>>| {
            if let Some(job) = search_job {
                job.spawn(workers, tx.clone());
            }
            if let Some(job) = site_files { job.spawn(workers, tx.clone(), render.clone()); }
            if let Some(batch) = slot_batch { batch.spawn(workers, tx.clone()); }
            if !cards.requests.is_empty() {
                let tx_cards = tx.clone();
                crate::build::background::spawn_traced_worker(workers, move || {
                    cards.run(tx_cards, || og_session.as_ref().is_some_and(|s| s.cancel.is_cancelled()))
                });
            }
            // Worker 1: Image conversion.
            // dispatch_image_conversions internally spawns its own async tasks in GUI
            // mode (via tauri::async_runtime::spawn) and runs synchronously in headless
            // mode; the tx clone lives inside the internally-spawned task until
            // run_image_conversion completes. When it joined another build's worker,
            // this worker stays until that work is done, so the seal holds it too,
            // or leaves it to a newer build and this build does not seal.
            // Also with no pictures: the dispatch ends what the ones that left had marked.
            {
                let ctx_for_image = background_ctx.clone();
                let tx_image = tx.clone();
                crate::build::background::spawn_traced_worker(workers, move || {
                    dispatch_image_conversions(
                        svc_arc_for_image.as_deref(),
                        &ctx_for_image,
                        Some(tx_image),
                        Some(seq),
                    )
                });
            }

            // Worker 2: Video conversion (consumes background_ctx).
            // Same dispatch pattern as image: internally spawns or runs sync.
            if !video_items_empty {
                let tx_video = tx.clone();
                crate::build::background::spawn_traced_worker(workers, move || {
                    dispatch_video_conversions(
                        svc_arc_for_video.as_deref(),
                        background_ctx,
                        Some(tx_video),
                    );
                    Ok(())
                });
            }

            // Worker 3: Background asset copy.
            // copy_deferred_assets runs synchronously (no internal spawn).
            {
                let tx_assets = tx.clone();
                let copying = session_for_assets.as_ref().map(|s| s.hold_ui_bound());
                let session = session_for_assets.clone();
                let render = render.clone();
                crate::build::background::spawn_traced_worker(workers, move || {
                    let _copying = copying;
                    let reporter_for_assets = reporter_for_assets
                        .as_deref()
                        .unwrap_or(crate::build::ports::reporter::discarding());
                    let stats = crate::build::media::pipeline::copy_deferred_assets(
                        &ctx_for_assets,
                        staged_html,
                        reporter_for_assets,
                        tx_assets,
                        asset_registry_for_assets,
                        &|| session.as_ref().is_some_and(|s| s.cancel.is_cancelled()) || !render.is_latest(),
                    );
                    // Publish the skipped-symlink count so the video worker
                    // (which emits BuildComplete) can include it in the event.
                    if let Some(counter) = skipped_symlinks_for_assets {
                        counter.fetch_add(
                            stats.skipped_symlinks,
                            std::sync::atomic::Ordering::Relaxed,
                        );
                    }
                    if let Some(ev) = crate::build::progress::make_symlink_skip_advisory(stats.skipped_symlinks) {
                        reporter_for_assets.report(&ev);
                    }
                    Ok(())
                });
            }
            // Derived text (adopt mode only, so a watcher is registered to
            // receive the rebuild): detached like the video encode, so the
            // placeholder generation seals now instead of after every read.
            // The finished reads trigger the rebuild that renders the text.
            if let Some(job) = derive_job {
                let deriving = session_for_derive.as_ref().map(|s| s.hold_ui_bound());
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                if let Some(s) = &session_for_derive {
                    s.bridge_to_atomic(cancel.clone());
                }
                tokio::task::spawn_blocking(move || {
                    let (_derive_lease, _deriving) = (derive_lease, deriving);
                    job.run(reporter_for_derive.as_deref(), &cancel);
                });
            }
            // No lane worker: in a process that keeps building, a
            // generation-free worker is never awaited by a seal, so the
            // previous build's index cannot land on this build's critical
            // path; its output is adopted from a receipt. A process that exits
            // has no next save to delay, hence the index worker above.

            // tx dropped here → coordinator drains only worker clones
        };
        let handle = BackgroundHandle::spawn_with_pending_and_terminal(
            pending,
            terminal_barrier,
            cache_lease,
            register_workers,
        );
        Some(handle)
    };

    log::debug!(target: "timing", "[build] total: {:?}", build_start.elapsed());

    // The gate was decided and emitted above, before "complete" — see the
    // `home_substituted` block. `home_ready` is carried down to here only to be
    // reported to the caller.

    Ok(PipelineRunOutput {
        is_empty,
        bg_handle,
        build_documents: documents,
        content_hashes: content_hashes_for_watch,
        missing_references: missing_references_for_publish,
        remote_pictures: remote_pictures_for_publish,
        unresolved_inputs: input_evidence.unresolved_structural(),
        cancelled: false,
        home_ready,
        publishable,
        gave_way,
        reloads,
        render: Some(render),
        unready_derivations: derived.as_ref().map(|d| d.unready()).unwrap_or_default(),
        folder_lock: folder_build_lock,
        locked_at_nanos,
    })
}

/// Helper to send Tier-1 progress updates (no-op when nothing is listening).
///
/// `None` means Tier-1 has nowhere to go — the CLI and test builds — not that
/// there is no reporter. See `build::tier1_reporter`.
pub(crate) fn send_progress(
    reporter: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    step: &str,
    msg: &str,
    pct: u8,
    done: bool,
    port: Option<u16>,
    empty: Option<bool>,
) {
    if let Some(r) = reporter {
        r.report(&super::progress::PipelineEvent::Progress {
            step: step.to_string(),
            message: msg.to_string(),
            percentage: pct,
            completed: done,
            port,
            is_empty: empty,
            reloads: None,
        });
    }
}

/// Show the sealed render again without rendering it, for a serving build that
/// stops because nothing changed since the seal. Staging still holds that
/// render, proven as the carry proves a page: every entry the seal names is
/// present. What remains is sweeping what it does not name, pointing the
/// preview at staging, and recording that `current` holds this render, so the
/// next build may sweep. `None` when an entry is missing or no sweep is
/// permitted; the caller then builds, which repairs both.
pub(crate) fn reveal_sealed_staging(paths: &MossPaths, sealed: &SiteHashes, generation: &str, encode_outputs: std::collections::HashSet<String>) -> Option<u64> {
    let stage_dir = paths.staging_dir();
    if !sealed.files.keys().all(|key| crate::build::io_utils::output_present(&stage_dir.join(key))) {
        return None;
    }
    // The stopping build holds its own cache lease, as every build does.
    let permit = crate::build::lifecycle::park_for_rebuild(paths, true, encode_outputs)?;
    crate::phase!("staging_sweep", { sweep_staging(&stage_dir, sealed, Some(&permit)) });
    let (render, _) = crate::build::lifecycle::show_render(paths, true);
    render.close_unsealed();
    crate::build::lifecycle::promote(paths, crate::build::ship::next_promotion_epoch(), Some(&render), generation, false).ok()?;
    Some(render.seq())
}

/// Unlink whatever the previous build's manifest does not name: variants the
/// orphan prune condemned, entries the presence pass dropped, outputs of pages
/// that no longer exist, `.pending.*` litter from an interrupted write.
///
/// Staging is the tree the preview reads, so this needs a
/// `lifecycle::SweepPermit`. Without one it does nothing: the leftovers never
/// reach a generation, because `ship_phase` copies `sealed.files()` and
/// nothing else, but the preview serves them until a build may sweep.
/// The one leftover that must not wait, the page of a deleted source, goes
/// through `lifecycle::StaleHtml` instead.
///
/// The seal tail sweeps against the manifest it just sealed; a build sweeps
/// before it renders unless the tail of the last build to enter swept, and an
/// unchanged entry before it reveals staging. The pre-render sweep must
/// stay: a producer trusts a file already at its address, so a stub the
/// presence pass dropped has to go before render.
///
/// An empty previous manifest (first build, or one that could not be read)
/// authorizes nothing either.
pub(crate) fn sweep_staging(
    stage_dir: &Path,
    previous: &SiteHashes,
    permit: Option<&crate::build::lifecycle::SweepPermit>,
) -> usize {
    let Some(permit) = permit.filter(|_| !previous.files.is_empty()) else {
        return 0;
    };
    let files = remove_stale_files(stage_dir, previous, "staging", permit);
    let dirs = remove_stale_dirs(stage_dir, &compute_expected_dirs(previous), permit);
    crate::build::phase::record_count("swept", files.removed());
    if files.removed() > 0 || dirs > 0 {
        log::info!("staging sweep: {}, {} dir(s)", files.describe(), dirs);
    }
    files.removed()
}

/// The seal tail's reclaim: unlink what `sealed` leaves unnamed. Walks staging
/// only when `SweepPermit::claim_whole_sweep` says residue the manifests
/// cannot name may be there; otherwise it removes the entries `previous` had
/// and `sealed` lacks, and those this build dropped after sealing. Returns
/// how many files it removed.
pub(crate) fn reclaim_staging(
    stage_dir: &Path,
    sealed: &crate::build::manifest::SealedManifest,
    previous: Option<&SiteHashes>,
    folder: &Path, entered_swept: bool,
    permit: &crate::build::lifecycle::SweepPermit,
) -> usize {
    let view = sealed.site_hashes_view();
    let whole = permit.claim_whole_sweep(folder, entered_swept);
    let Some(previous) = previous.filter(|p| !whole && !p.files.is_empty()) else {
        return sweep_staging(stage_dir, view, Some(permit));
    };
    let gone: std::collections::HashSet<String> = previous
        .output_keys()
        .filter(|key| !view.names(key))
        .chain(sealed.dropped())
        .cloned()
        .collect();
    let files = crate::build::media::pipeline::remove_stale_named(stage_dir, &gone, view, permit);
    let dirs = crate::build::media::pipeline::remove_emptied_dirs(stage_dir, &gone, permit);
    crate::build::phase::record_count("swept", files.removed());
    if files.removed() > 0 || dirs > 0 {
        log::info!("staging reclaim: {}, {} dir(s)", files.describe(), dirs);
    }
    files.removed()
}

/// Load previous hashes from .moss/build.nosync/hashes.json.
///
/// On load, runs `migrate_to_normalized_paths` to lowercase any keys that
/// predate the ServedPath chokepoint. This is a one-time, opportunistic
/// migration: subsequent builds re-derive state, so the migration is
/// self-healing — no version field needed in hashes.json.
pub fn load_previous_hashes(folder_path: &str) -> SiteHashes {
    let paths = MossPaths::new(Path::new(folder_path));
    let hashes_path = paths.hashes();
    let hashes: SiteHashes = if let Ok(content) = fs::read_to_string(&hashes_path) {
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        SiteHashes::default()
    };
    normalized_previous(hashes)
}

/// A manifest read from disk, with keys older moss versions wrote migrated.
fn normalized_previous(mut hashes: SiteHashes) -> SiteHashes {
    migrate_to_normalized_paths(&mut hashes);
    hashes
}

/// Normalize all path-typed entries in `hashes` so they match what
/// post-PR builds emit. Existing sites built with older moss versions
/// have capital-cased entries (e.g., `Resources/tide-tables.html`)
/// that diverge from what the new build pipeline produces.
///
/// Migrated:
/// - keys of `files: HashMap<String, String>`, except the notebook bundle's
/// - elements of `image_outputs`, `video_outputs` sets
/// - **values** of `source_to_output: HashMap<String, String>` (output paths;
///   keys legitimately keep source case as they look up output by source)
///
/// NOT migrated:
/// - `blocking_keys` — that field lives on `PendingManifest`, not `SiteHashes`,
///   and is not persisted to `hashes.json`.
/// - `sources` — keys are source paths (legitimately keep source case);
///   values are `SourceMetadata` not paths.
///
/// Collisions resolve by last-writer-wins via natural HashMap insert
/// semantics. The next build re-derives state, so non-deterministic
/// collision handling does not propagate.
fn migrate_to_normalized_paths(hashes: &mut SiteHashes) {
    use crate::build::served_path::ServedPath;
    use std::collections::{HashMap, HashSet};

    /// The slug form of `path`, or `None` for a generated path (`_moss/...`),
    /// which fails `from_source` and needs no migration.
    fn normalized(path: &str) -> Option<String> {
        ServedPath::from_source(path).ok().map(ServedPath::into_string)
    }

    fn migrate_map_keys<V: Clone>(map: &mut HashMap<String, V>, keep: &HashSet<String>) -> usize {
        let mut migrated = 0;
        let keys: Vec<String> = map.keys().cloned().collect();
        for k in keys {
            if keep.contains(&k) {
                continue;
            }
            let Some(normalized) = normalized(&k) else { continue };
            if normalized != k {
                if let Some(v) = map.remove(&k) {
                    map.insert(normalized, v);
                    migrated += 1;
                }
            }
        }
        migrated
    }

    fn migrate_set(set: &mut HashSet<String>) -> usize {
        let mut migrated = 0;
        let items: Vec<String> = set.iter().cloned().collect();
        for k in items {
            let Some(normalized) = normalized(&k) else { continue };
            if normalized != k {
                set.remove(&k);
                set.insert(normalized);
                migrated += 1;
            }
        }
        migrated
    }

    fn migrate_map_values(map: &mut HashMap<String, String>) -> usize {
        let mut migrated = 0;
        for v in map.values_mut() {
            let Some(normalized) = normalized(v) else { continue };
            if normalized != *v {
                *v = normalized;
                migrated += 1;
            }
        }
        migrated
    }

    // The notebook bundle is recorded through `for_jupyterlite_asset`, which keeps
    // case verbatim because the bundle's runtime loads files by exact name. Its
    // writer already produces final paths, so neither its own set nor its entries
    // in the general file map are rewritten.
    let bundle = hashes.notebook_outputs.clone();
    let total = migrate_map_keys(&mut hashes.files, &bundle)
        + migrate_set(&mut hashes.image_outputs)
        + migrate_set(&mut hashes.video_outputs)
        + migrate_map_values(&mut hashes.source_to_output);

    if total > 0 {
        log::info!(
            "[hashes.json] Migrated {} non-normalized entries to slug form (one-time)",
            total
        );
    }
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod tests;
