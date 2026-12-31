//! Blocking content generation phase: produces all HTML/CSS/JS needed for immediate preview.
//!
//! Part of the two-phase build pipeline. The blocking phase
//! writes every file that must exist before the preview iframe can render.
//! Asset-heavy work (images, static dirs, video conversion) is deferred to
//! `BackgroundContext` and handled by the background phase in `pipeline.rs`.

use crate::build::scan::path_collision::{logical_path, on_disk};
use moss_core::page::site_page::SitePage;
use crate::build::cloud_readiness;
use crate::build::phase::PhaseTrace;
use crate::build::cli_output::log_warn_problem;
use crate::moss_paths::MossPaths;
use crate::{build::types::ParsedDocument, types::{content::{ProjectStructure, SiteHashes, SiteResult}, services::BackgroundContext}};
use moss_core::PageKind;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

// Import progress helper
use crate::build::pipeline::send_progress;

// Generator submodule imports
use crate::build::scan::article_map::build_article_map;
use crate::build::scan::classify::folder_index_keys;
use crate::build::components::nav::NavigationBuilder;
use crate::build::page::layout::LayoutConfig;
use crate::build::markdown::{process_markdown_file, resolve_duplicate_slugs_with_lang, PageContext};
use crate::build::assets::paths::{compute_binary_hash, compute_content_hash, PathResolver};
use crate::build::context::BuildContext;
use crate::build::manifest::{HashBucket, PendingManifest};
use crate::build::media::qr;
use crate::build::outcome::BuildStopped;
use crate::build::served_path::ServedPath;
use crate::build::page::shell::{
    ShellProcessor, ShellType, ShellVars,
};
use crate::build::scan::page_map::{
    build_page_map_and_external_urls_cached, elect_homes, folder_of, is_home_translation, resolve_folder_languages, root_language,
    FolderLangCache, FrontmatterScanCache,
};
use crate::build::scan::page_map::resolve_path_with_overrides;
use crate::build::scan::cascade::apply_cascade;
use crate::build::scan::sort_inference::populate_direct_children_sorts;

// Sibling module imports (within build/render/)
pub use super::config::SiteConfig;
pub use crate::build::incremental_gates::IncrementalGates;
use super::config::logo_src;
use super::page_chrome::{ChromeAssets, PageChromeContext, PageFamily, PageOwnedAssets};
use super::preflight::{check_misplaced_theme_files, check_mixed_multilingual_structure};
use super::html::{RenderCtx, render_page, tab_title};
use super::source_evidence::{flatten_occurrences, AuthoredEvidence, SourceRecord};

/// # Note
/// The caller is responsible for creating the output directory and managing
/// atomic swaps. This function assumes output_dir is a clean, empty directory.
/// Tuple returned by [`generate_blocking_content`].
///
/// `documents` is the parsed page slice the caller (`pipeline::run`) hands
/// back to `build.rs` for post-build native-slot collection. An earlier
/// change made it include both renderable pages AND slot-only files
/// (e.g. `footer.md`) so `collect_footer_slots_by_language` and
/// `should_inject_subscribe_assets` can read the typed page set
/// directly — replacing the previous filesystem-scan hacks
/// (`render_footer_pages_from_disk`, `project_has_inline_subscribe`).
///
/// The fourth element is the shadow-verification snapshot: `Some` only under
/// `MOSS_INCREMENTAL_VERIFY=1`, and only ever consumed
/// AFTER the enhance hook has run — see `render::incremental::carry_verify`.
pub type BlockingContentOutput = (
    SiteResult,
    BackgroundContext,
    Vec<ParsedDocument>,
    Option<crate::build::render::incremental::CarryVerification>,
);

/// Map each auto-generated folder-index URL key (the lowercased slug path,
/// e.g. `writings`) back to that folder's ORIGINAL on-disk leaf name
/// (`Writings`).
///
/// The URL slug is intentionally lowercased for the address, but the
/// folder-index page TITLE/H1 must preserve the author's directory casing: a
/// home-less `Writings/` folder should read "Writings", not "writings". The
/// synthetic folder-index title is otherwise derived from the slug leaf, which
/// [`generate_slug`](crate::build::markdown::generate_slug) has already
/// lowercased — so without this lookup the on-disk case is lost.
///
/// Keys come from [`folder_index_keys`], so they line up exactly with the keys
/// the two folder-index synthesis blocks below seed.
fn folder_display_leaves(
    dirs: &[String],
    dir_overrides: &std::collections::HashMap<String, String>,
) -> std::collections::HashMap<String, String> {
    folder_index_keys(dirs, dir_overrides)
        .map(|(dir, key)| (key, dir.rsplit('/').next().unwrap_or(dir).to_string()))
        .collect()
}

/// The language a synthetic folder index speaks: its path (`en/` → `En`),
/// else what the folder declared or inferred — the SAME `folder_languages`
/// the authored pages read. Reading only the path put a synthesized index in
/// English chrome, saying "3 posts" over the Chinese articles it lists.
/// `folder_languages` is keyed by on-disk directory while `folder` is the
/// URL-space key, so the lookup only lands where slug and directory name
/// agree; a folder whose two names differ falls through to `site_lang`.
fn synthetic_folder_lang(
    folder: &str,
    folder_languages: &std::collections::HashMap<String, crate::i18n::Language>,
    site_lang: crate::i18n::Language,
) -> crate::i18n::Language {
    crate::i18n::path::ancestor_lang_from_path(&format!("{}/index.md", folder))
        .or_else(|| folder_languages.get(folder).copied())
        .unwrap_or(site_lang)
}

/// The synthetic folder document for an indexless folder — the one
/// constructor both folder-index synthesis blocks read, so a folder has
/// identical title, label and language as a page-tree entry and as an
/// emitted page.
///
/// Title: a term pseudo-folder takes the term's display name (the
/// first-seen original-case form — never `filename_text`, which would
/// mangle a hyphenated slug like "dario-yarn"); a term namespace root takes
/// its i18n heading; any other folder its ORIGINAL on-disk name (proper
/// case, "Writings") over the lowercased URL-slug leaf ("writings"), routed
/// through `filename_text` (no title-casing) so a folder named
/// `tech-tips` renders "tech tips" with or without an `index.md`. Falls
/// back to the slug leaf for URL-override/also_in folders with no matching
/// on-disk dir.
///
/// A term namespace root is kept out of every listing by the frontmatter
/// field an author would use for the same effect (`listed: false` —
/// `is_listable`, which every list-emitting site consults, and which also
/// drops it from the sitemap: the breadcrumb on every term page is the
/// crawler's path to it). `nav: false` is declared intent only: no folder
/// index is root-level, so none is ever a nav item today. No consumer needs
/// to know it is a root.
fn synthetic_folder_doc(
    folder: &str,
    term_index: &crate::build::terms::TermIndex,
    folder_display: &std::collections::HashMap<String, String>,
    folder_languages: &std::collections::HashMap<String, crate::i18n::Language>,
    site_lang: crate::i18n::Language,
    editions: &moss_core::home::Editions,
) -> ParsedDocument {
    let folder_leaf = folder.rsplit('/').next().unwrap_or(folder);
    let lang = synthetic_folder_lang(folder, folder_languages, site_lang);
    // A term namespace root (`authors`, `tags`) is the namespace in use,
    // whatever serves the key: the real directory a claim file lands in
    // (`作者/` with `url: authors`) IS the root, so its synthesized index
    // keeps the localized title and stays unlisted as the pseudo-root did.
    // Before 2026-09-05 a real directory outranked the pseudo-root, which
    // retitled Authors to `authors` and relisted it at the first claim file.
    let term_root = term_index.roots_in_use().any(|ns| ns == folder);
    let title = if let Some(term_display) = term_index.display(folder) {
        term_display.to_string()
    } else if let Some((kind, edition)) = term_index.kind_for(folder) {
        kind.title_in(edition)
    } else if let Some(endonym) = (!folder.contains('/')).then(|| moss_core::home::endonym(folder)).flatten() {
        // A language tree's synthesized home (`zh-hans/`, no `index.zh-hans.md`)
        // is titled by the language's own name, not its code's filename text.
        endonym.to_string()
    } else {
        let display_leaf = folder_display.get(folder).map(String::as_str).unwrap_or(folder_leaf);
        moss_core::heading::filename_text(display_leaf)
    };
    let hidden_root = term_root.then_some(false);
    // `terms::derive_terms` flags a REAL index's `is_place_namespace_root`
    // before this folder's synthetic doc even exists — both synthesis
    // blocks below push into `documents` after that pass already ran, so a
    // synthetic root was never visited by it. Set the same flag here
    // instead, from the same `TermIndex` the real pass reads, so a places
    // root declared only in `.moss/config.toml` reaches `is_explorer_root`
    // exactly like an authored one, not a visible title on one path and a
    // hidden one on the other.
    let is_place_root = term_index.place_namespace_roots().any(|ns| ns == folder);
    let url_path = format!("{}/index.html", folder);
    ParsedDocument {
        label: title.clone(),
        title,
        edition: editions.of(&url_path),
        url_path,
        lang_tag: Some(crate::i18n::lang_tag_in_tree(&format!("{folder}/index.md"), lang)),
        kind: PageKind::Folder,
        slug: folder_leaf.to_string(),
        permalink: format!("/{}/", folder), // allow:served-path-url-construct (folder index page permalink, derived from folder path)
        lang,
        clean_stem: folder_leaf.to_string(),
        nav: hidden_root,
        listed: hidden_root,
        is_place_namespace_root: is_place_root,
        term_sections: term_index.sections(folder).map(|sections| sections.to_vec()),
        place_children: term_index.children(folder).map(|children| children.to_vec()),
        direct_children_sort: crate::build::scan::sort_inference::kind_root_order(term_index, folder),
        ..Default::default()
    }
}

/// Hash a page's (or, since `is_reload_tracked_source_key` widened, one of
/// the synchronous vault-config sources') raw bytes for the durable manifest.
///
/// The parse cache's own index cannot answer "did the author change this page
/// since the last publish?" — it is a watch-loop memo, consulted only under
/// `BuildTrigger::ContentOnly`, and every cross-process entry point (`moss
/// build`, deploy) cold-misses it by construction. `SiteHashes::sources` can
/// answer it, and it is persisted. SHA-256 keeps page entries in the same hash
/// domain as the asset entries already in that map.
///
/// `stat` is the file's stat taken BEFORE `bytes` were read — see
/// [`stat_then`](crate::build::stat::stat_then), which every caller reads
/// through.
/// `pub(crate)`
/// rather than file-local: `pipeline.rs`'s places.toml registration is not
/// inside this file (the gazetteer is read before `generate_blocking_content`
/// is even called) and reuses this rather than a second hasher.
pub(crate) fn source_metadata(stat: Option<crate::build::stat::FileStat>, bytes: &[u8]) -> crate::build::types::SourceMetadata {
    use sha2::{Digest, Sha256};
    // No stat records the bytes' length and no sub-second mtime, which the
    // watcher gate never trusts: it always hashes (fail open).
    let stat = stat.unwrap_or(crate::build::stat::FileStat::whole_second(bytes.len() as u64, 0));
    crate::build::types::SourceMetadata::from_stat(format!("{:x}", Sha256::digest(bytes)), stat)
}

/// The publish record, for the uids a build gives pages. A record still
/// syncing holds the publish until a build has read it, so no page is
/// published under a uid derived without it.
fn load_publish_record(
    paths: &crate::moss_paths::MossPaths,
    input_evidence: &crate::build::cloud_ledger::InputEvidence,
) -> crate::build::manifest::live_baseline::Baseline {
    use crate::build::manifest::live_baseline::{self, Baseline, Unreadable};
    let baseline = live_baseline::load(paths);
    if let Baseline::Unreadable(why @ Unreadable::Withheld) = baseline {
        let records = paths.deploy_records_dir();
        input_evidence.require(&records, crate::build::cloud_ledger::InputRole::GeneratedData);
        input_evidence.read_error(&records, why.describe().to_string());
    }
    baseline
}

/// What the manifest remembers about a page between builds, `draft` included:
/// that flag is how a page carried forward unrendered stays out of the publish.
fn page_meta_of(doc: &crate::build::types::ParsedDocument) -> crate::types::content::PageMeta {
    crate::types::content::PageMeta {
        title: doc.title.clone(),
        date: doc.date.clone(),
        draft: doc.is_draft(),
        empty_source: doc.empty_source,
        uid: doc.uid.clone(),
    }
}

/// Register a page's source hash beside its `source_to_output` mapping.
///
/// **Call this everywhere `register_source_mapping` is called.** The two maps
/// must cover the same page set: a mapping without a hash makes the page
/// unclassifiable at publish time, and on a watch-loop rebuild — where most of
/// a large site is skipped — that is most of the site.
///
/// A page absent from `hashes` was neither read nor replayed this build: the
/// cloud deferred it, so its bytes are unknown and the previous hash stands.
fn register_page_source(
    pending: &mut PendingManifest,
    hashes: &HashMap<String, crate::build::types::SourceMetadata>,
    src: &str,
) {
    match hashes.get(src) {
        Some(meta) => pending.register_page_source_hash(src.to_string(), meta.clone()),
        // `None` here means the previous manifest had no hash either (first
        // build, or one predating page hashing) — the classifier's hash-carry
        // valve reads that as "unknown", never as added or deleted.
        None => {
            pending.carry_forward_page_source(src);
        }
    }
}

pub fn generate_blocking_content(
    root: &crate::vault::paths::VaultRoot,
    project_structure: &ProjectStructure,
    output_dir: &Path,
    services: Option<&crate::types::services::BuildServices>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    emit_source_lines: bool,
    site_config: SiteConfig,
    pending: &mut PendingManifest,
    // `BuildStopped`, not `String`: this runs before the cloud gate is emitted,
    // so an `Err` here is what used to silence it. See `build::outcome`.
) -> Result<BlockingContentOutput, BuildStopped> {
    // `false`: never the synchronous link-metadata fetch — the right default
    // for the many callers (tests, and any future caller) that don't know or
    // care about it. `pipeline::run`'s real build path calls
    // `generate_blocking_content_for_build` instead, so this name's contract
    // ("just render the site") never quietly changed under existing callers.
    let mut output = generate_blocking_content_for_build(
        root, project_structure, output_dir, services, progress_sender, emit_source_lines,
        site_config, pending, false, false,
        crate::build::inputs::build_instant(),
    )?;
    // No background phase follows either.
    write_site_files_now(&mut output, output_dir, pending)?;
    // No slot pass follows this entry point, so its pages are written as rendered.
    crate::build::emit::slots::write_as_rendered(output_dir, pending.take_unwritten_pages())?;
    Ok(output)
}

/// What the background phase writes after paint (the feeds, llms.txt,
/// sitemap.xml), written now, for a caller that runs no background phase.
pub(crate) fn write_site_files_now(
    output: &mut BlockingContentOutput,
    output_dir: &Path,
    pending: &mut PendingManifest,
) -> Result<(), String> {
    match output.1.site_files.take() {
        Some(site_files) => site_files.write_now(&output.2, output_dir, pending),
        None => Ok(()),
    }
}

/// Same as [`generate_blocking_content`], with the synchronous link-metadata
/// fetch gated by `exits_after_build` — `true` only for a process that exits
/// when the build returns (CLI, snapshot tests), same condition
/// `search_lane::Freshness::of` already reads for the same reason: an
/// interactive rebuild must not block on the network, so it keeps relying on
/// `start_background_sync`'s background task instead. The only caller
/// that needs this distinction is `pipeline::run`; every other caller wants
/// [`generate_blocking_content`]'s plain default. Unlike that one, it leaves the
/// rendered pages in `pending` for the slot pass to write. `defer_title_cards`
/// plans sharing cards for the background phase; standalone callers pass false.
/// `instant` is the moment the build is as of; every past/upcoming decision
/// reads the day it falls on in the site's zone (`inputs::effective_now`).

pub fn generate_blocking_content_for_build(
    root: &crate::vault::paths::VaultRoot,
    project_structure: &ProjectStructure,
    output_dir: &Path,
    services: Option<&crate::types::services::BuildServices>,
    progress_sender: Option<&dyn crate::build::ports::reporter::BuildReporter>,
    emit_source_lines: bool,
    mut site_config: SiteConfig,
    pending: &mut PendingManifest,
    exits_after_build: bool,
    defer_title_cards: bool,
    instant: jiff::Timestamp,
) -> Result<BlockingContentOutput, BuildStopped> {
    let total_start = std::time::Instant::now();
    let inputs_phase = PhaseTrace::start("render_inputs");
    let mut og_requests = Vec::new();

    // `pending` is pre-seeded with previous_hashes by the caller (PendingManifest::new).
    // Pattern A artifact registrations route through:
    //   BuildContext::for_render(output_dir, pending).emit(&ServedPath::from_source(&rel_path), bytes, HashBucket::Files)
    // Pattern D (OG cards, Sites 4/14b) register from the receipt the render returns
    //   (`CardOutput::register`): the file is already written, so nothing is re-written.
    //
    // Pattern E (SVG video placeholder) was removed; in the PREVIEW the
    // blueprint placeholder (injected client-side by the desktop app's preview
    // bridge, on top of what the preview server serves) stands in for a
    // thumbnail that hasn't landed yet. A
    // published site gets no placeholder — it can't contain a broken reference,
    // because moss refuses to deploy one. The previously-required
    // `blocking_insert!` macro is gone too.

    // `source_path` shorthand keeps the ~80 interior uses unchanged; the root NAME now
    // comes from `root.name()` and is never re-derived from this string.
    let source_path = root.as_str();
    let source_path_buf = root.path();
    let input_evidence = pending.input_evidence().expect("render requires build-attempt input evidence");
    let moss_dir = source_path_buf.join(".moss");
    let paths = MossPaths::from_moss_dir(moss_dir.clone());

    // Load previous hashes for:
    // 1. Video conversion caching (sources) — needed by BackgroundContext
    // 2. Carry-forward is already in `pending.inner` (seeded by caller via PendingManifest::new)
    let hashes_path = paths.hashes();
    let mut previous_hashes: SiteHashes =
        fs::read_to_string(&hashes_path).ok().and_then(|c| serde_json::from_str(&c).ok()).unwrap_or_default();
    let unsettled_cards = previous_hashes.take_unsettled_cards();
    // Note: the carry-forward of files/video_outputs/image_outputs/notebook_outputs is now
    // implicit in `pending` (caller seeded it with PendingManifest::new(previous_hashes)).
    // We still need `previous_hashes` for BackgroundContext.previous_hashes.

    crate::build::notebook::register_notebook_sources(pending, source_path_buf, &project_structure.notebook_files, &previous_hashes);

    // Create .moss directory if it doesn't exist
    if !moss_dir.exists() {
        // allow:raw_write `.moss` itself; the regenerable tree starts below it
        fs::create_dir_all(&moss_dir)
            .map_err(|e| format!("Failed to create .moss directory: {}", e))?;
    }

    // Copy user's favicon (svg, png, or ico) or write default moss logo.
    // When the favicon is SVG, also rasterize PNG sizes 16/32/180.
    let favicon = resolve_favicon(Path::new(source_path), output_dir)?;
    // Site 1 (Pattern A): register favicon in manifest.
    // resolve_favicon already wrote the file; re-read bytes so ctx.emit can
    // compute the SHA-256 and register in pending. The overwrite is harmless
    // (identical bytes). Fall back to apply_message on read error.
    {
        let rel = favicon.relative_path.clone();
        let abs = output_dir.join(&rel);
        match fs::read(&abs) {
            Ok(bytes) => {
                let sp = ServedPath::from_source(&rel)
                    .map_err(|e| format!("Failed to construct favicon path: {}", e))?;
                BuildContext::for_render(output_dir, pending)
                    .emit(&sp, &bytes, HashBucket::Files)
                    .map_err(|e| format!("Failed to emit favicon: {}", e))?;
            }
            Err(e) => {
                log::info!("could not read favicon for manifest registration {}: {}", rel, e);
                pending.apply_message(rel, &favicon.content_hash, HashBucket::Files, None);
            }
        }
    }
    register_favicon_files(output_dir, &favicon, pending)?;
    let favicon_filename = favicon.filename;
    let favicon_raster_sizes = favicon.raster_sizes;

    // Build ContentGraph once for Obsidian-style fuzzy path resolution.
    let content_graph = crate::build::scan::scan::build_content_graph(project_structure);
    log::debug!(target: "timing", "[render] content_graph: {:?}", total_start.elapsed());

    // Pre-compute home-file winners. The root folder name is load-bearing — it decides
    // whether a self-named note (`site/site.md`) is the home at `/`, and it seeds the site
    // name — and it now arrives already resolved on `root`. (Before 2026-07-24 this line
    // re-derived it by re-reading the filesystem, while `compute_home_overrides`, eight
    // lines down, read `""` from the same string.)
    let root_folder_name = root.name();
    // A doc with the `home: true` marker wins its folder's home slot regardless
    // of filename — lets `en/Mountain Home.md` (or any non-INDEX_STEM, non-self-named
    // file) be the EN homepage at `/en/` instead of getting a slug URL while
    // moss synthesizes an empty `en/index.html` titled `"En"`.
    let verbatim_dirs = crate::build::scan::classify::verbatim_index_dirs(
        &project_structure.html_files,
        &project_structure.passthrough_roots,
    );
    let reserved_dirs = crate::build::scan::classify::reserved_home_dirs(&project_structure.html_files, &project_structure.passthrough_roots);
    let frontmatter_scan_cache_path = paths.cache_frontmatter_scan();
    let mut frontmatter_scan_cache = FrontmatterScanCache::for_build(&frontmatter_scan_cache_path, project_structure);
    let (home_overrides, home_file_winners) = elect_homes(&project_structure.markdown_files, root, &reserved_dirs, &frontmatter_scan_cache);
    // The theme's stylesheet, read before the pages render (a faded closing
    // picture is measured over its page colour); hashed and copied to the
    // output with the CSS/JS assets below. Canonical location:
    // .moss/theme/style.css; check_misplaced_theme_files() warns about one at
    // the project root.
    let user_css_path = {
        let theme_css = source_path_buf.join(".moss").join("theme").join("style.css");
        if theme_css.exists() || crate::build::icloud::is_still_in_the_cloud(&theme_css) { Some(theme_css) } else {
            input_evidence.require(&theme_css, crate::build::cloud_ledger::InputRole::Theme);
            input_evidence.absent(&theme_css);
            None
        }
    };
    // The read, not the stat, decides whether this build has a user theme: a
    // cloud-evicted style.css stats as present but reads as absent, and linking
    // to a stylesheet this build never emits would 404 every page. Unstyled for
    // one build, restyled when the download lands.
    let (user_css_stat, user_css_content) = match user_css_path {
        Some(ref css_path) => {
            let (stat, content) = crate::build::stat::stat_then(css_path, |path| {
                cloud_readiness::read_optional_build_input(path, "user style.css", &input_evidence)
            });
            (stat, content?)
        }
        None => (None, None),
    };
    let markdown = crate::build::markdown::SiteMarkdown { lang: root_language(&site_config.lang, project_structure, &home_file_winners), ..site_config.markdown() };
    // Read before the pages render: a faded closing picture is measured over it.
    let page_ground = crate::build::markdown::hero_ink::PageGround {
        credit: site_config.colophon_credit.is_some(),
        ..crate::build::markdown::hero_ink::PageGround::of_theme(user_css_content.as_deref()).with_colophon(site_config.colophon)
    };

    // Build PageMap: pre-scan all markdown files to compute source_path → url_path mapping.
    // This includes cascading url overrides from folder index files, so child pages
    // get their final url_path before the main processing loop.
    //
    // Merged with the `external_url_map` pre-scan below (linkblog pattern)
    // into ONE read+parse pass per file, cached across builds by
    // `FrontmatterScanCache` — both fields live on the same parsed
    // frontmatter struct, and on an unchanged file neither needs re-reading
    // at all. Before this, both scans ran full-corpus on EVERY build
    // regardless of what changed: measured on a 226-page vault, ~150ms +
    // ~180ms on a rebuild that touched exactly one file.
    let (page_map, dir_overrides, external_url_map) = build_page_map_and_external_urls_cached(
        &project_structure.markdown_files,
        source_path_buf,
        root_folder_name,
        &home_file_winners,
        &home_overrides,
        &mut frontmatter_scan_cache,
    );
    if let Err(e) = frontmatter_scan_cache.save(&frontmatter_scan_cache_path) {
        log::info!("failed to persist frontmatter-scan cache: {}", e);
    }
    log::debug!(target: "timing", "[render] page_map ({} entries): {:?}", page_map.len(), total_start.elapsed());

    // Per-folder language for folders with no naming convention —
    // declared in the folder's index, else inferred — computed ONCE here (not
    // per page below), one vote over each folder's files; the record only
    // saves re-reading a folder whose files are unchanged. See
    // `scan::page_map::folder_lang`.
    let folder_lang_cache_path = paths.cache_folder_lang();
    let mut folder_lang_cache = FolderLangCache::load(&folder_lang_cache_path);
    // Its declaration rung reads `frontmatter_scan_cache`, which the page-map
    // pass above has just filled for every file — hence the ordering.
    let folder_languages = resolve_folder_languages(
        &project_structure.markdown_files, source_path_buf,
        &mut folder_lang_cache, &frontmatter_scan_cache, site_config.lang_declared,
    );
    if let Err(e) = folder_lang_cache.save(&folder_lang_cache_path) {
        log::info!("failed to persist folder-lang cache: {}", e);
    }
    log::debug!(target: "timing", "[render] folder_languages ({} folders): {:?}", folder_languages.len(), total_start.elapsed());

    // With the build's slug-overrides installed, the graph answers "what URL is
    // this file served at" for every emitter downstream.
    let content_graph = content_graph.with_output_overrides(dir_overrides.clone());

    // Same shape as `page_map` but keyed on source paths whose frontmatter
    // declares an absolute `external_url:` (linkblog pattern).
    // Empty when no page in the site sets the field. Passed into
    // `process_markdown_file` so the wikilink resolver routes cross-references
    // to the external destination instead of the local archive.
    drop(inputs_phase);
    let parse_setup_phase = PhaseTrace::start("render_parse_setup");

    // Resolved once at the pipeline's config construction and handed down (see
    // `SiteConfig::lang`); here the code becomes a `Language`, English being
    // what "no translation table" means. Reused as the canonical site_lang
    // below, so `process_markdown_file`, `resolve_duplicate_slugs_with_lang`
    // and the layout config all agree.
    let site_lang: crate::i18n::Language =
        crate::i18n::Language::from_code(&site_config.lang).unwrap_or(crate::i18n::Language::En);

    let deploy = crate::build::site_config::get_domain_config(source_path)
        .unwrap_or_default();
    // Inline `:::subscribe` forms post to this seta with this site id; no id renders the pending form.
    let site_id = site_config.seta.site_id.clone();
    let seta_url_for_build: String = site_config.seta.url.to_string();

    // Open the Loop A parse cache. Eligibility is
    // `site_config.incremental.parse_cache` — a SIBLING of the render
    // skip, not the same bit: both are off under `MOSS_NO_INCREMENTAL` and for
    // any non-`ContentOnly` trigger (there is still no second kill switch by
    // design), but the parse cache tolerates a batch containing stylesheets,
    // scripts and fonts, which cannot change any page's parse. Images and
    // `config.toml` still disable it. See `build/parse_cache.rs` and
    // `ChangeProof::allows_parse_cache_reuse`.
    //
    // The fingerprint covers Loop A's inputs that are not any page's own bytes
    // and that no page records — most importantly `dir_overrides`, so a folder
    // index's `url:` edit reshapes URLs for a whole subtree while moving no
    // other file. A mismatch bypasses the cache for the entire build. What a
    // page asks of the rest of the site is recorded with its answer instead
    // (`parse_cache::Read`), and `parse_answers` re-asks it.
    //
    // Arm the math-equation render cache's disk level for this build, once,
    // before any page's markdown is rendered (this function is the single
    // Loop A / render entry point every build path shares — see its own
    // doc). See `markdown::math`'s "Render caching" module doc section:
    // keyed by the same `TransformCache` every image/video transform already
    // uses.
    crate::build::markdown::math::set_disk_cache(crate::build::cache::TransformCache::for_site(
        &paths,
    ));
    let source_policy = &frontmatter_scan_cache.source_policy;
    let parse_session = crate::build::parse_cache::ParseSession::begin(
        Path::new(source_path),
        &paths.cache_hash_index(),
        site_config.incremental.parse_cache,
        crate::build::parse_cache::inputs_fingerprint(
            &dir_overrides,
            &external_url_map,
            root_folder_name,
            // MIRROR OF `process_markdown_file`'s SIGNATURE. Every build-level
            // scalar that reaches that call below — and therefore can change a
            // page's `html_content` without changing its bytes — must appear
            // here, or a cache hit replays HTML rendered under the old value,
            // since a `config.toml` edit keeps the cache. Add a parameter
            // there, add it here. The `[site]` flags ride as one
            // `SiteMarkdown`, the same value the call takes, so a field added
            // to it needs no edit here.
            // The scan can see a replacement after the source walk. Parsed images bake in
            // both dimensions and placeholders, including those of same-size replacements.
            &(&project_structure.image_files, &project_structure.video_files,
              crate::build::scan::members::CACHE_REVISION, source_policy, crate::build::parse_cache::site_scalars(
                site_lang,
                site_id.as_deref(),
                seta_url_for_build.as_str(),
                markdown,
                emit_source_lines,
                project_structure.has_content_folders,
                page_ground,
            )),
        ),
    );

    let parse_answers = crate::build::parse_cache::Answers { graph: &content_graph, page_map: &page_map, folder_languages: &folder_languages, home_winners: &home_file_winners, derived: site_config.derivations.as_deref() };

    // Process markdown files. Emits `MossEvent::BackgroundProgress` under task
    // "markdown" every MARKDOWN_PROGRESS_STRIDE files so both the GUI
    // deploy panel and watch-mode preview show a live counter during
    // long renders (~1s/file on large image-heavy sites,
    // where 131 files took ~97s before this instrumentation). The event
    // is emitted by every caller that passes an `AppHandle` — deploy,
    // watch, first-build — so this is the single source of truth for
    // rendering progress.
    const MARKDOWN_PROGRESS_STRIDE: usize = 5;
    let markdown_total = project_structure.markdown_files.len() as u32;
    let reporter = services.map_or(crate::build::ports::reporter::discarding(), |s| s.reporter.as_ref());

    // Build the media-dimension lookup once for the run — markdown emission
    // (via `process_markdown_file`) consults it through the structural-html
    // synthesizer to bake dimensions, LQIP, and the optional
    // `<picture><source>` wrap into the emitted HTML at event-iterator time.
    // The synthesizer in moss-core owns all attribute emission; no downstream
    // regex pass runs at the end of the per-doc loop.
    //
    // Ladders encoded by a previous build, read off disk BEFORE the lookup below
    // folds the registry into its snapshot. Order is the whole point: the
    // snapshot is built once, in the constructor, so a ladder registered after
    // that line is invisible for the rest of the build. See
    // `hls::register_existing_ladders`.
    if let Some(reg) = services
        .and_then(|s| s.assets.as_deref())
        .filter(|_| !project_structure.video_files.is_empty())
    {
        crate::build::media::hls::register_existing_ladders(output_dir, reg);
        crate::build::media::video::register_existing_posters(output_dir, reg);
    }
    // The widths each published picture keeps, read once: emission here and
    // the rung plan below must agree on every picture's rung set.
    let kept_rungs = crate::build::media::rungs::KeptRungs::load(&paths);
    let event_level_image_lookup = crate::build::media::dimensions::MediaDimensionLookup::new(
        &project_structure.image_files,
        &project_structure.video_files,
        &dir_overrides,
        services.and_then(|s| s.assets.as_deref()),
        &kept_rungs,
    )
    .with_page_ground(page_ground)
    .with_root(source_path_buf.to_path_buf());

    // Pre-fetched asset data (dims/LQIP/dominant-color from
    // MediaDimensionLookup, registered WebP/AVIF variants from AssetRegistry)
    // packaged for moss-core's synthesizer to consume.
    let asset_snapshot = event_level_image_lookup.asset_snapshot();

    // Derived text (`![[file.ext#fragment]]`): collect what the site's pages
    // ask the plugins' derivations to read and get it ready — read now in
    // await mode, queued for the background worker in adopt mode. Only a feed
    // for parallelism: what a publish must wait out is counted from the blocks
    // the render actually shows (`DerivedSite::unready`).
    if let Some(derived) = site_config.derivations.as_deref() {
        let pages: Vec<String> = project_structure.markdown_files.iter().map(|f| f.path.clone()).collect();
        derived.prepare(derived.demands(&pages, &content_graph), progress_sender);
    }

    // Source-path → hash of the bytes each page was rendered from: read this
    // build, or replayed from the parse cache. Absent means the cloud deferred
    // the page, which `register_page_source` turns into a carry-forward rather
    // than a gap. See `PendingManifest::register_page_source_hash`.
    let mut page_source_hashes: HashMap<String, crate::build::types::SourceMetadata> = HashMap::new();

    // Evidence uses the renderer's syntax mode while retaining coordinates in
    // the final physical source, never the transclusion-expanded markdown.
    let authored_evidence_parse_config = moss_core::ast::ParseConfig {
        math: site_config.markdown().math,
        ..Default::default()
    };

    // `deferred_paths` travels out of the parallel markdown pass. Missing
    // media stays attached to each document and is flattened after Loop A.
    drop(parse_setup_phase);
    let (mut documents, deferred_paths, source_records) = {
        use rayon::prelude::*;
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

        // Durable timing, all builds — the cpu-sum log below is debug-only.
        let _phase_markdown = PhaseTrace::start("render_markdown");

        // Parallel markdown: read → resolve → process is independent per file
        // (the dominant blocking-path cost measured on image vaults). The
        // Deferred-marker handlers are rebuilt per file below (each one
        // captures the site-root PathBuf, so sharing across files would mean
        // cloning it anyway, and MarkerHandler is `Box<dyn Fn>`, !Sync, so it
        // can't be shared across threads either).
        // Results collect in `markdown_files` order (rayon's indexed collect),
        // so `documents` order — which the render loop and the manifest depend
        // on — is identical to the old serial loop. Debug sub-phase timers are
        // atomic sums of per-file CPU (they overlap in wall-clock now).
        let md_read_ns = AtomicU64::new(0);
        let plugins_off_noted = std::sync::atomic::AtomicBool::new(false);
        let md_resolve_ns = AtomicU64::new(0);
        let md_process_ns = AtomicU64::new(0);
        let processed = AtomicUsize::new(0);
        let md_wall = std::time::Instant::now();

        // Paths skipped this build because their source (or an embedded
        // reference) was a cloud-dataless placeholder. Non-empty means this
        // build is incomplete — callers use it to skip `remove_stale_html`
        // (its previous-generation HTML must survive) and to suppress a
        // false "done" cloud-sync event. A `Mutex<Vec<_>>` (not per-thread +
        // reduce) because entries are rare and the lock is uncontended on
        // the fast path where nothing is evicted.
        let deferred_mutex: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());
        let focused_source = services.and_then(|s| s.session.as_ref())
            .and_then(|s| s.preview_requirement())
            .and_then(|requirement| match requirement.source {
                crate::system::folder_session::PreviewSource::File(path) => Some(path),
                _ => None,
            });
        let scope = crate::build::phase::beside_scope();
        let pack_error = std::sync::Mutex::new(None);
        let rendered: Vec<Option<(ParsedDocument, Option<(String, Option<crate::build::stat::FileStat>)>)>> = project_structure
            .markdown_files
            .par_iter()
            .map(|file_info| {
                    let _scope = scope.enter();
                    // Localize embed-error diagnostics (missing notebook/table)
                    // in the page's own language. The language folder is
                    // derivable from the path alone — before any frontmatter
                    // parse — which covers language-tree pages; the handlers are
                    // cheap to rebuild per file.
                    let embed_lang = crate::i18n::path::ancestor_lang_from_path(&file_info.path)
                        .unwrap_or(site_lang);
                    let resolve_marker_handlers = crate::build::embed_handlers::builtin_marker_handlers(
                        Path::new(source_path).to_path_buf(),
                        embed_lang,
                    );

                    // Monotonic progress — items finish out of order under
                    // parallelism, so report a completion count, not an index.
                    let done = processed.fetch_add(1, Ordering::Relaxed) + 1;
                    if markdown_total > 0
                        && (done % MARKDOWN_PROGRESS_STRIDE == 0 || done == markdown_total as usize)
                    {
                        reporter.report(&crate::build::progress::PipelineEvent::BackgroundProgress {
                            task: "markdown".to_string(),
                            current: done as u32,
                            total: markdown_total,
                            message: format!(
                                "Rendering markdown ({}/{})",
                                done,
                                markdown_total
                            ),
                            completed: false,
                            advisories: vec![],
                        });
                    }
                    let source_file_path = on_disk(Path::new(source_path), &file_info.path);

                    // Replay the previous build's parse when
                    // this page's bytes AND every file transcluded into it are
                    // provably unchanged. A hit skips the read, the Obsidian
                    // resolve and the parse — Loop A's whole per-file cost.
                    // The document returned here is a PRE-Reduce snapshot, the
                    // same shape the fresh path below produces, so the
                    // whole-corpus passes downstream cannot tell the two apart.
                    // Its source hash is the one the replay was validated
                    // against (`ParseSession::replayed_sources`).
                    if let Some(cached) = parse_session.lookup(&file_info.path, &parse_answers) {
                        return Some((cached, None));
                    }

                    let t_read = std::time::Instant::now();
                    // A source still in the cloud is DEFERRED, not dropped —
                    // `remove_stale_html` treats a page this build didn't emit
                    // as deleted. See `read_page_source`, which owns that call.
                    let (stat_before_read, content) = crate::build::stat::stat_then(&source_file_path, |path| {
                        crate::build::cloud_readiness::read_page_source(path, &deferred_mutex, &input_evidence)
                    });
                    let source_content = content?;
                    let (readable, moss_core::frontmatter::members::AccessProjection { source: content, access }) =
                        source_policy.read(&file_info.path, &source_content);
                    let empty_page = super::empty_home::is_empty_source(&content);
                    if empty_page && super::empty_home::skips_empty_source(&file_info.path, root_folder_name) { return None; }
                    md_read_ns.fetch_add(t_read.elapsed().as_nanos() as u64, Ordering::Relaxed);

                    // Runs once for the page, and once more over the whole source
                    // of a members page whose gated version a host can serve.
                    let parse = |content: &str| -> Option<ParsedDocument> {
                    // RESOLVE phase: transform Obsidian syntax (wikilinks, embeds,
                    // callouts, block refs) into standard markdown before HTML
                    // conversion.  This is transparent for non-Obsidian content.
                    //
                    // Typed embeds flow through here too:
                    // - Pure renderers (image, iframe, pdf, audio, video, 3D)
                    //   produce final HTML inline during wikilink resolution.
                    // - Deferred renderers (notebook, table, plugins) emit
                    //   markers resolved by MarkerHandlers in a post-pass.
                    let t_resolve = std::time::Instant::now();
                    // Thread the AssetSnapshot through. The
                    // snapshot is built once above the loop and reused for every
                    // markdown file in this build.
                    let derived_site = site_config.derivations.as_deref();
                    // Whether any block of this page rendered without text, so
                    // its parse is not replayed once the text exists.
                    let shows_unready = std::cell::Cell::new(false);
                    let read_derived = |path: &str, fragment: &str| {
                        let state = parse_session.read_derived(&file_info.path, derived_site, path, fragment);
                        if matches!(
                            state,
                            moss_core::resolve::embeds::derived::DerivedFragment::Pending
                                | moss_core::resolve::embeds::derived::DerivedFragment::Failed { .. }
                        ) || derived_site.is_some_and(|d| d.is_previous(path)) {
                            shows_unready.set(true);
                        }
                        state
                    };
                    let derivations = derived_site.map(|d| moss_core::resolve::embeds::derived::Derivations {
                        table: d.table(),
                        reader: &read_derived,
                    });
                    let mut resolve_result = moss_core::resolve::resolve_content_mapped(
                        &file_info.path,
                        &content,
                        &content_graph,
                        &|path| {
                            let full_path = on_disk(Path::new(source_path), path);
                            if focused_source.as_deref() == Some(file_info.path.as_str())
                                && crate::build::icloud::is_still_in_the_cloud(&full_path) {
                                crate::build::cloud_readiness::request_download_foreground(&full_path);
                            }
                            crate::build::cloud_readiness::read_page_source(&full_path, &deferred_mutex, &input_evidence)
                                .map(|source| source_policy.public_source(path, &source).into_owned())
                        },
                        &resolve_marker_handlers,
                        asset_snapshot,
                        derivations.as_ref(),
                        emit_source_lines,
                    );
                    md_resolve_ns.fetch_add(t_resolve.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    if shows_unready.get() {
                        parse_session.withhold(&file_info.path);
                    }

                    let t_process = std::time::Instant::now();
                    // Only a text embed no plugin derives counts as a problem; unresolved
                    // frontmatter wikilinks and broken transclusions stay advisory.
                    // Physical-source evidence is derived below from the
                    // final raw bytes, not from this expanded representation.
                    for diag in &resolve_result.diagnostics {
                        if diag.kind == moss_core::resolve::DiagnosticKind::UnderivedEmbed {
                            // No reader ran, so no read is recorded that a plugin
                            // switched back on would fail.
                            parse_session.withhold(&file_info.path);
                            if site_config.plugins_skipped {
                                if !plugins_off_noted.swap(true, std::sync::atomic::Ordering::Relaxed) {
                                    log::warn!("Resolve: text embeds show no text because plugins are off for this build (--no-plugins)");
                                }
                            } else {
                                log_warn_problem!(
                                    "Resolve: {} — ref '{}' in '{}'",
                                    diag.message,
                                    diag.reference,
                                    diag.source_path
                                );
                            }
                        } else {
                            log::warn!(
                                "Resolve: {} — ref '{}' in '{}'",
                                diag.message,
                                diag.reference,
                                diag.source_path
                            );
                        }
                    }

                    let resolved_content = &resolve_result.content_markdown;

                    // This file's folder's inferred language, when
                    // its path carries no naming convention — computed once
                    // above the loop, over the whole folder, never here.
                    let folder_lang = folder_languages.get(&folder_of(&file_info.path)).copied();

                    let page_context = PageContext {
                        has_content_folders: project_structure.has_content_folders,
                        seta_url: Some(&seta_url_for_build),
                        folder_lang,
                        derived_facts: &resolve_result.derived_facts,
                        authored_source: Some(&content), plain: source_policy.plain().is_plain(&file_info.path),
                        line_map: resolve_result.line_map.as_ref(),
                    };

                    let mut doc = process_markdown_file(&file_info.path, resolved_content, root_folder_name, &page_map, emit_source_lines && !page_context.plain, site_lang, site_id.as_deref(), markdown.under_rule(access.gate().is_some()), Some(&event_level_image_lookup), Some(&external_url_map), Some(&content_graph), page_context)
                        .map_err(|error| {
                            pack_error.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert(error);
                        })
                        .ok()?;
                    if empty_page { doc.mark_empty_source(); }
                    // Keep the transclusion
                    // edges the resolve phase just computed instead of dropping
                    // them on the floor. These are the ONLY page→page embed
                    // edges in the build — `![[note.md]]` is spliced from disk
                    // bytes here, before the AST dispatcher that fills
                    // `outgoing_links` ever runs — so they feed both the parse
                    // cache's validity check and `DepGraph::back_embeds`, which
                    // would otherwise be computed over an empty relation.
                    doc.embed_deps = std::mem::take(&mut resolve_result.embed_deps);
                    doc.drawn_files = std::mem::take(&mut resolve_result.drawn_files);
                    // Demote non-winner index files to normal pages.
                    // When multiple files qualify as home files (e.g., index.md and
                    // a self-named file like 山居.md), only the winner keeps kind = Folder.
                    // The loser gets a slug-based URL so it doesn't collide.
                    if doc.kind == PageKind::Folder && !home_file_winners.contains(&file_info.path) {
                        doc.kind = PageKind::Article;

                        // Check if this is a language-suffixed variant of the home file
                        // (e.g., index.zh-hans.md alongside the winning index.md).
                        // These should keep the winner's URL so resolve_duplicate_slugs_with_lang
                        // can properly deduplicate them (e.g., index.html → zh-hans/index.html),
                        // rather than getting a separate directory URL like /index/.
                        if is_home_translation(&file_info.path, &home_file_winners) {
                            // Give it the same URL as the winner (index.html for root,
                            // parent/index.html for nested). resolve_duplicate_slugs_with_lang
                            // will rename the non-default-language version.
                            let parent_path = Path::new(&file_info.path)
                                .parent()
                                .and_then(|p| p.to_str())
                                .unwrap_or("");
                            doc.url_path = if parent_path.is_empty() {
                                "index.html".to_string()
                            } else {
                                format!("{}/index.html", parent_path)
                            };
                            doc.permalink = format!("/{}", doc.url_path); // allow:served-path-url-construct (page permalink field, derived from url_path)
                            // Exclude from auto-nav: this is a translation of the homepage,
                            // not a separate navigable page.
                            doc.is_root_level = false;
                            // Home translations should use the Page template (not Article)
                            // to match the homepage's chrome (no article-style heading).
                            if doc.layout.is_none() {
                                doc.layout = Some("page".to_string());
                            }
                        } else {
                            let slug = crate::build::markdown::generate_slug(&doc.clean_stem);
                            let parent_path = Path::new(&file_info.path)
                                .parent()
                                .and_then(|p| p.to_str())
                                .unwrap_or("");
                            doc.url_path = if parent_path.is_empty() {
                                format!("{}/index.html", slug)
                            } else {
                                format!("{}/{}/index.html", parent_path, slug)
                            };
                            doc.permalink = format!("/{}", doc.url_path); // allow:served-path-url-construct (page permalink field, derived from url_path)
                            // Index files skip relative path adjustment in process_markdown_file.
                            // Now that this is a normal page, we need to apply it.
                            doc.rewrite_body(&|html| crate::build::markdown::adjust_relative_paths_for_pretty_urls_with_overrides(html, &dir_overrides));
                        }
                    }
                    // Root index files have no parent in their relative path.
                    // Apply the same "index title = parent folder" rule using source_path.
                    let is_root_index = moss_core::home::is_index_stem(&doc.title)
                        && !file_info.path.contains('/');
                    if is_root_index && !root.name().is_empty() {
                        doc.title = root.name().to_string();
                    }

                    // Resolve cover paths via ContentGraph.
                    // doc.cover is already resolved if it was a wikilink (via
                    // resolve_frontmatter_wikilinks in crates/moss-core/src/resolve/).
                    // The ContentGraph lookup here is a normalization step for cases
                    // where process_markdown_file may have made the path doc-relative.
                    //
                    // Cover values may be pipe-encoded ("path|attrs") with display
                    // params. Split off attrs before resolving, rejoin after.
                    if let Some(ref cover) = doc.cover {
                        if !cover.starts_with("http") {
                            let (path_part, attrs_str) = moss_core::media::split_pipe(cover);
                            if let Some(resolved) = content_graph.resolve_path(path_part, &file_info.path) {
                                doc.cover = if attrs_str.is_empty() {
                                    Some(resolved)
                                } else {
                                    Some(format!("{}|{}", resolved, attrs_str))
                                };
                            }
                        }
                    }

                    doc.logo = doc.logo.take().map(|logo| logo_src(&content_graph, &logo, &file_info.path));

                    // Slugify inline asset-dir segments in every doc's HTML
                    // (src, srcset, poster, data-placeholder-src). The resolve
                    // phase in moss-core uses source filesystem names; this maps
                    // intermediate directory segments to their URL slugs so the
                    // emitted reference matches the slugified output tree that
                    // copy_deferred_assets writes. An explicit `dir_overrides`
                    // entry wins; with an empty map the base slugification still
                    // fires (`My Photos` → `my-photos`), preserving the leaf and
                    // any `../` prefix. Idempotent on already-slugged paths.
                    doc.rewrite_body(&|html| {
                        crate::build::markdown::apply_dir_overrides_to_asset_paths(
                            html,
                            &dir_overrides,
                        )
                    });

                    // Placeholder attributes (width, height, loading, LQIP/color
                    // background, .mov→.mp4 src rewrite, poster, data-thumb-src)
                    // are emitted at parse time by the moss-core synthesizers
                    // (`render::{image,video,audio,iframe,model,pdf}`), which read
                    // from the `AssetSnapshot` built once per run; no post-pass
                    // touches the emitted HTML.

                    md_process_ns.fetch_add(t_process.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    Some(doc)
                    };
                    let doc = parse_session.recording(&file_info.path, &parse_answers, || {
                        let mut doc = parse(&content)?;
                        if access.is_restricted() && content != readable {
                            doc.members_gate = access.gate();
                            let full = match access.gate() {
                                Some(gate) => parse(&crate::build::emit::members::with_sign_out(&readable, gate, site_lang)),
                                None => parse(&readable),
                            };
                            doc.members_uses = full.as_ref().map(|full| crate::build::scan::members::MembersUses::of(access, full));
                            match full {
                                Some(full) if doc.members_gate.is_some() => doc.members_full = Some(Box::new(ParsedDocument { markdown_copy: None, ..full })),
                                // No reader gets this version yet, so only what it uses is kept, and what
                                // it embeds, so that a change there is a change of the page.
                                Some(full) => doc.embed_deps.extend(full.embed_deps),
                                None => {}
                            }
                        }
                        Some(doc)
                    })?;
                    Some((doc, Some((source_content, stat_before_read))))
                },
            )
            .collect();
        log::debug!(target: "timing", "[render] markdown ({} files): wall={:?} (cpu sums: read={:?} resolve={:?} process={:?})",
            project_structure.markdown_files.len(),
            md_wall.elapsed(),
            std::time::Duration::from_nanos(md_read_ns.load(Ordering::Relaxed)),
            std::time::Duration::from_nanos(md_resolve_ns.load(Ordering::Relaxed)),
            std::time::Duration::from_nanos(md_process_ns.load(Ordering::Relaxed)));
        if markdown_total > 0 {
            // Final completed event clears the "Rendering markdown" row.
            // Without this, progress-panel's stale timeout would hold the
            // task visible for 15s after the phase actually finished.
            reporter.report(&crate::build::progress::PipelineEvent::BackgroundProgress {
                task: "markdown".to_string(),
                current: markdown_total,
                total: markdown_total,
                message: crate::infra::app_advisory::t("markdown_rendered"),
                completed: true,
                advisories: vec![],
            });
        }
        if let Some(error) = pack_error.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner) {
            return Err(error.into());
        }
        // Collect fresh raw sources with their documents. Evidence and cache
        // identity are taken after this parallel read phase has ended.
        let mut docs = Vec::with_capacity(rendered.len());
        let mut source_records = Vec::new();
        for (doc, source) in rendered.into_iter().flatten() {
            let source = source.zip(doc.source_path.clone());
            if let Some(document_index) = crate::build::scan::slug::admit_unless_reserved_device_output(&mut docs, doc) {
                let Some(((source, stat_before_read), source_path)) = source else {
                    continue;
                };
                source_records.push(SourceRecord::fresh(document_index, source_path, source, stat_before_read));
            }
        }
        (docs, deferred_mutex.into_inner().unwrap(), source_records)
    };

    #[cfg(test)]
    if let Some(hook) = after_the_reads(source_path_buf) {
        hook();
    }
    let folder_index = crate::build::folder_index::NoFolderIndex;
    let url_index = crate::build::folder_index::NoUrlIndex;
    let reference_context = moss_core::resolve::reference::ReferenceContext {
        assets: &content_graph,
        folders: &folder_index,
        urls: &url_index,
    };
    let evidence_phase = PhaseTrace::start("render_source_evidence");
    let mut gated_embeds = Vec::new();
    for record in &source_records {
        let doc = &mut documents[record.document_index];
        let (readable, moss_core::frontmatter::members::AccessProjection { source: public_source, access }) = source_policy.read(&record.source_path, &record.source);
        let evidence = parse_session.recording(&record.source_path, &parse_answers, || {
            AuthoredEvidence::from_authored_source(
                &record.source_path,
                &public_source,
                &authored_evidence_parse_config,
                &reference_context,
            )
        });
        doc.missing_reference_occurrences = evidence.missing;
        doc.remote_picture_occurrences = evidence.remote_pictures;
        gated_embeds.extend(crate::build::scan::members::gated_embeds(source_policy, &record.source_path, &public_source, doc.members_full.is_some().then_some(&*readable).zip(access.gate()), &authored_evidence_parse_config, &content_graph));
        if let Some(uses) = &mut doc.members_uses {
            uses.also(crate::build::scan::members::files_below_the_line(&record.source_path, &public_source, &readable, &authored_evidence_parse_config, &content_graph));
        }
        parse_session.note_source_bytes(&record.source_path, record.source.as_bytes(), record.stat());
        parse_session.verify_shadow(&record.source_path, doc);
        page_source_hashes.insert(record.source_path.clone(), record.source_metadata());
    }
    page_source_hashes.extend(parse_session.replayed_sources());
    let live = crate::build::manifest::backfill::published_dir(&paths);
    // The one resolution, shared with the deploy guard so build and publish can
    // never disagree about what URL a generation embeds.
    let site_url = crate::build::site_url::resolve_for_project(source_path, site_config.site_url_override.as_deref())?;
    let (file_policy, members_files) = crate::build::scan::members::decide(
        source_path_buf, source_policy, project_structure, &documents, &dir_overrides, site_url.as_str(),
        &|address| live.as_ref().is_some_and(|dir| dir.join(address).is_file()),
    );
    crate::build::scan::members::check_build(source_path, &gated_embeds, &project_structure.other_files, &file_policy, members_files)?;
    let lists = crate::config::lists::Lists::load(Path::new(source_path));
    drop(evidence_phase);
    for event in [crate::build::progress::make_empty_folder_advisory(&project_structure.empty_folders), crate::build::progress::advisory_event("scan", lists.advisories())].into_iter().flatten() {
        reporter.report(&event);
    }
    let lists = lists.require(crate::config::lists::named_by(&documents, project_structure.plain_files(), &file_policy))?;
    // A drive's copy of a page leaves before uids are assigned, so it claims no
    // address and no uid; the file stays, and the person is asked.
    let held_copies = super::drive_copies::held_copies(&documents, || load_publish_record(&paths, &input_evidence));
    documents.retain(|d| !held_copies.iter().any(|h| d.source_path.as_deref() == Some(h.copy.as_str())));
    pending.register_held_copies(held_copies.iter().map(|h| h.copy.clone()));
    if let Some(event) = crate::build::progress::make_held_copy_advisory(&held_copies) {
        reporter.report(&event);
    }
    // `selection_comments` is whether the comments service is on.
    crate::build::progress::report_comments_without_service(reporter, &documents, site_config.selection_comments);

    let missing_references = flatten_occurrences(&documents, |d| &d.missing_reference_occurrences);
    let remote_pictures = flatten_occurrences(&documents, |d| &d.remote_picture_occurrences);

    // The PRE-reduce cache boundary: the passes below fold other documents'
    // state into a parsed document.
    parse_session.finish(&documents);
    crate::build::feeds::import_addresses::apply(source_path_buf, &mut documents)?;

    // Which uid each page is built under: its own, the published one, or one
    // derived from its path and bytes. After the snapshot above, so a replayed
    // page never carries a uid this pass assigned; nothing here writes the
    // author's files.
    let reduce_pre_start = std::time::Instant::now();
    let resolution = super::uid_dedup::assign_note_ids(
        &mut documents,
        || load_publish_record(&paths, &input_evidence),
        |src, uid| previous_hashes.built_under(src, uid),
        |src| page_source_hashes.get(src).map(|meta| meta.hash.clone()),
    );
    // A deferral is only logged (by `resolve_duplicate_uids`): there is nothing for the author to do.
    if !resolution.reassignments.is_empty() {
        for r in &resolution.reassignments {
            let line = format!(
                "Duplicate note ID '{}': '{}' keeps it, '{}' is built under a new one{}",
                r.uid,
                r.keeper_path,
                r.reassigned_path,
                if r.live_thread_at_risk {
                    " — a LIVE deployment exists under this ID and moss could not \
                     identify the published file; its comments may follow the wrong page"
                } else {
                    ""
                }
            );
            log_warn_problem!("{}", line);
        }
        if let Some(event) = crate::build::progress::make_duplicate_uid_advisory(&resolution.reassignments) {
            reporter.report(&event);
        }
    }
    log::debug!(target: "timing", "[reduce] uid_dedup: {:?}", reduce_pre_start.elapsed());

    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("processing_markdown"),
        55,
        false,
        None,
        None,
    );

    // Empty-folder onboarding:
    // when zero markdown files were discovered, push a synthetic homepage
    // BEFORE the layout-config / sitemap / llms.txt blocks so every
    // downstream `documents`-keyed consumer sees the empty-folder homepage:
    //   - LayoutConfig::new picks up `homepage_title` (~L897)
    //   - homepage_for_analytics filter (~L965)
    //   - sitemap entry generation (~L1767)
    //   - llms.txt site-title fallback (~L1814)
    //   - index.html homepage dispatch (~L1876)
    // `synthesize_empty_homepage` returns a `ParsedDocument` whose
    // `url_path == "index.html"`, `kind == Folder`, and `html_content`
    // carries an empty `html_content` (no injected h1 or placeholder body —
    // Drop-in for the cascade / slug-dedup / translation-links transforms
    // immediately below: each one is a no-op or trivially-correct for a
    // single self-contained synthetic doc with no source_path.
    //
    // Hoisted here (rather than just before the homepage render) because a
    // *deployed* empty site would
    // otherwise emit a sitemap with zero entries and an llms.txt titled
    // "site" (i18n fallback) instead of the folder name.
    if documents.is_empty() {
        let folder_name = root
            .name_opt()
            .unwrap_or_else(|| crate::i18n::t(site_lang, "site"));
        let doc = super::empty_home::synthesize_empty_homepage(folder_name, site_lang);
        documents.push(doc);
    }

    let folder_rows = crate::build::folder_embed::folder_rows::add(
        &mut documents,
        source_path_buf,
        &project_structure.html_files,
        &crate::build::site_config::get_build_passthrough(source_path).unwrap_or_default(),
        &dir_overrides,
        &input_evidence,
        |folder| synthetic_folder_lang(folder, &folder_languages, site_lang),
    );

    // Resolve slugs, build translation links, layout config.
    // `site_lang` was computed eagerly before the markdown loop (above) so that
    // per-document language resolution and slug deduplication agree on the same
    // site default. Reuse it here.
    // Out here because the article map, written far below, carries these to editor validation.
    let url_collisions;
    // Reverse map (slug folder-key → original on-disk leaf name) so every
    // auto-generated folder-index TITLE/H1 preserves the author's directory
    // casing ("Writings") even though the URL slug is lowercased ("writings").
    let folder_display = folder_display_leaves(&project_structure.dirs, &dir_overrides);
    let editions: moss_core::home::Editions;
    // Out here because the pipeline writes it after this function returns.
    let places_data;
    let listing_counts = crate::build::folder_embed::ListingCounts { site: site_config.children_count.clone(), ..Default::default() };
    let (layout_config, has_rss, show_rss_in_footer, term_index, calendar, now) = {
        // Profile the whole-corpus Reduce chain. Each pass
        // below folds OTHER pages' state into `documents`, so (unlike Loop A)
        // none of it is skippable by the parse cache — this is the floor on
        // a warm content-only rebuild once Loop A is a cache hit.
        let reduce_start = std::time::Instant::now();
        url_collisions = resolve_duplicate_slugs_with_lang(&mut documents, &site_config.lang);
        pending.record_output_collisions(crate::build::scan::slug::collision_messages(&url_collisions));
        // Sync permalink with updated url_path (dedup may have changed it)
        for doc in &mut documents {
            doc.permalink = format!("/{}", doc.url_path); // allow:served-path-url-construct (page permalink synced after slug dedup, stored in ParsedDocument)
        }
        // From the pages' addresses, not their files: a translation by file
        // name (`about.zh-hans.md`) is a page of the `zh-hans` edition too.
        editions = moss_core::home::Editions::new(markdown.lang, documents.iter().map(|d| d.url_path.as_str()));
        for doc in &mut documents {
            doc.edition = editions.of(&doc.url_path);
        }
        crate::build::types::mark_hidden_folders(&mut documents);
        crate::build::folder_embed::folder_rows::hide_noindex(&mut documents, &folder_rows);
        log::debug!(target: "timing", "[reduce] slug_dedup ({} docs): {:?}", documents.len(), reduce_start.elapsed());

        if documents.iter().any(|d| d.slot_only && d.html_content.contains("moss-hero-closing")) {
            crate::build::markdown::hero_ink::TypeTheme::note_unread(user_css_content.as_deref());
        }

        // Slot files (reserved-name `footer.md`) STAY in
        // `documents` so the per-page emission loop can see them — they're
        // structurally flagged via `ParsedDocument.slot_only` and the HTML
        // loop below short-circuits on that flag (`if doc.slot_only { continue }`).
        // Keeping the doc in the slice lets the post-build native-slot
        // collection (`pipeline::run` → `generate_native_slots` →
        // `collect_footer_slots_by_language`) reach `footer.md`'s parsed HTML through
        // the SAME data path every other page uses, deleting the
        // filesystem-rescan-and-reparse hack (`render_footer_pages_from_disk`).
        // The previous `retain` was filename-equality-gated (see
        // `is_excluded_from_pages`) so removing it doesn't widen the set of
        // excluded files — the HTML loop's `slot_only` gate enforces the
        // exact same exclusion.
        //
        // History: an earlier design introduced
        // the retain; this change replaces it with the structural flag.

        // Apply frontmatter cascade: parent pages push values to descendants.
        // Drafts now flow through cascade too, so cascade-defined sort/nav/layout
        // settings apply to them uniformly (a draft is rendered, just hidden
        // from listings).
        apply_cascade(&mut documents, markdown.fields);
        log::debug!(target: "timing", "[reduce] apply_cascade: {:?}", reduce_start.elapsed());
        let now = crate::build::inputs::effective_now(instant, crate::build::inputs::site_zone(&documents));
        crate::build::scan::section_color::apply_section_colors(&mut documents);

        // Populate `direct_children_sort` on every folder index. Must run AFTER
        // `apply_cascade` so that cascaded `sort:` values are visible to the
        // inference, and BEFORE any rendering that reads `direct_children_sort`
        // (listing card renderer, series-nav, editor inferred-axis hint).
        populate_direct_children_sorts(&mut documents);
        let unlinked = crate::build::scan::sort_inference::unlinked_folders(&documents);
        if let Some(note) = crate::build::scan::sort_inference::unlinked_note(&unlinked) {
            crate::build::cli_output::log_note!("{note}");
        }
        pending.note_unlinked_folders(unlinked);
        if let Some(note) = crate::build::scan::sort_inference::older_order_note(&documents) {
            crate::build::cli_output::log_note!("{note}");
        }
        log::debug!(target: "timing", "[reduce] populate_direct_children_sorts: {:?}", reduce_start.elapsed());

        // Term derivation:
        // every declared kind's fields become membership claims in term
        // pseudo-folders (`authors/<slug>`, `tags/<slug>`, or a declared
        // kind's own namespace) via the `also_in` slot, and their `*_page:`
        // claims resolve into `term_listing`. Must run before the marker
        // expansion just below: a body embed of a pseudo-folder term page
        // (`![[/places/kyoto/]]`, including an ancestor reached only through
        // `also_in` roll-up) is resolved in `folder_embed.rs`'s pseudo-folder
        // branch by matching the embed's target against each doc's
        // `also_in` — which is what this pass fills in. Resolving markers
        // first (the previous order) left `also_in` empty for every doc at
        // that point, so any such embed rendered a "Folder not found" div;
        // a real-folder embed (e.g. `/people/`) only ever worked because it
        // never needed `also_in` in the first place. Also runs before the
        // synthetic-index blocks further down (which seed the unclaimed term
        // keys) and before the incremental verdict (so listing digests see
        // the derived membership).
        let term_index = crate::build::terms::derive_terms(&mut documents, site_config.term_kinds.clone());
        crate::build::scan::sort_inference::order_pages_on_kind_roots(&mut documents, &term_index);
        // Design rule 3, byline surface: a name-list field's value that the
        // author also typed in a `byline:` row becomes a markdown link to
        // its term page. Before the verdict for the same reason as above —
        // the linked URL is part of each page's surface, so a claim
        // appearing elsewhere re-renders the bylines that point at it.
        crate::build::terms::link_terms_in_bylines(&mut documents, &term_index);
        // A page's term lines, for the same reason: a claim moving changes
        // their links and so the page's surface.
        crate::build::terms::set_term_lines(&mut documents, &term_index, site_lang);
        // The names a `cards = true` kind shows on listing cards: the same
        // per-page reading, before the same incremental hash.
        crate::build::terms::set_card_credits(&mut documents, &site_config.term_kinds);
        crate::build::components::field_places::set_card_fields(&mut documents, &site_config.field_decls, site_config.typesetting.as_deref());
        // A thread is part of each member's surface, so before the verdict.
        crate::build::scan::replies::mark_threads(&mut documents, &content_graph);
        if let Some(maps) = site_config.place_maps.as_ref() {
            crate::build::terms::places::warn_unknown_places(&documents, &site_config.term_kinds, maps.gazetteer());
        }
        crate::build::place_map::country_map::resolve::join(&mut documents, std::path::Path::new(source_path));
        log::debug!(target: "timing", "[reduce] derive_terms: {:?}", reduce_start.elapsed());

        // Now, while `documents` carries this pass's finished output.
        places_data = crate::build::place_map::places_data::handshake(&mut site_config.place_maps, &documents, site_config.math, &dir_overrides, &term_index);

        // The calendar plan is decided before the embeds, so an embedded listing
        // can carry its folder's calendar links.
        // Record what this build actually resolved — the deploy guard compares
        // it against a fresh resolution and rebuilds when they disagree. Before
        // anything else registers: a stylesheet's hash depends on its mount.
        pending.set_site_url(site_url.as_str());
        let config = crate::build::site_config::read_project_config(source_path);
        pending.record_output_collisions(config.ok().and_then(|c| c.site_address_conflict()).into_iter().collect());
        let calendar = crate::build::feeds::calendar::CalendarPlan::build(&documents, project_structure, &site_url);

        // A listing row names its page's language, so every page has its tag before any listing is drawn.
        super::lang_roots::fill_missing_lang_tags(&mut documents, &site_config.lang);

        // Translation links between documents sharing the same stem or translationKey, before any listing is drawn so a listing can show a translated piece once
        {
            use crate::i18n::link::{build_translation_links, DocumentInfo};
            let doc_infos: Vec<DocumentInfo> = documents
                .iter()
                .enumerate()
                .map(|(i, doc)| {
                    // Source path minus a leading language folder, so `a/x.md` and
                    // `zh-hans/a/x.md` share a directory (url_path keeps the folder).
                    let directory = doc.source_path.as_deref()
                        .map(|sp| &sp[moss_core::home::lang_tree_prefix(sp).map_or(0, |p| p.len() + 1)..])
                        .and_then(|sp| std::path::Path::new(sp).parent())
                        .and_then(|p| p.to_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    DocumentInfo {
                        index: i,
                        clean_stem: doc.clean_stem.clone(),
                        directory,
                        // The tag the doc's OWN page emits, so siblings advertise the
                        // same string back. Filled above; the fallback is only so a
                        // missed fill degrades to the site tag, not `hreflang=""`.
                        lang_tag: doc.lang_tag.clone().unwrap_or_else(|| crate::i18n::lang_tag(&site_config.lang)),
                        url_path: doc.url_path.clone(),
                        translation_key: doc.translation_key.clone(),
                    }
                })
                .collect();
            let all_links = build_translation_links(&doc_infos);
            for (i, links) in all_links.into_iter().enumerate() {
                documents[i].translations = links;
            }
        }
        #[cfg(test)]
        crate::build::site_pages_tests::record(root, &documents, &term_index, project_structure);

        // Inline `:::subscribe` forms get their page's language scope, judged
        // the same way the footer form's is, now that every page has parsed,
        // and before a stream listing copies a form into another page.
        crate::build::features::email::stamp_inline_subscribe_scopes(
            &mut documents,
            site_id.as_deref(),
            &seta_url_for_build,
        );

        // Resolve folder-list embed markers (`![[/folder/|limit:N,more]]`) and settle `from=` heroes.
        // moss-core emits a `<!--MOSS_MARKER_FOLDER_LIST:…-->` marker during
        // wikilink resolution; we expand it here, AFTER
        // `populate_direct_children_sorts` so the target folder's resolved axis
        // is available for inheritance, AFTER term derivation so a pseudo-folder
        // term embed's `also_in` is already populated, and BEFORE the HTML
        // render phase (which would otherwise emit the marker comment
        // unchanged into the page).
        crate::build::folder_embed::note_home_map_of_nav_root(&documents, &term_index.nav_entries(&site_config.term_nav));
        // A kind's root (`![[/districts/|style:grid]]`) lists term pages generated further down.
        let term_page = |key: &str| synthetic_folder_doc(key, &term_index, &folder_display, &folder_languages, site_lang, &editions);
        crate::build::terms::with_term_pages(&mut documents, &term_index, term_page, |documents| {
            crate::build::folder_embed::expand_markers_in_documents_with_place_maps(
                documents,
                project_structure,
                &dir_overrides,
                &event_level_image_lookup,
                site_config.typesetting.as_deref(),
                site_config.date_style,
                &listing_counts,
                site_config.place_maps.as_ref(),
                Some(&term_index),
                Some((&calendar, &site_url)),
                now,
            )
        });
        log::debug!(target: "timing", "[reduce] expand_markers_in_documents: {:?}", reduce_start.elapsed());

        log::debug!(target: "timing", "[reduce] translation_links: {:?}", reduce_start.elapsed());
        log::debug!(target: "timing", "[reduce] total (uid_dedup..translation_links): {:?}", reduce_pre_start.elapsed());
        drop(PhaseTrace::since("reduce", reduce_pre_start));

        // Create layout configuration.
        // Site name is one STRUCTURAL decision — `moss_core::home::site_name`
        // — shared with the bundled-SPA og:title path below so `<title>` and
        // `og:title` always agree. It keys off the home FILENAME stem (index /
        // readme / self-named → folder name), NOT the title VALUE, so a page
        // genuinely titled "Index" is no longer wrongly suppressed.
        let folder_name = root
            .name_opt()
            .unwrap_or_else(|| crate::i18n::t(site_lang, "site"));

        let homepage_title = documents
            .iter()
            .find(|d| d.url_path == "index.html")
            .map(|d| d.title.as_str());

        let resolved_site_name = moss_core::home::site_name(
            project_structure.homepage_file.as_deref(),
            homepage_title,
            folder_name,
        );
        let layout_config = LayoutConfig::new(folder_name, Some(resolved_site_name.as_str()))
            .with_lang_tag(crate::i18n::lang_tag(&site_config.lang));

        // The home page's logo, already the URL its file is published at
        let homepage_logo = documents
            .iter()
            .find(|d| d.url_path == "index.html")
            .and_then(|d| d.logo.clone());
        let layout_config = match homepage_logo {
            Some(logo) => layout_config.with_logo(logo),
            None => layout_config,
        };
        // Apply site-level config to LayoutConfig
        let layout_config = match site_config.typesetting {
            Some(ref ts) => layout_config.with_typesetting(ts.clone()),
            None => layout_config,
        };
        let layout_config = LayoutConfig { date_style: site_config.date_style, ..layout_config };
        let layout_config = layout_config.with_content_width(site_config.content_width.clone()).with_block_width(site_config.block_width.clone()).with_sections(site_config.sections);
        let layout_config = match site_config.comments {
            Some(c) => layout_config.with_comments(c),
            None => layout_config,
        };
        // [site].math (default true) rides on LayoutConfig so the per-page
        // render path (generate_html) can gate the math-copy script tag at
        // the site level without widening its signature.
        let layout_config = layout_config.with_math(site_config.math);
        // [site].link_preview / [site].heading_anchors (both default true),
        // same reason as math: the per-page render path gates the preview.js
        // and heading-anchor.js script tags off LayoutConfig, not SiteConfig.
        let layout_config = layout_config.with_link_preview(site_config.link_preview);
        let layout_config = layout_config.with_heading_anchors(site_config.heading_anchors);
        // [site].floating_nav (default false — opt-in) rides along for
        // the same reason: the emitter reads LayoutConfig, not SiteConfig.
        let layout_config = layout_config.with_floating_nav(site_config.floating_nav).with_series_position(site_config.series_position).with_ai(site_config.ai).with_colophon(site_config.colophon).with_colophon_credit(site_config.colophon_credit.clone());
        // [site].header (default "brand") rides along for the same reason:
        // the nav renderer reads LayoutConfig, not SiteConfig.
        let layout_config = layout_config.with_color_scheme(site_config.color_scheme).with_theme_color(crate::build::page::color_scheme::ThemeColor::of_theme(user_css_content.as_deref())).with_header_mode(site_config.header).with_header_scroll(site_config.header_scroll).with_share_cover(site_config.share_cover).with_term_nav(term_index.nav_entries(&site_config.term_nav));
        site_config.identity.add_copy_verification(
            crate::syndication::record::Records::in_vault(&crate::moss_paths::MossPaths::new(source_path_buf)).all(),
            site_url.as_str(),
        );
        let layout_config = layout_config.with_place_maps(site_config.place_maps.clone()).with_profile_links(site_config.identity.head_links()).with_page_links(site_config.identity.page_links());

        // RSS feed: always generated when a real (https) URL is resolved.
        // Localhost fallbacks (no deployment configured) skip RSS/sitemap.
        // Footer RSS link: additionally controlled by [features].rss_footer
        // toggle, but never shown when `has_rss` is false — `has_rss` is the
        // one place "does this build actually have a feed" is decided, and
        // the footer link must not disagree with the `<head>` link (gated on
        // the same value via `homepage_rss`/`head_alternates` below) about it. The
        // toggle alone used to be enough to print the footer link even on a
        // localhost/no-site-url build that writes no `rss.xml`, so every page
        // carried a link to a file that was never generated.
        let has_rss = site_url.is_deployed();
        // Search does NOT ride RSS's `is_deployed()` gate, and deliberately no
        // longer rides any mode bit: build output is mode-independent
        // by design, so preview and publish index alike, and the latency that
        // justified excluding preview is fixed at the source (indexing is a
        // background-phase worker). `site_config.search` is `[site].search`
        // as resolved in pipeline.rs, and stays the ONE value button and
        // emitter read.
        let has_search = site_config.search;
        let layout_config = layout_config.with_search(has_search);
        let show_rss_in_footer = has_rss
            && crate::build::site_config::get_site_rss_footer(source_path)
                .unwrap_or(None)
                .unwrap_or(false);

        (
            layout_config,
            has_rss,
            show_rss_in_footer,
            term_index,
            calendar,
            now,
        )
    };

    // Compute CSS hash for cache busting BEFORE HTML generation
    // This ensures the preview iframe loads fresh CSS/JS after rebuilds
    //
    // Task 1.3: Prepend the generated @layer order declaration and @layer tokens
    // block (from tokens.json) before minifying. site.css now contains only
    // rule blocks (var(--moss-*) references); token *definitions* live here.
    //
    // Which optional partials this build ships is a site-level fact — the
    // union of every page's parse-time features with the resolved config.
    // A sheet's *contents* reach the render skip through `css_version`, a hash
    // of them folded into `asset_versions` below. Which sheets and scripts the
    // shell links reaches it through the verdict's site-features digest, which
    // hashes `site_assets` whole. See the note on `SiteAssets` itself.
    //
    // Whether this build will produce media collection pages. Derived here,
    // from the same pure fold the media loop uses 1,700 lines below, because
    // `fullscreen.js` is gated on it and gates must be known before assets are
    // hashed.
    //
    // This also fixes a shipped bug. The loop used to set a `media_pages_generated`
    // flag as it went and read it for the script tag *inside the same loop*, so
    // the FIRST media collection page always rendered with no `fullscreen.js`
    // — its lightbox silently did nothing. A fact folded from `documents` up
    // front cannot depend on iteration order.
    let media_pages = !crate::build::media_collection::aggregate_media_collections(&documents)
        .iter()
        .all(|(_, items)| items.is_empty());

    // Check for user custom JS and compute its hash for cache busting.
    // Canonical location: .moss/theme/script.js. Files at the project root are
    // ignored; check_misplaced_theme_files() warns about them.
    let user_js_path = {
        let theme_js = source_path_buf.join(".moss").join("theme").join("script.js");
        if theme_js.exists() || crate::build::icloud::is_still_in_the_cloud(&theme_js) { Some(theme_js) } else {
            input_evidence.require(&theme_js, crate::build::cloud_ledger::InputRole::Theme);
            input_evidence.absent(&theme_js);
            None
        }
    };
    let (user_js_stat, user_js_content) = match user_js_path {
        Some(ref js_path) => {
            let (stat, content) = crate::build::stat::stat_then(js_path, |path| {
                cloud_readiness::read_optional_build_input(path, "user script.js", &input_evidence)
            });
            (stat, content?)
        }
        None => (None, None),
    };
    let theme_modules = crate::build::assets::theme_modules::ThemeModules::read(&source_path_buf.join(".moss").join("theme"), &input_evidence)?;

    let site_assets = crate::build::types::SiteAssets::of(
        &documents,
        layout_config.typesetting.as_deref(),
        now,
        crate::build::types::SiteAssets {
            media_pages,
            video_ladder: services
                .and_then(|s| s.assets.as_deref())
                .is_some_and(|r| r.iter_registered_variants().values().any(|k| k.hls)),
            theme_script: user_js_content.is_some() || theme_modules.has_entry(),
            places_explorer: crate::build::features::should_inject_places_explorer(&term_index, &site_config),
            map_layers: site_config.place_maps.as_ref().is_some_and(|maps| maps.has_layers()),
            colophon_credit: site_config.colophon_credit.is_some(),
            selection_tools: site_config.selection_tools,
            selection_comments: site_config.selection_comments,
            subscribe: site_config.email_footer,
            theme_takes: moss_core::css::ThemeTakes::of(user_css_content.as_deref()),
            // `search`, `link_preview`, `heading_anchors` and `math` already
            // live here, written by the config phase above. Re-reading them
            // from `site_config` would be a second copy of the same four
            // facts, which is how the tag gate and the CSS gate came to be
            // able to disagree.
            ..layout_config.assets
        },
    );
    let layout_config = layout_config.with_assets(site_assets);
    let css_content = crate::build::emit::stylesheet::assemble(&site_assets);
    let css_version = compute_content_hash(&css_content);
    // Every runtime script's bytes + content hash, from the one registration
    // table that also decides which get written. See `build::emit::scripts`.
    let scripts = crate::build::emit::scripts::ScriptAssets::resolve();
    // What a page's cover is looked up in, shared by every page.
    let cover_lookups = crate::build::page::cover::CoverLookups::new(&project_structure.image_files, &dir_overrides);
    let js_version = scripts.hash("theme").to_string();
    let fullscreen_hash = scripts.hash("fullscreen").to_string();


    // Warn when user placed style.css / script.js at the project root instead
    // of the canonical `.moss/theme/` directory. Silently ignoring these files
    // leaves a theme that has no effect and no reason why.
    for warning in check_misplaced_theme_files(source_path_buf) {
        log_warn_problem!("{}", warning);
    }

    // Warn when a language uses BOTH folder-per-language (zh-hans/index.md)
    // AND sibling suffix files (index.zh-hans.md). Folder-per-language is
    // canonical; mixing is ambiguous. We don't forbid either style — just
    // nudge authors toward consistency.
    {
        let md_paths: Vec<String> = project_structure
            .markdown_files
            .iter()
            .map(|f| f.path.clone())
            .collect();
        for warning in check_mixed_multilingual_structure(&md_paths) {
            log_warn_problem!("{}", warning);
        }
    }

    let has_user_css = user_css_content.is_some();
    // The stylesheet's references to theme files, pointed at their hashed
    // copies. Hashed after the rewrite so a changed font renames the sheet.
    let mut theme_css = user_css_content.as_deref().map(|content| {
        crate::build::emit::theme_css_assets::for_site(content, source_path_buf, &site_config.lang, &input_evidence)
    });
    for note in theme_css.iter().flat_map(|themed| &themed.notes) {
        log_warn_problem!("{}", note);
    }
    if site_config.share_cover.draws_cards() {
        // A missing pack draws the cards without Inter; a damaged one stops the build.
        crate::build::page::og_card::inter_faces().or_else(|e| if e.is_missing() { Ok(Default::default()) } else { Err(e) })?;
    }
    // Read when the first page is rendered, so a build that carries every page reads no theme file.
    let card_theme = std::sync::LazyLock::new(|| crate::build::page::og_card::theme::CardTheme::of_site(user_css_content.as_deref(), source_path_buf, &input_evidence));
    let new_og_sink = || crate::build::page::og_card::OgSink::for_build(defer_title_cards, &previous_hashes.files, &cover_lookups, site_config.share_cover.draws_cards().then(|| std::sync::Arc::clone(&card_theme)));
    let user_css_version = user_css_content.as_ref().zip(theme_css.as_ref()).map(|(content, themed)| {
        // Non-fatal: a theme problem never fails a build.
        for warning in crate::build::theme_lint::lint_theme_css(content, site_config.color_scheme) {
            log_warn_problem!("{}", warning);
        }
        compute_content_hash(&themed.css)
    });
    // Registered the same way a page's bytes are (`register_page_source`,
    // below) so `watch::compute_source_change_set`'s diff can name an
    // in-place style.css edit in `modified_paths` — see
    // `manifest::is_reload_tracked_source_key`. Registered over the REWRITTEN
    // sheet: an edit to a font it points at changes what the sheet says and
    // where it is served while `style.css` itself is untouched, and the
    // preview learns of that only through this entry. The stat is the one
    // taken before the read.
    if let Some(themed) = theme_css.as_ref() {
        pending.register_page_source_hash(
            crate::build::manifest::USER_CSS_SOURCE_KEY.to_string(),
            source_metadata(user_css_stat, themed.css.as_bytes()),
        );
    }

    let user_js_version = user_js_content.as_ref().map(|c| compute_content_hash(c));
    if let Some(content) = user_js_content.as_ref() {
        pending.register_page_source_hash(
            crate::build::manifest::USER_JS_SOURCE_KEY.to_string(),
            source_metadata(user_js_stat, content.as_bytes()),
        );
    }

    // `.moss/config.toml`: read fresh here (the many small readers elsewhere
    // in this crate each pull one field; this is the one place the whole
    // file's bytes are hashed) and registered the same way the theme files
    // above are, so an in-place edit — the user's own, or moss's settings UI
    // via `infra::toml_rewrite` — reaches `modified_paths` too. See
    // `manifest::is_reload_tracked_source_key`.
    //
    // `read_managed_toml_no_wait` (not the `user_css_path.exists()` pattern above):
    // it proves absence from the error rather than from a stat, which is the
    // only correct answer under iCloud eviction (see its doc comment). A
    // read error that is NOT "genuinely absent" (permission denied, a
    // transient I/O fault) must not fail this registration — the rest of the
    // crate already tolerates an unreadable config.toml and still publishes
    // (`an_unreadable_config_toml_still_lets_the_build_publish`); this is
    // one more source of that same field, not a new one, so it degrades the
    // same way: skip the registration, keep building.
    let config_toml_path = source_path_buf.join(".moss").join("config.toml");
    let (config_toml_stat, config_toml) =
        crate::build::stat::stat_then(&config_toml_path, crate::build::site_config::read_managed_toml_no_wait);
    match config_toml {
        Ok(Some(content)) => pending.register_page_source_hash(
            crate::build::manifest::CONFIG_TOML_SOURCE_KEY.to_string(),
            source_metadata(config_toml_stat, content.as_bytes()),
        ),
        Ok(None) => {}
        Err(e) => log::info!("[modified_paths] config.toml unreadable, not tracked this build: {e}"),
    }

    // Every content-addressed asset whose HASHED FILENAME appears in emitted
    // HTML, folded into one build-global key. A page that the incremental skip
    // carries forward keeps its old `<link href>`/`<script src>`, so if any of
    // these moved, that page now points at a file this build deleted.
    // See `FacadeCache::asset_versions` — this is the value it stores.
    //
    // The user theme's two hashes are in here because a `.moss/theme/` edit
    // (a font the stylesheet points at, as much as `style.css` itself) can
    // arrive as a `ContentOnly` trigger, and a skipped page keeps the old
    // stylesheet link. The stylesheet's hash covers the files it points at.
    let asset_versions = {
        // Script hashes come from the registration table, not a hand-written
        // list: a script added to `SITE_SCRIPTS` joins this key automatically.
        // A list maintained by hand is a list that silently loses an entry,
        // and a lost entry is a page pointing at a deleted file.
        let mut parts: Vec<&str> = vec![css_version.as_str(), crate::build::scan::members::CACHE_REVISION];
        parts.extend(scripts.all_hashes());
        // Feature sheets (`comments.css` et al.) resolve a phase later, in
        // `generate_native_slots`, so which ones this build LINKS is not known
        // here. Their bytes are, and that is the half this key can cover: the
        // hash is what the filename is made of, and a skipped page's already-
        // injected `<link href>` is never revisited by `inject_slots`.
        //
        // The other half — a sheet joining or leaving the linked set — is
        // closed elsewhere, and it is worth naming exactly where, because the
        // obvious answer is wrong. It is NOT "a set change is a config change,
        // and config changes aren't `ContentOnly`": adding a `:::subscribe` to
        // one markdown file is a `ContentOnly` trigger that adds `email.css`
        // site-wide. What closes it is that `inline_subscribe`
        // lives in `PageFeatures`, which the facade's SURFACE fingerprint
        // covers — so that edit trips `surface_changed` and forces a full
        // render. Narrowing the surface fingerprint would reopen this.
        let feature_style_hashes = crate::build::emit::feature_styles::all_hashes();
        parts.extend(feature_style_hashes.iter().map(String::as_str));
        parts.push(user_css_version.as_deref().unwrap_or(""));
        parts.push(user_js_version.as_deref().unwrap_or(""));
        parts.extend(theme_modules.hashes());
        crate::build::facade::debug_hash(&parts)
    };


    let has_sidebar_layout = super::page_chrome::has_sidebar_layout(&documents);

    // Term derivation already ran above, before `expand_markers_in_documents`
    // — see that call site for why. `term_index` is in scope from here on;
    // both synthetic-index loops below consult it for term-page titles.
    // URL keys of every index page the auto-index loop below synthesizes, for
    // `ArticleMap::generated`: the editor's URL index has no other way to learn
    // those pages exist (no source document).
    let mut generated_index_urls: Vec<String> = Vec::new();

    // One resolved set owns both the page tree and index emission.
    let folder_plan = super::build_shared::FolderIndexPlan::resolve(
        &mut documents,
        project_structure,
        &verbatim_dirs,
        &dir_overrides,
        &term_index,
        &input_evidence,
        |folder| synthetic_folder_doc(folder, &term_index, &folder_display, &folder_languages, site_lang, &editions),
    );
    crate::build::scan::cascade::apply_cascade_to_generated_folders(&mut documents, &folder_plan.entries.iter().map(|e| e.document_index).collect::<Vec<_>>());
    crate::build::terms::link_term_translations(&mut documents, &term_index);
    // A term card reads its members' pictures and dates, so it is set once
    // every pseudo-folder document exists.
    crate::build::terms::set_term_cards(&mut documents, &term_index);
    pending.record_output_collisions(super::build_shared::verbatim_collisions(&documents, project_structure, &dir_overrides));
    pending.record_output_collisions(project_structure.path_collisions.clone());
    let owned_by_documents = super::build_shared::withhold_shadowed_bodies(&mut documents, project_structure, &dir_overrides);
    crate::build::markdown::copy::settle(&mut documents, site_config.markdown_copies, &owned_by_documents, &crate::build::markdown::copy::Listings { project: project_structure, dir_overrides: &dir_overrides, place_maps: site_config.place_maps.as_ref(), now, site_lang });
    // The resolved set now contains both authored and synthetic folders.
    // Stamp every explorer root once so its facade includes the shared places
    // asset URL that its own map markup renders below.
    if let Some(hash) = site_config.place_maps.as_ref().and_then(|ctx| ctx.explorer_places_hash()) {
        for doc in documents.iter_mut().filter(|doc| doc.is_place_namespace_root) {
            doc.explorer_places_hash = Some(hash.to_string());
        }
    }

    // The incremental render verdict.
    //
    // The computation itself lives in `render/incremental/verdict.rs`: it was
    // produced here, logged here, and consumed by exactly one `partition`
    // fifty lines below, so nothing else in the build could learn it.
    // Without what that render planned, a page it left on the stage is rendered
    // again: its card is in no manifest.
    let staged_render = crate::build::emit::slots::staged_render(&paths).filter(|render| {
        !site_config.share_cover.draws_cards() || crate::build::page::og_card::queue::CardQueue::of(services.and_then(|s| s.session.as_ref())).describes(render)
    });
    let verdict = crate::build::render::incremental::verdict::compute(
        &documents,
        &crate::build::render::incremental::verdict::VerdictInputs {
            policy: crate::build::render::incremental::IncrementalPolicy::resolve(&site_config),
            project: project_structure,
            cache_path: &paths.cache_dep_graph(),
            output_dir,
            asset_versions: &asset_versions,
            dir_overrides: &dir_overrides,
            site_lang,
            math: site_config.math,
            layout: &layout_config,
            build_day: now.date(),
            render_id: pending.render_id(),
            sealed_render_id: previous_hashes.render_id.as_deref(),
            staged_render_id: staged_render.as_deref(),
            graph: Some(&content_graph),
            site_assets: &site_assets,
            unsettled_cards: &unsettled_cards,
        },
    );
    // The carry machinery's own price, and on a real vault the largest single
    // step of a one-page-edit rebuild: 215ms of a 509ms call on a 223-page
    // site with a deep tree, against 13ms of 388ms on a bench vault of 226
    // tiny posts in one flat folder. It fingerprints every document, loads and
    // re-saves the facade cache, and builds the dep graph — all sized by the
    // vault, not by the edit. The partition it feeds costs 1.0ms and the one
    // page it spares costs 3.5ms. Medians of 7 rebuilds.

    // Built once here rather than once per page. See `BuildShared`.
    let mut shared = super::build_shared::BuildShared::new(scripts, &event_level_image_lookup, now);
    shared.calendar = calendar;
    shared.theme_modules = theme_modules;
    shared.listing_counts = listing_counts;

    let rss_href = ServedPath::for_rss("").unwrap().to_relative_url();
    let page_rss_link = has_rss.then(|| format!(r#"<link rel="alternate" type="application/rss+xml" title="RSS" href="{rss_href}">"#));
    let mut page_paths = PathResolver::new().with_css_version(&css_version)
        .with_js_version(shared.scripts.hash("theme"))
        .with_favicon_filename(&favicon_filename)
        .with_favicon_raster_sizes(favicon_raster_sizes.clone())
        .with_dir_overrides(dir_overrides.clone());
    if let Some(v) = user_css_version.as_deref() { page_paths = page_paths.with_user_css_version(v); }
    if let Some(v) = user_js_version.as_deref() { page_paths = page_paths.with_user_js_version(v); }
    let page_owned = PageOwnedAssets::collect(project_structure, source_path_buf, &input_evidence)?;
    let render_context = RenderCtx {
        chrome: PageChromeContext {
            documents: &documents, project: project_structure, layout: &layout_config, site_lang,
            assets: ChromeAssets {
                paths: page_paths, scripts: &shared.scripts, has_user_css, has_user_js: user_js_content.is_some(), page_owned: &page_owned,
                head_alternates: page_rss_link.as_deref(),
                theme_modules: &shared.theme_modules,
            },
            show_rss_in_footer, emit_source_lines, has_sidebar_layout,
            trail: moss_core::page::nav::TrailRule::of(&documents, project_structure.has_content_folders),
            media_lookup: shared.media_lookup,
        },
        content_graph: Some(&content_graph), dir_overrides: &dir_overrides,
        site_url: &site_url, output_dir: Some(output_dir), source_root: source_path_buf, shared: &shared,
    };

    // The render-prelude cut: the literal homepage (`index.html`)
    // is excluded from the to_render/to_carry partition below (it is looked
    // up via `documents.iter().find`, not iterated) and used to be rendered
    // unconditionally every build — ~230-260ms on the 226-page reference
    // vault, the dominant single cost of the per-build prelude, because
    // `generate_html_collect_og(.., is_homepage: true)` runs `folder_embed`'s
    // full card synthesis (title/excerpt/cover/dimensions per child) over
    // every listed document regardless of what changed.
    //
    // The listing-group model already models the root homepage as listing-group host (a) in
    // `listing::groups_read_by`, so `verdict.may_skip` already proves — via
    // the same per-page facade diff plus listing-group digest every other
    // carried page relies on — whether the homepage's own content AND every
    // field its card listing reads (title, excerpt, cover, sort order, ...)
    // are unchanged. Computed here, before the render loop, so the OG-card
    // carry-forward gate below (keyed on "was anything carried this build")
    // can see it too.
    let homepage_index_sp = ServedPath::from_source("index.html").unwrap();
    // An authored homepage is written by the asset copy: nothing is rendered or carried there.
    let authored_home = owned_by_documents.contains(homepage_index_sp.as_str());
    // A page this build may leave on the stage, with the proof it is still there.
    let carry_proof = |doc: &ParsedDocument| {
        crate::build::render::incremental::CarryProof::for_document(
            doc,
            &verdict,
            &previous_hashes,
            output_dir,
            &site_url,
            layout_config.assets.selection_tools,
        )
    };
    let homepage_carry_proof = documents
        .iter()
        .find(|d| d.url_path == "index.html" && !authored_home)
        .and_then(|doc| {
            carry_proof(doc)
        });
    let homepage_carried = homepage_carry_proof.is_some();

    // Generate HTML files
    //
    // The completion `BackgroundProgress { completed: true }` event is
    // emitted on every exit path (success OR fs error) so the progress
    // panel doesn't leave the "Rendering pages" row visible for its 15s
    // stale timeout on a mid-loop error. Implemented by capturing the
    // loop result, emitting completion, then propagating with `?`.
    let html_total = documents.len() as u32;
    const HTML_PROGRESS_STRIDE: usize = 5;
    // Shadow verification, opt-in via
    // `MOSS_INCREMENTAL_VERIFY=1`. Only the SNAPSHOT is taken here — the
    // comparison happens in `build::pipeline` after the enhance hook, because
    // what this render phase produces is pre-slot-injection and the bytes on
    // disk are the previous build's post-injection output. See
    // `incremental::carry_verify`.
    let mut carry_verification = crate::build::render::incremental::CarryVerification::start();
    let mut page_count = {
        use rayon::prelude::*;
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Durable timing, all builds.
        let _phase_html_pages = PhaseTrace::start("render_html_pages");

        // A page rendered in phase 1 (parallel). Manifest registration is
        // deferred to phase 2 (sequential) so the `&mut PendingManifest` is
        // never shared across threads. Rayon's indexed `collect` preserves
        // `documents` order, so phase-2 registration runs in the SAME order as
        // the old single-threaded loop — the manifest's HashMap/HashSet
        // internals never observe a different insertion order, and the sealed
        // `hashes.json` is byte-identical. HTML generation (the ~8s cost on a
        // large image site) is embarrassingly parallel: each page writes its
        // own HTML + OG PNGs to distinct paths and reads only immutable inputs.
        struct RenderedPage<'a> {
            url_sp: ServedPath,
            html: String,
            og_outputs: crate::build::page::og_card::OgSink<'a>,
            source_mapping: Option<(String, ServedPath)>,
            /// This page's title/date, registered into `SiteHashes::page_meta`
            /// alongside `source_mapping` (same `Some` condition — both come
            /// from `doc.source_path.is_some()`). See that field's doc for why.
            page_meta: Option<crate::types::content::PageMeta>,
            /// `(url_path, previous build's final bytes)` — populated only
            /// under `MOSS_INCREMENTAL_VERIFY=1`, for pages this build would
            /// have carried. Read before the re-render overwrites the file.
            carried_previous: Option<(String, Vec<u8>)>,
            is_not_found: bool,
        }

        // Same emission gates as the old loop: skip the homepage (rendered
        // separately below with is_homepage: true), synthetic folder indexes
        // (source_path == None — rendered by the auto-generate loop below; they
        // live in `documents` only so parent pages discover them as children),
        // and slot-only files (footer.md etc. parse for their HTML
        // but emit no standalone page).
        //
        // Of those that DO emit, the `RenderVerdict` spares the ones nothing can have changed. Two
        // disqualifiers on top of the verdict make page loss structurally
        // impossible rather than merely unlikely: the page must still be on
        // disk in the persistent stage dir, and the previous build's manifest
        // must still carry its entry. Missing either, we render — the skip has
        // to PROVE it is safe, not assume it.
        let (mut to_render, mut to_carry): (
            Vec<&ParsedDocument>,
            Vec<(&ParsedDocument, crate::build::render::incremental::CarryProof)>,
        ) = documents
            .iter()
            .filter(|doc| {
                !(doc.url_path == "index.html"
                    || crate::build::render::lang_roots::is_generated_folder(doc)
                    || doc.slot_only
                    || owned_by_documents.contains(&doc.url_path))
            })
            .fold((Vec::new(), Vec::new()), |(mut render, mut carry), doc| {
                match carry_proof(doc) {
                    Some(proof) => carry.push((doc, proof)),
                    None => render.push(doc),
                }
                (render, carry)
            });

        // Shadow verification. Move the carried set into
        // the render set and remember which pages those were; each one snapshots
        // the previous build's final bytes on its way through the loop below,
        // and `pipeline` compares them once slot injection has produced this
        // build's final bytes. Deliberately opt-in: it costs a full render,
        // which is precisely what the verdict exists to avoid.
        let verify_shadow: std::collections::HashSet<String> = if carry_verification.is_some() {
            let shadow: std::collections::HashSet<String> =
                to_carry.iter().map(|(d, _)| d.url_path.clone()).collect();
            log::info!(
                target: "incremental",
                "MOSS_INCREMENTAL_VERIFY=1: re-rendering {} carried pages to byte-compare them",
                shadow.len(),
            );
            to_render.extend(to_carry.drain(..).map(|(doc, _)| doc));
            shadow
        } else {
            std::collections::HashSet::new()
        };

        // Fetch metadata for the external grid-cell links this build shows,
        // before any page below reads the cache, so a card is complete on
        // this build. Only a build that exits when done fetches here: it has
        // no next build to finish a card for it, so it gets the full fetch
        // budget; an interactive rebuild never blocks on the network (it
        // asks for the cards it lacks in the background once it returns,
        // `features::sync::fetch_link_meta_in_background`). All of `documents`, not just
        // `to_render`, because the homepage and the generated indexes render
        // further down, outside that partition. URLs already fresh in the
        // cache cost nothing.
        let external_urls_this_build = crate::build::render::grid_cells::external_urls_across_build(
            documents.iter(),
        );
        if exits_after_build && !external_urls_this_build.is_empty() {
            let url_refs: Vec<&str> = external_urls_this_build.iter().map(String::as_str).collect();
            let _trace = PhaseTrace::start("link_meta_build_fetch");
            crate::build::page::link_meta::fetch_for_ending_build(&url_refs, &moss_dir, |cold| {
                // A slow site can hold this up to the full budget; say why.
                if reporter.is_terminal() {
                    eprintln!("Fetching {cold} link previews…");
                }
            });
        }

        // Materialize any downloaded cover into THIS build's output — every
        // build, not gated on `exits_after_build`: `output_dir` is fresh
        // each time, so a cover fetched on a previous build still needs
        // its files linked into today's staging even when nothing new was
        // fetched above. Cheap on a warm cache (a CAS copy, not a
        // re-encode). Reads the link-meta cache directly rather than
        // reusing whatever the fetch above returned, so a URL an earlier
        // background fetch wrote still gets its cover materialized here.
        if !external_urls_this_build.is_empty() {
            let url_refs: Vec<&str> = external_urls_this_build.iter().map(String::as_str).collect();
            let mut link_meta_cache = crate::build::page::link_meta::read_link_meta_from_cache(&url_refs, &moss_dir, Some(&input_evidence));
            // Taken after the fetch above, so a build that exits records only the cards it could not fetch.
            pending.note_waiting_link_cards(crate::build::page::link_meta::waiting_cards(&link_meta_cache, &moss_dir));
            let _trace = PhaseTrace::start("remote_cover_materialize");
            crate::build::media::remote_cover::materialize_remote_covers(
                &mut link_meta_cache,
                &moss_dir,
                output_dir,
                pending,
            );
        }

        // Render in parallel. Progress is emitted on a monotonic
        // completion counter (tasks finish out of order). `reporter` is
        // Option<&AppHandle> and AppHandle is Sync, so emitting from worker
        // threads is sound. Errors surface in `documents` order in the registration pass below, so
        // the first error propagated is identical to the sequential loop's.
        let render_total = to_render.len();
        crate::build::phase::record_count("pages_rendered", render_total);
        crate::build::phase::record_count("pages_carried", to_carry.len());
        let rendered_atomic = AtomicUsize::new(0);
        // Open question: how much of this span is per-PAGE work
        // (which a narrower render set reclaims) vs per-BUILD prelude above
        // (which it does not). Answered by the checkpoint below — with the
        // INFO after the loop it cuts the span into before / render / phase-2,
        // and on a one-page edit the render is ~3ms against ~340ms before it.
        log::debug!(target: "timing", "[render] html_pages: partition done ({} to render, {} to carry): {:?}", to_render.len(), to_carry.len(), total_start.elapsed());
        let t_render_pages = std::time::Instant::now();
        let scope = crate::build::phase::beside_scope();
        let rendered: Vec<Result<RenderedPage, BuildStopped>> = to_render
            .par_iter()
            .map(|doc| {
                let _scope = scope.enter();
                let url_sp = ServedPath::from_source(&doc.url_path)
                    .map_err(|e| format!("Failed to construct article URL path: {}", e))?;
                let output_file_path = output_dir.join(url_sp.as_str());
                let mut og_outputs = new_og_sink();
                // `is_homepage` used to be hardcoded false here, so only the
                // site-default-locale home (rendered separately below, never
                // reaching this generic loop) carried `data-page="home"` —
                // every other locale's own `<lang>/index.html` fell through
                // this arm and never got it. `is_language_root` is the
                // existing structural "is this doc A home" check (the nav
                // language switcher already trusts it for the same
                // locale-root question), so this is the one place that
                // decides it, read instead of re-hardcoded.
                let html_page = render_page(&render_context,
                    Some(doc),
                    crate::build::render::lang_roots::is_language_root(&doc.url_path),
                    Some(&mut og_outputs),
                )?;

                // Snapshot BEFORE the slot pass replaces the file: these are
                // the previous build's FINAL (post-slot-injection) bytes, and
                // they are the only copy of them that survives this build.
                let carried_previous = if verify_shadow.contains(&doc.url_path) {
                    crate::build::render::incremental::CarryVerification::read_previous(
                        url_sp.as_str(),
                        &output_file_path,
                    )
                } else {
                    None
                };

                let source_mapping = match doc.source_path.as_ref() {
                    Some(src) => Some((src.clone(), url_sp.clone())),
                    None => None,
                };
                let page_meta = doc.source_path.as_ref().map(|_| page_meta_of(doc));

                // Emit BackgroundProgress so the deploy panel shows what
                // `wait_for_in_flight_work` is actually waiting on. Monotonic
                // in completion order (was `doc_index` — non-monotonic under
                // parallelism); total stays `html_total` for continuity with
                // the final completed emit below.
                let done = rendered_atomic.fetch_add(1, Ordering::Relaxed) + 1;
                if html_total > 0 && (done % HTML_PROGRESS_STRIDE == 0 || done == render_total) {
                    reporter.report(&crate::build::progress::PipelineEvent::BackgroundProgress {
                        task: "html_pages".to_string(),
                        current: done as u32,
                        total: html_total,
                        message: crate::infra::app_advisory::fmt("rendering_pages", &[("n", &done.to_string()), ("total", &html_total.to_string())]),
                        completed: false,
                        advisories: vec![],
                    });
                }

                Ok(RenderedPage {
                    url_sp,
                    html: html_page,
                    og_outputs,
                    source_mapping,
                    page_meta,
                    carried_previous,
                    is_not_found: doc.is_not_found_page(),
                })
            })
            .collect();

        log::info!(
            target: "timing",
            "[render] html pages: parallel render of {} pages took {:?} ({} carried); the rest of this span is per-build prelude",
            render_total,
            t_render_pages.elapsed(),
            to_carry.len(),
        );
        log::debug!(target: "timing", "[render] html_pages: phase1 done: {:?}", total_start.elapsed());

        // Register into `pending` sequentially, in `documents` order.
        // Wrap in a closure so `?` short-circuits to the inner Result and the
        // completion event fires on every exit path (Ok or Err) before we
        // propagate — same rationale as the original loop.
        let mut count: usize = 0;
        let loop_result: Result<(), BuildStopped> = (|count: &mut usize,
                                                      verify: &mut Option<
            crate::build::render::incremental::CarryVerification,
        >| {
            for page in rendered {
                let page = page?;
                if let (Some(verify), Some((url_path, previous))) = (verify.as_mut(), page.carried_previous) {
                    verify.record(url_path, previous);
                }
                page.og_outputs.register(&page.url_sp, pending, &mut og_requests);
                // A static host shows the root `404.html` for an unknown
                // address, so the not-found page is also written there; an
                // author's own `404.html` file wins.
                if page.is_not_found
                    && !project_structure.html_files.iter().any(|f| f.path == crate::build::served_path::NOT_FOUND_FILE)
                {
                    pending.register_unwritten_page(&ServedPath::for_not_found(), page.html.clone());
                }
                pending.register_unwritten_page(&page.url_sp, page.html);
                // Register source→output mapping so the file watcher's rename-hint
                // resolver can find the output path without re-deriving slug rules.
                // See `build::watch::build_rebuild_event_with_renames`.
                if let Some((src, url_sp2)) = page.source_mapping {
                    pending.register_source_mapping(src.clone(), &url_sp2);
                    register_page_source(pending, &page_source_hashes, &src);
                    if let Some(meta) = page.page_meta {
                        pending.register_page_meta(src.clone(), meta);
                    }
                }
                *count += 1;
            }

            // Manifest carry-forward for the skipped pages.
            // `remove_stale_html` deletes every
            // `index*.html` under the stage dir whose key is absent from THIS
            // build's `blocking_keys`, so a page we chose not to re-render is
            // a page we must re-register or destroy. The previous entry is
            // reused verbatim: the file on disk is literally the previous
            // build's bytes, so its hash is too, and the sealed manifest stays
            // identical to the previous build across the skipped region.
            for (doc, proof) in &to_carry {
                proof.register_all(pending);
                shared.listing_counts.carry(&doc.url_path);
                if let Some(src) = doc.source_path.as_ref() {
                    pending.register_source_mapping(src.clone(), proof.html_path());
                    register_page_source(pending, &page_source_hashes, src);
                    pending.register_page_meta(
                        src.clone(),
                        page_meta_of(doc),
                    );
                }
                *count += 1;
            }

            // A language home an authored document owns emits nothing, but its
            // source still maps to that address and its metadata still serves.
            for doc in documents.iter().filter(|d| d.url_path != "index.html" && owned_by_documents.contains(&d.url_path)) {
                let (Some(src), Ok(sp)) = (doc.source_path.as_ref(), ServedPath::from_source(&doc.url_path)) else { continue };
                pending.register_source_mapping(src.clone(), &sp);
                register_page_source(pending, &page_source_hashes, src);
                pending.register_page_meta(src.clone(), page_meta_of(doc));
                *count += 1;
            }

            // Slot-only sources (`footer.md` and its per-language siblings) are
            // build inputs that own no output, so the loops above, keyed on an
            // emitted output, skip them. Their hash still belongs in `sources`:
            // the sweep's drift compare reads a walked file with no entry as new
            // and would rebuild on every pass. No `register_source_mapping`: the
            // hash-only shape keeps a slot out of the publish classifier and the
            // seal's deleted-page prune.
            for src in documents.iter().filter(|doc| doc.slot_only).filter_map(|doc| doc.source_path.as_ref()) {
                register_page_source(pending, &page_source_hashes, src);
            }

            // A page's auto-generated OG card is written and registered by
            // the SAME render call the carry above skipped, so the cards of
            // every carried page have to be re-registered too.
            if layout_config.share_cover.draws_cards() && (!to_carry.is_empty() || homepage_carried) {
                crate::build::page::og_card::carry_previous_cards(
                    &previous_hashes,
                    output_dir,
                    pending,
                );
            }
            Ok(())
        })(&mut count, &mut carry_verification);
        // Emit the final completed event regardless of whether the loop
        // succeeded — even on an early-return error, we want the progress
        // panel to drop the "Rendering pages" row so the failure surface
        // (toast, notification) is the user's only visible signal. Guarded
        // by `html_total > 0` for symmetry with the in-loop emit; an empty
        // site shouldn't briefly flash a "Rendered 0 pages" row.
        if html_total > 0 {
            // Use the SAME `total` as the in-loop emits so the progress row
            // doesn't visually flip-flop at completion (e.g. "220/240" →
            // "220/220"). Some documents may be skipped (already-rendered
            // index.html, synthetic docs) so `count < html_total`; we report
            // the denominator the user's been watching all along and the
            // numerator the loop actually achieved.
            reporter.report(&crate::build::progress::PipelineEvent::BackgroundProgress {
                task: "html_pages".to_string(),
                current: count as u32,
                total: html_total,
                message: crate::infra::app_advisory::fmt("rendered_pages", &[("n", &count.to_string())]),
                completed: true,
                advisories: vec![],
            });
        }
        loop_result?;
        count
    };
    log::debug!(target: "timing", "[render] html_pages: {:?}", total_start.elapsed());
    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("generating_pages"),
        60,
        false,
        None,
        None,
    );

    // Auto-generate folder index pages for folders that have child documents
    // but no explicit index.md. This implements Principle 2: "Folders and .md
    // files correspond to HTML pages."
    {
        // Generated folder documents now share the facade verdict with
        // authored pages. Carry still proves the previous HTML and any
        // expected QR output are present in both the manifest and stage tree;
        // otherwise this loop renders the page from the resolved plan.
        let _phase_auto_index = PhaseTrace::start("render_auto_folder_indexes");
        let mut auto_index_count = 0usize;
        let mut auto_index_carried = 0usize;

        for entry in &folder_plan.entries {
            let folder = &entry.folder;
            // Filter to direct children through the CANONICAL selector
            // (the listing-group model's rule 3). This loop used to carry an
            // inlined second copy of the membership filter — prefix test,
            // `also_in`, `is_listable`, direct-child remainder — which meant
            // "one selector, therefore no drift" was false and the listing
            // digest could not honour a rule the renderer honours. `folder` is
            // already a URL-space (slugified) key, and the synthetic index
            // lists direct children, with neither homepage filter, unless the
            // plan gave it a depth. An edition's generated home lists like an
            // authored one.
            let index = &documents[entry.document_index];
            let home = moss_core::page::listing::home_defaults(index);
            let depth_all = index.children_depth.as_deref().map_or(home.depth_all, |d| d == "all");
            let folder_docs: Vec<&ParsedDocument> =
                crate::build::folder_embed::select_children_by_slug(
                    folder,
                    depth_all,
                    home.scoped,
                    home.scoped,
                    &documents[entry.document_index].edition,
                    &documents,
                    project_structure,
                );

            // An empty `folder_docs` is not skipped: the plan admits only a
            // folder with a page somewhere beneath it, or a term page, so an
            // empty slice here is a folder whose pages sit deeper down.

            let auto_url_path = format!("{}/index.html", folder);
            let folder_doc = &documents[entry.document_index];
            let mut verification_snapshot = None;
            if let Some(proof) = carry_proof(folder_doc) {
                if carry_verification.is_some() {
                    verification_snapshot =
                        crate::build::render::incremental::CarryVerification::read_previous(
                            proof.html_path().as_str(),
                            &output_dir.join(proof.html_path().as_str()),
                        )
                        .map(|(_, previous)| previous);
                } else {
                    proof.register_all(pending);
                    shared.listing_counts.carry(&folder_doc.url_path);
                    generated_index_urls.push(format!("{}/", folder));
                    page_count += 1;
                    auto_index_carried += 1;
                    continue;
                }
            }
            let page_title = folder_doc.title.clone();
            let localized_site_name = render_context.chrome.site_title(Some(folder_doc));

            generated_index_urls.push(format!("{}/", folder));

            let all_docs_refs: Vec<&ParsedDocument> = documents.iter().collect();
            let article_list = crate::build::folder_embed::generated_folder_listing(
                folder_doc, &folder_docs, &all_docs_refs, project_structure, &dir_overrides,
                layout_config.typesetting.as_deref(), layout_config.date_style, &event_level_image_lookup, site_lang,
                &shared.listing_counts, term_index.kinds(), now,
            );
            let place_children_html = crate::build::components::place_hierarchy::render_children(
                folder_doc.place_children.as_deref().unwrap_or(&[]),
            )
            .unwrap_or_default();
            // Synthetic folder index: no markdown source, so prepend the shared
            // <h1 class="moss-folder-title"> via moss_core::heading::folder_title. Same
            // helper used by folder_cover::render (cover branch) and
            // render/html.rs (no-cover branch).
            //
            // Generated folder documents are not authored nav items, so their
            // headings do not use the authored title-suppression rule.
            //
            // No `data-source-fm="title"` either: no markdown file backs
            // this heading, so a click on it in the editor preview has no
            // `title` field to point at.
            //
            // Heading/map ordering (design decision 7, "the map is the
            // page") lives in `render_explorer_folder_lead`, shared with
            // `is_explorer_root_for_doc` (`render/html.rs`'s authored path).
            let (is_explorer_root, content_html) = crate::build::place_map::PlaceMapRenderContext::render_explorer_folder_lead(
                layout_config.place_maps.as_ref(),
                folder_doc.is_place_namespace_root,
                !folder_doc.shows_own_map(true),
                &page_title,
                folder,
                all_docs_refs.iter().copied(),
                &auto_url_path,
                &article_list,
                &place_children_html,
            );

            let chrome = render_context.chrome.shell_vars(
                Some(folder_doc), PageFamily::GeneratedFolder, false, is_explorer_root, crate::build::page::default_width::of_page(Some(folder_doc), &layout_config).column, &site_url,
            );
            // Generated bodies keep their term sections and place-map layout;
            // they do not enter the authored children or metadata branches.
            let vars = ShellVars {
                title: tab_title(&page_title, &localized_site_name, false),
                homepage_content: content_html,
                share_qr_attr: qr::share_qr_attr(&auto_url_path, true, &site_url, layout_config.assets.selection_tools),
                ..chrome
            };
            let html_page = ShellProcessor::new().process(ShellType::Page, vars);


            let auto_sp = ServedPath::from_source(&auto_url_path)
                .map_err(|e| format!("Failed to construct auto-index path: {}", e))?;
            pending.register_unwritten_page(&auto_sp, html_page);

            if let (Some(verify), Some(previous)) = (carry_verification.as_mut(), verification_snapshot) {
                verify.record(auto_sp.as_str().to_string(), previous);
            }
            page_count += 1;
            auto_index_count += 1;
            // Per-folder DEBUG line removed 2026-09-15 (measured ~650
            // lines/session in a real upload) — redundant
            // with the one INFO summary just below, which already carries
            // the total; no build-affecting behavior depended on it.
        }
        drop(_phase_auto_index);
        log::info!(
            target: "incremental",
            "{auto_index_count} generated folder indexes rendered, {auto_index_carried} carried",
        );
    }

    // Site 6 (Pattern A): emit _moss/style.<hash>.css (content-hashed filename).
    // css_content is still used above for cache-busting (css_version); emit here.
    BuildContext::for_render(output_dir, pending)
        .emit(&ServedPath::for_default_stylesheet_hashed(&css_version), css_content.as_bytes(), HashBucket::Files)
        .map_err(|e| format!("Failed to emit _moss/style.<hash>.css: {}", e))?;

    // Copy user's custom CSS if present.
    // Canonical location: .moss/theme/style.css. Files at the project root are
    // ignored; see check_misplaced_theme_files() for the user-facing warning.
    // Output is `/_moss/theme/style.css` (verbatim theme mount).
    //
    // Reuses the single read taken near the top of this function rather than
    // reading style.css again. Two reads are two answers: the first decides
    // whether every page *links* the stylesheet, this one decides whether the
    // build *emits* it, and an eviction landing between them makes the site
    // link a file it never wrote — 404 on every page, which is the exact
    // outcome the deferral was added to prevent. One read, one answer.
    if let Some(ref themed) = theme_css {
        // Site 7 (Pattern A): _moss/theme/style.<hash>.css and the hashed files it points at.
        themed.emit(output_dir, pending)?;
    }

    // Copy user's custom JS if present.
    // Canonical location: .moss/theme/script.js. Files at the project root are
    // ignored; see check_misplaced_theme_files() for the user-facing warning.
    // Output is `/_moss/theme/script.js` (verbatim theme mount).
    // Same single-read rule as style.css above.
    if let Some(ref user_js_content) = user_js_content {
        let user_js_hash = compute_binary_hash(user_js_content.as_bytes());
        // Site 8 (Pattern A): emit _moss/theme/script.<hash>.js (content-hashed filename).
        BuildContext::for_render(output_dir, pending)
            .emit(&ServedPath::for_custom_script_hashed(&user_js_hash), user_js_content.as_bytes(), HashBucket::Files)
            .map_err(|e| format!("Failed to emit _moss/theme/script.<hash>.js: {}", e))?;
    }

    shared.theme_modules.emit(&mut BuildContext::for_render(output_dir, pending))?;

    // theme.js is emitted with every other runtime script by `scripts.emit()`
    // below — it is the `gate: |_| true` row in SITE_SCRIPTS. The hand-rolled
    // emit that used to sit here wrote the same bytes to the same path a second
    // time.

    // Everything from here to `[render] total` scales with the document
    // count, not with what changed: on a one-page edit it is all overhead.
    // The `timing` checkpoints below are cumulative from `total_start`.
    let site_files_phase = PhaseTrace::start("render_site_files");

    // The feeds, llms.txt and sitemap.xml are written after the preview paints.
    let mut site_files = crate::build::feeds::site_files::SiteFiles::new(Path::new(source_path), site_url.as_str(), site_lang, &dir_overrides);
    site_files.theme_font_slices(theme_css.as_mut().map(|themed| std::mem::take(&mut themed.slices)).unwrap_or_default());
    site_files.markdown_copies(&documents, crate::build::markdown::copy::SiteBar::of(&layout_config, project_structure, site_lang), site_config.publish_source.clone().map(|fields| std::sync::Arc::new(crate::build::emit::source_copy::PublishedSource::read(project_structure, &documents, source_policy, &file_policy, fields, site_config.math))));
    // Only with a real https URL.
    if has_rss {
        let url = site_url.as_str();
        site_files.feeds();

        // Generate robots.txt (user's own will overwrite during background asset copy)
        let robots_content = site_config.ai.robots_txt(url);
        // robots.txt, from the site's search and AI settings.
        BuildContext::for_render(output_dir, pending)
            .emit(&ServedPath::for_robots_txt(), robots_content.as_bytes(), HashBucket::Files)
            .map_err(|e| format!("Failed to emit robots.txt: {}", e))?;
        if let Some(tdmrep) = site_config.ai.tdmrep_json() {
            BuildContext::for_render(output_dir, pending)
                .emit(&ServedPath::for_tdmrep_json(), tdmrep.as_bytes(), HashBucket::Files)
                .map_err(|e| format!("Failed to emit tdmrep.json: {}", e))?;
        }

        // Which pages get a code, and where it lives, is decided in ONE place —
        // `build/media/qr.rs` — because `render/html.rs` has to reach the same
        // verdict to write `data-share-qr`. Anything decided here instead is
        // invisible to the reader, which is how folder notes ended up with
        // cards missing their QR corner.
        qr::emit_share_qrs(&documents, &site_url, layout_config.assets.selection_tools, output_dir, pending)?;
    }
    if frontmatter_scan_cache.restricts_pages(&project_structure.markdown_files) { pending.mark_restricts_pages(); }

    // Calendar files for event pages and for folders of them. Written whether or
    // not the site has a deployed address, so a preview serves the links the
    // pages carry.
    shared.calendar.emit(output_dir, pending)?;
    site_config.identity.emit(&previous_hashes, output_dir, pending)?;
    log::debug!(target: "timing", "[render] prelude: rss+sitemap+robots+qr: {:?}", total_start.elapsed());

    // Search indexing (Pagefind) does NOT run here. Pagefind walks rendered
    // HTML on disk, and at this point homepage/media-collection/subscribe
    // pages haven't been written yet and stale pages from deleted/renamed
    // sources haven't been cleaned up — indexing here would miss pages and
    // index 404s. The pipeline caller runs it after `remove_stale_html` and
    // after `generate_blocking_content` returns, using `BackgroundContext::search_enabled`
    // (set below). See `build/feeds/search.rs`.

    // llms.txt: an index of the listed pages, unless AI answers are asked not to.
    // Its links are absolute, so like the sitemap it waits for a real address.
    if has_rss && site_config.ai.publishes_llms_txt() {
        site_files.llms();
    }
    // Beside the output, never in it: they carry a personal address, and a person
    // or a hook may publish the output as it is.
    let mut service = crate::build::manifest::ServiceFiles::new();
    if deploy.seta_site_id().is_some() {
        crate::build::emit::welcome_email::emit(&documents, &mut service)?;
        crate::build::emit::members::emit_sender(&site_config.members, &mut service);
        lists.add_to(&mut service);
    }
    pending.record_service_files(service);
    site_config.blocks.emit_assets(&documents, output_dir, pending)?;
    crate::plugins::contributions::public_data::emit(&site_config.public_data, output_dir, pending)?;
    crate::build::emit::commerce::emit(&documents, site_config.forms.as_deref().map_err(|off| *off), site_config.booking.as_ref(), site_config.newsletter.as_ref(), site_config.email_installed, deploy.seta_site_id(), output_dir, pending)?;
    crate::build::emit::members::emit(&site_config.members, output_dir, pending)?;
    crate::build::features::comment::link_block::emit(site_config.comment_moderation.as_ref(), output_dir, pending)?;
    let own_icon = (!favicon.used_default).then_some(crate::build::site_meta::site_identity::OwnIcon { file: &favicon_filename, raster_sizes: &favicon_raster_sizes });
    crate::build::site_meta::site_identity::emit(&layout_config, own_icon, user_css_content.as_deref(), output_dir, pending)?;
    drop(site_files_phase);
    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("generating_feeds"),
        65,
        false,
        None,
        None,
    );

    // Generate index.html - either use homepage document or generate auto-index
    //
    // Empty-folder onboarding:
    // a synthetic homepage was pushed into `documents` earlier — just after
    // markdown processing finished and before slug/layout/sitemap loops —
    // so the lookup below finds it identically to a real `index.md`.
    // See the `documents.is_empty()` block above the "Resolve slugs" header.
    if !documents.is_empty() {
        // Try to find a homepage document (index.md -> index.html or README.md -> index.html).
        let homepage_doc = documents.iter().find(|d| d.url_path == "index.html");

        if homepage_carried {
            // `homepage_carried` (computed above, before
            // the render loop) already proved via `verdict.may_skip` that
            // neither the homepage's own facade nor any listing group it
            // reads has moved — reuse the previous build's index.html
            // verbatim instead of re-running folder_embed's card synthesis.
            homepage_carry_proof.as_ref().expect("homepage carry has proof").register_all(pending);
            shared.listing_counts.carry("index.html");
        } else if !authored_home {
            let _phase_home = PhaseTrace::start("render_homepage");
            let mut homepage_og_outputs = new_og_sink();
            let index_html = render_page(&render_context,
                homepage_doc, homepage_doc.is_some(), Some(&mut homepage_og_outputs),
            )?;
            homepage_og_outputs.register(&homepage_index_sp, pending, &mut og_requests);
            pending.register_unwritten_page(&homepage_index_sp, index_html);
        }
        // Register source→output for the homepage's source markdown (e.g.
        // index.md, readme.md, or a self-named home file) so the rename-hint
        // resolver can find it. The main HTML write loop above skips
        // url_path == "index.html"; this is the only emission site for it.
        // Needed whether the homepage was rendered or carried: a carried
        // homepage still needs its source mapping refreshed so the watcher's
        // rename-hint resolver keeps working across this build.
        let homepage_source = homepage_doc.and_then(|d| d.source_path.clone());
        if let Some(src) = homepage_source {
            pending.register_source_mapping(src.clone(), &homepage_index_sp);
            register_page_source(pending, &page_source_hashes, &src);
            if let Some(doc) = homepage_doc {
                pending.register_page_meta(
                    src.clone(),
                    page_meta_of(doc),
                );
            }
        }
        page_count += 1;
    }

    let records_phase = PhaseTrace::start("render_site_records");
    // What sitemap.xml lists: every page a reader is meant to land on. That is
    // every page registered by now, the home page included; then the media
    // collection pages, the pages still in the cloud, the static `.html` pages
    // and the notebook viewers, each added below. Not the redirect stubs and
    // noindex subscribe pages in between. `pending.files()` would also hand
    // back the previous build's pages until seal, a deleted source's among them.
    let mut sitemap_pages: std::collections::BTreeSet<String> = pending.pages_registered().cloned().collect();
    // After the sitemap's pages are taken: a gated version is not a page of
    // its own. Every build, since a carried page's gated version is not carried.
    let mut gates = crate::build::emit::members::file_gates(project_structure.plain_files(), &file_policy, &dir_overrides);
    for (path, html, gate) in super::page_chrome::render_gated_pages(&render_context, &documents, &sitemap_pages)? {
        gates.extend(gate.map(|gate| (path.as_str().to_string(), gate.to_string())));
        pending.register_unwritten_page(&path, html);
    }
    pending.record_gates(gates);

    // All asset copying (images, other files, static dirs, colocated assets) is
    // deferred to the background phase. The guiding principle: "every source file
    // either becomes HTML (markdown) or gets copied to the same relative path."
    // The background phase does a single filesystem walk instead of maintaining
    // separate lists per category.
    //
    // blocking_keys is now accumulated in `pending` incrementally (via ctx.emit and
    // `CardOutput::register`). No separate tracking needed.
    //
    // Carry-forward of previous_hashes.files is implicit: PendingManifest was seeded
    // with previous_hashes (via PendingManifest::new in the caller). Blocking-phase
    // emits overwrite individual entries; non-emitted entries survive automatically.
    // The explicit carry-forward loop is no longer needed.

    // Build and save article map for syndication support
    // This creates a mapping from URL paths to article metadata
    generated_index_urls.sort(); // HashMap iteration order above; the persisted map must be stable
    let (mut article_map, article_bodies) = build_article_map(
        &documents,
        &project_structure.dirs,
        &dir_overrides,
        &url_collisions,
        &generated_index_urls,
        &term_index,
        &editions,
    );
    article_map.page_languages = documents.iter().map(|doc| {
        let lang = doc.lang_tag.clone().unwrap_or_else(|| crate::i18n::lang_tag(&site_config.lang));
        (crate::build::scan::article_map::to_pretty_url(&doc.url_path), lang)
    }).collect();
    article_map.page_site_names = documents.iter().map(|doc| {
        (crate::build::scan::article_map::to_pretty_url(&doc.url_path), render_context.chrome.site_title(Some(doc)))
    }).collect();
    let article_map = std::sync::Arc::new(article_map);
    // The shards go to the store before the map that names them exists.
    let link = article_bodies.write(&crate::build::cache::ObjectStore::new(crate::moss_paths::MossPaths::from_moss_dir(moss_dir.clone()).cache_local_objects()))
        .and_then(|()| article_map.save_linked(&moss_dir))
        .inspect_err(|e| log::info!("⚠️ Failed to save article map: {}", e)).ok().flatten();
    // The publish of this render's generation reads this map, never the file
    // above, which the next render replaces.
    pending.record_articles(article_map.clone(), link);

    // `.moss/build.nosync/inventory.json` — what `moss list` reads back. Written here
    // rather than derived from the article map because the signals that answer
    // "why is this page not in the listing?" (draft / listed / nav-item /
    // slot_only) exist together only on `ParsedDocument`, and the article map
    // drops slot-only documents entirely. See `build::emit::inventory`, whose file
    // `moss list` reads back.
    //
    // Non-fatal, like the article map above: a site that built correctly must
    // not be failed by a report file. The cost is real though — `moss list`
    // cannot tell a stale inventory from a current one, so it would report the
    // PREVIOUS build's pages as if they were this build's. Hence the warning:
    // it is the only signal that the two have diverged.
    let site_pictures = crate::build::page::placements::SiteInputs {
        path_resolver: &PathResolver::new().with_dir_overrides(dir_overrides.clone()), source_root: Path::new(source_path),
        share_cover: site_config.share_cover, lookups: &cover_lookups, assets: asset_snapshot,
    };
    let pictures = crate::build::page::placements::pictures_by_page(&documents, &site_pictures);
    if let Err(e) = crate::build::emit::inventory::write_inventory(
        &documents,
        &moss_dir,
        project_structure.has_content_folders,
        &layout_config.lang_tag,
        layout_config.typesetting.as_deref(),
        &shared.listing_counts.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
        &pictures,
    ) {
        log::info!("⚠️ Failed to save inventory: {}", e);
    }

    // Data the page scripts fetch, each written only where its script reads it.
    let script_data = [
        site_config.link_preview.then(|| (
            ServedPath::for_previews_manifest(),
            crate::build::feeds::previews::previews_json(&documents, Path::new(source_path), site_config.math),
        )),
        site_config.floating_nav.then(|| (
            ServedPath::for_folder_index(),
            crate::build::folder_embed::path_menu::folder_index(&documents, project_structure, now),
        )),
    ];
    for (path, json) in script_data.into_iter().flatten() {
        if let Err(e) = BuildContext::for_render(output_dir, pending).emit_held(&path, json.into_bytes(), HashBucket::Files) {
            log::info!("Failed to emit {}: {}", path.as_str(), e);
        }
    }

    // Site 16 (Pattern B): emit subscribe landing pages for moss-deployed sites.
    //
    // Seta's /confirm/:token 302-redirects to {siteUrl}/subscribe/confirmed after
    // double-opt-in, so the site always needs these two pages. Emitted for every
    // moss-deployed site regardless of [channels.email] (subscribe form and seta
    // POST /sites/:id/subscribe share the same gate). Pages are <1KB each,
    // noindex/nofollow, harmless on sites that never use them.
    //
    // User-override guard: skip any path whose url_path already appears in the
    // rendered documents list. That means the author created their own source file
    // (content/subscribe/confirmed.md or folder-style equivalent) whose output
    // lands at the same rel_path — their version wins. Checking the documents list
    // is more accurate than a filesystem probe because it covers all source
    // conventions (filename, folder/index.md, slug overrides, etc.).
    //
    // Hash format: xxHash3 via ctx.emit (was sha2::Sha256 in the pipeline.rs version).
    // One-time deploy diff for subscribe/{confirmed,expired}/index.html — this is
    // an expected, documented behavior.
    {
        let domain_cfg =
            crate::build::site_config::get_domain_config(source_path).unwrap_or_default();
        if domain_cfg.site_id.is_some() {
            for (rel_path, html) in
                crate::build::features::email::render_subscribe_landing_pages(site_lang, &css_version)
            {
                // User override: skip if a user-authored document already occupies this URL.
                let already_emitted_by_user =
                    documents.iter().any(|d| d.url_path == rel_path);
                if already_emitted_by_user {
                    continue;
                }
                let subscribe_sp = ServedPath::from_source(&rel_path)
                    .map_err(|e| format!("Failed to construct subscribe page path: {}", e))?;
                pending.register_unwritten_page(&subscribe_sp, html);
            }
        }
    }

    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("converting_videos"),
        75,
        false,
        None,
        None,
    );

    // This build's promises go into a registry of its own, which replaces the
    // shared one after the last promise below: the preview reads the shared one
    // meanwhile, and a stale `Failed` there would strip a live `<source>` in
    // build.rs's tail.
    let shared_registry = services.and_then(|s| s.assets.as_deref());
    let build_registry = shared_registry.map(|_| crate::types::assets::AssetRegistry::new());

    // Non-blocking video conversion:
    // Collect video items for background processing instead of converting inline.
    // Videos will be converted in a background task AFTER the preview opens.
    let video_items = {
        use crate::build::media::ffmpeg::collect_videos_for_conversion;
        let items = collect_videos_for_conversion(project_structure);
        if !items.is_empty() {
            log::info!(
                "📹 Found {} video(s) for background conversion",
                items.len()
            );

            // Populate AssetRegistry with pending assets for placeholder support.
            // This allows the preview server to serve SVG placeholders while videos convert
            if let Some(registry) = build_registry.as_ref() {
                for item in &items {
                    // Map source path through dir_overrides, then derive mp4 key.
                    // This ensures registry keys match HTML <video src> paths.
                    let mapped = resolve_path_with_overrides(item, &dir_overrides);
                    let mp4_path = moss_core::asset_paths::to_mp4(&mapped);

                    // Get dimensions and dominant_color from project_structure.video_files
                    let video_meta = project_structure.video_files.iter()
                        .find(|v| &v.path == item);

                    let dimensions = video_meta.and_then(|m| m.dimensions);
                    let dominant_color = video_meta.and_then(|m| m.dominant_color.clone());

                    // Bug 1 — source passthrough: map BOTH the emitted
                    // .mp4 URL and the source's own resolved URL to the
                    // ABSOLUTE source (.mov/.mp4) so the preview server can
                    // serve the playable original (Range-aware) at the .mp4
                    // URL while the transcode runs in the background. The
                    // source path is relative to the project root; join it
                    // the same way run_video_conversion does.
                    let source_abs = std::path::Path::new(source_path).join(item);
                    registry.set_source_passthrough(mp4_path.clone(), source_abs.clone());
                    registry.set_source_passthrough(mapped.clone(), source_abs);

                    registry.set_pending(mp4_path, dimensions, dominant_color);
                }
            }
        }
        items
    };

    // Generate media collection pages (photography, videos, experiments)
    {
        use crate::build::media_collection::{aggregate_media_collections, generate_media_page, MediaType};

        let media_collections = aggregate_media_collections(&documents);

        // Get homepage info for consistent navigation
        let homepage_doc = project_structure
            .homepage_file
            .as_ref()
            .and_then(|_| documents.iter().find(|d| d.url_path == "index.html"));

        let media_site_title = homepage_doc
            .map(|d| d.title.clone())
            .unwrap_or_else(|| crate::i18n::t(site_lang, "site").to_string());

        // Generate navigation HTML for media pages
        let nav_builder = NavigationBuilder::new(
            &documents,
            &media_site_title,
            None,
            site_lang,
            project_structure.has_content_folders,
        )
        .with_color_scheme(layout_config.color_scheme)
        .with_search(layout_config.assets.search)
        .with_header_mode(match layout_config.header {
            // A generated media page has no island to carry the controls.
            crate::build::components::nav::HeaderMode::None => crate::build::components::nav::HeaderMode::Brand,
            mode => mode,
        })
        .with_term_nav(layout_config.term_nav.clone(), "")
        .with_asset_snapshot(shared.media_lookup.asset_snapshot());
        let nav_builder = if let Some(ref logo) = layout_config.logo_path {
            nav_builder.with_logo(logo.clone())
        } else {
            nav_builder
        };

        let nav_html = nav_builder.generate_navigation();

        let color_scheme_attrs = layout_config.color_scheme.html_attrs();
        let theme_meta = layout_config.theme_color.meta(layout_config.color_scheme);

        for (media_type, items) in &media_collections {
            if items.is_empty() {
                continue;
            }

            let page_slug = match media_type {
                MediaType::Photography => "photography",
                MediaType::Video => "videos",
                MediaType::Interactive => "experiments",
            };

            let media_path_resolver = PathResolver::new().with_css_version(&css_version).with_js_version(&js_version).with_dir_overrides(dir_overrides.clone());
            let fullscreen_url;
            // `media_pages` (folded from `documents` before any rendering), NOT
            // the loop's own `media_pages_generated` accumulator, which is
            // still false on the first iteration — the first media collection
            // page used to render with no fullscreen.js and a dead lightbox.
            let js_fullscreen_path_arg: Option<&str> = if media_pages {
                fullscreen_url = ServedPath::for_runtime_js_hashed("fullscreen", &fullscreen_hash)
                    .unwrap()
                    .to_relative_url();
                Some(fullscreen_url.as_str())
            } else {
                None
            };
            let page_html = generate_media_page(
                media_type,
                items,
                &media_site_title,
                &nav_html,
                &media_path_resolver.css_path(),
                site_lang,
                &layout_config.lang_tag,
                Some(&event_level_image_lookup),
                &media_path_resolver.js_path(),
                &shared.scripts.lazy_chunk_attrs(&layout_config.assets),
                js_fullscreen_path_arg,
                &shared.scripts.tag("search", &layout_config.assets, &media_path_resolver),
                layout_config.ai.robots_tag(false).as_deref(),
                &color_scheme_attrs,
                &theme_meta,
            );

            let page_url = format!("{}/index.html", page_slug);
            let page_sp = ServedPath::from_source(&page_url)
                .map_err(|e| format!("Failed to construct media page path: {}", e))?;
            pending.register_unwritten_page(&page_sp, page_html);
            sitemap_pages.insert(page_url);

            page_count += 1;
            log::info!(
                "✅ Generated /{}/index.html with {} items",
                page_slug,
                items.len()
            );
        }

        // fullscreen.js is emitted with every other script, from the
        // `emit::scripts` table, gated on the same `media_pages` fact this
        // loop's `<script>` tag reads.
    }

    // Every runtime script this build ships, from the registration table.
    // Each file's gate is the same fact its `<script>` tag reads, so a tag can
    // never name a file that was skipped. Replaces seven hand-rolled
    // `if gate { emit }` blocks; see `build::emit::scripts`.
    shared.scripts.emit(&site_assets, output_dir, pending)?;
    // The visit counter is unhashed so hand-written pages can name it; see `emit::beacon`.
    crate::build::emit::beacon::emit(&deploy, root.as_str(), output_dir, pending)?;

    // Email/RSS math PNG projection. This is only the GATE
    // (the fullscreen.js conditional-emission precedent above) — the emission
    // itself lives emit-shaped in `build::emit::math_png`, never in this file.
    // Runs even with `[site].math = false`: the retention half re-registers
    // PNGs already referenced by sent emails (append-only; rasterization is
    // gated on `math_enabled` inside).
    crate::build::emit::math_png::emit_math_pngs(&documents, site_config.math, output_dir, pending)
        .map_err(|e| format!("Failed to emit math PNGs: {}", e))?;
    // The diagrams' email and feed pictures, the same append-only shape.
    crate::build::emit::diagram_png::emit_diagram_pngs(&documents, output_dir, pending)
        .map_err(|e| format!("Failed to emit diagram pictures: {}", e))?;
    drop(records_phase);
    let redirects_phase = PhaseTrace::start("render_redirects_sitemap");

    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("generating_media_pages"),
        92,
        false,
        None,
        None,
    );

    // Stale cleanup: deferred to background (runs LAST after all assets placed).
    // Running it here would delete deferred assets that haven't been copied yet.

    // Debug-only safety net: every ParsedDocument with a source_path AND an
    // emitted HTML output should have a source_to_output mapping. If this
    // ever fires, an HTML emission path was added without a paired
    // `pending.register_source_mapping(...)` call — that file's renames will
    // silently fall through to redirect-home. The two known emission sites
    // (main HTML write loop ~line 1067 and homepage emission ~line 1751)
    // both register; this asserts no NEW emission site has been added that
    // forgets to. No-op in release builds.
    #[cfg(debug_assertions)]
    {
        let s2o = pending.source_to_output();
        let files = pending.files();
        for doc in &documents {
            if let Some(src) = doc.source_path.as_ref() {
                // A partial is never emitted; its address may be a real page's.
                if !doc.slot_only && files.contains_key(&doc.url_path) && !s2o.contains_key(src) {
                    log::info!(
                        "rename-event-propagation safety net: ParsedDocument with \
                         source_path={:?} and emitted url_path={:?} is missing \
                         from source_to_output. An HTML emission path was added \
                         without calling pending.register_source_mapping; \
                         in-app renames of this file will fall through to \
                         redirect-home.",
                        src, doc.url_path
                    );
                }
            }
        }
    }

    // Every page this build could not read keeps the HTML it published last
    // time. Without this the mark-and-sweep reads "emitted nothing" as
    // "deleted" and three later passes remove the page — and since
    // `sealed.files()` is what deploy uploads, publishing during an eviction
    // would un-publish a live page. See
    // `PendingManifest::carry_forward_deferred_page`.
    //
    // Both eviction forms are covered, and they arrive by different routes:
    // Sonoma+ leaves the real name in the walk, so the render pass tried it and
    // recorded it in `deferred_paths`; macOS 12-13 replaces the file with a
    // hidden `.name.icloud` sibling, so the render pass never saw the page at
    // all and only the scan's `evicted_paths` knows about it.
    {
        let root_path = Path::new(source_path);
        let deferred_sources = deferred_paths
            .iter()
            .chain(project_structure.evicted_paths.iter())
            .filter_map(|p| p.strip_prefix(root_path).ok())
            .map(logical_path)
            .collect::<std::collections::BTreeSet<_>>();
        // Fires per evicted page on every build. One INFO count; paths at DEBUG.
        let mut carried = 0usize;
        for src in deferred_sources {
            if let Some(key) = pending.carry_forward_deferred_page(&src) {
                // The mapping is reinstated above; its hash has to come with it
                // or the page reads as deleted at the next publish.
                register_page_source(pending, &page_source_hashes, &src);
                carried += 1;
                log::debug!("[build] {} is still in the cloud — keeping its published {}", src, key);
                sitemap_pages.insert(key);
            }
        }
        if carried > 0 { log::info!("[build] {} page(s) still in the cloud — keeping their published output", carried); }
    }

    // Static `.html` pages and notebook viewers are written after this, by the
    // asset walk and the notebook step, at served paths the scan already fixes.
    // The redirect table counts them as served, and the sitemap lists them.
    let static_pages: Vec<(ServedPath, &str)> = project_structure
        .html_files
        .iter()
        .filter_map(|f| Some((ServedPath::from_source(&resolve_path_with_overrides(&f.path, &dir_overrides)).ok()?, f.path.as_str())))
        .collect();
    // The publish record reads each notebook's address from here.
    let mut notebook_viewers: Vec<ServedPath> = Vec::new();
    for f in &project_structure.notebook_files {
        let Ok(copy) = crate::build::notebook::copy_path(&f.path, &dir_overrides) else { continue };
        pending.record_asset_output(&f.path, copy.as_str());
        notebook_viewers.extend(crate::build::notebook::viewer_of(copy.as_str()).ok());
    }

    // Gap #3 fix: emit the redirect table into the pending manifest so the seal
    // (and therefore the generation-id) covers it. The baseline is the record
    // of what the last publish put live (`.moss/deploy/`), so it reflects the
    // URLs serving at the point a new build starts.
    //
    // Planned here, after every page this phase registers (the media collection
    // pages, the subscribe pages and the pages carried forward because their
    // source is still in the cloud), so that a target or an old address taken by
    // one of them reads as served: a translation still in the cloud is not gone,
    // and an old address pointing at it must not be sent to another language.
    //
    // We use the IN-MEMORY `article_map` — not a re-read from disk — because
    // `article_map.save()` may not have flushed yet and, more importantly,
    // the in-memory value is the authoritative result of this build.
    //
    // A term whose namespace moved (`author` declared under `[terms.people]`)
    // keeps serving its old `authors/<slug>/` URL: those moves are recomputed
    // from the kinds table every build and stored nowhere, so they ride in
    // beside the persisted rename history.
    let term_stubs = [
        crate::build::terms::kind_move_stubs(&term_index),
        crate::build::terms::claim_stubs(&term_index),
        crate::build::terms::edition_move_stubs(&term_index),
        crate::build::terms::place_slug_stubs(&term_index),
        super::build_shared::shadowed_edition_home_stubs(&verbatim_dirs, &home_file_winners),
        folder_plan.passthrough_stubs.clone(),
    ]
    .concat();
    if has_rss {
        site_files.sitemap();
    }
    let table_inputs = crate::build::feeds::redirects::TableInputs {
        term_stubs,
        has_deployed_url: site_url.is_deployed(),
        declared: site_config.declared_redirects.clone(),
        written_later: static_pages.iter().map(|(sp, _)| sp).chain(&notebook_viewers).map(|sp| sp.as_str().to_string()).chain(site_files.addresses()).collect(),
    };
    match crate::build::feeds::redirects::emit_redirect_table(
        &paths,
        &article_map,
        &table_inputs,
        output_dir,
        pending,
    ) {
        // A build that could not read what is live cannot notice a rename, and
        // an unnoticed rename 404s the old URL for good.
        //
        // Logged, not shown. The author cannot make the record readable, and
        // the risk is conditional on a rename she has not made — so the app
        // panel said only that something she had never heard of was missing.
        // The moment worth her attention is a rename made WHILE the record is
        // unusable, and this function is where that becomes visible: compare
        // the previous `article_map` on disk with `current_article_map` before
        // `article_map.save()` overwrites it. Deferred deliberately, not
        // forgotten (2026-08-29).
        Ok((health, later_copies)) => {
            use crate::build::feeds::redirects::BaselineHealth;
            for (from, to) in later_copies {
                site_files.keep_copy(from, &to);
            }
            // A missing record is a note: it says nothing about the content, and
            // the next publish ends it. A record that exists and cannot be used
            // stays a problem.
            match health {
                BaselineHealth::Fine => {}
                BaselineHealth::Unusable(why) => {
                    log_warn_problem!("{} — a renamed page's old link may 404 until then", why.describe());
                }
                BaselineHealth::NoBaselineYet => {
                    crate::build::cli_output::log_note!(
                        "this site has no usable record of what is live yet; the next publish writes it — a renamed page's old link may 404 until then"
                    );
                }
            }
        }
        Err(e) => log::info!("Failed to emit the redirect table: {}", e),
    }

    if has_rss {
        sitemap_pages.extend(static_pages.iter().filter_map(|(sp, src)| {
            let listed = sp.as_str().ends_with(".html")
                && crate::build::scan::members::file_access(&file_policy, src).is_public()
                && !crate::build::feeds::sitemap::declares_noindex(&Path::new(source_path).join(src));
            listed.then(|| sp.as_str().to_string())
        }));
        sitemap_pages.extend(notebook_viewers.iter().map(|sp| sp.as_str().to_string()));
        site_files.list_in_sitemap(sitemap_pages);
    }
    site_files.promise(pending);

    // Debug-only safety net for the publish classifier's lockstep invariant:
    // every source that got an output mapping also got a source hash. A page
    // with a mapping and no hash has nothing to diff against the last publish,
    // so it can only read as added or deleted — and on a watch-loop rebuild,
    // where most of a large site is carried rather than re-read, that would be
    // most of the site. Placed after the deferred carry-forward above so an
    // evicted page's carry counts. No-op in release builds.
    #[cfg(debug_assertions)]
    {
        let hashed = pending.page_sources();
        let missing: Vec<&String> = pending
            .source_to_output()
            .keys()
            .filter(|src| !hashed.contains(*src))
            .collect();
        if !missing.is_empty() {
            log::info!(
                "publish-classification safety net: {} source(s) have an output \
                 mapping but no source hash (e.g. {:?}). An emission or carry \
                 path calls register_source_mapping without the paired \
                 register_page_source(...); those pages cannot be classified.",
                missing.len(),
                &missing[..missing.len().min(3)]
            );
        }
    }

    let site_hashes = pending.hashes_clone();

    // `hashes.json` is NOT written here. The seal+persist task in `build.rs`
    // is the sole writer — it runs after deferred phases (image, video,
    // notebook) finish emitting and `PendingManifest::seal` has applied
    // mark-and-sweep pruning to the four output buckets. Writing an
    // intermediate manifest at this point would land a pre-sweep, pre-deferred
    // snapshot on disk; if anything reads it during the window before
    // seal+persist (or seal+persist fails midway), it would observe stale
    // entries and the deploy validation would trip. Confirmed-safe consumers
    // of `hashes.json` during this window: deferred-phase mtime check
    // (file-missing → mtime=0 → safe re-hash); `load_previous_hashes` (next
    // build start only, gated by `FolderSession`); `push_site_inner` (waits
    // for seal+persist via `resolve_sealed_manifest_for_deploy`).
    send_progress(
        progress_sender,
        "generating",
        &crate::infra::app_advisory::t("finalizing"),
        95,
        false,
        None,
        None,
    );

    let site_title = project_structure
        .homepage_file
        .clone()
        .or_else(|| documents.first().map(|d| d.title.clone()))
        .unwrap_or_else(|| crate::i18n::t(site_lang, "untitled_site").to_string());

    drop(redirects_phase);
    // The background lane's work list and the math cache's sweep.
    let _phase_handoff = PhaseTrace::start("render_handoff");

    // Build site-level meta defaults for bundled-SPA `<head>` injection
    // (link-preview defaults). The injector preserves anything
    // the SPA author already set, so we always pass these defaults — the SPA
    // wins on conflict.
    //
    // Sources:
    // * description / title  — homepage frontmatter
    // * og:* / twitter:*     — pre-rendered with the homepage's title+description
    // * theme-color          — the theme's root `--moss-color-bg` (`ThemeColor`)
    // * canonical_url        — derived per-folder at injection time from `site_host`
    // * raster_favicons      — `<link rel="icon">` to the same favicon the moss
    //                           templates emit (user's `assets/favicon.{svg,png,ico}`,
    //                           or moss's default logo SVG when none was provided).
    //                           Without this, bundled SPAs fall back to the browser's
    //                           tab default — a real site's bundled SPA shipped without
    //                           a favicon link for exactly this reason.
    // * apple-touch-icon     — left None for now; needs raster PNG sizes (TODO 4.3c).
    let spa_defaults = {
        use crate::build::page::meta::{build_og_tags_website, build_twitter_tags};
        use crate::build::site_meta::spa_inject::SpaDefaultsOwned;

        let homepage_doc = documents.iter().find(|d| d.url_path == "index.html");
        // Plain text: this feeds SPA default meta/og/twitter description tags
        // (`SpaDefaultsOwned::description` below), the same surface
        // `share_card_description_str` serves for an ordinary page — the
        // frontmatter value is markdown and must be reduced, not printed
        // verbatim, the way an explicit `description:` used to leak its
        // `_..._`/`**...**` markers straight into these tags.
        let homepage_description: Option<String> = homepage_doc
            .and_then(|d| d.description.as_deref())
            .map(crate::build::page::meta::strip_markdown_inline)
            .filter(|s| !s.trim().is_empty());
        // og:title routes through the SAME structural decision the static
        // `<title>` uses — `home::site_name` keys off the home filename
        // stem, so a no-`title:` root index yields the folder name here too
        // (previously this path used `doc.title` UNFILTERED and could leak the
        // stem). `<title>` and `og:title` now agree on every path.
        let folder_name = root
            .name_opt()
            .unwrap_or_else(|| crate::i18n::t(site_lang, "site"));
        let homepage_title: String = moss_core::home::site_name(
            project_structure.homepage_file.as_deref(),
            homepage_doc.map(|d| d.title.as_str()),
            folder_name,
        );

        // Extract host for the canonical URL helper. SiteUrl.host() strips the
        // scheme; we strip a possible trailing slash too. Gated on the resolved
        // URL being https — localhost builds (http://localhost...) skip
        // canonical + og:url emission entirely, matching the has_rss gate that
        // skips feed generation for unconfigured sites. Per the design spec,
        // an unconfigured site shipping localhost URLs in canonical/og:url
        // would be useless noise; absence of those tags is the cleaner signal.
        let site_host: Option<String> = if site_url.is_deployed() {
            Some(site_url.host().trim_end_matches('/').to_string())
        } else {
            None
        };

        // For og:url + canonical, use the site root URL (the SPA folder URL is
        // applied per-injection in `as_borrowed`). og:image is left None for
        // now — the auto-generated card is wired separately.
        let og_tags = if let Some(ref host) = site_host {
            let site_root_url = format!("https://{}/", host.trim_start_matches("www."));
            Some(build_og_tags_website(
                &homepage_title,
                &site_title,
                homepage_description.as_deref().unwrap_or(""),
                &site_root_url,
                None,
                "", // locale; empty skips og:locale
                &site_url,
            ))
        } else {
            None
        };
        let twitter_tags = Some(build_twitter_tags(
            &homepage_title,
            homepage_description.as_deref().unwrap_or(""),
            None,
            None,
            &site_url,
        ));

        // Build the favicon `<link>` tag(s) from the resolved favicon. When the
        // favicon is SVG, we rasterized PNG sizes 16/32 — emit those alongside
        // the SVG so older browsers and email/messaging clients (which
        // sometimes don't follow `image/svg+xml`) still get a real icon.
        // Without this, bundled SPAs fall back to /favicon.ico (usually 404 →
        // blank tab icon). The apple-touch-icon (180x180 PNG) is emitted
        // separately below.
        let raster_favicons: Option<String> = {
            let mime = match Path::new(&favicon_filename).extension().and_then(|e| e.to_str()) {
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("ico") => "image/x-icon",
                _ => "image/svg+xml",
            };
            let mut tags = format!(
                r#"<link rel="icon" type="{}" href="/assets/{}">"#,
                mime, favicon_filename
            );
            for size in [32u32, 16] {
                if favicon_raster_sizes.contains(&size) {
                    tags.push('\n');
                    tags.push_str(&format!(
                        r#"<link rel="icon" type="image/png" sizes="{size}x{size}" href="/{}">"#,
                        ServedPath::for_favicon_raster(size).as_str()
                    ));
                }
            }
            Some(tags)
        };
        let apple_touch_icon: Option<String> = if favicon_raster_sizes.contains(&180) {
            Some(format!(r#"<link rel="apple-touch-icon" sizes="180x180" href="/{}">"#, ServedPath::for_favicon_raster(180).as_str()))
        } else {
            None
        };

        let crate::build::page::color_scheme::ThemeColor { light: tc_light, dark: tc_dark } = &layout_config.theme_color;
        let owned = SpaDefaultsOwned {
            description: homepage_description,
            og_tags,
            twitter_tags,
            apple_touch_icon,
            raster_favicons,
            theme_color_light: Some(tc_light.clone()),
            theme_color_dark: Some(tc_dark.clone()),
            color_scheme: site_config.color_scheme,
            site_host,
            site_www_canonical: false,
        };
        if owned.has_anything() { Some(owned) } else { None }
    };

    // Collect images that need WebP conversion, mirroring `video_items`.
    // Loads a HashIndex here so `collect_images_for_conversion` can resolve
    // `source_oid` cheaply (stat-match hit) without re-hashing the file.
    // Also returns the rung-collision map (built from ProjectStructure,
    // which the background worker doesn't have) for BackgroundContext.
    let (image_items, rung_plan) = {
        use crate::build::cache::{HashIndex, TransformCache};
        use crate::build::image::{collect_images_for_conversion, ImageCompressionConfig};

        let hash_index_path = paths.cache_hash_index();
        let mut hash_index = HashIndex::load(&hash_index_path);
        let transforms = TransformCache::for_site(&paths);
        let config = ImageCompressionConfig::default();
        let items = collect_images_for_conversion(
            project_structure,
            &transforms,
            &mut hash_index,
            &config,
            Some(&input_evidence),
        );
        if !items.is_empty() {
            log::debug!(
                "🖼  Found {} image(s) for background WebP conversion",
                items.len()
            );
        }

        // Collision guard (design § Guards): dir-override-mapped paths of
        // every vault image file → the user's absolute source path, built
        // ONCE (not an O(n) scan per rung). A user's real file named
        // exactly like a generated rung (photo.w800.webp beside photo.jpg)
        // wins — never clobber user content. We skip that rung's
        // registration; the emitted srcset candidate stays live because
        // ServeDir/deploy serves the user's actual file
        // (wrong-image-but-200, warned below). Render-side emission is NOT
        // suppressed: render cannot see collisions and must not
        // (deterministic-agreement contract). Above the services gate: the
        // plan rides `BackgroundContext` to the worker in headless builds too.
        let rung_plan = crate::build::media::rungs::RungPlan { collisions: crate::build::media::rungs::rung_collision_map(project_structure, &dir_overrides), kept: kept_rungs.clone() };

        // Every variant URL the synthesizer will emit is promised before first
        // paint, and a source this build cannot encode is settled instead:
        // `media/promise.rs`.
        let items = crate::build::media::promise::promise_image_variants(
            build_registry.as_ref(),
            pending,
            items,
            project_structure,
            &dir_overrides,
            &rung_plan,
            source_path,
        );
        site_files.never_made(pending.never_made_originals());
        // No page of this build is servable yet: pages reach the stage only in
        // `emit::slots::apply_to_stage_and_manifest`, after this function returns.
        if let (Some(shared), Some(own)) = (shared_registry, build_registry) {
            shared.replace_with(own);
        }

        (items, rung_plan)
    };

    // Create BackgroundContext with video items for async processing.
    // canonical_dir is set to None here; build.rs sets it during rebuilds.
    // Thread ffmpeg_bin_path from scan so build.rs doesn't re-download
    let background_ctx = BackgroundContext {
        og_requests,
        carried_unsealed: pending.rereads_left().cloned().collect(),
        site_files: Some(site_files),
        video_items,
        image_items,
        source_path: source_path.to_string(),
        staging_dir: output_dir.to_path_buf(),
        moss_dir: moss_dir.clone(),
        previous_hashes: previous_hashes.clone(),
        mount: pending.mount(),
        start_time: std::time::Instant::now(),
        dir_overrides,
        spa_defaults,
        passthrough_roots: project_structure.passthrough_roots.clone(),
        search_enabled: layout_config.assets.search,
        ffmpeg_bin_path: project_structure.ffmpeg_bin_path.clone(),
        notebook_files: project_structure.notebook_files.clone(),
        rung_plan,
        carried_advisories: Vec::new(),
        file_policy: file_policy.clone(),
        source_oids: Default::default(),
    };

    // Math render cache build-end hook (see `parse_cache::math_cache_finish_build`'s
    // doc for why it belongs HERE — after `emit_math_pngs`'s sweep above, not
    // at `ParseSession::finish` near the top of this function): drop this
    // root's superseded equations and record its current set.
    crate::build::parse_cache::math_cache_finish_build(Path::new(source_path), &documents);

    Ok((
        SiteResult {
            page_count,
            site_build_dir: output_dir.to_string_lossy().to_string(),
            site_title,
            hashes: site_hashes,
            deferred_paths,
            missing_references,
            remote_pictures,
            term_index,
            now,
            places_data,
            placeholders_deferred: verdict.defers_to_settle(),
        },
        background_ctx,
        // Surface the parsed page slice to the caller so
        // post-build native-slot generation (`generate_native_slots` in
        // `build.rs`) can consult typed `features.inline_subscribe` flags
        // and pick up slot-only files (root `footer.md`) through the same
        // pipeline the rest of the site uses. Replaces the prior
        // filesystem-scan hacks `project_has_inline_subscribe` and
        // `render_footer_pages_from_disk`.
        documents,
        // Shadow-verification snapshots. `None` unless
        // `MOSS_INCREMENTAL_VERIFY=1`; the comparison belongs to the caller,
        // which is the only place that has run the enhance hook.
        carry_verification,
    ))
}

/// Outcome of [`resolve_favicon`]: tells the caller which file landed at
/// `assets/<filename>` and lets it register the file in the build's hashes
/// manifest for stale-cleanup.
pub(super) struct ResolvedFavicon {
    pub filename: String,
    pub relative_path: String,
    pub content_hash: String,
    /// True when no user favicon was found and the moss-logo default was used.
    pub used_default: bool,
    /// The sizes of `assets/favicon-<size>.png` written beside the favicon:
    /// every size in `SIZES` for an SVG favicon, the sizes that fit a supplied
    /// PNG, or none. The pages link exactly these.
    pub raster_sizes: Vec<u32>,
    /// Whether `/favicon.ico` was written at the site root.
    pub root_ico: bool,
}

/// Registers the favicon PNGs and `/favicon.ico` that `resolve_favicon` wrote
/// in the build's manifest. Only the sizes it reports as written are registered.
fn register_favicon_files(
    output_dir: &Path,
    favicon: &ResolvedFavicon,
    pending: &mut PendingManifest,
) -> Result<(), String> {
    if favicon.root_ico {
        let bytes = fs::read(output_dir.join(crate::build::site_meta::favicon::ROOT_ICO)).map_err(|e| format!("Failed to read favicon.ico: {}", e))?;
        let sp = ServedPath::from_source(crate::build::site_meta::favicon::ROOT_ICO).map_err(|e| format!("Failed to construct favicon.ico path: {}", e))?;
        BuildContext::for_render(output_dir, pending)
            .emit(&sp, &bytes, HashBucket::Files)
            .map_err(|e| format!("Failed to emit favicon.ico: {}", e))?;
    }
    let sizes = &favicon.raster_sizes;
    // Site 2 (Pattern A): register each rasterized PNG in the manifest.
    // The actual bytes were written synchronously by `generate_favicons`;
    // re-hash via ctx.emit using SHA-256. Fall back to apply_message on
    // read error so stale cleanup still preserves the path.
    for &size in sizes {
        let rel = format!("assets/favicon-{}.png", size);
        let abs = output_dir.join(&rel);
        match fs::read(&abs) {
            Ok(bytes) => {
                let sp = ServedPath::from_source(&rel)
                    .map_err(|e| format!("Failed to construct favicon PNG path: {}", e))?;
                BuildContext::for_render(output_dir, pending)
                    .emit(&sp, &bytes, HashBucket::Files)
                    .map_err(|e| format!("Failed to emit favicon PNG: {}", e))?;
            }
            Err(e) => {
                log::info!("could not hash {}: {}", rel, e);
                pending.apply_message(rel, "favicon-png", HashBucket::Files, None);
            }
        }
    }
    Ok(())
}

/// Resolve the site's favicon: copy the user's `assets/favicon.{svg,png,ico}`
/// if present, otherwise write moss's default logo as `assets/favicon.svg`.
///
/// When the resolved favicon is an SVG (user-provided or moss default), also
/// rasterize PNG sizes 16/32/180 into the same `assets/` folder. A supplied
/// PNG gets the sizes that fit its shorter side, never upscaled; an ICO is
/// copied as before, since its decoder is not built in. The
/// 180px PNG doubles as the apple-touch-icon. The supplied file itself is
/// always copied unchanged and stays the primary icon.
///
/// Returns the filename (relative to `assets/`) for use by the template,
/// plus the relative path and content hash so the caller can register the
/// file in the build's hashes manifest.
pub(super) fn resolve_favicon(
    source_path: &Path,
    output_dir: &Path,
) -> Result<ResolvedFavicon, String> {
    let assets_dir = source_path.join("assets");
    let favicon_dest_dir = output_dir.join("assets");
    crate::build::io_utils::create_output_dir_all(&favicon_dest_dir)
        .map_err(|e| format!("Failed to create assets directory: {}", e))?;

    let user_favicon = crate::build::site_meta::favicon::own_icon_file(source_path).map(str::to_string);

    // Read it here, because an unreadable favicon must not fail the build.
    // This runs *before* the cloud gate is computed, so a hard error returns
    // Err from the whole pipeline and no gate event is emitted at all — the
    // user would get a build failure instead of the "waiting for cloud sync"
    // screen, over a few bytes of decoration. Both offline forms fall through
    // to the default; the supervisor's arrival detection rebuilds with the
    // real one.
    let user_favicon: Option<(String, Vec<u8>)> = user_favicon.and_then(|name| {
        let path = assets_dir.join(&name);
        let defer = |reason: &str| {
            crate::build::cloud_readiness::request_download(&path);
            crate::build::cli_output::log_note!("favicon {} is {} — using the default until it arrives", name, reason);
            None
        };
        if crate::build::icloud::is_evicted(&path) {
            return defer("still in the cloud");
        }
        match fs::read(&path) {
            Ok(bytes) => Some((name.clone(), bytes)),
            Err(e) if crate::build::icloud::is_offline_not_absent(&path, &e) => {
                defer("unreadable but not gone")
            }
            Err(e) => {
                log::warn!("favicon {} could not be read ({}) — using the default", name, e);
                None
            }
        }
    });

    // Both writes go through `io_utils`. The default-favicon
    // write below is the pipeline's FIRST output write, which is why an evicted
    // `.moss/build.nosync/` surfaced here first: it failed `EDEADLK`, the
    // `?` returned from the whole pipeline, and the cloud gate four hundred
    // lines below never got to speak. The read above already guarded that
    // hazard for the user's favicon; the write did not.
    let (filename, relative_path, content_hash, used_default) = if let Some((name, bytes)) = user_favicon {
        crate::build::io_utils::write_output_if_changed(&favicon_dest_dir.join(&name), &bytes)
            .map_err(|e| format!("Failed to write favicon: {}", e))?;
        let hash = compute_content_hash(&String::from_utf8_lossy(&bytes));
        let rel = format!("assets/{}", name);
        (name, rel, hash, false)
    } else {
        // The tab icon carries its own round ground, applied only in this
        // written copy — see `ground_default_favicon`'s doc comment for why.
        let grounded_favicon = crate::build::site_meta::favicon::ground_default_favicon(crate::build::page::shell::DEFAULT_FAVICON);
        crate::build::io_utils::write_output_if_changed(&favicon_dest_dir.join("favicon.svg"), grounded_favicon.as_bytes())
            .map_err(|e| format!("Failed to write default favicon: {}", e))?;
        let hash = compute_content_hash(&grounded_favicon);
        (
            "favicon.svg".to_string(),
            "assets/favicon.svg".to_string(),
            hash,
            true,
        )
    };

    // When the favicon we just wrote is an SVG, rasterize PNG sizes for legacy
    // browsers, the apple-touch-icon, and bundled-SPA `<link rel="icon">` tags.
    // Fail-open: if rasterization fails (bad SVG, OOM, etc.) we log a warning
    // and continue with just the SVG.
    // A supplied PNG is decoded (capped, by content) and resized into the same
    // sizes. An ICO is not decoded (its decoder is not built in), so it stays
    // as written above and links alone, as before. So does a PNG that does not
    // decode or is too small: that is not an error.
    let raster_sizes: Vec<u32> = if filename == "favicon.svg" {
        let svg_source = favicon_dest_dir.join("favicon.svg");
        match crate::build::site_meta::favicon::generate_favicons(
            &svg_source,
            &favicon_dest_dir,
        ) {
            Ok(sizes) => sizes,
            Err(e) => {
                log::info!(
                    "Failed to rasterize favicon PNGs: {}. Continuing with SVG only.",
                    e
                );
                Vec::new()
            }
        }
    } else if let Ok(img) = crate::build::media::decode::sniff_decode(&favicon_dest_dir.join(&filename)) {
        match crate::build::site_meta::favicon::generate_favicons_from_raster(&img, &favicon_dest_dir) {
            Ok(sizes) => sizes,
            Err(e) => {
                log::warn!(
                    "Failed to resize favicon {} into PNG sizes: {}. Continuing with the original only.",
                    filename,
                    e
                );
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    // A raster trio left by an earlier default-SVG build is not removed here:
    // the pages read `raster_sizes`, never the directory, so a leftover
    // file ships no `<link>` tag (2026-09-14), and the permitted
    // staging sweep removes it once no manifest names it.

    let root_ico = crate::build::site_meta::favicon::write_root_ico(&favicon_dest_dir.join(&filename), output_dir)
        .map_err(|e| format!("Failed to write favicon.ico: {}", e))?;

    Ok(ResolvedFavicon {
        filename,
        relative_path,
        content_hash,
        used_default,
        raster_sizes,
        root_ico,
    })
}

/// Each runs once, in the next build of its folder, after the render has read
/// every page and before any source hash is registered. Keyed by folder, not
/// thread-local: `run_pipeline` renders on the blocking pool.
#[cfg(test)]
pub(crate) static AFTER_THE_READS: std::sync::Mutex<Vec<(std::path::PathBuf, AfterTheReads)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
type AfterTheReads = Box<dyn FnOnce() + Send>;

#[cfg(test)]
fn after_the_reads(root: &std::path::Path) -> Option<AfterTheReads> {
    let mut hooks = AFTER_THE_READS.lock().unwrap_or_else(|e| e.into_inner());
    let at = hooks.iter().position(|(folder, _)| folder == root)?;
    Some(hooks.remove(at).1)
}

#[cfg(test)]
mod favicon_tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn no_user_favicon_writes_moss_logo() {
        let source = TempDir::new().expect("source tempdir");
        let output = TempDir::new().expect("output tempdir");
        // Source has no assets/favicon.* — simulate a fresh site.
        fs::create_dir_all(source.path().join("assets")).unwrap();

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert!(result.used_default, "should fall back to moss logo when no user favicon");
        assert_eq!(result.filename, "favicon.svg");

        let written = fs::read_to_string(output.path().join("assets/favicon.svg")).expect("read written");
        assert!(written.contains("<svg"), "moss logo should be SVG");
        // The favicon-emitted copy is DEFAULT_FAVICON on its round ground,
        // not the bare mark in the padded box every other consumer expects.
        // See `favicon::ground_default_favicon`.
        assert_eq!(
            written,
            crate::build::site_meta::favicon::ground_default_favicon(
                crate::build::page::shell::DEFAULT_FAVICON
            ),
            "fallback should write DEFAULT_FAVICON on its round ground, path data untouched"
        );
        assert_ne!(
            written,
            crate::build::page::shell::DEFAULT_FAVICON,
            "the emitted favicon must not carry the padded default viewBox verbatim"
        );
    }

    #[test]
    fn user_svg_favicon_takes_priority_over_moss_logo() {
        let source = TempDir::new().expect("source tempdir");
        let output = TempDir::new().expect("output tempdir");
        let assets = source.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        let user_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>"#;
        fs::write(assets.join("favicon.svg"), user_svg).unwrap();

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert!(!result.used_default, "user favicon should win over default");
        assert_eq!(result.filename, "favicon.svg");

        let written = fs::read_to_string(output.path().join("assets/favicon.svg")).expect("read");
        assert_eq!(written, user_svg, "should copy the user's favicon bytes verbatim");
    }

    #[test]
    fn user_png_favicon_takes_priority() {
        let source = TempDir::new().expect("source tempdir");
        let output = TempDir::new().expect("output tempdir");
        let assets = source.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        // Minimal PNG signature; content doesn't need to be a real image for this test.
        let user_png = b"\x89PNG\r\n\x1a\nfake-png-bytes";
        fs::write(assets.join("favicon.png"), user_png).unwrap();

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert!(!result.used_default);
        assert_eq!(result.filename, "favicon.png");
    }

    /// Writes a solid-colour PNG favicon of the given size into a fresh source
    /// tree and returns the tree (kept alive by the caller) and output dir.
    fn png_favicon_site(w: u32, h: u32) -> (TempDir, TempDir) {
        let source = TempDir::new().expect("source tempdir");
        let output = TempDir::new().expect("output tempdir");
        let assets = source.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
            .save(assets.join("favicon.png"))
            .unwrap();
        (source, output)
    }

    #[test]
    fn wide_png_favicon_gets_square_sizes_centred_on_transparent() {
        let (source, output) = png_favicon_site(240, 180);

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert_eq!(result.filename, "favicon.png", "the supplied PNG is still the primary icon");
        assert_eq!(result.raster_sizes, vec![16, 32, 180], "a 240x180 PNG has a 180 shorter side");
        for size in [16u32, 32, 180] {
            let path = output.path().join(format!("assets/favicon-{size}.png"));
            let img = image::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).to_rgba8();
            assert_eq!(img.dimensions(), (size, size), "{size}px output must be square");
            // 240x180 fits the square at full width, so the band is 3/4 of the
            // height, centred: transparent above and below, opaque across it.
            let band_h = size * 3 / 4;
            let top = (size - band_h) / 2;
            let bottom = top + band_h;
            if top > 0 {
                assert_eq!(img.get_pixel(size / 2, top - 1)[3], 0, "{size}px: row above the band must be transparent");
            }
            assert_eq!(img.get_pixel(size / 2, top)[3], 255, "{size}px: first band row must be opaque");
            assert_eq!(img.get_pixel(size / 2, bottom - 1)[3], 255, "{size}px: last band row must be opaque");
            if bottom < size {
                assert_eq!(img.get_pixel(size / 2, bottom)[3], 0, "{size}px: row below the band must be transparent");
            }
            assert_eq!(img.get_pixel(0, size / 2)[3], 255, "{size}px: the picture spans the full width");
        }
    }

    #[test]
    fn mid_size_png_favicon_gets_16_and_32_but_no_180() {
        let (source, output) = png_favicon_site(64, 64);

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert_eq!(result.raster_sizes, vec![16, 32], "a 64px source must not claim a 180px icon");
        assert!(output.path().join("assets/favicon-16.png").exists());
        assert!(output.path().join("assets/favicon-32.png").exists());
        assert!(!output.path().join("assets/favicon-180.png").exists(), "180 must not be upscaled from 64");
    }

    /// A 32-179px source writes 16 and 32 only. Registration must follow the
    /// sizes written: a hash for a 180 file that does not exist is a placeholder
    /// entry, and the build logs "could not hash" for every such size.
    #[test]
    fn manifest_registers_only_the_favicon_sizes_written() {
        let (source, output) = png_favicon_site(64, 64);
        let result = resolve_favicon(source.path(), output.path()).expect("resolve");
        let mut pending = PendingManifest::new(SiteHashes::default());

        register_favicon_files(output.path(), &result, &mut pending).expect("register");

        let files = pending.files();
        assert!(files.contains_key("assets/favicon-16.png"));
        assert!(files.contains_key("assets/favicon-32.png"));
        assert!(
            !files.contains_key("assets/favicon-180.png"),
            "a size that was not written must not get a manifest entry"
        );
    }

    // The next two pin behaviour that must not change: a source that is too
    // small, or that does not decode, is copied and linked alone, with no
    // error. They pass before and after the resize step exists.

    #[test]
    fn small_png_favicon_keeps_copy_only_behaviour() {
        let (source, output) = png_favicon_site(20, 20);

        let result = resolve_favicon(source.path(), output.path()).expect("resolve");

        assert_eq!(result.filename, "favicon.png");
        assert!(result.raster_sizes.is_empty());
        assert!(output.path().join("assets/favicon.png").exists());
        assert!(!output.path().join("assets/favicon-16.png").exists(), "a 20px source is too small for any size");
    }

    #[test]
    fn corrupt_png_favicon_is_copied_without_failing_the_build() {
        let source = TempDir::new().expect("source tempdir");
        let output = TempDir::new().expect("output tempdir");
        let assets = source.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("favicon.png"), b"\x89PNG\r\n\x1a\nnot really a png").unwrap();

        let result = resolve_favicon(source.path(), output.path()).expect("a corrupt favicon must not fail the build");

        assert_eq!(result.filename, "favicon.png");
        assert!(result.raster_sizes.is_empty());
        assert!(!output.path().join("assets/favicon-16.png").exists());
    }
}
