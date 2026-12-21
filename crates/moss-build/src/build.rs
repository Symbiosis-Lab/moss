//! moss build orchestration - Static site generation from folders
//!
//! This module orchestrates the build process including:
//! - Tauri commands for GUI and CLI build
//! - Preview server integration
//! - File watching for live development
//!
//! ## Module Structure
//! - `pipeline` - Core build orchestration with zero-flicker staging pattern
//! - `video` - Video transcoding and conversion pipeline
//! - `media::pipeline` - Asset copying, cleanup, and synchronization
//! - `watch` - File watching for live development mode
//! - `render` - Pure static site generation (no Tauri dependencies)
//!
//! # Build directory model: staging and generations
//!
//! There is no `site/` directory. Every build writes to two directories:
//!
//! - `stage_dir/` (`.moss/build.nosync/staging/`) — writer surface + at-rest reader.
//!   All emits write here. HTML carries preview-only annotations
//!   (`data-source-line`, `data-source-range`, `data-source-fm`, `data-source-file`,
//!   `data-source-none`, `data-moss-preview`) used by editor↔preview scroll-sync
//!   and click-to-source. `data-source-file` names the page (path from the site
//!   root) that owns an element rendered into another page: a listing card, a
//!   navigation entry. Lines and fields then refer to that file, not this one.
//!   The preview server reads from stage when no rebuild is in progress.
//!
//! - `generations/<gen-id>/` — immutable frozen deploy output. Written once by
//!   `materialize_and_promote` after sealing. The `current` symlink points to
//!   the active generation; deploy reads from it. A rebuild parks the preview
//!   on `current` only when `current` already holds the render on screen, and
//!   the render moves it back to stage (`build::lifecycle`).
//!
//! The bridge between them is the **ship** operation:
//!
//! - **Ship** (`ship_phase` in `build/ship.rs`): once per build, after the
//!   manifest is sealed. Writes each sealed entry into a new generation (from
//!   held bytes or the CAS blob, else the staged file) and repoints `current`
//!   at it — the "frozen good build" the next rebuild's preview parks on.
//!
//! Ship is parameterized by extension-keyed transform (`ship::transform_for`):
//! HTML gets `StripPreviewAttrs`; everything else gets `CopyAsIs`. Adding a
//! future transform (minification, sourcemap removal, etc.) is a one-line
//! addition to `transform_for`.
//!
//! ## Who moves the preview
//!
//! `build::lifecycle` is the one writer of the served pointer. A rebuild parks
//! on `current` when `current` holds the render on screen (and may then sweep
//! staging); otherwise it leaves the preview on staging and unlinks nothing. A
//! render shows staging when it may be published. A generation withheld as
//! unreadable withdraws its render back to `current`.
//!
//! ## Lifecycle types
//!
//! - `manifest::PendingManifest` / `SealedManifest` — typestate seal pattern.
//!   `seal()` enforces the `blocking_keys ⊆ (files ∪ image_outputs)` invariant
//!   at one point.
//! - `manifest::HashBucket` — disambiguates registration buckets.
//! - `context::BuildContext` — the blocking phase's emit handle (`for_render`:
//!   writes to stage, registers in the pending manifest). Background workers
//!   register through the coordinator's channel (`coordinator::EmitMessage`)
//!   instead. Neither writes to a generation.
//! - `coordinator::ManifestCoordinator` — single-writer drain of background
//!   emits. Channel close = materialization barrier → seal.
//! - `background::BackgroundHandle` — JoinSet wrapper. `await_completion`
//!   joins all workers, awaits coordinator, returns `SealedManifest`.
//! - `ship::ship_phase` — writes the generation from the sealed manifest.

pub mod pipeline;
#[cfg(test)]
pub(crate) mod site_pages_tests;
pub mod reason;
pub use reason::BuildReason;
pub mod cloud_ledger;
pub(crate) mod cloud_prefetch;
pub mod cloud_provider;
pub mod cloud_readiness;
pub mod icloud;
pub mod markdown;
pub mod media;
pub mod render;
// Back-compat alias for `build::media::video`.
pub(crate) use media::video;
// Back-compat alias for `build::media::image`.
pub(crate) use media::image;
pub mod watch;
pub mod features;
pub mod components;
pub mod background;
pub mod context;
pub mod coordinator;
pub mod manifest;
pub mod progress;
pub mod ports;
pub mod process_hooks;
pub use process_hooks::spawn_process_hooks;
pub mod seal_phase;
pub mod ship;
pub mod terms;
pub mod place_map;
pub mod types;
pub mod assets;
pub mod cache;
// A file's stat record and the one rule the stat-keyed caches trust it by.
pub mod stat;
// What a `moss build` prints, and the problem count `--strict` reads. Split out
// of `crate::diagnostics` because the rest of that module is tauri-plugin-log.
pub mod cli_output;
pub mod debounce;
pub mod degrade;
pub mod embed_handlers;
pub mod emit;
pub mod facade;
pub mod incremental_gates;
pub(crate) mod inputs;
pub mod folder_embed;
pub mod folder_index;
pub mod feeds;
pub mod footer;
pub mod io_utils;
pub(crate) mod lifecycle;
pub mod media_collection;
pub mod notebook;
pub mod outcome;
pub mod parse_cache;
pub mod served_path;
pub mod page;
pub mod phase;
pub mod record;
pub mod prior_output;
pub mod scan;

pub mod site_config;
pub mod site_meta;
pub mod site_url;
pub use moss_core::page::nav::slot as slots;
pub mod enhance;
pub mod store_gc;
pub mod svg_util;
pub mod theme_lint;
pub(crate) mod template_check;

// Re-export for public API (used by integration tests via lib.rs)
pub use scan::scan::scan_folder;
pub use scan::scan::scan_folder_with_dedup;
// Re-export for deploy sync (push_site reads the hashes manifest)
pub use pipeline::load_previous_hashes;

use crate::build::feeds::search_lane;
use crate::build::outcome::{retry_once_after_discard, BuildStopped};
use crate::plugins::{ProcessContext, ProjectInfo};
use crate::types::{content::ProjectStructure, runtime::SiteDirectoryState};
use crate::vault::paths::VaultRoot;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Pipeline configuration types
// ---------------------------------------------------------------------------

/// How progress events are delivered.
///
/// Design note: Progress is a property of the pipeline, not a
/// separate concept. The pipeline emits events; the sink decides where they go.
///
/// This was an enum with a `Channel(tauri::ipc::Channel, tauri::AppHandle)`
/// variant until 2026-08-17. Naming tauri in the type meant every file that
/// held a sink named tauri too, which `moss-build` may not do. The
/// three variants became the three implementations in [`reporter`]; the
/// tauri-backed one is `crate::events::TauriReporter`, app-side.
///
/// `Arc` rather than `Box`: the sink is cloned into `spawn_blocking` closures.
pub type ProgressSink = std::sync::Arc<dyn ports::reporter::BuildReporter>;

/// Discard every event — tests and headless builds.
pub fn null_sink() -> ProgressSink {
    std::sync::Arc::new(ports::reporter::NullReporter)
}

/// Print human-readable progress to stderr — CLI mode.
pub fn stdout_sink() -> ProgressSink {
    std::sync::Arc::new(ports::reporter::StdoutReporter)
}

/// How plugins participate in the build.
///
/// Design note: Inspired by Rollup's hook ordering -- the pipeline
/// is mode-agnostic, branching via config not code path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginMode {
    /// Wait for process hooks before build (moss build)
    Blocking,
    /// Fire process hooks, don't wait (preview mode)
    NonBlocking,
    /// Skip process hooks, collect slot content only (watch-mode rebuilds).
    /// Process hooks fetch external data (e.g., Matters sync) and should only
    /// run on the initial build, not on every file-edit rebuild.
    SlotsOnly,
    /// Skip all plugin hooks (--no-plugins)
    Skip,
}

/// Classification of what triggered this build.
///
/// Read by `incremental_gates`, which resolves both incremental
/// gates from it at the entry point. The watch path classifies a debounced
/// batch once, where the raw `notify` event kinds are still available, instead
/// of re-deriving that classification later from a `Vec<PathBuf>` with no kind
/// information. `Full` is the only correct value once path information is
/// unavailable or ambiguous — never guess a narrower variant from partial
/// data (Bazel/Make's over-approximate-never-under-approximate discipline).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum BuildTrigger {
    /// No usable path information, or the batch could affect the site's
    /// structure (create/remove/rename) — must be treated as a full rebuild.
    #[default]
    Full,
    /// Every changed path in the batch is a create/remove/rename — narrower
    /// than `Full` in *kind* even though it still implies a full rebuild
    /// today; carries paths for the day something downstream can act on it.
    Structural(Vec<PathBuf>),
    /// Every changed path in the batch is a plain content edit to an
    /// existing file — no create/remove/rename anywhere in the batch.
    ContentOnly(Vec<PathBuf>),
    /// The caller watched nothing: a one-shot build, or a watch session's
    /// first. The gates may prove from the last sealed manifest what changed
    /// since (`incremental_gates::ChangeProof`), and render everything when
    /// they cannot. Opt-in: `Full` stays the answer for a caller that needs
    /// every page rendered, such as `moss build --strict`.
    Unobserved,
    /// Pictures the last render could not finish have settled (their blur and
    /// colour, `media::promise`). Proved from the last seal like `Unobserved`,
    /// which may not hold its media settled; renders the pages that show one.
    ///
    /// `edited`: a save merged into it, so the user started this build and it
    /// announces itself; the render is the same either way.
    ImagesSettled { edited: bool },
    /// A video's poster or streams settled. Renders every page, as `Full`
    /// does, because a video output can change a page no verdict models.
    VideosSettled,
}

impl BuildTrigger {
    /// Whether the shells hear this build's progress. A re-render only media
    /// settling started is not one the user asked for, so the line, already
    /// on "Updated", stays there; its errors and its completion still arrive.
    pub fn announces(&self) -> bool {
        match self {
            BuildTrigger::ImagesSettled { edited } => *edited,
            BuildTrigger::VideosSettled => false,
            BuildTrigger::Full | BuildTrigger::Unobserved | BuildTrigger::Structural(_) | BuildTrigger::ContentOnly(_) => true,
        }
    }

    /// A rebuild for paths the watcher saw, rather than a build that stands
    /// alone or starts a session. Every variant is named, so a new one has to
    /// choose.
    pub fn is_watch_batch(&self) -> bool {
        match self {
            BuildTrigger::ContentOnly(_) | BuildTrigger::Structural(_) => true,
            BuildTrigger::Full | BuildTrigger::Unobserved | BuildTrigger::ImagesSettled { .. } | BuildTrigger::VideosSettled => false,
        }
    }

    /// Coalesce two triggers whose batches are being merged into one build.
    ///
    /// Safe rather than a guess because the gates that read this
    /// (`incremental_gates`) are predicates over the PATH SET, not over "was
    /// this one debounced batch": the union of two content-only batches is
    /// exactly as safe as one batch that had carried both paths, since a
    /// non-markdown path on either side fails the union's check as it would
    /// have failed its own. Everything else over-approximates, as
    /// `classify_trigger` does — `Structural` wins over `ContentOnly`, and
    /// `Full`, which carries no paths and so no evidence, absorbs both.
    /// `Unobserved` absorbs an event batch, because the proof it asks for
    /// compares the whole disk with the last seal and so sees those paths too;
    /// it may absorb only triggers caused by a disk change, so every variant
    /// is named below and a new one has to choose. `ImagesSettled` absorbs
    /// those and `Unobserved` alike: its proof is the same walk, and the
    /// pictures it owes still have to render; absorbing anything but another
    /// settle makes it `edited`. `VideosSettled` renders every page, so it
    /// stays itself only beside a quiet settle and is `Full` beside anything
    /// the user started.
    pub fn merge(self, other: BuildTrigger) -> BuildTrigger {
        use BuildTrigger::{ContentOnly, Full, ImagesSettled, Structural, Unobserved, VideosSettled};
        fn union(mut a: Vec<PathBuf>, b: Vec<PathBuf>) -> Vec<PathBuf> {
            for p in b {
                if !a.contains(&p) {
                    a.push(p);
                }
            }
            a
        }
        match (self, other) {
            (Full, _) | (_, Full) => Full,
            (VideosSettled, VideosSettled | ImagesSettled { edited: false })
            | (ImagesSettled { edited: false }, VideosSettled) => VideosSettled,
            (VideosSettled, _) | (_, VideosSettled) => Full,
            (ImagesSettled { edited: a }, ImagesSettled { edited: b }) => ImagesSettled { edited: a || b },
            (ImagesSettled { .. }, _) | (_, ImagesSettled { .. }) => ImagesSettled { edited: true },
            (Unobserved, Unobserved | ContentOnly(_) | Structural(_))
            | (ContentOnly(_) | Structural(_), Unobserved) => Unobserved,
            (Structural(a), Structural(b))
            | (Structural(a), ContentOnly(b))
            | (ContentOnly(a), Structural(b)) => Structural(union(a, b)),
            (ContentOnly(a), ContentOnly(b)) => ContentOnly(union(a, b)),
        }
    }
}

/// The host seam — [`ports::host::HostPorts`], [`ports::host::HostStore`]
/// and the closure aliases that travel with them — re-exported at the
/// historic `crate::build::` spelling its consumers already use.
///
/// The declarations live in `build/ports/` so the seam-width ratchet can see
/// them; see that module for why.
pub use ports::host::{HostPorts, HostStore, ServerFuture, ShellPorts};

/// Single configuration struct for all pipeline behavior.
///
/// Design note: Inspired by Vite's mode-agnostic config.
/// Each entry point builds a PipelineConfig and calls run_pipeline().
/// There is no branching logic inside the build -- all behavioral
/// differences are expressed in the config.
pub struct PipelineConfig {
    /// The vault root this invocation builds — resolved ONCE, at the entry point.
    /// Carries the load-bearing folder name; nothing downstream re-derives it.
    pub root: VaultRoot,
    /// How to deliver progress events
    pub progress: ProgressSink,
    /// Plugin participation mode
    pub plugins: PluginMode,
    /// Whether the host starts file watching after this build. Informational:
    /// the watch is host-started; nothing inside `run_pipeline` reads it.
    pub watch: bool,
    /// Start the embedded preview server after this build completes.
    /// Orchestration ONLY — never read this as "is this a preview build":
    /// build output is mode-independent by design.
    /// The folder-open build passes true; watch rebuilds pass false because
    /// the server is already running — any content gated on this flag
    /// flip-flops on disk between those two triggers (the 2026-06-10 email
    /// footer bug).
    pub start_server: bool,
    /// What the host provides to this build — see [`HostPorts`].
    pub host: HostPorts,
    /// What triggered this build — see `BuildTrigger`. Read by
    /// `incremental_gates::ChangeProof::for_build`.
    pub trigger: BuildTrigger,
    /// Why the host asked for this build, printed on its `build.summary` line.
    /// `None` where the host does not say, as in the CLI and tests.
    pub reason: Option<BuildReason>,
    /// True when this build is invoked from a process that will exit shortly
    /// after `run_pipeline` returns (CLI subcommands, snapshot tests). Such
    /// callers cannot rely on a background task to fill the link-meta or
    /// comment cache — it gets killed before completion. When set, the build
    /// waits, under time limits, for link metadata (`build::render::blocking`)
    /// before it renders and for comments
    /// (`features::sync::refresh_comments_for_exiting_build`) before they are
    /// read into its pages. Defaults to
    /// `false`; only `start_cli_build` and `build_sync` flip it.
    ///
    /// Note: this is NOT derivable from `progress` or the host ports. The
    /// moss binary is a Tauri app even in CLI mode, so a shell can be
    /// attached. And `progress: Null` is used by GUI-initiated rebuilds
    /// (deploy, plugin install, watch) where the runtime IS alive — those
    /// must NOT fetch synchronously.
    pub exits_after_build: bool,
    /// CLI `--site-url` override. When `Some`, the value is passed through to
    /// `generate_blocking_content` via `SiteConfig` and ultimately consumed by
    /// `resolve_site_url` (Task 2.5). `None` everywhere except the CLI entry
    /// point that received the flag.
    pub site_url_override: Option<String>,
    /// A preview server already serving this folder, as its dispatcher knew it.
    /// Only the watcher sets it; `None` does not mean nothing is serving.
    pub server_port: Option<u16>,
    /// Promotion epoch minted at ADMISSION by the per-folder rebuild worker
    /// (`build_shell::watch::worker`), `None` for every other caller.
    ///
    /// The epoch is what orders this build against other builds of the same
    /// folder at promotion time (`lifecycle::promote`). Minting it when the
    /// worker dequeues the request — rather than when the build finishes —
    /// means a build that wedges and un-wedges after its successor can never
    /// mint a newer epoch and promote stale output over it (the
    /// zombie-promotes-stale defect). `None` preserves the old post-build
    /// mint exactly, which is safe wherever builds of a folder are strictly
    /// serialized (CLI, deploy, plugin install).
    pub admission_epoch: Option<u64>,
    /// What is serving this folder RIGHT NOW — supplied by the app half
    /// (`build_shell::live_port_resolver`), `None` for CLI and headless builds.
    /// Both fields' reasoning lives on
    /// [`ports::LivePortResolver`](crate::build::ports::LivePortResolver).
    pub live_port: Option<crate::build::ports::LivePortResolver>,
    /// `(old, new)` source paths of the renames a watch batch saw,
    /// project-relative with `/` separators, for the `FileChanged` the build
    /// sends when it shows its render (through `host.events`, on every
    /// shown render). Pairs that turn out stale are dropped there.
    pub rename_pairs: Vec<(String, String)>,
}

impl PipelineConfig {
    /// The source folder path (was the `source: PathBuf` field).
    pub fn source(&self) -> &Path { self.root.path() }

}

/// The reporter to use for Tier-1 (loading-screen) progress, if anything is
/// listening for it.
///
/// `None` is not "no reporter" — it is "Tier-1 has nowhere to go", which is the
/// case for stdout and null. That distinction is load-bearing: before this was
/// a port it read `Option<&Channel>`, so in CLI mode `send_progress` was a
/// no-op and the CLI printed its own coarse progress instead. Returning the
/// reporter unconditionally here would push every fine-grained pipeline step to
/// stderr. See `reporter::BuildReporter::wants_tier1`.
pub(crate) fn tier1_reporter(sink: &ProgressSink) -> Option<ProgressSink> {
    sink.wants_tier1().then(|| sink.clone())
}

/// Lightweight homepage detection for use outside the full scan pipeline.
///
/// Lists `.md` files in the root directory and uses moss-core's home file
/// detection to find the homepage (index.md, readme.md, _index.md, etc.).
/// Does NOT do a full recursive scan — just a single directory listing.
///
/// Skips root agent-config files, which the scanner also skips but this raw
/// `read_dir` would not: `detect_home_file_in_folder` falls back to "first
/// document alphabetically", so `AGENTS.md` wins any folder without an
/// `index.md` and elects a homepage the scan refuses to publish.
pub fn quick_detect_homepage(root: &VaultRoot) -> Option<String> {
    let filenames: Vec<String> = std::fs::read_dir(root.path())
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| moss_core::source_edit::policy::is_page_path(&e.path()))
        .filter(|e| !scan::classify::is_agent_config_name(&e.file_name().to_string_lossy()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    let filename_refs: Vec<&str> = filenames.iter().map(|s| s.as_str()).collect();
    moss_core::home::detect_home_file_in_folder(&filename_refs, root.name())
        .map(|s| s.to_string())
}

/// Resolve the site name from the homepage file's frontmatter title or folder
/// name, at context-construction time (before the full build pipeline runs).
///
/// The structural index-stem-vs-folder-name decision is owned by
/// `moss_core::home::site_name` — the SAME owner the render pipeline's
/// `<title>`/`og:title` route through — so this no longer duplicates
/// the pipeline's title logic. The only work done here is the legitimate I/O:
/// reading the homepage file to recover its frontmatter `title:`.
///
/// Body-`# H1` is intentionally NOT consulted: moss never sources a page title
/// from body content (Obsidian-match, 2026-05-30). The previous `extract_h1_heading`
/// fallback here contradicted that rule and was the duplicate this consolidates
/// away.
///
/// Note: The lightweight frontmatter parser handles unquoted, double-quoted,
/// and single-quoted title values. It does not handle multi-line YAML values
/// or escaped quotes — acceptable for site title use cases.
pub fn resolve_site_name(root: &VaultRoot, homepage_file: Option<&str>) -> Option<String> {
    // Legitimate I/O: read the homepage's frontmatter `title:` (if any).
    let frontmatter_title = homepage_file.and_then(|homepage| {
        let full_path = root.path().join(homepage);
        std::fs::read_to_string(&full_path)
            .ok()
            .and_then(|content| extract_frontmatter_title(&content))
            .filter(|t| !t.trim().is_empty())
    });

    // Delegate the structural decision (index-stem/self-named → folder name,
    // else frontmatter title, else folder name) to the shared owner.
    // `name_opt()` keeps the `None`-for-`/` shape this function always had.
    root.name_opt().map(|folder| {
        moss_core::home::site_name(homepage_file, frontmatter_title.as_deref(), folder)
    })
}

/// Extract the `title` field from a document's frontmatter (either dialect).
///
/// Performs a lightweight line-by-line parse -- no full YAML parser needed.
fn extract_frontmatter_title(content: &str) -> Option<String> {
    // Where the block ends is `frontmatter_span`'s call, for both dialects; a
    // simplified-frontmatter page used to come back titleless without it.
    let span = moss_core::frontmatter::frontmatter_span(content)?;
    // Char-aligned: `fields` is a line-boundary range from the splitter.
    #[allow(clippy::string_slice)]
    let fields = &content[span.fields];

    for line in fields.lines() {
        // Only match top-level keys (not indented nested YAML)
        if let Some(rest) = line.strip_prefix("title:") {
            let value = rest.trim();
            // Strip surrounding quotes if present
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value);
            return Some(value.to_string());
        }
    }

    None
}

/// Whether `fingerprint` differs from the last one logged for the site at
/// `folder`, and remember it. One line per change per site keeps the context a
/// support reader needs without repeating it on every rebuild.
fn fingerprint_changed(folder: &str, fingerprint: &str) -> bool {
    static LAST: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::LazyLock::new(Default::default);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.get(folder).map(String::as_str) == Some(fingerprint) {
        return false;
    }
    last.insert(folder.to_string(), fingerprint.to_string());
    true
}

fn collect_native_slots_for_documents(
    folder_path: &str,
    cached_domain_config: crate::config::deployment::DomainDeploymentConfig,
    project_structure: &ProjectStructure,
    pages: Vec<crate::build::types::ParsedDocument>,
    start_server: bool,
    site_lang: &str,
    site_comments: Option<bool>, // see generate_native_slots's own param doc
    input_evidence: Option<&crate::build::cloud_ledger::InputEvidence>,
) -> crate::build::enhance::ResolvedSlots {
    // `get_services_config` falls back to the home page's `analytics:` front
    // matter in memory.
    let services_config = crate::build::site_config::get_services_config(folder_path)
        .unwrap_or_default();

    if let Err(problem) = services_config.validate() {
        crate::build::cli_output::log_warn_problem!("{problem}");
    }
    let channels_config = crate::plugins::discovery::get_channels_config(folder_path)
        .unwrap_or_default();
    let email_channel_installed = channels_config.is_installed("email");
    let matters_domain = crate::build::features::comment::resolve_matters_domain(
        &crate::build::site_config::resolve_environment(folder_path),
        None,
    )
    .unwrap_or_else(|| {
        crate::build::features::comment::MATTERS_DOMAIN_FALLBACK.to_string()
    });
    let comments_enabled = services_config.comments_on().is_some();
    let has_inline_subscribe = pages.iter().any(|p| p.features.inline_subscribe);
    let has_footer_file = pages.iter().any(|p| p.slot_only || p.slot.is_some());

    // Site fingerprint: a PII-free, one-line summary of the build-shaping state
    // that decides footer chrome + slot resolution. Emitted BEFORE the
    // no-services early-return below, so the services-free case is covered
    // too; names and counts only. Logged when it changes, not on every build.
    let fingerprint = format!(
        "site fingerprint: pages={}, email_installed={}, comments={}, seta_site={}, footer_md={}, inline_subscribe={}, analytics={}",
        pages.len(),
        email_channel_installed,
        comments_enabled,
        cached_domain_config.seta_site_id().is_some(),
        has_footer_file,
        has_inline_subscribe,
        services_config.analytics.is_some(),
    );
    if fingerprint_changed(folder_path, &fingerprint) {
        log::info!(target: "moss::build", "{fingerprint}");
    }

    // Record the site's audiences ({scope, lang}) so every reader — the email
    // settings command — gets EXACTLY what the build
    // derived, with no re-derivation drift. Same judge
    // (`derive_language_sections`) as the subscribe form's supported_scopes, so
    // form and picker agree.
    //
    // ABOVE the no-services early-return: this is the site's language, not an
    // email detail, and a vault with no services installed has one too. It was
    // written below the guard until 2026-08-31, which was invisible while the
    // root language also lived in config.toml. Best-effort: a write failure
    // must not fail the build (readers fall back to a fresh derive).
    {
        // The ROOT audience (scope "") leads the list, carrying the language the
        // build just resolved. It used to be prepended by `email_site_langs`
        // from `[site] lang` in config.toml — a value the build wrote there and
        // read back. The build knows the language; writing it into the artifact
        // it already emits every build is what let the config write go away.
        let sections =
            crate::build::features::email::site_audience_list(Some(site_lang), &pages);
        let meta_path =
            crate::moss_paths::MossPaths::new(Path::new(folder_path)).site_languages();
        if let Ok(json) = serde_json::to_string(&sections) {
            let _ = crate::build::io_utils::write_output(&meta_path, json.as_bytes());
        }
    }

    // Subscribe-family membership (`email` channel / inline `:::subscribe`) is
    // single-sourced through `should_inject_subscribe_assets` so this early-return
    // guard and the downstream injector cannot drift.
    if !(services_config.analytics.is_some()
        || services_config.comments.is_some()
        || services_config.email.is_some()
        || cached_domain_config.seta_site_id().is_some()
        || comments_enabled
        || crate::build::features::should_inject_subscribe_assets(&pages, email_channel_installed)
        || has_footer_file
        || crate::build::footer::has_cached_folder_slots(folder_path)
        || pages.iter().any(|p| !p.features.block_assets.is_empty()))
    {
        return crate::build::enhance::ResolvedSlots::empty();
    }

    let article_map_path = crate::moss_paths::MossPaths::new(Path::new(folder_path)).article_map();
    let native_article_map = load_article_map_for_features(&article_map_path);
    let domain = cached_domain_config.domain.clone();
    // Walks every image and video, so built only when a colophon first reads it.
    let media_lookup = std::cell::LazyCell::new(|| crate::build::media::dimensions::MediaDimensionLookup::new(
        &project_structure.image_files,
        &project_structure.video_files,
        // Feature/email path: no dir_overrides in scope here. Base slugification
        // (empty map) matches feature-page cover/slug URLs; a per-folder slug
        // override does not reach this snapshot. See BUG 6 notes on the lookup.
        &std::collections::HashMap::new(),
        // Feature/email path: no `BuildServices` here, so no variants.
        None,
        // Keyed by the same base slugification as the dims above, so a picture
        // under an overridden folder misses both and gets no srcset at all.
        &crate::build::media::rungs::KeptRungs::load(&crate::moss_paths::MossPaths::new(Path::new(folder_path))),
    ));

    crate::build::features::generate_native_slots(
        &services_config,
        folder_path,
        email_channel_installed,
        &matters_domain,
        &native_article_map,
        &pages,
        &site_lang,
        domain.as_deref(),
        &cached_domain_config,
        start_server,
        Some(&|| &*media_lookup),
        site_comments,
        input_evidence,
    )
}

// ---------------------------------------------------------------------------
// Unified pipeline entry point
// ---------------------------------------------------------------------------

/// Unified pipeline function -- the single source of truth for build.
///
/// All entry points (`build`, `build_with_options`, `build_sync`,
/// `build_folder`) build a [`PipelineConfig`] and delegate here.
/// Behavioral differences (progress delivery, plugin participation, server
/// startup) are expressed in the config, not as branching logic.
///
/// # Returns
/// * `Ok(String)` -- success message with build summary
/// * `Err(String)` -- error message describing what went wrong

/// Read the deploy plugin's `video_max_size_mb` config value.
///
/// Which plugin that is comes from [`site_config::current_deploy_plugin`], the
/// one resolver every "where does this site publish" question asks. It used to
/// ask `get_deploy_plugin_readonly` instead, which falls back to the sole
/// installed deploy plugin — so a moss-hosted vault with a deploy plugin
/// installed encoded every video under that plugin's cap while publishing
/// nowhere near it.
///
/// Returns `Some(mb)` if a deploy plugin is in effect and has a
/// `video_max_size_mb` setting, otherwise `None` (the caller uses the generic
/// default). Read once per build by `run_pipeline` and carried on
/// `BuildServices`; the video worker used to call this itself, which put plugin
/// discovery and the manifest schema inside the compiler — both forbidden
/// there by name.
pub fn deploy_video_max_size_mb(folder_path: &str) -> Option<u32> {
    use crate::plugins::discovery::{get_plugin_config_with_defaults, load_installed_plugin};
    let plugin_name = crate::build::site_config::current_deploy_plugin(folder_path)?;
    // Overlay persisted values on the plugin's manifest-declared defaults, so an
    // unset `video_max_size_mb` still honors the plugin author's cap instead of
    // falling through to the generic VideoCompressionConfig default.
    //
    // Read the installed manifest directly rather than via `discover_plugins`:
    // discovery's first act is `ensure_bundled_plugins_installed`, which would
    // turn this read into a write over installed plugin code.
    let defaults = load_installed_plugin(folder_path, &plugin_name)
        .map(|p| p.manifest.config)
        .unwrap_or_default();
    let config = get_plugin_config_with_defaults(folder_path, &plugin_name, &defaults);
    config.get("video_max_size_mb")?.as_u64().map(|v| v as u32)
}

/// The video cap this build should use, or `None` to fall back to the generic
/// default.
///
/// A named function rather than an inline `if` so the `--no-plugins` guard is
/// testable. It is the whole of the guard: under `PluginMode::Skip` the deploy
/// plugin is never consulted, because consulting it means asking discovery,
/// and discovery writes.
pub fn video_cap_for_build(skip_plugins: bool, folder_path: &str) -> Option<u32> {
    if skip_plugins {
        return None;
    }
    deploy_video_max_size_mb(folder_path)
}

/// Read the value a build's cache keys are derived from.
///
/// Split out of `run_pipeline` so it can be tested directly. It is the only
/// thing standing between an injected `CacheKeyInputs` and a stub: every
/// in-tree pipeline test supplies a literal fingerprint, so a regression that
/// filled this with an empty string would leave the whole workspace green
/// while silently disabling "the moss binary changed, re-render everything".
///
/// Took a `folder_path` for the second key, a digest over installed enhance
/// plugins, until that capability was retired.
pub fn sample_cache_keys() -> crate::build::ports::CacheKeyInputs {
    crate::build::ports::CacheKeyInputs {
        builder: crate::plugins::fingerprint::builder_fingerprint(),
    }
}

/// Makes `hashes` the watcher's refresh baseline, only while `render` is what
/// the preview shows.
///
/// A withheld render was never shown and a cancelled build has no render.
/// Stashing either's hashes poisons the baseline: the next build's
/// `changed_output_files` diff (`watch::RefreshPlan`) then compares against
/// output the user never saw, drops pages edited before it, and the preview
/// silently never refreshes. An older render's tail is refused the same way
/// once a newer render is shown.
///
/// The top-level listing the build took before its scan rides the same guard:
/// the sweep skips an entry-set change only when a shown build listed it.
pub(crate) fn stash_shown_build(folder_path: &str, render: Option<&crate::build::lifecycle::Render>, hashes: crate::types::content::SiteHashes, listing: Option<Vec<PathBuf>>) {
    let Some(render) = render else { return };
    render.while_shown(|| {
        let records = crate::system::build_records::records();
        records.record_content_hashes(folder_path, hashes);
        if let Some(listing) = listing {
            records.record_scanned_listing(folder_path, listing);
        }
    });
}

/// Run one build end to end, then log the single `build.summary` INFO line
/// aggregating every phase/count `run_pipeline_body` recorded — see
/// `build/phase.rs`'s module doc for why the collector needs its own
/// wrapper rather than living inside the traced body: the body's
/// `Result<String, String>` has no room to carry timing data back out, and
/// `PHASE_TIMINGS`-equivalent state must be gone by the time this fn
/// returns, not read after the fact from a task that no longer exists.
pub async fn run_pipeline(mut config: PipelineConfig) -> Result<String, String> {
    if !config.trigger.announces() {
        config.progress = std::sync::Arc::new(ports::reporter::Unannounced(config.progress));
        let host = &mut config.host.services.reporter;
        *host = std::sync::Arc::new(ports::reporter::Unannounced(host.clone()));
    }
    // Ownership precedes migrations, cache leases and render/output writes.
    // The server retains a shared guard when this build returns.
    let _owner = crate::ops::serve::ownership::acquire_for_folder(
        config.source(), crate::ops::serve::ownership::HostKind::Cli,
        crate::system::app_version().to_string(), String::new(),
        if config.start_server && config.watch { crate::ops::serve::ownership::OnConflict::StandBy }
        else { crate::ops::serve::ownership::OnConflict::Refuse }, None,
    ).await?;
    let _activity = crate::platform::begin_build();
    let pipeline_start = std::time::Instant::now();
    let (result, collector) = crate::build::phase::with_collector(async {
        let reads_before = cloud_readiness::download_reads();
        let result = run_passes(&config).await;
        cloud_readiness::record_download_pool(reads_before);
        result
    }).await;
    crate::build::phase::finish_build(&collector, pipeline_start.elapsed(), &result, config.source(), &config.trigger, config.reason);
    result
}

use crate::build::media::promise::{drive_passes, Pass, PassOutcome};

async fn run_passes(config: &PipelineConfig) -> Result<String, String> {
    let passes = drive_passes(config.plugins, |pass| run_pipeline_body(config, pass)).await;
    end_build(&config.progress, &config.host.events, passes)
}

/// Tells the shells how the whole build ended. Only the passes' joint result
/// counts: a second pass that fails leaves the first pass's sealed site.
pub(crate) fn end_build(progress: &ProgressSink, events: &ProgressSink, passes: Result<(PassOutcome, bool), BuildStopped>) -> Result<String, String> {
    match passes {
        Ok((outcome, completion_held)) => {
            if completion_held {
                emit_build_complete(progress, outcome.port, outcome.is_empty, None);
            }
            Ok(outcome.message)
        }
        Err(stopped) => {
            report_failure(events, &stopped);
            Err(stopped.into_message())
        }
    }
}

/// Tells the shells a build failed, so the line does not stay on "Updating…".
pub(crate) fn report_failure(events: &ProgressSink, stopped: &BuildStopped) {
    if !stopped.shells_know() {
        events.report(&progress::PipelineEvent::Error { phase: "build".to_string(), message: stopped.message().to_string() });
    }
}

/// The "Build complete" progress event. `port` is what the preview server is
/// listening on right now, if one is; `reloads` is whether a paint follows it.
fn emit_build_complete(progress: &ProgressSink, port: Option<u16>, is_empty: bool, reloads: Option<bool>) {
    progress::emit_event(
        progress,
        &progress::PipelineEvent::Progress {
            step: "build".to_string(),
            message: "Build complete".to_string(),
            percentage: 100,
            completed: true,
            port,
            is_empty: Some(is_empty),
            reloads,
        },
    );
}

async fn run_pipeline_body(config: &PipelineConfig, pass: Pass) -> Result<PassOutcome, BuildStopped> {
    use crate::build::phase::PhaseTrace;
    let _pipeline_trace = PhaseTrace::start("run_pipeline");
    let folder_path = config.root.as_str().to_string();

    if folder_path.is_empty() {
        return Err("Empty folder path provided".into());
    }

    // This build's ordered identity is acquired before any work that can
    // complete after another admitted build. The projection tail carries this
    // value to its atomic install; it must never mint one after rendering.
    let build_generation = config
        .admission_epoch
        .unwrap_or_else(crate::build::ship::next_promotion_epoch);

    // This build may write the object store and staging from here until its
    // background workers join: scan stores blobs, render and the media workers
    // write staging. While the lease is open no other build of this folder may
    // unlink from staging (`lifecycle::park_for_rebuild`). It rides into the
    // pipeline's background handle, and a retried attempt takes a fresh one if
    // the first attempt's handle took it down with it.
    let lifecycle_paths = crate::moss_paths::MossPaths::new(config.source());
    // A build with no place on this computer for its output stops here, so
    // the output never lands in the folder.
    let build_root = lifecycle_paths.resolve_build_root()?;
    // A sweep an earlier run's exit cut off resumes during this build.
    crate::build::store_gc::sweep_in_background(crate::build::store_gc::gone_dir(&lifecycle_paths.generations_dir()));
    log::info!(target: "build", "build.root {}", build_root.display());
    let cache_lease = std::sync::Arc::new(std::sync::Mutex::new(Some(
        crate::build::lifecycle::cache_write_lease(&lifecycle_paths),
    )));

    // Bring `.moss/` up to date before ANYTHING reads it. This used to sit
    // inside `pipeline::run`, which put it after the `[services]` read that
    // feeds the native-process sync — so a site still on the pre-v2 schema
    // spawned comment/review sync with default service settings on its first
    // build after upgrading, `v1_to_v2` being the step that reshapes
    // `[services]`. Hoisting it to the entry point makes migration persistence
    // a precondition the entry point satisfies, and it closes that ordering
    // hole on the way.
    config.host.store.run_vault_migrations(&config.root);
    // Before anything below reads `.moss/`. A later write there (a
    // migration of the build tree) moves the next build's record, which costs
    // that build one full render, never a stale page; process hooks remeasure.
    let options = crate::build::inputs::options(config.site_url_override.as_deref(), matches!(pass.plugins, PluginMode::Skip), config.source());
    let mut last_seal = incremental_gates::LastSeal::read(config.source(), options.clone(), config.exits_after_build && !config.defers_image_placeholders());

    // Derive the .moss dir — always present, used as the preview-server dedup key.
    let moss_dir_path = config.source().join(".moss");
    let moss_dir_str = moss_dir_path.to_string_lossy().to_string();

    // allow:raw_write `.moss` itself
    std::fs::create_dir_all(&moss_dir_path).map_err(|e| format!("Failed to create .moss directory: {}", e))?;
    let paths_at_start = crate::moss_paths::MossPaths::from_moss_dir(moss_dir_path.to_path_buf());
    // An edit's rebuild skips it; the next full build takes what synced since.
    let full_build = !config.trigger.is_watch_batch();
    if full_build { crate::build::lifecycle::tree_migration::fold_store_copies(&paths_at_start) }
    crate::infra::moss_paths::move_local_facts_out(&paths_at_start);
    crate::vault::synced_siblings::reconcile_synced_state(&paths_at_start);

    crate::infra::moss_paths::ensure_moss_gitignore(&moss_dir_path)?;
    crate::infra::moss_paths::note_hidden_moss_files(config.source());

    // Retire what an older moss left behind: the synced ~5 MB copy of the
    // record of what is live in `.moss/data/`, which on one vault was the
    // single file a provider would not hand back, plus the legacy
    // output roots and a directory-shaped `current` that fails every
    // promotion. Per build, not per folder-open — neither location is watched,
    // so a file that finally syncs mid-session has no other trigger.
    crate::build::manifest::live_baseline::migrate(&crate::moss_paths::MossPaths::new(
        config.source(),
    ));
    crate::infra::moss_paths::retire_legacy_roots(&lifecycle_paths);

    // Keep this project's coding-agent guidance current — see `SYNC_TRIGGERS`.
    if !pass.repeat {
        crate::cli::agents::sync::sync_after_build(config.source(), full_build);
        if full_build { crate::platform::folder_icon::mark_moss_folder(config.source()) }
    }

    // What to serve from the moment the server is ready, before this rebuild
    // produces annotated /staging: the last frozen generation (current → gen)
    // if it exists, else /staging — see initial_serve_dir().
    let initial_serve_dir = crate::moss_paths::MossPaths::new(config.source()).initial_serve_dir();

    // CRITICAL (C3 / regression cce38aa0fc): in GUI mode the preview SERVER
    // reads the app-MANAGED cell, so the build must run against that SAME Arc —
    // otherwise showing staging at build completion writes a disconnected Arc
    // the server never sees. Share the managed Arc (GUI) or a fresh one (CLI).
    // The CLI case is NOT "no live server" — `moss build --serve` runs one here,
    // so the fresh Arc is handed to `start_preview_server` below.
    let shared_dir = config
        .host
        .site_dir
        .clone()
        .unwrap_or_else(|| crate::moss_paths::Served::of(&lifecycle_paths, initial_serve_dir.clone()).into_cell());
    let standalone_state = SiteDirectoryState { current_dir: shared_dir };
    // Points the cell here only if it names nothing or another folder: every
    // later move belongs to `lifecycle`, which never steps the preview back to
    // a generation older than the render on screen.
    // `cache_lease` above already holds this folder's record.
    let _ = crate::build::lifecycle::adopt_server(&lifecycle_paths, &standalone_state.current_dir);

    // Start preview server FIRST — before scan, before anything. The shared Arc
    // already rests on initial_serve_dir (the frozen `current` generation when the
    // site was built before), so the server serves the last-built HTML immediately
    // while we rebuild in the background.
    let port = if config.start_server {
        // Hand the server THIS build's cell — in CLI mode that is the only way it
        // learns that the render moved it to staging.
        let cell = Some(standalone_state.current_dir.clone());
        let launched = match config.host.launch_server.as_ref() {
            Some(launch) => launch(moss_dir_str.clone(), cell).await,
            None => Err("this host provides no preview server".to_string()),
        };
        match launched {
            Ok(p) => {
                log::info!("🚀 Preview server started on port {}", p);
                Some(p)
            }
            Err(e) => {
                log::info!("⚠️ Preview server failed to start: {}", e);
                // Surface the failure to the frontend. Without this, the
                // pipeline still completes with `port: None` and the panel
                // silently warns then sits at the last BackgroundProgress
                // value forever. The typed event lets `preview-state.ts`
                // flip to an error state and unblock the user.
                config.host.events.report(&progress::PipelineEvent::PreviewServerFailed {
                    message: e.clone(),
                    open_in_another_app: crate::ops::serve::ownership::open_in_another_app(&standalone_state.current_dir).await,
                });
                return Err(BuildStopped::told(e));
            }
        }
    } else {
        config.server_port // what its dispatcher knew; `live_port` knows now
    };

    // Asked wherever used, never resolved once and carried — and asked through
    // the seam, so this file never calls into `build_shell`:
    let port_now = crate::build::ports::port_of_this_build(port, config.live_port.clone());
    // Tell the frontend the port early, so the previous build's pages are on
    // screen in milliseconds — but only while those pages are still
    // recognizably this site. Withholding this leaves the user on the
    // blueprint grid and its build progress, which beats watching a broken
    // version of their own work. See `build::prior_output`.
    if let Some(p) = port_now() {
        // Not from `cache_keys` — that is sampled later, after process hooks.
        // The builder half is a memoized constant for the life of the process
        // (`OnceLock` in `plugins::fingerprint`), so reading it here and there
        // cannot disagree; only the plugin half is timing-sensitive.
        let prior = prior_output::classify_prior_output(
            config.source(),
            &initial_serve_dir,
            &crate::plugins::fingerprint::builder_fingerprint(),
        );
        log::info!("Prior output for early preview: {:?}", prior);
        if prior.may_show_early() {
            pipeline::send_progress(Some(&*config.progress), "server-ready", "Loading preview...", 5, false, Some(p), Some(false));
        }
    }

    // Below the server launch: a serving build that stops has already put the
    // sealed generation on screen.
    let at_entry = match incremental_gates::stop_at_entry(config, pass, &mut last_seal, options.clone(), port_now()).await {
        Ok(outcome) => return Ok(outcome),
        Err(at_entry) => at_entry,
    };

    // --- SCAN ONCE at pipeline start ---
    // Build ProjectInfo + ProjectStructure once; shared by all consumers
    // (process hooks, enhance, build).
    // Before the scan, so the scan saw every entry it names.
    let scanned_listing = watch::scope::watch_targets_with_error(Path::new(&folder_path)).ok()
        .map(|targets| targets.into_iter().map(|(path, _)| path).collect::<Vec<_>>());
    let _scan_trace = PhaseTrace::start("scan");
    let scan_failure = |failure: scan::scan::ScanFailure| {
        let evidence = cloud_ledger::InputEvidence::new(config.source());
        evidence.require(config.source(), cloud_ledger::InputRole::DirectoryStructure);
        evidence.read_error(config.source(), failure.to_string());
        crate::system::build_records::records().install_publish_preflight(
            &folder_path, types::PublishPreflightProjection {
                build_generation, missing_references: Vec::new(), unresolved_inputs: evidence.unresolved_structural(),
                drafts_linked: Vec::new(), remote_pictures: Vec::new(), unlinked_folders: Vec::new(),
            },
        );
        if matches!(&failure, scan::scan::ScanFailure::Storage(unavailable) if unavailable.pending.is_some()) {
            cloud_readiness::raise_gate_for_a_deferred_build(
                &folder_path, 0, &[], config.progress.as_ref(), &failure.to_string(),
            );
        } else {
            // A terminal scan error supersedes the previous deferred attempt.
            // The host reports the actual failure; it must not inherit a stale
            // cloud waiting latch or announce a usable generation.
            cloud_readiness::take_gate(&folder_path);
        }
        format!("Failed to scan folder: {}", failure)
    };
    let (project_info, project_structure) = {
        let ps = scan::scan::scan_folder_with_dedup_emit_with_error(
            &folder_path,
            config.host.shell.as_ref().map(|s| &*s.metadata_dedup),
            config.host.shell.as_ref().map(|s| &s.scan_events),
            config.defers_image_placeholders(),
            cloud_readiness::storage::OperationOwner::of(config.host.services.session.as_ref()),
        )
        .map_err(&scan_failure)?;
        let pi = ProjectInfo::from_structure(&ps, &config.root);
        (pi, ps)
    };

    drop(_scan_trace);

    // Derive plugin wait behavior from PluginMode
    let skip_plugins = matches!(pass.plugins, PluginMode::Skip);
    let skip_process = matches!(pass.plugins, PluginMode::SlotsOnly);

    // Honor PluginMode::NonBlocking's contract ("Fire process hooks, don't wait
    // — preview mode") on the LIVE-PREVIEW path (NonBlocking + a running server).
    // There the process hook (e.g. the whole Matters sync, minutes long) runs
    // DETACHED: the first build below paints immediately on pre-hook content and
    // the file watcher fills articles in progressively as the download lands —
    // instead of the preview sitting blank until the entire sync finishes and
    // then dumping every article at once.
    //
    // Everything else still AWAITS inline:
    //  - Blocking (moss build / publish): derivations and the enhance hook
    //    must read complete process output
    //    (e.g. comment.json). The detached path preserves this via the file
    //    watcher — its final debounce batch re-runs the pipeline (enhance
    //    included) on the complete on-disk output (see the detached branch below).
    //  - A NonBlocking build with no server (rare, non-preview) stays one-shot.
    let detach_process =
        matches!(pass.plugins, PluginMode::NonBlocking) && config.start_server;
    let wait_process = !detach_process;

    // Execute process hooks (unless plugins are skipped or SlotsOnly).
    // SlotsOnly skips process hooks — they fetch external data (e.g., Matters sync)
    // and should only run on the initial build, not on every file-edit rebuild.
    // Whether plugins run is a Config decision, never a routing fork:
    // a missing `AppHandle` is not a licence to build a plugin-less site behind
    // the user's back. The process path needs no app.
    let process_hooks_handle: Option<crate::build::ports::spawner::Joining> =
        if !skip_plugins && !skip_process {
            Some(spawn_process_hooks(
                &folder_path,
                config.host.plugins.clone(),
                &*config.host.spawner,
                project_info.clone(),
                if detach_process { crate::plugins::hook_state::AskedBy::Person } else { crate::plugins::hook_state::AskedBy::Build },
            ))
        } else { None };

    if let Some(handle) = process_hooks_handle {
        if wait_process {
            let _trace = PhaseTrace::start("process_hooks_await");
            // Blocking build: wait for the hook, so derivations and the enhance
            // hook read its complete output under `.moss/`.
            let await_start = std::time::Instant::now();
            progress::announce_process_hook_wait(&config.progress, port_now());
            if let Err(e) = handle.await {
                log::info!("process hook task failed: {}", e);
            }
            let waited_ms = await_start.elapsed().as_millis();
            progress::announce_process_hook_done(&config.progress, waited_ms, port_now());
            // This build renders what the hook wrote under `.moss/`, so it
            // proves from a measurement taken after it.
            last_seal.remeasure(config.source(), options);
        } else {
            // Live preview (NonBlocking + running server): honor the contract —
            // do NOT await. `spawn_process_hooks` already runs the hook in its
            // own detached task, and dropping a `Spawner::spawn` handle detaches
            // rather than aborts (the underlying runtime aborts only via an
            // explicit `.abort()`), so dropping it here lets the run complete. The first build below paints the
            // shell immediately; the file watcher then rebuilds as the hook's
            // output lands, and its FINAL batch re-runs the enhance hook on the
            // COMPLETE process output — the watcher watches `.moss/data/social/`,
            // where a build-started hook writes its comment data.
            // This preserves the invariant that made Blocking await, without
            // blocking the preview on the entire sync.
            log::info!("[diag] preview-wait: process hooks detached — preview paints now, watcher fills as sync lands");
            drop(handle);
        }
    }

    let last_seal = std::sync::Arc::new(last_seal);

    // Sample the cache keys here, and only here.
    //
    // "Here" is load-bearing in two directions. It is *after* the process
    // hooks, because a hook writes files into `.moss/plugins/<name>/` and the
    // plugin digest hashes every file in that directory — sampling earlier
    // records a digest of the folder as it was before the hook touched it, so
    // the change lands one build late. And it is *once*, because the GUI and
    // the CLI both funnel through `run_pipeline`: two sampling sites would let
    // the two binaries derive different keys for the same folder, a divergence
    // `build_parity_test` cannot see because it compares emitted bytes rather
    // than what was reused. See `ports::CacheKeyInputs`.
    let cache_keys = sample_cache_keys();

    // Derivations come from the same admitted plugins the hooks above ran
    // from, read after them: a hook may have installed one.
    let derived_site = crate::system::derive::site::DerivedSite::load(!skip_plugins, std::path::Path::new(&folder_path), config.host.services.derived_work_gate());

    crate::build::template_check::warn_template_problems(Path::new(&folder_path));

    // Cache domain config once — reused by native process, feature slots, and build.
    // Avoids re-reading and re-parsing .moss/state.toml on every access.
    let cached_domain_config = crate::build::site_config::get_domain_config(&folder_path)
        .unwrap_or_default();

    // --- NATIVE PROCESS PHASE ---
    //
    // Comment + review fetches are network I/O and MUST NOT sit on the build's
    // critical path. We spawn them as a background task; their output (written
    // to .moss/data/social/*.json) is read by the NEXT build's enhance phase.
    //
    // Architectural invariant: `run_pipeline` waits on the network only where
    // `config.exits_after_build` (CLI / snapshot tests) leaves no long-lived
    // runtime and no next build: the link-meta fetch before render
    // (`build::render::blocking`) and the comment refresh in the slot resolver
    // below (it needs this build's article map), both under a time limit. The
    // refresh runs while the build holds the folder lock, so an app building
    // the same folder waits on it for up to that limit. GUI builds never
    // fetch inline — the background task handles them async. If you find yourself wanting to add a NEW network fetch —
    // don't. Spawn it from `features::sync` so build still returns immediately
    // when the upstream is slow or unreachable.
    //
    // Skipped during SlotsOnly (watch rebuilds) — those run frequently and
    // would otherwise pile up sync tasks. The `features::sync` module also has
    // a per-folder singleflight so even if SlotsOnly's behavior changes, rapid
    // rebuilds don't compound.
    if !skip_process && !config.exits_after_build {
        let _trace = PhaseTrace::start("native_process_spawn");
        crate::build::features::sync::start_background_sync(
            folder_path.clone(),
            cached_domain_config.clone(),
            // The typed bus, not `config.progress`: this completion event is a
            // frontend signal, and in CLI mode the progress sink prints to
            // stderr — routing it there would add a line `moss build` has
            // never printed.
            config.host.events.clone(),
            &*config.host.spawner,
        );
    }

    // Build the site.
    // Note: Don't error on empty folder - file watcher will detect when content arrives
    // (e.g., when process plugins download files). Frontend shows placeholder based
    // on is_empty in the progress update.

    // The host constructed BuildServices at the entry point
    // (`BuildServices::from_app` / `headless_for`); this build takes its
    // own handle on the shared Arcs.
    let mut services = config.host.services.clone();
    // Read the deploy plugin's video cap HERE, once: the video worker is a
    // leaf of the compiler and may not ask the plugin layer anything.
    // One reader means the GUI and the CLI cannot encode the same
    // video two different ways.
    // Guarded on `skip_plugins`: the read reaches `load_installed_plugin`, and
    // a `--no-plugins` build asks the plugin layer nothing at all.
    services.deploy_video_max_size_mb = video_cap_for_build(skip_plugins, &folder_path);
    services.plugins_skipped = skip_plugins;
    // Each pipeline attempt below moves its own clone of `services`
    // into `spawn_blocking`, so both `advertise_sealed` call sites (seal task,
    // exits-after-build tail) take the registry handle from here instead.
    let assets_for_advertise = services.assets.clone();

    let port_owned = port_now.clone(); // moved into whichever run-arm executes

    // Emit build-start progress for CLI (the stdout reporter prints to stderr)
    pipeline::send_progress(Some(&*config.progress), "build", "Building site...", 10, false, port_now(), None);

    // --- BUILD: Generate marked HTML, then resolve slots before artifact finalization ---
    // The internal pipeline renders HTML with <!-- slot:NAME --> markers, writes
    // the fresh article-map, calls this resolver to collect native/plugin slots
    // from the current build's documents, and injects slots before hash
    // comparison, ship_phase, and manifest seal.
    let _build_trace = PhaseTrace::start("build");
    let pipeline_build_start = std::time::Instant::now();
    // `pipeline::run()` returns `PipelineRunOutput`; `build_documents` carries the parsed page slice.
    // The parsed page slice is threaded all the way back from
    // `generate_blocking_content` so pre-finalization native slot collection
    // (`generate_native_slots`) can consult typed feature flags
    // (`features.inline_subscribe`) and reach slot-only files (`footer.md`)
    // through the same data path the rest of the build uses.
    //
    // Slots come from moss's own features only — the comment section, the
    // subscribe form, the analytics beacon. A plugin could contribute one
    // through the `enhance` capability until that capability was retired,
    // having gone three months with no implementation in any plugin, bundled
    // or WIP.
    let listing_host = (!skip_plugins).then(|| crate::build::emit::listing_style::ListingHost::new(&config.host.plugins, &folder_path));
    let refresh_comments_first = config.exits_after_build && !skip_process && at_entry == incremental_gates::AtEntry::Build { comments_refreshed: false };
    let make_slot_resolver = |folder_path_for_slots: String,
                              cached_domain_config_for_slots: crate::config::deployment::DomainDeploymentConfig,
                              project_structure_for_slots: ProjectStructure|
     -> pipeline::SlotResolver {
        let start_server_for_slots = config.start_server;
        let listing_host = listing_host.clone();
        Box::new(move |pages, site_lang, site_comments, input_evidence| {
            // The article map this build just wrote names the pages to ask about.
            if refresh_comments_first {
                let _refresh_trace = PhaseTrace::start("comment_refresh");
                crate::build::features::sync::refresh_comments_for_exiting_build(
                    folder_path_for_slots.clone(),
                    cached_domain_config_for_slots.clone(),
                );
            }
            let _slots_trace = PhaseTrace::start("slot_resolution");
            let mut slots = collect_native_slots_for_documents(
                &folder_path_for_slots,
                cached_domain_config_for_slots,
                &project_structure_for_slots,
                pages.to_vec(),
                start_server_for_slots,
                site_lang,
                site_comments,
                input_evidence,
            );
            slots.set_listing_host(listing_host);
            Ok(slots)
        })
    };

    let pipeline::PipelineRunOutput { is_empty: _is_empty, bg_handle: _bg_handle, build_documents, content_hashes, missing_references, remote_pictures, unresolved_inputs, cancelled, home_ready: _home_ready, publishable, gave_way, reloads, render, unready_derivations, folder_lock, locked_at_nanos } = {
        // One attempt: its own clones, its own `SlotResolver`.
        let attempt = || {
            let root_owned = config.root.clone();
            // Share the Arc (C3) — NOT SiteDirectoryState::new (a fresh Arc) — so the
            // pipeline's pointer moves drive the SAME state the preview server reads.
            let state_owned = SiteDirectoryState { current_dir: standalone_state.current_dir.clone() };
            let lease = cache_lease
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
                .unwrap_or_else(|| crate::build::lifecycle::cache_write_lease(&lifecycle_paths));
            let reporter_owned = tier1_reporter(&config.progress);
            let ps = project_structure.clone();
            let site_url_override = config.site_url_override.clone();
            let (trigger, builder, last_seal) = (config.trigger.clone(), cache_keys.builder.clone(), last_seal.clone());
            let search_freshness = search_lane::Freshness::of(config.exits_after_build);
            let slot_resolver = make_slot_resolver(folder_path.clone(), cached_domain_config.clone(), ps.clone());
            let cache_keys_owned = cache_keys.clone();
            let derived_owned = derived_site.clone();
            let (services, port_owned) = (services.clone(), port_owned.clone());
            let refresh = crate::build::watch::RefreshRequest { rename_pairs: config.rename_pairs.clone(), events: config.host.events.clone() };
            // spawn_blocking does not inherit task-locals: without this bridge
            // every phase inside pipeline::run would go unrecorded.
            let run = crate::build::phase::inherit_blocking(move || {
                let incremental = crate::build::render::IncrementalGates::for_build(&trigger, root_owned.path(), &builder, &last_seal);
                pipeline::run_leased(&root_owned, Some(&state_owned), reporter_owned.as_deref(), &port_owned, Some(&services), Some(slot_resolver), &ps, site_url_override, incremental, search_freshness, &cache_keys_owned, derived_owned, Some(lease), refresh, Some(last_seal.clone()))
            });
            let folder = folder_path.clone();
            async move {
                let built = tokio::task::spawn_blocking(run).await.unwrap_or_else(|e| Err(BuildStopped::from(format!("Build task panicked: {}", e))));
                built.inspect_err(|stopped| {
                    use crate::system::build_records::BuildEnd;
                    let end = if stopped.is_deferred() { BuildEnd::Downloading } else { BuildEnd::Failed };
                    crate::system::build_records::records().record_build_end(&folder, build_generation, end);
                })
            }
        };
        retry_once_after_discard(attempt).await?
    };
    // Feed the build.summary collector the counts that are already in scope
    // here and nowhere else convenient — reading them back out of
    // `run_pipeline`'s `Result<String, String>` after the fact isn't
    // possible, so they're recorded at the point they're computed instead.
    crate::build::phase::record_value("pages", build_documents.len());
    if !cancelled {
        // "Skipped" is every document that only fills a slot (a `partial: true`
        // file, `footer.md`): it has no page of its own, so it is not a page.
        let skipped = build_documents.iter().filter(|d| d.slot_only).count();
        crate::build::cli_output::note_built(build_documents.len() - skipped, skipped);
    }
    // Fetch the link cards this build showed waiting.
    // Asked here, by every interactive build: the comment sync above starts
    // before a build knows its links, and a watch rebuild starts no sync. A
    // build that exits fetched its cards before it rendered.
    if !cancelled && !config.exits_after_build {
        let urls = crate::build::render::grid_cells::external_urls_across_build(build_documents.iter());
        let refs: Vec<&str> = urls.iter().map(String::as_str).collect();
        crate::build::features::sync::fetch_link_meta_in_background(&refs, &moss_dir_path, &*config.host.spawner);
    }
    crate::build::phase::record_value("missing_references", missing_references.len());
    crate::build::phase::record_value("cancelled", cancelled as usize);
    crate::build::phase::record_value("publishable", publishable as usize);

    // Stash the build's IN-MEMORY content hashes (keyed by folder): the next
    // watch rebuild's refresh baseline (`watch::RefreshPlan`) and admission
    // gate read them instead of hashes.json, which a detached seal task
    // writes only after the background media phase.
    //
    // INVARIANT (gate-soundness keystone): a FAILED build must never reach
    // this block. The `?` on the pipeline result above returns first, so the
    // previous SHOWN build's stash survives as the baseline for both the
    // watcher's refresh diff and the admission-time content-hash gate. Were a
    // failed build's hashes stashed, the user's edit could compare "unchanged"
    // against output that never rendered and the retry be gated out forever.
    // Do not move this block ahead of the error return.
    stash_shown_build(&folder_path, render.as_ref(), content_hashes, scanned_listing);

    // Install this completed build's full publish evidence as one ordered
    // snapshot. An empty vector is the answer that unblocks publish; the
    // generation guard prevents an older completion from erasing newer work.
    let drafts_linked = crate::build::manifest::link_audit::drafts::drafts_linked(
        &build_documents,
        |src| std::fs::read_to_string(config.source().join(src)).ok(),
    );
    // Under the folder lock, so the records are this render's own.
    let seal_evidence = crate::build::inputs::SealEvidence::of_render(&folder_path, !cancelled && unresolved_inputs.is_empty() && unready_derivations.pending == 0, &missing_references, &drafts_linked, &remote_pictures);
    crate::system::build_records::records().install_publish_preflight(
        &folder_path,
        crate::build::types::PublishPreflightProjection { build_generation, missing_references, unresolved_inputs, drafts_linked, remote_pictures, unlinked_folders: scan::sort_inference::unlinked_folders(&build_documents) },
    );

    // Beside the other seal-time gate records: how many derived-text blocks
    // this render showed as a placeholder (a publish waits for zero), counted
    // from what it rendered. Written on every build, zero included, so a
    // rebuild that finds the text clears the refusal. A build that stopped
    // because the folder closed rendered nothing to count.
    if !cancelled {
        crate::system::build_records::records().record_pending_derivations(&folder_path, unready_derivations.pending);
    }

    // And which structural sources this build had to carry forward rather
    // than read. Same unconditional-write reasoning as the preflight projection:
    // a source that arrives fixes nothing if the CLEAN verdict never lands
    // because only failures were ever recorded.

    // The seal shares the admission-time generation with the projection. A
    // content-hash `generation_id` can never say which build is newer.
    let promotion_epoch = build_generation;

    // The seal task owns the BackgroundHandle: every build awaits its workers
    // and seals, whether or not a publish follows.

    let mut media_rerender_owed = false;
    if let Some(handle) = _bg_handle {
        if config.host.shell.is_some() || !config.exits_after_build {
            // A long-lived runtime takes the lock again for its materialize;
            // see `infra::folder_lock`'s module doc.
            drop(folder_lock);
            // Long-lived runtime — the desktop app, or a headless
            // `moss build --serve --watch` rebuild. Detached seal task,
            // announced through whichever ports fit the shell: the app's
            // webviews + AppState, or the SSE carrier. Until 2026-08-24 this
            // was three arms — app-with-AppState, an app-sans-AppState
            // "legacy" arm that awaited the workers and threw the seal away,
            // and NO arm at all for headless watch, whose rebuilds updated
            // staging forever without ever promoting a generation.
            //
            // Compute paths for this build's source folder. We need:
            //   - hashes.json (manifest persistence target)
            //   - staging (stale-cleanup target — moved here from
            //     copy_deferred_assets: cleanup must run AFTER the
            //     coordinator has merged in-flight worker EmitMessages, otherwise
            //     a freshly-written `.webp` can be deleted as "stale" before its
            //     registration is observed).
            let mp = crate::moss_paths::MossPaths::new(std::path::Path::new(&folder_path));
            let hashes_path = mp.hashes();
            let stage_dir = mp.staging_dir();

            // Acquire FolderSession clone so the spawned task can decrement
            // its UiBound counter once seal+persist completes.
            let session_opt = services.session.clone();

            // Taken BEFORE spawning so wait_for_in_flight_work gates on this
            // task starting immediately (no window where has_ui_bound() is false).
            let sealing = session_opt.as_ref().map(|s| s.hold_ui_bound());

            // The host's ports ride into the 'static task as owned Arcs —
            // which is the whole point of resolving them at the entry point:
            // nothing here holds a tauri::State across an await boundary.
            let seal_ports = SealPorts {
                events: config.host.events.clone(),
                announcer: config.host.announcer.clone(),
            };
            let store = config.host.store.clone();
            // Clone folder_path so the spawn can construct MossPaths for materialize.
            // (MossPaths is not Clone; we pass the root string and construct inside.)
            let folder_path_for_mat = folder_path.clone();
            // The encode-degrade pass's registry: the render/blocking phase
            // registered variants into it, cloned so the 'static spawned task
            // can pass it to advertise_sealed's degrade step.
            let assets_for_seal = assets_for_advertise.clone();
            // Held for the tail's life so a folder switch cannot evict this
            // folder's lifecycle record (and its promotion epoch) under it.
            let lifecycle_record = crate::build::lifecycle::lock_for(&mp);
            let encodes = config.host.services.cancellation.clone();

            // Dropping the returned Joining DETACHES the task (the runtime
            // aborts only via an explicit `.abort()`), which is exactly what
            // a detached seal wants.
            let _detached = config.host.spawner.spawn(Box::pin(async move {
                let _lifecycle_record = lifecycle_record;
                seal_ports.events.report(&crate::build::progress::PipelineEvent::BackgroundProgress {
                    task: "sealing".to_string(),
                    current: 0,
                    total: 1,
                    message: "Preparing...".to_string(),
                    completed: false,
                    advisories: vec![],
                });
                let wait = SealWait::start();
                match handle.await_completion().await {
                    Ok((sealed, cache_lease)) => {
                        log::info!(
                            "seal+persist: generation {} sealed ({} files), {}",
                            sealed.generation_id(),
                            sealed.all_files().len(),
                            wait.finish()
                        );
                        let mp_for_mat = crate::moss_paths::MossPaths::new(
                            std::path::Path::new(&folder_path_for_mat),
                        );
                        let handed_back = advertise_sealed(
                            &seal_ports,
                            &mp_for_mat,
                            &hashes_path,
                            &stage_dir,
                            sealed,
                            assets_for_seal,
                            std::sync::Arc::new(move |g: &str| store.is_pinned(g)),
                            session_opt.clone(),
                            promotion_epoch,
                            locked_at_nanos,
                            render,
                            &folder_path_for_mat,
                            SealGuards {
                                // Detached: the app or a `--serve --watch`
                                // process outlives this task and may still be
                                // reading `stage_dir`, so lifecycle licenses
                                // the sweep, or not.
                                sweep: crate::build::lifecycle::SealSweep::Serving(encodes),
                                cache_lease,
                                gave_way,
                                // Long-lived runtime: the materialize is
                                // debounced (`build::seal_phase`), and the
                                // hand-off is non-blocking, so the `sealing` hold
                                // drops once the per-build half is done.
                                handoff: Handoff::Lane,
                            },
                            seal_evidence,
                        )
                        .await;
                        debug_assert!(handed_back.is_none(), "the lane hand-off keeps nothing for its caller");
                    }
                    Err(crate::build::background::BuildError::LeftToNewerBuild) => {
                        // Like a tail that leaves to a newer sealed render: no
                        // record and no event, the newer build owes both.
                        log::info!("seal+persist: render #{} left to a newer build waiting on the same images", render.as_ref().map_or(0, crate::build::lifecycle::Render::seq));
                    }
                    Err(e) => {
                        log::error!("seal+persist: background work failed: {}", e);
                        crate::system::build_records::records().record_build_end(&folder_path_for_mat, promotion_epoch, crate::system::build_records::BuildEnd::Failed);
                        seal_ports.events.report(
                            &crate::build::progress::PipelineEvent::BackgroundProgress {
                                task: "sealing".to_string(),
                                current: 1,
                                total: 1,
                                message: "Seal failed".to_string(),
                                completed: true,
                                advisories: vec![],
                            },
                        );
                    }
                }
                // AFTER cleanup, so deploy's wait_for_in_flight_work gates on
                // the cleanup step too.
                drop(sealing);
            }));
        } else {
            // No app context AND the caller (CLI / build_sync / snapshot harness)
            // will drop the tokio runtime as soon as this returns. A detached
            // seal would be cancelled mid-write when the runtime shuts down,
            // leaving deferred assets missing from the current generation — so
            // this arm awaits the SAME tail inline. Until 2026-08-24 it was a
            // hand-copied subset of that tail, which is how it silently lacked
            // the encode-degrade pass: a background encode failure
            // shipped a live 404 inside <picture> from `moss build` while the
            // app degraded it. The host's announcer, as in the detached arm:
            // hardcoding `LogAnnouncer` here dropped the manifest a C4f hosted
            // deploy publishes. `tier2_reporter(None)` because the
            // headless carrier is the one publisher here. The session
            // is the one the CLI entry point registered — BOTH of them, since
            // 2026-08-24; `run_cli_build` (the path an ordinary `moss build`
            // takes) registered none until then, and an earlier version of this
            // comment named only `start_cli_build`. So the tail takes the same
            // stage-write guard the build's own span took. A plain CLI process
            // has no other build to contend for it; a serving process that runs
            // a one-shot build (a version saved through its HTTP carrier) does,
            // which is why every path takes the folder lock before this guard.
            let wait = SealWait::start();
            match handle.await_completion().await {
                Ok((sealed, cache_lease)) => {
                    log::info!(
                        "seal+persist (sync): generation {} sealed ({} files), {}",
                        sealed.generation_id(),
                        sealed.all_files().len(),
                        wait.finish()
                    );
                    #[cfg(test)]
                    let _ = ONE_SHOT_TAIL_TEST_HOOK.try_with(|hook| hook("rendered"));
                    let mp = crate::moss_paths::MossPaths::new(std::path::Path::new(&folder_path));
                    let Some(mut pending) = advertise_sealed(
                        &SealPorts {
                            events: config.host.events.clone(),
                            announcer: config.host.announcer.clone(),
                        },
                        &mp,
                        &mp.hashes(),
                        &mp.staging_dir(),
                        sealed,
                        assets_for_advertise.clone(),
                        std::sync::Arc::new(|_: &str| false),
                        services.session.clone(),
                        promotion_epoch,
                        locked_at_nanos,
                        render,
                        &folder_path,
                        SealGuards {
                            // Inline arm: per the comment above, the caller
                            // drops the tokio runtime as soon as this
                            // returns. The only later reader of `stage_dir` is
                            // this process's own second pass, which starts from
                            // the manifest sealed here; the sweep keeps what
                            // that manifest names. Reclaim now or never.
                            sweep: crate::build::lifecycle::SealSweep::Final(crate::build::lifecycle::final_build_permit(&mp)),
                            gave_way,
                            cache_lease,
                            handoff: Handoff::Caller,
                        },
                        seal_evidence,
                    )
                    .await
                    else {
                        unreachable!("Handoff::Caller always returns the seal")
                    };
                    #[cfg(test)]
                    let _ = ONE_SHOT_TAIL_TEST_HOOK.try_with(|hook| hook("sealed"));
                    // Held across the seal above; released by the materialize
                    // once `current` has moved. See `infra::folder_lock`.
                    pending.folder_lock = Some(folder_lock);
                    // CLI / one-shot arm: keep sealing synchronously, exactly
                    // as before this split — the caller drops the tokio
                    // runtime as soon as `run_pipeline` returns, so a
                    // debounced materialize would never get to run.
                    // Only here: this arm is a build that exits, and the owed flag is
                    // false when a watch worker took the re-render instead.
                    media_rerender_owed = pending.media_rerender_owed;
                    crate::build::seal_phase::run_now(pending).await;
                }
                Err(e) => {
                    log::error!("seal+persist (sync): background work failed: {}", e);
                    crate::system::build_records::records().record_build_end(&folder_path, promotion_epoch, crate::system::build_records::BuildEnd::Failed);
                }
            }
        }
    }

    log::debug!(target: "timing", "[pipeline] build returned: {:?}", pipeline_build_start.elapsed());
    drop(_build_trace);


    // Emit build-complete progress for CLI. Skipped for a `cancelled` result
    // (a folder-switch-mid-wait early return): that placeholder result's
    // `is_empty: true` doesn't describe a real build, and this event's
    // `port`/GUI progress channel is shared app-wide (not folder-scoped on
    // the frontend) — emitting it here could flip the CURRENT (different)
    // folder's preview to a spurious "ready, empty site" state while its own
    // build is still in flight.
    //
    // Held back while a second pass is owed: `run_passes` emits it after the last.
    if !cancelled && !media_rerender_owed {
        emit_build_complete(&config.progress, port_now(), _is_empty, reloads); // port: again about NOW
    }

    let port = port_now();
    Ok(PassOutcome { message: generated_message(config, port), owed: media_rerender_owed, is_empty: _is_empty, port })
}

/// What a finished build says it generated, and the preview's address when it
/// serves one.
fn generated_message(config: &PipelineConfig, port: Option<u16>) -> String {
    use crate::ops::serve::ownership::{generated_line, preview_ready_line};
    let paths = crate::moss_paths::MossPaths::new(config.source());
    let generated = generated_line(config.root.name_opt().unwrap_or("unnamed-site"), &paths.staging_dir(), port.is_some());
    match port {
        Some(port) => format!("{generated}\n{}", preview_ready_line(&format!("http://localhost:{port}"))),
        None => generated,
    }
}


/// Load article-map.json and convert to the ArticleInfo map needed by native features.
pub fn load_article_map_for_features(
    article_map_path: &Path,
) -> std::collections::HashMap<String, crate::build::features::ArticleInfo> {
    use crate::build::features::ArticleInfo;

    if !article_map_path.exists() {
        return std::collections::HashMap::new();
    }

    let content = match std::fs::read_to_string(article_map_path) {
        Ok(c) => c,
        Err(_) => return std::collections::HashMap::new(),
    };

    let value: serde_json::Value = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(_) => return std::collections::HashMap::new(),
    };

    let articles = match value.get("articles").and_then(|a| a.as_object()) {
        Some(a) => a,
        None => return std::collections::HashMap::new(),
    };

    let mut result = std::collections::HashMap::new();
    for (url_path, article) in articles {
        let uid = article
            .get("uid")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .to_string();

        if uid.is_empty() {
            continue;
        }

        let info = ArticleInfo {
            url_path: url_path.clone(),
            title: article
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string(),
            uid: uid.clone(),
            review_of: article
                .get("frontmatter")
                .and_then(|fm| fm.get("review_of"))
                .and_then(|r| r.as_str())
                .map(|s| s.to_string()),
            rating: article
                .get("frontmatter")
                .and_then(|fm| fm.get("rating"))
                .and_then(|r| r.as_u64())
                .map(|r| r as u8),
            cover: article
                .get("frontmatter")
                .and_then(|fm| fm.get("cover"))
                .and_then(|c| c.as_str())
                .map(|s| s.to_string()),
            comments: article
                .get("frontmatter")
                .and_then(|fm| fm.get("comments"))
                .and_then(|c| c.as_bool()),
            lang: article
                .get("frontmatter")
                .and_then(|fm| fm.get("lang"))
                .and_then(|l| l.as_str())
                .map(|s| s.to_string()),
        };

        result.insert(uid, info);
    }

    result
}

/// Image/video output-variant paths that are NEW-or-CHANGED in `sealed`
/// versus `previous`. Restricted to the image/video output buckets — the ones
/// the preview iframe can srcset-swap; notebook outputs are excluded (no swap
/// path exists yet). Every variant is mirrored into `files` with a content hash
/// (see `manifest.rs` register: ImageOutputs/VideoOutputs land in `files` too),
/// so a byte-change (source edited, same filename → re-encode) is detected via
/// the hash, not merely add/remove. Empty result → nothing the preview needs to
/// swap (pure text edit, or an identical re-encode). Pure (no AppHandle/FS) so
/// the post-seal diff in `advertise_sealed` is unit-testable in isolation.
pub fn diff_settled_assets(
    previous: &crate::types::content::SiteHashes,
    sealed: &crate::types::content::SiteHashes,
) -> Vec<crate::build::progress::SettledAsset> {
    use crate::build::progress::SettledAsset;
    // A variant is "settled" when it now carries a content hash in `files` that
    // the previous manifest didn't (new or re-encoded). asset_type is taken
    // from the bucket the path lives in — authoritative, not an extension guess:
    // image_outputs → "image"; video_outputs → "video", refined to "thumbnail"
    // for the poster frames (`.thumb.jpg`, `.poster.jpg`). These strings match the canonical
    // asset_type the real-time AssetReady path emits and iframe-bridge swaps on.
    let is_settled = |path: &str| {
        let new_entry = sealed.files.get(path);
        new_entry.is_some() && new_entry != previous.files.get(path)
    };
    let mut changed: Vec<SettledAsset> = Vec::new();
    for path in &sealed.image_outputs {
        if is_settled(path) {
            changed.push(SettledAsset { path: path.clone(), asset_type: "image".to_string() });
        }
    }
    for path in &sealed.video_outputs {
        if is_settled(path) {
            let asset_type = if moss_core::asset_paths::is_video_still(path) { "thumbnail" } else { "video" };
            changed.push(SettledAsset { path: path.clone(), asset_type: asset_type.to_string() });
        }
    }
    changed.sort_by(|a, b| a.path.cmp(&b.path));
    changed.dedup_by(|a, b| a.path == b.path);
    changed
}

/// How long a seal tail waited for its workers, on both clocks.
///
/// `Instant` does not advance while the process is suspended (App Nap, a
/// sleeping lid) and `SystemTime` does, so the gap between the two is a
/// direct reading of suspension — the inference `stuck.md` had to make from
/// two log timestamps becomes one line.
struct SealWait {
    mono: std::time::Instant,
    wall: std::time::SystemTime,
}

/// A wall-minus-monotonic gap above this is reported as a suspension rather
/// than scheduler noise.
const SEAL_WAIT_SUSPENSION_WARN: std::time::Duration = std::time::Duration::from_secs(5);

impl SealWait {
    fn start() -> Self {
        Self { mono: std::time::Instant::now(), wall: std::time::SystemTime::now() }
    }

    /// `workers awaited <mono> s (wall <wall> s)`, with a WARN beside it when
    /// the two clocks disagree by more than [`SEAL_WAIT_SUSPENSION_WARN`].
    fn finish(&self) -> String {
        let mono = self.mono.elapsed();
        let wall = self.wall.elapsed().unwrap_or(mono);
        if wall.saturating_sub(mono) > SEAL_WAIT_SUSPENSION_WARN {
            crate::build::cli_output::log_note!(
                "process was suspended ~{} s during the seal wait",
                wall.saturating_sub(mono).as_secs()
            );
        }
        format!("workers awaited {:.1} s (wall {:.1} s)", mono.as_secs_f64(), wall.as_secs_f64())
    }
}

/// The subset of [`HostPorts`](crate::build::HostPorts) a seal tail needs,
/// cloned ONCE where the tail is launched instead of field-by-field at every
/// call site — the next port a tail needs joins here instead of growing
/// `advertise_sealed`'s signature again. `Clone` because a debounced
/// materialize (`build/seal_phase.rs`) carries its own copy into a request
/// that may outlive the call that built it — every field is already an
/// `Arc`/`Option<Arc<_>>`, so this is a pointer copy, not real cloning.
#[derive(Clone)]
pub(crate) struct SealPorts {
    pub events: crate::build::ProgressSink,
    pub announcer: std::sync::Arc<dyn crate::build::ports::announcer::SealAnnouncer>,
}

/// The seal tail's one-off RAII permits plus passthrough values, bundled by
/// value so the next one joins as a field rather than growing
/// `advertise_sealed`'s parameter list again — the same move `SealPorts`
/// already makes for the host ports above. Bundling changes neither field's
/// lifetime: each is still read or dropped at its own point inside
/// `advertise_sealed`, on its own schedule.
#[derive(Default)]
pub(crate) struct SealGuards {
    /// How the tail sweeps staging against the sealed manifest.
    pub sweep: crate::build::lifecycle::SealSweep,
    /// The build's `lifecycle::CacheWriteLease`, handed back by
    /// `BackgroundHandle::await_completion` instead of being dropped there.
    /// Held across `materialize_and_promote` (`ship_phase`) in
    /// `advertise_sealed`, so a concurrent `collect_build_store` cannot GC a
    /// CAS blob this generation's own ship still needs to read — the bug
    /// this field exists to close. Dropped explicitly right after, before
    /// that same tail's own `collect_build_store` call can trigger cache GC
    /// (see the `drop(guards.cache_lease)` there).
    ///
    /// `advertise_sealed`'s only early return is the overtaken tail's, which
    /// hands nothing on to materialize, so releasing the lease there is safe.
    /// Any other early return would let RAII release `cache_lease` before
    /// `materialize_and_promote` runs, silently reopening the GC race this
    /// field exists to close, with no compiler error to catch it.
    pub cache_lease: Option<crate::build::lifecycle::CacheWriteLease>,
    /// Where the finished seal goes; see [`Handoff`].
    pub handoff: Handoff,
    /// The render gave way to a fresh walk and was not shown, so the
    /// generation is withheld too (`WithholdReason::GaveWay`).
    pub gave_way: bool,
}

/// Where `advertise_sealed` sends the seal it finishes.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Handoff {
    /// Back to the caller, which materializes it at once: the one-shot arm,
    /// whose caller reads `current` as soon as this returns.
    #[default]
    Caller,
    /// To the folder's debounce lane: the long-lived arm.
    Lane,
}

/// The focused preview switch is separate from the whole-generation evidence
/// checked at seal time. A pending input withholds the durable generation even
/// when the selected route was safe to show from staging.
/// Run the whole-site link audit, then record which of its dead links are
/// THIS build's own still-pending promise: a video, or its poster, that
/// `blocking.rs`'s synchronous render already referenced but whose background
/// encode has not landed. Pulled out of `advertise_sealed` so it is testable
/// on its own — a `stage_dir`, a `SealedManifest`, and an `AssetRegistry` —
/// without the rest of the seal tail's materialize/persist machinery.
///
/// The publish gate (`deploy::refuse_publish`) refuses on exactly this
/// recorded subset. Every OTHER dead link `link_audit::audit` finds — a
/// stale link to a deleted page, an external host, a deliberately unbuilt
/// draft, an optional variant nothing ever dispatched, or a permanently
/// failed encode (which drops out of `pending_keys()` the moment it fails) —
/// stays advisory-only; see the false-refusal cases pinned in
/// `link_audit_tests.rs`.
///
/// `FolderSession::has_ui_bound` / `wait_for_in_flight_work` can observe "no
/// in-flight work" in the gap between a video run dropping its hold and the
/// follow-up rebuild's admission. A publish landing in that gap still cannot
/// ship a page whose asset it promised and did not deliver, because the promise
/// recorded here outlives the counter's timing. Those two keep their job as a
/// UX/perf wait (skip a redundant upload, show the "waiting for background
/// tasks" spinner) for the window-close handler, the CLI's post-build wait
/// (`finish_cli_build`), and the preview server's wait.
fn record_promise_gate(
    stage_dir: &std::path::Path,
    sealed: &crate::build::manifest::SealedManifest,
    assets: Option<&std::sync::Arc<crate::types::assets::AssetRegistry>>,
    folder_path: &str,
    page_links: &crate::build::media::orphan_prune::PageLinks,
) -> Vec<crate::build::manifest::link_audit::DeadLink> {
    crate::build::emit::commerce::audit_next(stage_dir, sealed);
    let dead_links = crate::build::manifest::link_audit::audit_and_report(stage_dir, sealed, page_links);

    // Posters are deliberately not registry-tracked (`DeliveryKind::
    // registry_tracked` in `build/media/video.rs`) — nothing ever calls
    // `set_pending` for one. Derive its key from the sibling video's own
    // pending mp4 key instead, via the same `to_thumb`/`to_mp4` pair
    // `moss-core`'s video renderer used to write `poster=` in the first
    // place, so the two keys always agree.
    let promised: std::collections::HashSet<String> = assets
        .map(|registry| {
            let mut keys = registry.pending_keys();
            let posters: Vec<String> = keys
                .iter()
                .filter_map(|k| moss_core::asset_paths::to_thumb_if_video(k))
                .collect();
            keys.extend(posters);
            keys
        })
        .unwrap_or_default();

    let unfulfilled =
        crate::build::manifest::link_audit::dead_links_among_promises(&dead_links, &promised);
    let in_cloud = promised_sources_in_cloud(assets, &unfulfilled);
    crate::system::build_records::records().record_promised_dead_links(
        folder_path,
        crate::system::build_records::PromisedDeadLinks {
            links: unfulfilled.clone(),
            in_cloud,
        },
    );
    unfulfilled
}

/// Base names of the sources behind the unfulfilled promises that are still in
/// the cloud. A promise is waiting on a download, not an encode, when its
/// source is dataless; the author needs to hear that, so the refusal names the
/// file. A poster is not registry-tracked, so each pending key's source is also
/// indexed under its derived poster key.
fn promised_sources_in_cloud(
    assets: Option<&std::sync::Arc<crate::types::assets::AssetRegistry>>,
    unfulfilled: &[crate::build::manifest::link_audit::DeadLink],
) -> Vec<String> {
    let Some(registry) = assets else { return Vec::new() };
    let mut sources: std::collections::HashMap<String, std::path::PathBuf> =
        std::collections::HashMap::new();
    for key in registry.pending_keys() {
        let Some(source) = registry.source_passthrough(&key) else { continue };
        if let Some(poster) = moss_core::asset_paths::to_thumb_if_video(&key) {
            sources.insert(poster, source.clone());
        }
        sources.insert(key, source);
    }
    let mut names: Vec<String> = unfulfilled
        .iter()
        .filter_map(|link| crate::build::manifest::link_audit::candidate_keys(&link.href))
        .flatten()
        .filter_map(|key| sources.get(&key))
        .filter(|source| crate::build::icloud::is_still_in_the_cloud(source))
        .filter_map(|source| source.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names.dedup();
    names
}

// Test-only rendezvous for `cache_lease_ship_tests.rs`. A task-local rather
// than a plain static so concurrent tests (and any thread hop mid-`.await`)
// never cross-talk — same reasoning as `phase::ASYNC_PHASE_COLLECTOR`. Scoped
// by that test around its call to `advertise_sealed` and sampled once below,
// right after `materialize_and_promote` and before `drop(guards.cache_lease)`: the
// one window a guard-based probe can't see, because `_stage_write_guard` is
// held uniformly across the whole tail. Unset (the `try_with` miss) on every
// other call path, which the sampler below treats as "nothing to record".
// `pub(crate)`: sampled from `build/seal_phase.rs`'s `run_materialize_phase`,
// which is where `materialize_and_promote`'s call site now lives (the
// materialize step moved out of `advertise_sealed` so it can be debounced).
#[cfg(test)]
tokio::task_local! {
    pub(crate) static SHIP_PHASE_LEASE_SAMPLE: std::sync::Arc<std::sync::atomic::AtomicUsize>;
}

// Test-only: called by a one-shot build's inline tail with "rendered" before
// its seal, "sealed" after it, and "shipping" just before its materialize
// copies the generation: the span another moss process could build in.
// `SEAL_HANDOFF_TEST_HOOK` is called by every seal tail just before its
// hand-off, under the stage-write lock.
#[cfg(test)]
tokio::task_local! {
    pub(crate) static ONE_SHOT_TAIL_TEST_HOOK: std::sync::Arc<dyn Fn(&str) + Send + Sync>;
    pub(crate) static SEAL_HANDOFF_TEST_HOOK: std::sync::Arc<dyn Fn() + Send + Sync>;
}

/// The seal's per-build half: everything that depends only on `stage_dir` and
/// the in-memory `sealed` manifest, never on a materialized generation.
/// Always runs inline, synchronously, in the seal task — on every watch
/// rebuild, not just the ones a debounced materialize eventually acts on.
///
/// Returns a [`crate::build::seal_phase::PendingSeal`]: the generation-dependent
/// half (`materialize_and_promote`, generation GC, the search-lane request,
/// and everything downstream of knowing whether promotion succeeded) moved out
/// into `build/seal_phase.rs`'s `run_materialize_phase`, so it can be debounced
/// (idle-fired, or forced via `seal_phase::settle`) instead of running on every
/// call. See that module's doc for why the split falls exactly here — in
/// short: `verdict` (Ship vs. Withhold) and the `stage_dir` bytes are both
/// already final at this point, without touching `generations/<id>/` at all.
async fn advertise_sealed(
    ports: &SealPorts,
    mp: &crate::moss_paths::MossPaths,
    hashes_path: &std::path::Path,
    stage_dir: &std::path::Path,
    mut sealed: crate::build::manifest::SealedManifest,
    assets: Option<std::sync::Arc<crate::types::assets::AssetRegistry>>,
    is_pinned: std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>,
    session: Option<std::sync::Arc<crate::system::folder_session::FolderSession>>,
    promotion_epoch: u64,
    locked_at_nanos: u64, // When this build took the folder lock: render order across processes, not `promotion_epoch`'s admission order.
    // The render `lifecycle::show_render` minted for this build.
    render: Option<crate::build::lifecycle::Render>,
    // The exact key `folder_session::registry()` and `ops::watch::worker`
    // register under — passed rather than derived from `mp.project_root()`
    // so a `MossPaths` normalization can never drift the two apart. See the
    // step-7b call into `trigger_media_settle_rerender` below.
    folder_path: &str,
    // The seal tail's one-off RAII permits — see `SealGuards` for what each
    // field is and when it is read or dropped. `sweep` is consumed
    // below, inline; `cache_lease` travels into the returned `PendingSeal`
    // for the materialize phase to drop.
    guards: SealGuards,
    // The render's half of `BuildInputs::evidence`; this tail adds its own.
    evidence: Option<crate::build::inputs::SealEvidence>,
) -> Option<crate::build::seal_phase::PendingSeal> {
    // The seal's per-build half, which a detached tail runs after `run_pipeline`
    // has returned; the lane's materialize and promotion stay paced.
    let _activity = crate::platform::begin_build();
    let _phase = crate::build::phase::PhaseTrace::start("seal_persist");
    let sealed_at = std::time::Instant::now();
    // A caller hand-off never yields: its caller reads `current` next.
    let yields = guards.handoff == Handoff::Lane;
    let render_seq = render.as_ref().map(crate::build::lifecycle::Render::seq);
    if let Some(render) = &render { render.note_sealed(); }
    // Right after seal, before any repair pass can rewrite `stage_dir`: the
    // reference point `ship_phase`'s integrity check compares against, for
    // every entry it will read from the mutable stage path rather than an
    // immutable CAS blob. This is what makes "seal to ship" a real window —
    // a concurrent build's rewrite anywhere between here and `ship_phase`
    // (now possibly much later, behind the debounce) is exactly what the
    // check exists to catch; `verify_ship_integrity` only warns, it never
    // fails the ship, so a wider window does not turn into a new failure mode.
    crate::phase!("seal_stamp", { sealed.stamp_all_ship_fingerprints(stage_dir) });
    // Read the PREVIOUS on-disk manifest BEFORE the write below overwrites it,
    // so the post-seal asset diff compares the freshly-sealed view against the
    // prior build. Missing/corrupt → default (empty), so a first build treats
    // every materialized variant as new.
    //    `None` when the file exists but could not be read or parsed: an
    //    unreadable manifest is not an empty one, and diffing against empty
    //    reads every variant as newly settled.
    let previous_hashes: Option<crate::types::content::SiteHashes> = match std::fs::read_to_string(hashes_path) {
        Ok(c) => serde_json::from_str(&c).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Default::default()),
        Err(_) => None,
    };

    // Seal-persist-race-404 fix: acquire the SAME per-folder stage-write
    // guard that `build_inner` (pipeline.rs) holds across its own
    // stage-writing span. This task runs detached — well after the
    // watcher's `is_rebuilding` lock has already released — so without this
    // guard, the encode-degrade pass below (which reads and rewrites the
    // live, possibly-being-served `stage_dir`) can interleave with a NEXT
    // rebuild's writes into that same directory. See
    // `FolderSession::stage_write_lock` doc comment for the full rationale.
    //
    // Held across THIS phase's own writes (repair + the hashes.json below)
    // and its lane hand-off, not across the materialize phase — that phase
    // runs later, often much later behind the seal's idle debounce, and holding a
    // per-folder write lock for that whole window would serialize every
    // rebuild behind it, which is exactly the latency this split exists to
    // remove. `run_materialize_phase` re-acquires the same lock, freshly, for
    // its own (much shorter) span.
    //
    // It serializes WRITERS. It is not, and cannot be, a reader-side guard:
    // the preview server takes no lock, so the rule that keeps it whole is
    // that this phase unlinks only what the render on screen does not name.
    // A session another opening replaced leaves without writing: the stage is
    // the new opening's now (see `FolderSession::lock_stage_if_current`).
    let _stage_write_guard = match &session {
        Some(s) => {
            let Some(guard) = crate::phase!("lock_wait", { s.lock_stage_if_current().await }) else {
                log::info!("seal tail for a closed opening of this folder left without writing");
                return None;
            };
            Some(guard)
        }
        None => None,
    };
    // Tails that seal together queue on this lock. A newer sealed render's
    // tail writes everything this one would, so this one leaves, rather than
    // wait its turn or land after it and roll it back. A render whose asset
    // walk stopped for a newer one leaves too: its generation lacks what the
    // walk never reached, and the preview keeps its last whole one.
    if yields && (sealed.outcome() == crate::build::manifest::RenderOutcome::Superseded || render.as_ref().is_some_and(crate::build::lifecycle::Render::newer_sealed)) {
        log::info!("seal tail for render #{} left to a newer render", render_seq.unwrap_or_default());
        if let Some(render) = &render { render.note_overtaken(); }
        return None;
    }

    // Remove every variant that must not ship, then repair the HTML that
    // referenced it. Runs before the hashes.json write below, which would
    // otherwise describe bytes just deleted from stage_dir; it writes into
    // `stage_dir`, under `_stage_write_guard` above. The registry is read
    // here because it is the only thing in this phase that needs one — see
    // `degrade::repair_staged_html` for the four sources and why their order
    // is what it is.
    let (mut presence_verdict, mut rewritten, page_links) = crate::phase!("seal_repair", { crate::build::degrade::repair_staged_html(
        mp,
        stage_dir,
        &mut sealed,
        assets.as_ref().map(|r| r.failed_keys()).unwrap_or_default(),
    ) });
    let kept = if presence_verdict.repairs_staging() {
        let late = crate::system::build_records::records().late_redirects(folder_path);
        crate::phase!("seal_kept", { crate::build::feeds::kept_addresses::keep(mp, stage_dir, &mut sealed, &late) })
    } else {
        Vec::new()
    };
    crate::system::build_records::records().record_kept(folder_path, kept.clone());
    // Background assets have drained. Validate only the selected page's
    // direct local CSS/script outputs before writing hashes.json or scheduling
    // promotion; media and unrelated pages do not affect preview readiness.
    let active_session = session.as_ref().filter(|s| !s.cancel.is_cancelled() && s.is_current());
    let selected_requirement = active_session.and_then(|s| s.preview_requirement());
    if guards.gave_way && matches!(&presence_verdict, crate::build::ship::ShipVerdict::Ship) {
        presence_verdict = crate::build::ship::ShipVerdict::Withhold(crate::build::ship::WithholdReason::GaveWay);
    }
    if matches!(&presence_verdict, crate::build::ship::ShipVerdict::Ship) {
        if let Some(requirement) = selected_requirement.as_ref() {
            if let Some(sample) = sealed.mark_missing_preview_outputs(requirement, stage_dir) {
                presence_verdict = crate::build::ship::ShipVerdict::Withhold(
                    crate::build::ship::WithholdReason::Unverified {
                        entries: 1,
                        sample: vec![sample],
                    },
                );
            }
        }
    }
    let revealed = render.as_ref().zip(selected_requirement.as_ref()).filter(|(render, request)| {
        sealed.preview_readiness_with_outputs(request, stage_dir) == crate::build::manifest::PreviewReadiness::Usable
            && render.reveal_if_latest()
    });
    if let Some((render, request)) = revealed {
        rewritten.extend(render.restored_output(&request.url_path, sealed.site_hashes_view()));
        if ports.events.shell_listening()
            && crate::build::cloud_readiness::take_gate(folder_path)
        {
            let remaining = sealed.unresolved_inputs().len();
            let provider = crate::build::cloud_provider::detect_from_path(mp.project_root());
            ports.events.cloud_sync(&crate::build::ports::reporter::CloudSync {
                folder: folder_path,
                phase: "home_ready",
                provider,
                total: remaining,
                downloaded: 0,
                remaining,
                blocking: None,
                unavailable: &[],
                unavailable_count: 0,
            });
        }
        ports.events.stage_ready(stage_dir);
    }
    // The focused preview may be usable while another page's metadata is
    // still in the cloud. Keep the last complete hashes/generation as the
    // durable baseline until this attempt has read every required input.
    let verdict = presence_verdict;

    // `sealed` is now final — every pass that can drop a manifest entry has
    // run, so the earlier builds' residue is swept against it.
    let guarded_ship = _stage_write_guard.is_some() && verdict == crate::build::ship::ShipVerdict::Ship;
    let serving = guards.sweep.serving_permit(render.as_ref().filter(|_| guarded_ship), std::path::Path::new(folder_path), guards.cache_lease.is_some());
    if let Some(permit) = guards.sweep.final_permit().or(serving.as_ref()) {
        crate::phase!("seal_reclaim", { crate::build::pipeline::reclaim_staging(stage_dir, &sealed, previous_hashes.as_ref(), std::path::Path::new(folder_path), crate::build::lifecycle::entered_swept(mp, locked_at_nanos), permit) });
        crate::build::lifecycle::note_tail_swept(mp, locked_at_nanos);
    }
    drop(serving);

    // Last moment the manifest and the stage agree on what shipped — the one
    // place a whole-site link check can run. Advisory for almost
    // every dead link it finds; the one exception is this build's own
    // still-unfulfilled promise, which `record_promise_gate` below carries to
    // `refuse_publish` — see that function's doc and `link_audit`'s module
    // docs on the publish/media race this closes.
    let unfulfilled = crate::phase!("seal_link_audit", { record_promise_gate(stage_dir, &sealed, assets.as_ref(), folder_path, &page_links) });

    // The addresses this build stops serving, for the publish gate. Recorded
    // on every seal, empty included, like the promise verdict above.
    crate::phase!("seal_removed", { crate::system::build_records::records().record_removed_addresses(
        folder_path,
        crate::build::manifest::backfill::removed_for_seal(mp, sealed.site_hashes_view()),
    ) });

    // Persist so the next build's load_previous_hashes reads a complete
    // manifest. This is the "hashes.json incremental baseline": it needs only
    // the in-memory `sealed` manifest and `stage_dir`, both final at this
    // point, never `generations/<id>/` — so it stays per-build rather than
    // waiting on the (now debounced) materialize. Gated on `verdict` alone
    // (not on whether materialize will later succeed, race, or get
    // superseded): a `Withhold` here is the one case where writing would make
    // `hashes.json` describe a page set nothing will ever promote, the same
    // reason the pre-split code refused it via `tail_owns_shared_state`. The
    // materialize phase's own `Superseded`/`Err` outcomes need no matching
    // withdrawal here — the debouncer is level-triggered, and an overtaken
    // tail leaves before this write, so the write that stands is the newest
    // sealed render's.
    sealed.set_media_settled(crate::build::inputs::media_settled(previous_hashes.as_ref(), sealed.site_hashes_view(), guards.handoff == Handoff::Caller));
    sealed.note_problems();
    crate::system::build_records::records().record_pack_misses(folder_path, sealed.pack_misses());
    sealed.set_evidence(evidence.filter(|_| unfulfilled.is_empty()).map(|evidence| crate::build::inputs::SealEvidence { kept, ..evidence }));
    if verdict == crate::build::ship::ShipVerdict::Ship {
        if let Err(e) = crate::phase!("seal_write", { sealed.write_to_disk(hashes_path) }) {
            log::info!("advertise_sealed: failed to write hashes.json: {}", e);
        }
    }

    // Post-seal asset diff (`AssetsSettled` / the LQIP swap): its real
    // dependency is `stage_dir`, which every build repairs above regardless
    // of whether this build's generation is ever promoted — the preview reads
    // `staging/`, not a generation, so a freshly-encoded variant is visible to
    // it the moment repair_staged_html finishes, not when ship_phase later
    // copies the same bytes into `generations/<id>/`. So this stays gated on
    // `verdict` (was staging trustworthy this build?), same as the hashes.json
    // write above — NOT on whether materialize later succeeds, which is a
    // strictly narrower (and, for a materialize I/O failure specifically,
    // wrong) condition: a failed COPY into the generation directory says
    // nothing about whether the SOURCE bytes in staging, which is what the
    // frontend actually fetches, are fine.
    let view = sealed.site_hashes_view();
    let settled_changed = match &previous_hashes {
        Some(previous) => diff_settled_assets(previous, view),
        None => diff_settled_assets(&Default::default(), view),
    };
    let mut media_rerender_owed = false;
    if verdict == crate::build::ship::ShipVerdict::Ship && !settled_changed.is_empty() {
        // Two settle kinds have no catch-up path once a page has already
        // shipped a placeholder that consumed them — see
        // `trigger_media_settle_rerender`'s doc for the full case-by-case
        // reasoning. Reuses the render's own existing trigger path rather
        // than growing a second one here.
        media_rerender_owed =
            media::promise::trigger_media_settle_rerender(folder_path, &settled_changed, previous_hashes.as_ref());
        ports.events.report(&crate::build::progress::PipelineEvent::AssetsSettled {
            changed: settled_changed,
        });
    }
    if verdict == crate::build::ship::ShipVerdict::Ship {
        media::promise::keep_settle_promise(folder_path);
    }

    // The render's second FileChanged, with the number of the one sent when it
    // was shown: what the background wrote after the show, and the repairs.
    // A render revealed only now announced nothing yet, so every change counts.
    // Staging is what the preview serves, whatever the ship verdict. A render
    // the preview never serves sends none.
    if sealed.was_shown() || revealed.is_some() {
        let changed = watch::changed_after_show(view, &previous_hashes.unwrap_or_default(), |key| sealed.landed_after_show(key), rewritten);
        if !changed.is_empty() {
            let mut event = crate::types::events::FileChangeEvent::new();
            event.set_changed_output_files(changed);
            event.render_seq = render_seq;
            ports.events.report(&crate::build::progress::PipelineEvent::FileChanged(event));
        }
    }
    // The show's stash lacks what landed after it (deferred share cards) and
    // the repairs; while the preview still shows this render, its sealed view
    // is the next build's baseline, or a save that changes nothing reloads.
    stash_shown_build(folder_path, render.as_ref(), view.clone(), None);

    // Everything from here down needs a materialized generation (or needs to
    // know whether one exists) — handed to the materialize phase, which runs
    // it now (the CLI/one-shot arm) or debounced (the long-lived arm). The
    // stage-write guard is not carried into that phase: it re-acquires its
    // own, later, only for the span that actually reads `stage_dir`.
    let pending = crate::build::seal_phase::PendingSeal {
        sealed,
        verdict,
        ports: ports.clone(),
        folder_path: folder_path.to_string(),
        stage_dir: stage_dir.to_path_buf(),
        sealed_at,
        promotion_epoch,
        locked_at_nanos,
        render,
        is_pinned,
        session: session.clone(),
        cache_lease: guards.cache_lease,
        folder_lock: None,
        media_rerender_owed,
        parse: crate::build::parse_cache::take_for_seal(std::path::Path::new(folder_path)),
    };
    // The standing change set describes the adopted generation; say it is
    // stale now, since the tail that replaces it may be a debounce away.
    if pending.verdict == crate::build::ship::ShipVerdict::Ship { ports.announcer.note_unadopted_seal(mp.project_root(), pending.sealed.generation_id()).await; }
    // Under the guard, so within one folder session the lane's requests
    // arrive in lock order and its last is the newest render's.
    #[cfg(test)]
    let _ = SEAL_HANDOFF_TEST_HOOK.try_with(|hook| hook());
    let handed_back = match guards.handoff {
        Handoff::Caller => Some(pending),
        Handoff::Lane => {
            crate::build::seal_phase::request(mp.root(), pending);
            None
        }
    };
    drop(_stage_write_guard);
    handed_back
}

/// Retain generations, sweep the content-addressed cache and start the lock
/// folder's litter sweep after a successful materialize. Called from
/// `advertise_sealed`, the one seal tail on every path, so `moss build` keeps
/// `generations/` bounded too.
///
/// Both collectors are non-fatal: a GC failure never invalidates a build that
/// already succeeded.
///
/// **Callers must hold the per-folder `stage_write_lock`** for generation GC;
/// the cache sweep gates itself on the folder's cache leases.
pub(crate) fn collect_build_store(
    mp: &crate::moss_paths::MossPaths,
    current_gen_id: &str,
    pinned: &std::collections::HashSet<String>,
) {
    use crate::build::store_gc;

    let project_path = mp.project_root().to_string_lossy().to_string();
    // The app resolves the two app-side inputs — the config knob and the
    // last-deployed pointer — and hands `store_gc` plain data, which
    // keeps the collector tauri-free.
    let last_deployed = crate::build::site_config::get_domain_config(&project_path)
        .ok()
        .and_then(|c| c.last_deployed_generation_id);
    let roots = store_gc::gc_roots(current_gen_id, pinned, last_deployed.as_deref());
    let keep = store_gc::effective_keep_generations(
        crate::build::site_config::get_build_keep_generations(&project_path),
        &mp.build_dir(),
    );
    if let Err(e) = store_gc::gc_old_generations(&mp.generations_dir(), &mp.current_generation_marker(), &roots, keep) {
        log::info!("generation GC failed (non-fatal): {}", e);
    }
    store_gc::sweep_in_background(store_gc::gone_dir(&mp.generations_dir()));
    crate::build::manifest::publish_view::sweep_unclaimed_articles(&mp.build_dir());
    store_gc::record_store_size(&mp.build_dir());
    crate::infra::folder_store::touch_use(&mp.record_dir());
    store_gc::maybe_gc_cache(mp);
    crate::infra::folder_lock::spawn_litter_sweep();
    crate::infra::folder_store::collect_gone();
}


#[cfg(test)]
#[path = "build/epoch_ordering_tests.rs"]
mod epoch_ordering_tests;

#[cfg(test)]
#[path = "build/promise_gate_tests.rs"]
mod promise_gate_tests;

#[cfg(test)]
#[path = "build/cache_lease_ship_tests.rs"]
mod cache_lease_ship_tests;

#[cfg(test)]
#[path = "build/overlap_tests.rs"]
mod overlap_tests;

#[cfg(test)]
#[path = "build/log_line_tests.rs"]
mod log_line_tests;
