//! Snapshot Tests for moss Build Output
//!
//! These tests verify that moss build produces consistent, deterministic output.
//!
//! The suite lives in the repo that owns the pipeline, so a render change and
//! its fixture refresh land in one commit. Some fixture names (`basic-site`,
//! `media-site`, `hooks-site` at least) are also read by other test suites —
//! check before deleting any of them.
//!
//! ## Test Strategy
//! - **Full content comparison** for HTML files (with normalization)
//! - **Structure-only comparison** for assets (presence check)
//!
//! ## Running Tests
//! ```bash
//! cargo test -p moss-build --test snapshot_tests
//! ```
//!
//! ## Updating Snapshots
//! ```bash
//! SNAPSHOTS=overwrite cargo test -p moss-build --test snapshot_tests
//! ```
//!
//! ## Parallel-safety and determinism
//!
//! Each `run_snapshot_test` call copies its fixture input to a fresh
//! `$TMPDIR/moss_snapshot_test_<uuid>/` directory before building, so
//! concurrent tests cannot share `.moss/build.nosync/` state via the fixture
//! input path. Tests are safe to run with the default `--test-threads`
//! value (number of logical CPUs). Re-run
//! `SNAPSHOTS=overwrite cargo test -p moss-build --test snapshot_tests -- --test-threads=1`
//! after changing output-affecting code to bring the expected directory back
//! in sync.
//!
//! ### Env-var discipline
//!
//! A `[channels.email]` config in a fixture just adds the subscribe form +
//! email CSS to the output — no build path performs network fetches, so
//! snapshot tests stay deterministic and offline.

use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "it/copy_dir.rs"]
mod copy_dir;
use copy_dir::copy_dir_recursive;
use walkdir::WalkDir;

/// What moss writes as a site's favicon when the site has none of its own —
/// the same bytes `shell.rs` includes as `DEFAULT_FAVICON`, read through
/// moss-build's own public API (this test binary is part of the moss-build
/// crate, not a downstream consumer of it).
const MOSS_MARK: &str = moss_build::build::page::shell::DEFAULT_FAVICON;

/// Reconstruction of the desktop app's `moss::build_sync`
/// from moss-build's own public API, so this suite has no dependency on the
/// desktop crate. `cli_host_ports` is the exact headless host `moss-cli build`
/// uses in production — not a parallel build path invented for this test.
///
/// The one behavioral difference from the desktop wrapper: `HostStore::
/// run_vault_migrations` here is `CliStore`'s (migrates `.moss/config.toml` in
/// memory only), where the desktop wrapper's `AppStore` also rewrites the file
/// on disk. Every fixture's checked-in config is already current, so both
/// arms produce the same build output; this only matters for a fixture whose
/// config is intentionally stale (there is none in this suite today).
fn build_sync(folder_path: &str, auto_serve: bool) -> Result<String, String> {
    use moss_build::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    use moss_build::cli::host::cli_host_ports;
    use moss_build::vault_root::VaultRoot;

    let source = PathBuf::from(folder_path);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&source),
        progress: moss_build::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: auto_serve,
        host: cli_host_ports(folder_path),
        trigger: BuildTrigger::Full, reason: None,
        // Mirrors `build_sync`'s own doc comment on `PipelineConfig::
        // exits_after_build`: this process drops its runtime right after
        // `run_pipeline` returns, so link cards are fetched before render
        // rather than on a background task that would be killed first.
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
}

/// Get the project root directory (where Cargo.toml is)
fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Get the test fixtures directory
fn fixtures_dir() -> PathBuf {
    project_root().join("tests").join("fixtures").join("snapshot-sites")
}

/// Normalize HTML content for snapshot comparison.
/// Removes/redacts values that may change between runs:
/// - Timestamps
/// - Absolute paths
/// - Generated IDs
/// - Temp directory names (UUIDs)
fn normalize_html(content: &str) -> String {
    let mut normalized = content.to_string();

    // Remove/normalize any potential timestamp comments
    // Example: <!-- Generated: 2024-01-15 12:34:56 -->
    let timestamp_re = regex::Regex::new(r"<!-- Generated:.*?-->").unwrap();
    normalized = timestamp_re.replace_all(&normalized, "<!-- Generated: [TIMESTAMP] -->").to_string();

    // Normalize any absolute paths that might leak into output
    // Replace /Users/... or /home/... paths with [PATH]
    let path_re = regex::Regex::new(r#"(?:/Users|/home)/[^"'\s<>]+"#).unwrap();
    normalized = path_re.replace_all(&normalized, "[PATH]").to_string();

    // A folder-name title keeps its digit-dash-digit runs in no-break spans,
    // which cut the random directory name in pieces; join it first.
    let split_dir_re =
        regex::Regex::new(r#"moss_snapshot_test_(?:[a-f0-9-]|<span class="moss-nobreak">|</span>)+"#).unwrap();
    normalized = split_dir_re
        .replace_all(&normalized, |m: &regex::Captures| {
            m[0].replace(r#"<span class="moss-nobreak">"#, "").replace("</span>", "")
        })
        .to_string();

    // Normalize temp directory names (moss_snapshot_test_UUID pattern)
    // These appear in titles and site names
    let temp_dir_re = regex::Regex::new(r"moss_snapshot_test_[a-f0-9-]{36}").unwrap();
    normalized = temp_dir_re.replace_all(&normalized, "[TEST_DIR]").to_string();

    // Normalize the SPACE-form of the temp-dir name. When a fixture's homepage
    // has no `title:`, the site name falls back to the project folder name,
    // resolved through `moss_core::heading::filename_text`, which replaces the
    // `_`/`-` in `moss_snapshot_test_<uuid>` with spaces. This surfaces
    // as `<title>moss snapshot test <uuid-words></title>` on every page — a
    // per-run, non-deterministic value, redact it like the underscore form.
    let temp_dir_spaced_re =
        regex::Regex::new(r"moss snapshot test [a-f0-9]{8} [a-f0-9]{4} [a-f0-9]{4} [a-f0-9]{4} [a-f0-9]{12}")
            .unwrap();
    normalized = temp_dir_spaced_re
        .replace_all(&normalized, "[TEST_DIR]")
        .to_string();

    // Also normalize any other UUID-like patterns that might appear
    let uuid_re = regex::Regex::new(r"[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}").unwrap();
    normalized = uuid_re.replace_all(&normalized, "[UUID]").to_string();

    // Normalize LQIP (Low-Quality Image Placeholder) data URIs. The pure-Rust
    // image crate's JPEG encoder is not bit-identical across platforms when
    // downscaling produces sub-pixel rounding differences (macOS vs Linux).
    // The LQIP byte-for-byte content is not part of the user-facing contract;
    // its presence and shape are. Replace the base64 payload with a marker so
    // snapshots are platform-independent.
    let lqip_re = regex::Regex::new(r#"data:image/jpeg;base64,[A-Za-z0-9+/=]+"#).unwrap();
    normalized = lqip_re.replace_all(&normalized, "data:image/jpeg;base64,[LQIP]").to_string();

    // Strip auto-generated OG card meta tags. Card rendering uses resvg with
    // system fonts and silently falls back to no card on environments where
    // resvg can't resolve a font (Linux CI). The card's existence is not
    // part of the snapshot's user-facing contract; filenames in `_moss/og/`
    // are content-hashed and skipped via the file walker filter below.
    // Drop og:image, og:image:alt, og:image:width, og:image:height, twitter:card,
    // twitter:image, twitter:image:alt so HTML comparison ignores their absence.
    let og_meta_re = regex::Regex::new(
        r#"\s*<meta\s+(property|name)="(og:image(?::alt|:width|:height)?|twitter:card|twitter:image(?::alt)?)"[^>]*>\n?"#
    ).unwrap();
    normalized = og_meta_re.replace_all(&normalized, "\n").to_string();

    // Normalize the content-hashed OG-card filename wherever it survives the
    // meta-tag stripping above — notably the JSON-LD structured-data
    // `"image": "/_moss/og/<hash>.png"` field. The hash is derived from the
    // card's rendered content (which includes the site name); when the site
    // name falls back to the per-run temp-dir folder name (a title-less
    // homepage), the hash is non-deterministic across runs. Like the og:image
    // meta tags, the card's existence — not its hash — is the contract.
    let og_hash_re = regex::Regex::new(r#"/_moss/og/[a-f0-9]+\.png"#).unwrap();
    normalized = og_hash_re.replace_all(&normalized, "/_moss/og/[OG_HASH].png").to_string();

    // Strip staging/ preview annotation attributes so snapshot golden files
    // remain valid. staging/ carries data-source-line, data-source-fm,
    // data-source-file, data-source-none, and data-moss-preview for editor scroll-sync.
    // ship_phase strips them for deploy-ready output; normalize_html must
    // strip them too so snapshots are portable between staging/ and deploy.
    let anno_line_re = regex::Regex::new(r#" data-source-line="\d+""#).unwrap();
    normalized = anno_line_re.replace_all(&normalized, "").to_string();
    let anno_fm_re = regex::Regex::new(r#" data-source-fm="[^"]*""#).unwrap();
    normalized = anno_fm_re.replace_all(&normalized, "").to_string();
    let anno_file_re = regex::Regex::new(r#" data-source-file="[^"]*""#).unwrap();
    normalized = anno_file_re.replace_all(&normalized, "").to_string();
    let anno_none_re = regex::Regex::new(r#" data-source-none"#).unwrap();
    normalized = anno_none_re.replace_all(&normalized, "").to_string();
    let anno_preview_re = regex::Regex::new(r#" data-moss-preview"#).unwrap();
    normalized = anno_preview_re.replace_all(&normalized, "").to_string();
    let anno_range_re = regex::Regex::new(r#" data-source-range="[^"]*""#).unwrap();
    normalized = anno_range_re.replace_all(&normalized, "").to_string();

    // Normalize dates in format "YYYY · M · D" or "YYYY · M" (used in article listings)
    // This ensures tests don't fail when run on different dates
    let date_full_re = regex::Regex::new(r"\d{4} · \d{1,2} · \d{1,2}").unwrap();
    normalized = date_full_re.replace_all(&normalized, "[DATE]").to_string();

    let date_month_re = regex::Regex::new(r"\d{4} · \d{1,2}").unwrap();
    normalized = date_month_re.replace_all(&normalized, "[DATE]").to_string();

    // Normalize an article's own date line, which `format_article_date`
    // renders in the site's language rather than the numeric "YYYY · M · D"
    // form above (still used, unchanged, by a listing card's compact date —
    // the two regexes just above this one). English: "Month D, YYYY" /
    // "Month YYYY"; Chinese (zh-hans/zh-hant): "YYYY年M月D日" / "YYYY年M月". The
    // day-inclusive pattern runs first so the month-only one can't leave a
    // stray "日" behind.
    let month_names = "January|February|March|April|May|June|July|August|September|October|November|December";
    let date_en_full_re =
        regex::Regex::new(&format!(r"(?:{month_names}) \d{{1,2}}, \d{{4}}")).unwrap();
    normalized = date_en_full_re.replace_all(&normalized, "[DATE]").to_string();
    let date_en_month_re = regex::Regex::new(&format!(r"(?:{month_names}) \d{{4}}")).unwrap();
    normalized = date_en_month_re.replace_all(&normalized, "[DATE]").to_string();
    let date_zh_full_re = regex::Regex::new(r"\d{4}年\d{1,2}月\d{1,2}日").unwrap();
    normalized = date_zh_full_re.replace_all(&normalized, "[DATE]").to_string();
    let date_zh_month_re = regex::Regex::new(r"\d{4}年\d{1,2}月").unwrap();
    normalized = date_zh_month_re.replace_all(&normalized, "[DATE]").to_string();

    // Normalize year headings in article listings (e.g., <h2>2025</h2>)
    let year_heading_re = regex::Regex::new(r"<h2>(20\d{2})</h2>").unwrap();
    normalized = year_heading_re.replace_all(&normalized, "<h2>[YEAR]</h2>").to_string();

    // Sort moss-card elements to handle filesystem ordering differences between macOS/Linux
    // Extract all moss-card elements, sort them, and replace the section
    let article_item_re = regex::Regex::new(r#"<p class="moss-card"><a href="[^"]+"><span class="date">\[DATE\]</span><span class="title">[^<]+</span></a></p>"#).unwrap();
    let mut article_items: Vec<&str> = article_item_re.find_iter(&normalized).map(|m| m.as_str()).collect();
    if article_items.len() > 1 {
        article_items.sort();
        // Replace all article items with sorted versions
        let sorted_items = article_items.join("\n");
        // Find the section containing article items and replace
        let section_re = regex::Regex::new(r#"(<section class="moss-cards-minimal-year-group minimal">\s*<h2>\[YEAR\]</h2>\s*)(<p class="moss-card">.*?</p>\s*)+"#).unwrap();
        if let Some(cap) = section_re.find(&normalized) {
            let section_start = cap.as_str();
            if let Some(prefix_match) = regex::Regex::new(r#"<section class="moss-cards-minimal-year-group minimal">\s*<h2>\[YEAR\]</h2>\s*"#).unwrap().find(section_start) {
                let new_section = format!("{}{}\n", prefix_match.as_str(), sorted_items);
                normalized = section_re.replace(&normalized, new_section.as_str()).to_string();
            }
        }
    }

    normalized
}

/// Paths whose presence depends on the build environment (font availability,
/// image-encoding determinism) and shouldn't gate the snapshot diff.
///
/// `_moss/og/<hash>.png` — auto-generated OG cards. resvg silently falls back
/// to no card on environments where it can't resolve a font, so Linux CI may
/// emit no PNGs while macOS local emits several. The og:image meta tags that
/// reference these are stripped in normalize_html so HTML comparison is
/// platform-independent too.
fn is_platform_variant_path(rel: &Path) -> bool {
    // `rel` may carry OS separators (backslash on Windows); normalize to `/`
    // before the prefix check or the og-card filter silently fails on Windows
    // and the PNGs leak into the comparison.
    let s = moss_core::slug::normalize_separators(&rel.to_string_lossy());
    s.starts_with("_moss/og/") && s.ends_with(".png")
}

/// Compare two directories for snapshot testing.
/// Returns a list of differences found.
/// Text artifacts whose content `compare_directories` checks.
///
/// Until 2026-08-04 this was `html` and `css` only, and everything else
/// was presence-checked but never read. Artifacts with a stable filename rotted
/// where no test could see it — a QR SVG drifted across two regenerations with
/// no QR source change, no dependency change and no URL change anywhere in the
/// tree. (Content-hashed names like `theme.<hash>.js` were already caught, but
/// by the "Missing file" arm, not by content.)
///
/// Deliberately a list of *text* formats rather than "everything that is not an
/// image": a new binary format should have to opt in here after someone has
/// thought about whether its bytes are reproducible, rather than silently
/// joining the compared set and going red on an unrelated dependency bump.
///
/// Raster images (png/jpg/jpeg/webp) stay presence-only ON PURPOSE. Their bytes
/// come out of an encoder and can legitimately differ between libwebp /
/// image-crate versions and between platforms, so comparing them would turn a
/// routine dependency bump into a red release gate on someone else's machine.
/// The HTML that references them already asserts their dimensions and srcset
/// rungs. Pixel-level regressions want a perceptual diff, not this function.
fn is_content_compared(extension: &str) -> bool {
    matches!(
        extension,
        "html" | "css" | "js" | "svg" | "txt" | "json" | "xml"
    )
}

/// Build the "First diff at char N: ..." debug suffix `compare_directories`
/// appends when two content-compared files differ. Pulled out on its own so
/// the char/byte-index handling can be pinned by a unit test independent of
/// running a full fixture build.
fn diff_preview(expected: &str, actual: &str) -> String {
    // Find first difference position for debugging
    let first_diff = expected
        .chars()
        .zip(actual.chars())
        .enumerate()
        .find(|(_, (a, b))| a != b)
        .map(|(i, _)| i);

    if let Some(pos) = first_diff {
        // `pos` is a CHAR index (from `.chars().enumerate()` above), so the
        // window bounds below must stay in char indices too — slicing a
        // `str` on a byte offset derived from a char count only happens to
        // work when every character is one byte.
        let start = pos.saturating_sub(20);
        let end = pos + 50;
        format!(
            "\n  First diff at char {}: expected '{}' vs actual '{}'",
            pos,
            char_window(expected, start, end),
            char_window(actual, start, end)
        )
    } else if expected.len() != actual.len() {
        format!("\n  Length differs: {} vs {}", expected.len(), actual.len())
    } else {
        String::new()
    }
}

/// The substring of `s` covering char indices `[start_char, end_char)`,
/// clamped to `s`'s length. Indexes by chars rather than bytes so the result
/// always falls on a char boundary, however many bytes each character takes.
fn char_window(s: &str, start_char: usize, end_char: usize) -> &str {
    let at = |n| s.char_indices().nth(n).map(|(b, _)| b).unwrap_or(s.len());
    &s[at(start_char)..at(end_char)]
}

fn compare_directories(actual: &Path, expected: &Path) -> Vec<String> {
    let mut diffs = Vec::new();

    // Collect all files in expected directory. Key each relative path on its
    // `/`-form string so set membership is separator-agnostic — on Windows
    // WalkDir yields backslash paths that would otherwise never equal the
    // `/`-form expected manifest.
    let expected_files: Vec<String> = WalkDir::new(expected)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(expected).unwrap().to_path_buf())
        .filter(|p| !is_platform_variant_path(p))
        .map(|p| moss_core::slug::normalize_separators(&p.to_string_lossy()))
        .collect();

    // Collect all files in actual directory
    let actual_files: Vec<String> = WalkDir::new(actual)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(actual).unwrap().to_path_buf())
        .filter(|p| !is_platform_variant_path(p))
        .map(|p| moss_core::slug::normalize_separators(&p.to_string_lossy()))
        .collect();

    // Check for missing files (in expected but not in actual)
    for expected_file in &expected_files {
        // `expected_file` is a `/`-form relative string; `Path::join` accepts
        // `/`-separated input on Windows, so `.exists()` resolves correctly.
        let actual_path = actual.join(expected_file);
        if !actual_path.exists() {
            diffs.push(format!("Missing file: {}", expected_file));
            continue;
        }

        // Compare file contents for HTML files
        let extension = Path::new(expected_file)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if is_content_compared(extension) {
            let expected_content = fs::read_to_string(expected.join(expected_file))
                .unwrap_or_else(|_| String::new());
            let actual_content = fs::read_to_string(&actual_path)
                .unwrap_or_else(|_| String::new());

            let normalized_expected = normalize_html(&expected_content);
            let normalized_actual = normalize_html(&actual_content);

            if normalized_expected != normalized_actual {
                let diff_info = diff_preview(&normalized_expected, &normalized_actual);

                diffs.push(format!(
                    "Content differs: {}\n  Expected ({} chars): {}...\n  Actual ({} chars): {}...{}",
                    expected_file,
                    normalized_expected.len(),
                    &normalized_expected.chars().take(100).collect::<String>(),
                    normalized_actual.len(),
                    &normalized_actual.chars().take(100).collect::<String>(),
                    diff_info
                ));
            }
        }
        // Everything else is presence-only — see
        // `is_content_compared` for why that is deliberate.
    }

    // Check for extra files (in actual but not in expected)
    for actual_file in &actual_files {
        if !expected_files.contains(actual_file) {
            diffs.push(format!("Extra file: {}", actual_file));
        }
    }

    diffs
}

/// Update expected snapshots with actual output.
/// Only run when SNAPSHOTS=overwrite is set.
fn update_snapshots(actual: &Path, expected: &Path) -> std::io::Result<()> {
    // Remove existing expected directory
    if expected.exists() {
        fs::remove_dir_all(expected)?;
    }

    // Write the SAME normalized form that `compare_directories` compares.
    copy_dir_normalized(actual, expected)?;

    Ok(())
}

/// Copy `src` to `dst` as the snapshot's stored form: the same normalization
/// `compare_directories` applies, and the same exclusions its walker applies.
///
/// Why this is not a plain `copy_dir_recursive`: comparison normalizes BOTH
/// sides and skips platform-variant paths entirely, so per-run values —
/// temp-dir UUIDs, absolute paths, LQIP base64, OG card bytes — are invisible
/// to it. Storing them raw therefore costs nothing at compare time and no test
/// can ever fail because of them, which is exactly why they accumulated: every
/// `SNAPSHOTS=overwrite` rewrote them with fresh per-run garbage and produced a
/// huge diff that had nothing to do with the change under review. Writing the
/// compared form makes a regen's diff mean something.
///
/// Two rules, both mirroring the compare side rather than inventing a second
/// policy:
///
///   - `is_platform_variant_path` files are NOT written. `_moss/og/<hash>.png`
///     is the case that matters: resvg's output is not byte-stable and the
///     filename is a content hash of it, so every regen replaced ~18 PNGs per
///     fixture that the walker then skipped. The card's existence, not its
///     bytes, is the contract.
///   - A content-compared file is stored normalized. Every other file is
///     stored empty: the comparison checks only that it exists, so its
///     presence is its whole stored form. Storing its bytes let encoder
///     output that is not reproducible under load (HLS segments from x264's
///     frame-threaded rate control, re-encoded images) rewrite the fixture on
///     every regen with nothing changed.
///
/// This does NOT apply to `copy_dir_recursive`'s other caller, which stages a
/// fixture's `input/` into the temp build dir — that side is the build's
/// source and must stay byte-exact.
fn copy_dir_normalized(src: &Path, dst: &Path) -> std::io::Result<()> {
    copy_dir_normalized_rel(src, dst, Path::new(""))
}

fn copy_dir_normalized_rel(src: &Path, dst: &Path, rel: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let child_rel = rel.join(entry.file_name());
        let dst_path = dst.join(entry.file_name());

        if path.is_dir() {
            copy_dir_normalized_rel(&path, &dst_path, &child_rel)?;
            continue;
        }
        if is_platform_variant_path(&child_rel) {
            continue;
        }
        let extension = child_rel.extension().and_then(|e| e.to_str()).unwrap_or("");
        if is_content_compared(extension) {
            fs::write(&dst_path, normalize_html(&fs::read_to_string(&path)?))?;
        } else {
            fs::write(&dst_path, b"")?;
        }
    }
    Ok(())
}

#[test]
fn presence_only_files_store_the_same_form_whatever_their_bytes() {
    let stored = |segment: &[u8]| {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::create_dir_all(src.path().join("clip.hls")).unwrap();
        fs::write(src.path().join("clip.hls/seg-1.m4s"), segment).unwrap();
        // The playlist is text but carries the measured bitrate, so it varies too.
        fs::write(src.path().join("clip.hls/master.m3u8"), segment).unwrap();
        fs::write(src.path().join("index.html"), "<p>kept</p>").unwrap();
        copy_dir_normalized(src.path(), &dst.path().join("expected")).unwrap();
        let read = |rel: &str| fs::read(dst.path().join("expected").join(rel)).unwrap();
        (read("clip.hls/seg-1.m4s"), read("clip.hls/master.m3u8"), read("index.html"))
    };
    let (segment, playlist, page) = stored(b"one run's encoder output");
    assert_eq!((segment, playlist), (Vec::new(), Vec::new()));
    assert_eq!(page, b"<p>kept</p>");
    assert_eq!(stored(b"one run's encoder output"), stored(b"another run's"));
}

/// `copy_dir_normalized` stores normalized text, and `compare_directories` then
/// normalizes it AGAIN before comparing. That is only sound if normalization is
/// idempotent — otherwise a stored fixture would drift a second time on read and
/// every regen would still churn, which is the bug the normalizing copy exists to
/// fix. This pins the property for each redaction rule.
#[test]
fn normalize_html_is_idempotent() {
    let raw = concat!(
        "<!-- Generated: 2026-07-28 12:00:00 -->\n",
        "<title>moss snapshot test 3f2a1b0c 4d5e 6f70 8192 a3b4c5d6e7f8</title>\n",
        "<p>/Users/someone/repo/moss/fixture.md</p>\n",
        "<p>moss_snapshot_test_3f2a1b0c-4d5e-6f70-8192-a3b4c5d6e7f8</p>\n",
        "<p>bare uuid 0e1d2c3b-4a59-6879-8a9b-0c1d2e3f4a5b</p>\n",
        "<img src=\"data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQ==\">\n",
        "<meta property=\"og:image\" content=\"https://example.com/card.png\">\n",
        "<meta name=\"twitter:card\" content=\"summary_large_image\">\n",
    );

    let once = normalize_html(raw);
    let twice = normalize_html(&once);
    assert_eq!(
        once, twice,
        "normalize_html must be a fixed point after one pass — a rule that re-matches its own \
         output would make every SNAPSHOTS=overwrite churn again"
    );

    // And it must actually have redacted, or the assertion above is vacuous.
    for leaked in [
        "2026-07-28 12:00:00",
        "/Users/someone",
        "moss_snapshot_test_3f2a1b0c",
        "0e1d2c3b-4a59-6879-8a9b-0c1d2e3f4a5b",
        "/9j/4AAQSkZJRgABAQAAAQ==",
        "og:image",
        "twitter:card",
    ] {
        assert!(!once.contains(leaked), "{leaked:?} survived normalization");
    }
}

/// `diff_preview`'s `pos` comes from `.chars().enumerate()`, so it counts
/// characters, not bytes. Slicing `expected[start..end]` with that count used
/// directly as a byte offset is only safe by coincidence — it breaks as soon
/// as a multi-byte character sits before the difference and pushes the char
/// count away from the byte count. This pins the fixed, char-boundary-safe
/// behavior with invented CJK text: 30 three-byte filler characters place the
/// difference at char 31, so the naive `pos - 20 == 11` byte offset used to
/// land mid-character and panic.
#[test]
fn diff_preview_handles_difference_after_multibyte_prefix() {
    let filler = "測".repeat(30);
    let expected = format!("{filler}第一段。tail");
    let actual = format!("{filler}第二段。tail");

    let preview = diff_preview(&expected, &actual);

    assert!(
        preview.contains("First diff at char 31"),
        "unexpected preview: {preview}"
    );
    assert!(preview.contains('一'), "unexpected preview: {preview}");
    assert!(preview.contains('二'), "unexpected preview: {preview}");
}

/// Removes a scratch build directory when dropped.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Build a copy of a fixture's input in a scratch directory, returning the
/// directory's guard and the build output.
fn build_fixture(fixture_name: &str) -> (Cleanup, PathBuf) {
    let input_dir = fixtures_dir().join(fixture_name).join("input");
    let temp_dir = std::env::temp_dir().join(format!("moss_snapshot_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");
    let cleanup = Cleanup(temp_dir.clone());
    copy_dir_recursive(&input_dir, &temp_dir).expect("Failed to copy input files");
    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed for {}: {:?}", fixture_name, result);
    (cleanup, MossPaths::new(&temp_dir).staging_dir())
}

/// Run a snapshot test for a given fixture.
fn run_snapshot_test(fixture_name: &str) {
    let fixture_dir = fixtures_dir().join(fixture_name);
    let input_dir = fixture_dir.join("input");
    let expected_dir = fixture_dir.join("expected");

    // Skip if input doesn't exist
    if !input_dir.exists() {
        eprintln!("Skipping {}: input directory not found", fixture_name);
        return;
    }

    let (_cleanup, output_dir) = build_fixture(fixture_name);

    // Check if we should update snapshots
    let should_update = std::env::var("SNAPSHOTS").map(|v| v == "overwrite").unwrap_or(false);

    if should_update {
        update_snapshots(&output_dir, &expected_dir)
            .expect("Failed to update snapshots");
        println!("Updated snapshots for: {}", fixture_name);
    } else if expected_dir.exists() {
        // Compare with expected
        let diffs = compare_directories(&output_dir, &expected_dir);

        if !diffs.is_empty() {
            panic!(
                "Snapshot mismatch for {}:\n{}",
                fixture_name,
                diffs.join("\n")
            );
        }
    } else {
        panic!(
            "No expected snapshots found for {}. Run with SNAPSHOTS=overwrite to generate.",
            fixture_name
        );
    }
}

// =============================================================================
// Snapshot Tests
// =============================================================================

// Two fixture sites are not included here yet.

#[test]
fn snapshot_basic_site() {
    run_snapshot_test("basic-site");
}

#[test]
fn snapshot_cascade_sort_site() {
    run_snapshot_test("cascade-sort-site");
}

#[test]
fn snapshot_collection_site() {
    run_snapshot_test("collection-site");
}

#[test]
fn snapshot_empty_site() {
    run_snapshot_test("empty-site");
}

/// One declared term kind over three frontmatter fields — the only fixture
/// where a term page's listing is split into per-field sections, and the
/// only witness that `moss-term-role` is emitted at all (the contract
/// table's sync test does not scan this crate).
#[test]
fn snapshot_term_kinds_site() {
    run_snapshot_test("term-kinds-site");
}

/// The places build slice: a declared place-typed kind, a `.moss/places.toml`
/// gazetteer with a two-level parent chain (a country with no gazetteer row
/// of its own), a claimed and a generated place page, and the automatic
/// place line. Only a whole-build snapshot can see the roll-up's generated
/// ancestor page, the breadcrumb/children markup, and that no coordinate
/// digit ever reaches rendered output.
#[test]
fn snapshot_places_site() {
    run_snapshot_test("places-site");
}

/// `[map.layers.<name>]`: `layers.json`, the explorer's `data-layers`
/// attribute and the empty credit line on every map figure. Sites without
/// layers are covered byte for byte by every other fixture.
#[test]
fn snapshot_map_layers_site() {
    run_snapshot_test("map-layers-site");
}

/// A historical layer drawn from a real cropped plate: tiles, the tile index
/// with the plate's footprint, the derived credit and the notice section.
#[test]
fn snapshot_map_layers_plate_site() {
    run_snapshot_test("map-layers-plate-site");
}

/// `route: true` over four stops, two of them (Harbor / Harbor Overlook)
/// resolved to the identical coordinate so the badge-offset rule actually
/// fires, plus one region-precision stop (Inland Reach) for the hollow
/// badge — a whole-build snapshot is the only layer that can see the
/// dashed line, the numbered badges, and the globe inset's thin line
/// together, byte for byte.
#[test]
fn snapshot_places_route_site() {
    run_snapshot_test("places-route-site");
}

/// The places explorer's world/tile SVGs (`place_map::emit_world_svg`/
/// `emit_tile_svg`, emitted by `emit::place_map_assets`) land under one
/// `_moss/map.<hash>/` directory — exactly one, since for a given pack and
/// generator version the hash is a function of `tiles.json` (the
/// gazetteer's cells and the fit they were chosen for), not of page content
/// (see `place_map_assets::assets_hash`'s own tests for the gazetteer half
/// of that claim). Their brotli-q11 size is page weight
/// the explorer's later task will actually serve, so it is pinned here the
/// same way `svg.rs`'s own `the_world_map_stays_under_its_inline_budget`
/// pins the places-root aggregate map: measured at landing (this commit)
/// and allowed only to shrink without a reviewed reason for growth.
///
/// On the `places-site` fixture, world.svg stays under 96 KiB, the
/// aggregate map's own budget, since the two emitters share a rendering
/// body. The fixture's Kansai-region places need their 3x3 neighbourhood
/// plus the cells under their opening view: 15 tiles, 160,852 brotli bytes
/// (ceiling 512 KiB). `tiles.json` lists exactly the tiles emitted, plus
/// `k`, so the explorer knows which cells exist without probing and cannot
/// disagree with the build about the scale it rendered them at.
#[test]
fn place_map_explorer_assets_land_in_one_hashed_directory_within_budget() {
    use std::io::Write;

    const WORLD_SVG_BROTLI_CEILING: usize = 96 * 1024;
    const TILES_BROTLI_CEILING: usize = 512 * 1024;

    let (_cleanup, output) = build_fixture("places-site");
    let moss_dir = output.join("_moss");
    let map_dirs: Vec<PathBuf> = fs::read_dir(&moss_dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("map."))
        .map(|entry| entry.path())
        .collect();
    assert_eq!(map_dirs.len(), 1, "expected exactly one place-map assets directory: {map_dirs:?}");
    let map_dir = &map_dirs[0];

    let brotli_len = |bytes: &[u8]| -> usize {
        let mut compressor = brotli::CompressorWriter::new(Vec::new(), 4096, 11, 22);
        compressor.write_all(bytes).unwrap();
        compressor.into_inner().len()
    };

    let world_bytes = fs::read(map_dir.join("world.svg")).expect("world.svg must be emitted");
    let world_brotli = brotli_len(&world_bytes);
    assert!(
        world_brotli <= WORLD_SVG_BROTLI_CEILING,
        "world.svg grew to {world_brotli} brotli bytes, over the {WORLD_SVG_BROTLI_CEILING} ceiling"
    );

    let mut tile_count = 0usize;
    let mut tiles_brotli_total = 0usize;
    for entry in fs::read_dir(map_dir).unwrap().filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("tile-") {
            continue;
        }
        tile_count += 1;
        tiles_brotli_total += brotli_len(&fs::read(entry.path()).unwrap());
    }
    assert!(tile_count > 0, "expected at least one tile SVG");
    assert!(
        tile_count <= 15,
        "expected the Kansai neighbourhood and its opening view's cells, not the whole pack: {tile_count} tiles"
    );
    assert!(
        tiles_brotli_total <= TILES_BROTLI_CEILING,
        "{tile_count} tiles total {tiles_brotli_total} brotli bytes, over the {TILES_BROTLI_CEILING} ceiling"
    );

    #[derive(serde::Deserialize)]
    struct TileIndex {
        k: f64,
        columns: u32,
        rows: u32,
        cells: Vec<(i16, i16)>,
    }
    let index: TileIndex =
        serde_json::from_slice(&fs::read(map_dir.join("tiles.json")).expect("tiles.json must be emitted"))
            .expect("tiles.json must be {k, columns, rows, cells}");
    assert_eq!(index.cells.len(), tile_count, "tiles.json must list exactly the tiles actually emitted");
    assert_eq!(index.k, 44.0, "tiles.json's k must match the build's own TILE_K");
    assert_eq!((index.columns, index.rows), (36, 18), "tiles.json's grid must match the build's own tile grid");
}

/// The places root and a parent place's listing mark every place their
/// pages name, each once and by its own precision: Kyoto (city) with a
/// dot, and Nara, whose invalid precision falls back to country, with a
/// soft fade, drawn first so it never covers a dot. Osaka has no
/// longitude, so it is listed but not marked.
#[test]
fn place_listing_maps_mark_their_member_places() {
    let (_cleanup, output) = build_fixture("places-site");
    let markers = |page: &str| -> Vec<String> {
        let html = fs::read_to_string(output.join(page)).unwrap();
        let layer = &html[html.find("data-map-layer=\"marker\"").unwrap_or_else(|| panic!("{page} has no map"))..];
        let layer = &layer[..layer[1..].find("data-map-layer").unwrap_or(layer.len() - 1)];
        layer
            .match_indices("data-map-marker=\"")
            .map(|(index, _)| layer[index + 17..].split('"').next().unwrap().to_string())
            .collect()
    };
    assert_eq!(markers("places/index.html"), ["places/nara", "places/kyoto-city"]);
    assert_eq!(markers("places/japan/index.html"), ["places/kyoto-city"]);
}

/// `input/places/index.md` is a real page at the "places" namespace root —
/// the fixture's own intro prose, not the synthetic root `blocking.rs`
/// generates when no such file exists. A real index at a term namespace
/// root used to win outright: the synthetic root was skipped and the term
/// map went with it, because the splice in `render/html.rs` only fired for
/// a claimed term page, never for the unclaimed root itself. The fix keeps
/// both — the page's own intro, and the map below it.
#[test]
fn real_index_at_a_place_namespace_root_keeps_its_own_map() {
    let (_cleanup, output) = build_fixture("places-site");
    let html = fs::read_to_string(output.join("places/index.html")).unwrap();
    assert!(
        html.contains("Every place this site names, gathered on one map."),
        "the real places/index.md's own intro must still render: {html}"
    );
    assert!(
        html.contains("moss-place-map"),
        "a real folder index at a place namespace root must still get the term map: {html}"
    );
}

/// Place maps may use gazetteer coordinates for rendering, but should not
/// expose the raw coordinate values in generated text assets.
#[test]
fn places_site_output_does_not_leak_raw_coordinates() {
    let expected_dir = fixtures_dir().join("places-site").join("expected");
    for entry in WalkDir::new(&expected_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path()) else { continue }; // binary asset (favicon, js bundle)
        for needle in ["35.0116", "135.7681", "34.6937", "34.6851", "135.8048"] {
            assert!(
                !text.contains(needle),
                "{} contains a raw gazetteer coordinate digit sequence ({needle})",
                entry.path().display()
            );
        }
    }
}

/// Builds an independent copy of the `places-site` fixture, optionally
/// mutating its input first, and returns the `_moss/places.<hash>.json`
/// filename's hash segment.
fn places_json_hash(mutate: impl FnOnce(&Path)) -> String {
    let input_dir = fixtures_dir().join("places-site").join("input");
    let temp_dir = std::env::temp_dir().join(format!("moss_places_hash_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");
    let _cleanup = Cleanup(temp_dir.clone());
    copy_dir_recursive(&input_dir, &temp_dir).expect("Failed to copy input files");
    mutate(&temp_dir);

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let moss_dir = MossPaths::new(&temp_dir).staging_dir().join("_moss");
    fs::read_dir(&moss_dir)
        .expect("_moss dir must exist")
        .flatten()
        .find_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix("places.").and_then(|rest| rest.strip_suffix(".json")).map(str::to_string)
        })
        .expect("_moss/places.<hash>.json must exist")
}

/// The real-build counterpart to `places_data`'s own
/// `an_unrelated_page_edit_never_moves_the_output` and
/// `a_places_toml_edit_that_moves_a_resolved_coordinate_changes_the_output`
/// unit tests, which exercise `emit_places_data` directly on a hand-built
/// document slice. Only a real build can see whether the hash the two
/// pipeline call sites actually write — `places_data::emit`'s own output —
/// tracks the same contract end to end, through real markdown parsing and
/// gazetteer loading rather than fixture `ParsedDocument`/`Gazetteer` values
/// built by hand.
#[test]
fn places_json_hash_tracks_resolved_coordinates_not_unrelated_edits() {
    let before = places_json_hash(|_| {});

    // `index.md` is the home page and carries no `location:` of its own —
    // editing it must never move the hash.
    let after_unrelated_edit = places_json_hash(|dir| {
        let index = dir.join("index.md");
        let mut content = fs::read_to_string(&index).unwrap();
        content.push_str("\n\nAn unrelated sentence, added after the baseline build.\n");
        fs::write(&index, content).unwrap();
    });
    assert_eq!(
        before, after_unrelated_edit,
        "editing a page with no location must never move the places.json hash"
    );

    // Moving Kyoto's resolved coordinate must move the hash.
    let after_coordinate_move = places_json_hash(|dir| {
        let places_toml = dir.join(".moss/places.toml");
        let content = fs::read_to_string(&places_toml).unwrap();
        let moved = content.replace("lat = 35.0116\nlng = 135.7681", "lat = 36.0\nlng = 136.0");
        assert_ne!(content, moved, "fixture's places.toml no longer has Kyoto's expected lat/lng — update this test");
        fs::write(&places_toml, moved).unwrap();
    });
    assert_ne!(
        before, after_coordinate_move,
        "moving a resolved place's coordinate must move the places.json hash"
    );
}

/// A site with no home file at the root, and image directories the
/// `[editor].attachment_folder` setting names as storage.
///
/// Two things only a whole-build snapshot can see: the synthesized-homepage
/// arm of `html.rs` (no other fixture reaches it with actual content), and
/// that no `index.html` is emitted under any `assets/` directory while every
/// image variant beneath one still is.
#[test]
fn snapshot_no_home_site() {
    run_snapshot_test("no-home-site");
}

#[test]
fn snapshot_slugged_cover_site() {
    run_snapshot_test("slugged-cover-site");
}

#[test]
fn snapshot_multilingual_site() {
    run_snapshot_test("multilingual-site");
}

#[test]
fn snapshot_customization_site() {
    run_snapshot_test("customization-site");
}

// Pre-existing fixture directories that were never registered as snapshot
// tests. Registering them here so the next snapshot regeneration also
// refreshes their `expected/` output. CI now diffs them on every run.
#[test]
fn snapshot_callouts_site() { run_snapshot_test("callouts-site"); }
#[test]
fn snapshot_diagrams_site() { run_snapshot_test("diagrams-site"); }
#[test]
fn snapshot_catalog_site() { run_snapshot_test("catalog-site"); }
#[test]
fn snapshot_folder_note_site() { run_snapshot_test("folder-note-site"); }
#[test]
fn snapshot_hooks_site() { run_snapshot_test("hooks-site"); }
#[test]
fn snapshot_forms_site() { run_snapshot_test("forms-site"); }
#[test]
fn snapshot_immersive_site() { run_snapshot_test("immersive-site"); }
#[test]
fn snapshot_media_site() { run_snapshot_test("media-site"); }
#[test]
fn snapshot_navigation_site() { run_snapshot_test("navigation-site"); }
#[test]
fn snapshot_reading_controls_site() { run_snapshot_test("reading-controls-site"); }
#[test]
fn snapshot_slots_site() { run_snapshot_test("slots-site"); }
#[test]
fn snapshot_structure_site() { run_snapshot_test("structure-site"); }
/// A video embed alone in its paragraph, and one sharing its paragraph with
/// a caption — pins `<video>` end to end for both, so a regression that
/// falls the mid-paragraph one back to `<img>` shows here, not just in
/// moss-core's own unit tests.
#[test]
fn snapshot_video_embed_site() { run_snapshot_test("video-embed-site"); }
#[test]
fn snapshot_bilingual_lang_tree_site() { run_snapshot_test("bilingual-lang-tree-site"); }
/// A page's `slot: footer-left` beats `footer.md`, and a language tree with no
/// footer of its own takes the site's.
#[test]
fn snapshot_footer_fill_site() { run_snapshot_test("footer-fill-site"); }

/// `data-page="home"` on `<body>` used to carry only the SITE-default
/// locale's home (`index.html`) — the "is this doc A home" check that feeds
/// it compared `url_path` against the bare literal `"index.html"`, which a
/// language root like `zh-hans/index.html` can never equal. A theme's
/// `[data-page="home"]` rule (listed by `moss describe --json`'s
/// `scope_attributes`) silently never matched on any non-default locale.
#[test]
fn every_locale_home_carries_data_page_home() {
    let (_cleanup, output_dir) = build_fixture("bilingual-lang-tree-site");
    let en_home = fs::read_to_string(output_dir.join("index.html")).expect("en home built");
    let zh_home = fs::read_to_string(output_dir.join("zh-hans/index.html")).expect("zh-hans home built");
    let zh_about =
        fs::read_to_string(output_dir.join("zh-hans/about/index.html")).expect("zh-hans non-home built");
    assert!(
        en_home.contains(r#"data-page="home""#),
        "default-locale home must carry data-page=\"home\""
    );
    assert!(
        zh_home.contains(r#"data-page="home""#),
        "zh-hans' own home must ALSO carry data-page=\"home\" -- got:\n{zh_home}"
    );
    assert!(
        !zh_about.contains(r#"data-page="home""#),
        "a non-home page must not carry data-page=\"home\" -- got:\n{zh_about}"
    );
}

/// Build a site written inline into a scratch directory.
fn build_inline_site(files: &[(&str, &str)]) -> (Cleanup, PathBuf) {
    let temp_dir = std::env::temp_dir().join(format!("moss_snapshot_test_{}", uuid::Uuid::new_v4()));
    let cleanup = Cleanup(temp_dir.clone());
    for (rel, body) in files {
        let path = temp_dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).expect("create dir");
        fs::write(path, body).expect("write file");
    }
    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);
    (cleanup, MossPaths::new(&temp_dir).staging_dir())
}

/// A default-language root with three posts and an `en/` tree with its own
/// home and two posts. `en_home_extra` is spliced into the `en/` home's
/// frontmatter.
fn bilingual_site_with_posts(en_home_extra: &str) -> (Cleanup, PathBuf) {
    let post = |title: &str, lang: &str| {
        format!("---\ntitle: {title}\nlang: {lang}\ndate: 2026-03-01\n---\n\nBody of {title}.\n")
    };
    let en_home = format!("---\ntitle: English Home\nlang: en\n{en_home_extra}---\n\nWelcome.\n");
    build_inline_site(&[
        (".moss/config.toml", "[site]\ndomain = \"example.com\"\n"),
        ("index.md", "---\ntitle: Root Home\nlang: zh-hans\n---\n\nHello.\n"),
        ("harbor-notes.md", &post("Harbor Notes", "zh-hans")),
        ("orchard-notes.md", &post("Orchard Notes", "zh-hans")),
        ("quarry-notes.md", &post("Quarry Notes", "zh-hans")),
        ("en/index.md", &en_home),
        ("en/lantern-notes.md", &post("Lantern Notes", "en")),
        ("en/meadow-notes.md", &post("Meadow Notes", "en")),
    ])
}

fn assert_homes_list_only_their_own_language(en_home_extra: &str) {
    let (_cleanup, out) = bilingual_site_with_posts(en_home_extra);
    let root = fs::read_to_string(out.join("index.html")).expect("root home built");
    let en = fs::read_to_string(out.join("en/index.html")).expect("en home built");
    for page in [&root, &en] {
        assert!(page.contains(r#"data-page="home""#), "every home carries data-page=home");
    }
    for title in ["Lantern Notes", "Meadow Notes"] {
        assert!(en.contains(title), "en home must list {title}:\n{en}");
        assert!(!root.contains(title), "root home must not list {title}:\n{root}");
    }
    for title in ["Harbor Notes", "Orchard Notes", "Quarry Notes"] {
        assert!(root.contains(title), "root home must list {title}:\n{root}");
        assert!(!en.contains(title), "en home must not list {title}:\n{en}");
    }
    for slug in ["harbor-notes", "orchard-notes", "quarry-notes"] {
        assert!(
            !en.contains(&format!("href=\"/{slug}")) && !en.contains(&format!("href=\"{slug}")),
            "en home links a default-language address ({slug}):\n{en}"
        );
    }
    assert!(en.contains("/en/lantern-notes"), "en home links under its own prefix:\n{en}");
}

/// Each language's home lists its own tree: the `en/` home lists only `en/`
/// posts (linked under `/en/`), the root home only the default tree.
#[test]
fn language_homes_list_only_their_own_language_tree() {
    assert_homes_list_only_their_own_language("");
}

#[test]
fn language_home_with_children_depth_all_lists_only_its_own_tree() {
    assert_homes_list_only_their_own_language("children_depth: all\n");
}

/// moss's colophon is the footer's last child, so a theme's footer layout can
/// place the mark. Without a footer it stays after `</main>`.
#[test]
fn colophon_is_the_footers_last_child_when_the_page_has_a_footer() {
    let (_cleanup, out) = build_inline_site(&[
        (".moss/config.toml", "[site]\ndomain = \"example.com\"\n"),
        ("index.md", "---\ntitle: Lantern Notes\n---\n\nHello.\n"),
        ("footer.md", "Written by the quarry committee.\n"),
    ]);
    let html = fs::read_to_string(out.join("index.html")).expect("index.html");
    let footer_start = html.find("<footer").expect("footer rendered");
    let footer_end = html.find("</footer>").expect("footer closed");
    let colophon = html.find("<div class=\"moss-colophon\"").expect("colophon rendered");
    assert!(
        footer_start < colophon && colophon < footer_end,
        "the colophon must sit inside <footer>: {html}"
    );
    assert_eq!(html.matches("moss-colophon\"").count(), 1, "exactly one colophon");
    let after_colophon = &html[colophon..footer_end];
    assert!(
        after_colophon.trim_end().ends_with("</div>"),
        "the colophon is the footer's last child: {after_colophon}"
    );
    assert!(
        html.find("Written by the quarry committee.").unwrap() < colophon,
        "authored footer content comes before the colophon"
    );
}

#[test]
fn snapshot_flat_site() {
    run_snapshot_test("flat-site");
}

#[test]
fn snapshot_folder_embed_site() {
    // Exercises `![[/folder/|limit:N,sort:axis]]` end-to-end:
    // - first embed: Date axis (limit:3) → newest three + automatic "More →" to /journal/
    // - second embed: all five entries, no limit, no More link
    // - third embed: sort overridden to Title (alphabetical, limit:3) → More link automatic
    // More → is emitted automatically whenever limit truncates; no opt-in flag needed.
    run_snapshot_test("folder-embed-site");
}

#[test]
fn snapshot_folder_passthrough_iframe() {
    // Companion to folder-embed-site: that fixture exercises the
    // markdown-index folder LISTING branch (FolderListing); this one
    // exercises the static-index PASSTHROUGH branch end-to-end.
    //
    // `index.md` embeds `![[/app/]]` where `app/` is a passthrough subtree
    // with a source `index.html` and NO markdown index. classify_reference
    // routes it to FolderIndexIframe → try_render_folder_index_iframe, which
    // synthesizes `<iframe src="app/index.html">`. The embedding page is the
    // root index (is_index_source ⇒ true), so no pretty-URL `../` is added —
    // the src is the depth-correct, output-space (lowercase) relative path.
    run_snapshot_test("folder-passthrough-iframe");
}

/// Regression: homepage with `children_depth: all` and dateless folder
/// children but dated grandchildren. Pre-fix, axis was inferred from
/// direct children only (Title — no dates), the date resort was skipped,
/// year grouping was suppressed even though the flattened corpus has
/// dated essays. Post-fix, the listing recomputes the axis
/// on the scope the reader actually sees (Date), and year-grouped
/// output appears.
#[test]
fn snapshot_flatten_year_group_site() {
    run_snapshot_test("flatten-year-group-site");
}

/// Negative pair to flatten-year-group-site: same content but no
/// `children_depth: all`. The renderer iterates direct children only
/// (a single dateless essays/ folder), so it must NOT year-group. The
/// pair locks in conditional behavior — a future refactor that makes
/// year grouping fire unconditionally fails this fixture.
#[test]
fn snapshot_flatten_no_year_group_site() {
    run_snapshot_test("flatten-no-year-group-site");
}

#[test]
fn snapshot_embed_style_grid() {
    run_snapshot_test("embed-style-grid");
}

#[test]
fn snapshot_embed_depth_all() {
    run_snapshot_test("embed-depth-all");
}

/// A single page with a `.glb` wikilink embed, on otherwise-unmodified
/// code, so the `<model-viewer>` head script is byte-pinned before the
/// head-asset plumbing that decides whether to inject it moves anywhere.
#[test]
fn snapshot_model_embed_site() {
    run_snapshot_test("model-embed-site");
}

#[test]
fn snapshot_children_limit_more() {
    run_snapshot_test("children-limit-more");
}

// =============================================================================
// Directory Structure Tests (verify file presence without content comparison)
// =============================================================================

/// Test that basic site generates expected file structure
#[test]
fn test_basic_site_structure() {
    let temp_dir = std::env::temp_dir().join(format!("moss_struct_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create minimal test content
    fs::write(temp_dir.join("index.md"), "# Home\nWelcome.").unwrap();
    fs::write(temp_dir.join("about.md"), "# About\nAbout us.").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    // Verify expected files exist
    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(site_dir.join("index.html").exists(), "index.html should exist");
    assert!(site_dir.join("about/index.html").exists(), "about/index.html should exist");
    // CSS is now emitted with a content-hash filename; verify by prefix scan.
    let has_hashed_css = fs::read_dir(site_dir.join("_moss"))
        .map(|entries| entries.flatten().any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        }))
        .unwrap_or(false);
    assert!(has_hashed_css, "_moss/style.<hash>.css should exist");
}

/// Test that collection site generates index for collection folder
#[test]
fn test_collection_site_structure() {
    let temp_dir = std::env::temp_dir().join(format!("moss_coll_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create collection content with index.md in the folder
    fs::write(temp_dir.join("index.md"), "# Home\nWelcome.").unwrap();
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    fs::write(
        temp_dir.join("blog/index.md"),
        "---\ntitle: Blog\n---\n# Blog\nMy blog."
    ).unwrap();
    fs::write(
        temp_dir.join("blog/post-1.md"),
        "---\ntitle: Post 1\n---\n# Post 1\nContent."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    assert!(site_dir.join("index.html").exists(), "index.html should exist");
    assert!(site_dir.join("blog/index.html").exists(), "blog/index.html should exist");
    assert!(site_dir.join("blog/post-1/index.html").exists(), "blog/post-1/index.html should exist");
}

/// Test that homepage displays collection cards via {{cards}} shortcode
#[test]
fn test_homepage_collection_cards_with_covers() {
    let temp_dir = std::env::temp_dir().join(format!("moss_card_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage with grid shortcode containing folder link
    fs::write(
        temp_dir.join("index.md"),
        "# My Site\nWelcome.\n\n:::grid\n[Blog](blog)\n:::\n"
    ).unwrap();

    // Create collection with cover image in index.md
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    fs::write(
        temp_dir.join("blog/index.md"),
        "---\ntitle: Blog\ncover: https://example.com/cover.jpg\n---\n# Blog\nMy blog posts."
    ).unwrap();
    fs::write(
        temp_dir.join("blog/post-1.md"),
        "---\ntitle: Post 1\ndate: 2024-01-15\n---\n# Post 1\nContent."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let homepage_content = fs::read_to_string(site_dir.join("index.html"))
        .expect("Failed to read index.html");

    // Should preserve the moss-grid wrapper while replacing the resolved
    // folder-link cell with a folder card. The .moss-grid[data-columns=N]
    // CSS handles layout — no swap to moss-cards[data-layout=grid].
    assert!(
        homepage_content.contains(r#"class="moss-grid""#),
        "Homepage should keep moss-grid wrapper (with its data-columns) after folder-link resolution. Got:\n{}",
        &homepage_content[..homepage_content.len().min(2000)]
    );

    // Should have moss-card elements
    assert!(
        homepage_content.contains(r#"class="moss-card""#),
        "Homepage should have moss-card elements"
    );

    // Should have cover image using <img> tag (not CSS background-image)
    assert!(
        homepage_content.contains("moss-card-cover") && homepage_content.contains("<img"),
        "Collection cards should use <img> tags for covers. Got:\n{}",
        &homepage_content[..homepage_content.len().min(8000)]
    );

    // Cover <img> should route through the synthesizer with media_lookup —
    // proven by `<picture><source srcset="…webp">` wrapping (the unconditional
    // raster-original promise added 2026-05-20). Before ea23c7543 the
    // `process_folder_links_in_grids` path emitted a bare `<img>`; after, the
    // cover goes through `render_item_with_typesetting(..., media_lookup, loading)`
    // which feeds the synthesizer. `data-placeholder-src` was removed from the
    // emitter in 6f9f260e2 — iframe-bridge now matches by URL substring against
    // `src`/`srcset`, so the test asserts the surviving shape: <picture> wrap
    // + a webp <source>.
    assert!(
        homepage_content.contains("<picture><source srcset=")
            && homepage_content.contains("cover.webp"),
        "Cover should be wrapped in <picture> with a webp <source srcset> (synthesizer with media_lookup). Got:\n{}",
        &homepage_content[..homepage_content.len().min(2000)]
    );

    // Should have title and count in card content
    assert!(
        homepage_content.contains("moss-card-content"),
        "Collection cards should have moss-card-content section"
    );
}

/// Test partial grid resolution: resolved links become collection-cards,
/// unresolved links stay as plain moss-grid-card cells.
#[test]
fn test_collection_requires_index_md() {
    let temp_dir = std::env::temp_dir().join(format!("moss_reqidx_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Grid with two links: blog (has index.md) and articles (no index.md).
    // Both resolve as collection-cards because articles/ gets a synthetic
    // index entry in the page tree (auto-generated folder index).
    fs::write(
        temp_dir.join("index.md"),
        "# My Site\nWelcome.\n\n:::grid\n[Blog](blog)\n---\n[Articles](articles)\n:::\n"
    ).unwrap();

    // Create a folder WITH index.md
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    fs::write(
        temp_dir.join("blog/index.md"),
        "---\ntitle: Blog\n---\n# Blog\nMy blog posts."
    ).unwrap();
    fs::write(
        temp_dir.join("blog/post-1.md"),
        "---\ntitle: Blog Post 1\ndate: 2024-01-15\n---\n# Post 1\nContent."
    ).unwrap();

    // Create a folder WITHOUT index.md — still resolves as a collection
    // because the pipeline synthesizes an index entry for it.
    fs::create_dir_all(temp_dir.join("articles")).unwrap();
    fs::write(
        temp_dir.join("articles/article-1.md"),
        "---\ntitle: Article 1\ndate: 2024-01-10\n---\n# Article 1\nContent."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let homepage_content = fs::read_to_string(site_dir.join("index.html"))
        .expect("Failed to read index.html");

    // Both links resolve to folder cards within the preserved moss-grid wrapper.
    // The .moss-grid[data-columns=N] CSS handles layout — no swap to moss-cards.
    assert!(
        homepage_content.contains(r#"class="moss-grid""#),
        "Should keep moss-grid wrapper when all links resolve (articles/ has synthetic index). Got:\n{}",
        &homepage_content[..homepage_content.len().min(2000)]
    );

    // Both links should become moss-card elements
    assert!(
        homepage_content.contains(r#"class="moss-card""#),
        "Both links should become moss-card elements. Got:\n{}",
        &homepage_content[..homepage_content.len().min(2000)]
    );

    // Articles folder gets auto-generated index.html, so articles appear there
    // (not on the homepage). Verify the auto-generated index exists.
    let articles_index = site_dir.join("articles/index.html");
    assert!(
        articles_index.exists(),
        "articles/ should get auto-generated index.html"
    );
    let articles_content = fs::read_to_string(&articles_index)
        .expect("Failed to read articles/index.html");
    assert!(
        articles_content.contains("Article 1"),
        "Article 1 should appear in auto-generated articles index"
    );
}

/// Test that collection index pages show their article list
#[test]
fn test_collection_index_shows_article_list() {
    let temp_dir = std::env::temp_dir().join(format!("moss_collidx_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage
    fs::write(temp_dir.join("index.md"), "# My Site\nWelcome.").unwrap();

    // Create collection with multiple articles
    fs::create_dir_all(temp_dir.join("tutorials")).unwrap();
    fs::write(
        temp_dir.join("tutorials/index.md"),
        "---\ntitle: Tutorials\n---\n# Tutorials\nLearn something new."
    ).unwrap();
    fs::write(
        temp_dir.join("tutorials/getting-started.md"),
        "---\ntitle: Getting Started\ndate: 2024-01-10\n---\n# Getting Started\nFirst steps."
    ).unwrap();
    fs::write(
        temp_dir.join("tutorials/advanced.md"),
        "---\ntitle: Advanced Topics\ndate: 2024-01-15\n---\n# Advanced Topics\nDeep dive."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let collection_index = fs::read_to_string(site_dir.join("tutorials/index.html"))
        .expect("Failed to read tutorials/index.html");

    // Collection index should show its articles
    assert!(
        collection_index.contains("Getting Started"),
        "Collection index should list 'Getting Started' article. Got:\n{}",
        &collection_index
    );
    assert!(
        collection_index.contains("Advanced Topics"),
        "Collection index should list 'Advanced Topics' article"
    );

    // Should have moss-cards structure (v1)
    assert!(
        collection_index.contains(r#"data-layout="list""#) || collection_index.contains(r#"data-layout="minimal""#),
        "Collection index should have article listing structure"
    );
}

/// Test that article links in collection index have correct relative paths
/// Bug: Links were all pointing to "index.html" instead of "article-slug/index.html"
#[test]
fn test_collection_index_article_links_have_correct_href() {
    let temp_dir = std::env::temp_dir().join(format!("moss_href_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage
    fs::write(temp_dir.join("index.md"), "# My Site\nWelcome.").unwrap();

    // Create collection with multiple articles
    fs::create_dir_all(temp_dir.join("tutorials")).unwrap();
    fs::write(
        temp_dir.join("tutorials/index.md"),
        "---\ntitle: Tutorials\n---\n# Tutorials\nLearn something new."
    ).unwrap();
    fs::write(
        temp_dir.join("tutorials/getting-started.md"),
        "---\ntitle: Getting Started\ndate: 2024-01-10\n---\n# Getting Started\nFirst steps."
    ).unwrap();
    fs::write(
        temp_dir.join("tutorials/advanced.md"),
        "---\ntitle: Advanced Topics\ndate: 2024-01-15\n---\n# Advanced Topics\nDeep dive."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let collection_index = fs::read_to_string(site_dir.join("tutorials/index.html"))
        .expect("Failed to read tutorials/index.html");

    // Article links should use pretty URLs (directory paths without index.html)
    // generate_children uses depth-aware PathResolver, so links are root-relative via "../"
    assert!(
        collection_index.contains(r#"tutorials/getting-started/"#),
        "Article link should contain 'tutorials/getting-started/' path. Got:\n{}",
        &collection_index
    );
    assert!(
        collection_index.contains(r#"tutorials/advanced/"#),
        "Article link should contain 'tutorials/advanced/' path. Got:\n{}",
        &collection_index
    );

    // Verify it does NOT have the buggy pattern where all links point to just "index.html"
    // Count occurrences of href="index.html" (without path prefix)
    let buggy_pattern = r#"href="index.html""#;
    let buggy_count = collection_index.matches(buggy_pattern).count();
    assert!(
        buggy_count == 0,
        "Found {} occurrences of buggy href=\"index.html\" pattern (should be 0). Links should have article folder prefix.",
        buggy_count
    );
}

/// Test that flatten: true lists all descendants recursively
#[test]
fn test_flatten_lists_all_descendants() {
    let temp_dir = std::env::temp_dir().join(format!("moss_flatten_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage with children_depth: all (flattens all descendants)
    fs::write(
        temp_dir.join("index.md"),
        "---\ntitle: My Site\nchildren_depth: all\n---\n# My Site\nAll articles."
    ).unwrap();

    // Create nested folder structure
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    fs::write(
        temp_dir.join("blog/index.md"),
        "---\ntitle: Blog\n---\n# Blog"
    ).unwrap();
    fs::write(
        temp_dir.join("blog/post-1.md"),
        "---\ntitle: Blog Post 1\ndate: 2024-01-15\n---\n# Post 1\nContent."
    ).unwrap();

    fs::create_dir_all(temp_dir.join("tutorials")).unwrap();
    fs::write(
        temp_dir.join("tutorials/index.md"),
        "---\ntitle: Tutorials\n---\n# Tutorials"
    ).unwrap();
    fs::write(
        temp_dir.join("tutorials/intro.md"),
        "---\ntitle: Intro Tutorial\ndate: 2024-01-10\n---\n# Intro\nContent."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let homepage = fs::read_to_string(site_dir.join("index.html"))
        .expect("Failed to read index.html");

    // With flatten: true, homepage should list articles from ALL subfolders
    assert!(
        homepage.contains("Blog Post 1"),
        "Flattened homepage should list 'Blog Post 1' from blog/. Got:\n{}",
        &homepage[..homepage.len().min(3000)]
    );
    assert!(
        homepage.contains("Intro Tutorial"),
        "Flattened homepage should list 'Intro Tutorial' from tutorials/"
    );
}

/// Test that without flatten, a folder index only lists direct children
#[test]
fn test_no_flatten_only_direct_children() {
    let temp_dir = std::env::temp_dir().join(format!("moss_noflatten_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create folder with nested structure (no flatten)
    fs::write(temp_dir.join("index.md"), "# Home").unwrap();
    fs::create_dir_all(temp_dir.join("articles")).unwrap();
    fs::write(
        temp_dir.join("articles/index.md"),
        "---\ntitle: Articles\n---\n# Articles"
    ).unwrap();
    fs::write(
        temp_dir.join("articles/direct-child.md"),
        "---\ntitle: Direct Child\ndate: 2024-01-15\n---\n# Direct\nContent."
    ).unwrap();

    // Nested subfolder
    fs::create_dir_all(temp_dir.join("articles/sub")).unwrap();
    fs::write(
        temp_dir.join("articles/sub/index.md"),
        "---\ntitle: Sub\n---\n# Sub"
    ).unwrap();
    fs::write(
        temp_dir.join("articles/sub/nested-article.md"),
        "---\ntitle: Nested Article\ndate: 2024-01-10\n---\n# Nested\nContent."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let articles_index = fs::read_to_string(site_dir.join("articles/index.html"))
        .expect("Failed to read articles/index.html");

    // Should list direct child
    assert!(
        articles_index.contains("Direct Child"),
        "Folder index should list direct child 'Direct Child'. Got:\n{}",
        &articles_index[..articles_index.len().min(3000)]
    );

    // Should NOT list nested article (it's in a subfolder)
    assert!(
        !articles_index.contains("Nested Article"),
        "Folder index without flatten should NOT list nested 'Nested Article'"
    );
}

/// Test that breadcrumbs auto-enable when no nav items exist.
/// A site with only folders (no root-level .md besides index.md) has no nav items,
/// so breadcrumbs should auto-enable for nested pages.
#[test]
fn test_breadcrumbs_auto_enable_when_no_nav_items() {
    let temp_dir = std::env::temp_dir().join(format!("moss_bread_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("index.md"), "# Home").unwrap();
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    fs::write(
        temp_dir.join("blog/index.md"),
        "---\ntitle: Blog\n---\n# Blog"
    ).unwrap();
    fs::write(
        temp_dir.join("blog/my-post.md"),
        "---\ntitle: My Post\ndate: 2024-01-15\n---\n# My Post\nContent."
    ).unwrap();
    // A folder with no index.md: its index page is synthesized by the
    // render loop, which carried its own breadcrumb rule until 2026-09-05
    // (explicit `breadcrumb: true` only) — so on a nav-less site the
    // article had a trail and the folder between it and home did not.
    fs::create_dir_all(temp_dir.join("notes")).unwrap();
    fs::write(temp_dir.join("notes/a-note.md"), "---\ntitle: A Note\n---\ntext").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // With no nav items, breadcrumbs should auto-enable for nested pages
    let article = fs::read_to_string(site_dir.join("blog/my-post/index.html"))
        .expect("Failed to read blog/my-post/index.html");
    assert!(article.contains("breadcrumb"), "Nested article should have breadcrumb when no nav items");
    // …and for synthesized folder indexes by the same rule. A trail's crumbs
    // carry `data-trail-crumb`; the plain site name does not.
    let folder = fs::read_to_string(site_dir.join("notes/index.html"))
        .expect("Failed to read notes/index.html");
    assert!(
        folder.contains("data-trail-crumb"),
        "Synthesized folder index should have the same auto-enabled breadcrumb as its articles"
    );
}

/// A relative image path is linked at the file's own address, not the authored relative one
#[test]
fn test_image_paths_adjusted_for_pretty_urls() {
    let temp_dir = std::env::temp_dir().join(format!("moss_imgpath_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("index.md"), "# Home").unwrap();
    fs::create_dir_all(temp_dir.join("blog")).unwrap();
    // Article with relative image path
    fs::write(
        temp_dir.join("blog/my-post.md"),
        "---\ntitle: My Post\n---\n# My Post\n\n![photo](../../assets/photo.jpg)\n\n![abs](/assets/abs.jpg)\n\n![ext](https://example.com/img.jpg)"
    ).unwrap();

    // Create the image asset
    fs::create_dir_all(temp_dir.join("assets")).unwrap();
    fs::write(temp_dir.join("assets/photo.jpg"), "fake-image").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let article = fs::read_to_string(site_dir.join("blog/my-post/index.html"))
        .expect("Failed to read article");

    // `../../assets/photo.jpg` climbs out of the site from blog/my-post.md, so
    // it is found by name like the wiki form and linked at the file's own
    // address, whatever depth the page is served from.
    assert!(
        article.contains("<img src=\"/assets/photo.jpg\""),
        "An image path that leaves the site should resolve to the file by name. Got:\n{}",
        &article[..article.len().min(3000)]
    );
    assert!(
        !article.contains("../assets/photo.jpg"),
        "No relative form of the path should remain"
    );

    // Absolute paths should be unchanged
    assert!(
        article.contains("/assets/abs.jpg"),
        "Absolute paths should be unchanged"
    );

    // External URLs should be unchanged
    assert!(
        article.contains("https://example.com/img.jpg"),
        "External URLs should be unchanged"
    );
}

/// A link written as a site-root address of a Markdown source file
/// (`/notes/alpha.md`) points where the page is served, like the same link
/// written without the leading `/`. Any other root address stays as written.
#[test]
fn test_root_address_of_a_page_source_links_to_the_served_page() {
    let temp_dir = std::env::temp_dir().join(format!("moss_rootmd_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("notes")).expect("Failed to create temp directory");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("notes/alpha.md"), "---\ntitle: Alpha\n---\n# Alpha\n").unwrap();
    fs::write(temp_dir.join("notes/data.csv"), "a,b\n1,2\n").unwrap();
    fs::write(
        temp_dir.join("index.md"),
        "# Home\n\n[plain](notes/alpha.md)\n\n[rooted](/notes/alpha.md)\n\n[[/notes/alpha.md|wiki]]\n\n\
         [no ext](/notes/alpha)\n\n[missing](/notes/missing.md)\n\n[wrong case](/Notes/Alpha.md)\n\n[csv](/notes/data.csv)\n",
    )
    .unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);
    let home = fs::read_to_string(MossPaths::new(&temp_dir).staging_dir().join("index.html"))
        .expect("Failed to read home page");

    let href_of = |text: &str| -> String {
        let re = regex::Regex::new(&format!(r#"<a [^>]*href="([^"]*)"[^>]*>{}</a>"#, regex::escape(text))).unwrap();
        re.captures(&home)
            .unwrap_or_else(|| panic!("no link {text:?} in:\n{}", &home[..home.len().min(4000)]))[1]
            .to_string()
    };
    let served = href_of("plain");
    assert!(!served.ends_with(".md"), "the page is not served at its source name: {served}");
    assert_eq!(href_of("rooted"), served);
    assert_eq!(href_of("wiki"), served);
    assert_eq!(href_of("no ext"), "/notes/alpha");
    assert_eq!(href_of("missing"), "/notes/missing.md");
    assert_eq!(href_of("wrong case"), "/Notes/Alpha.md");
    assert_eq!(href_of("csv"), "/notes/data.csv");
}

// Series navigation tests removed: classification system was removed.
// Series navigation will be re-added using the page tree in a future PR.

/// Test that CSS has no default underlines on links
#[test]
fn test_css_no_default_link_underlines() {
    let temp_dir = std::env::temp_dir().join(format!("moss_csstest_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create minimal site
    fs::write(temp_dir.join("index.md"), "# Test\nContent.").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    // CSS is now emitted with a content-hash filename; find it by prefix scan.
    let moss_dir = MossPaths::new(&temp_dir).staging_dir().join("_moss");
    let hashed_css_path = fs::read_dir(&moss_dir)
        .expect("_moss dir must exist")
        .flatten()
        .find(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        })
        .map(|e| e.path())
        .expect("_moss/style.<hash>.css must exist");
    let css_content = fs::read_to_string(&hashed_css_path)
        .expect("Failed to read hashed style.css");

    // The global `a` rule should have text-decoration:none (not underline).
    // CSS may be minified so check for the minified form.
    assert!(
        css_content.contains("text-decoration:none"),
        "Global link style should have text-decoration: none. Got first 500 chars:\n{}",
        &css_content[..css_content.len().min(500)]
    );
}

/// Test that articles in a folder with `order` get prev/next series navigation
#[test]
fn test_series_navigation_with_order() {
    let temp_dir = std::env::temp_dir().join(format!("moss_series_nav_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage
    fs::write(temp_dir.join("index.md"), "---\ntitle: My Site\n---\n# My Site").unwrap();

    // Create series folder with series (explicit order)
    fs::create_dir_all(temp_dir.join("series")).unwrap();
    fs::write(
        temp_dir.join("series/index.md"),
        "---\ntitle: My Series\nseries:\n  - part-1\n  - part-2\n  - part-3\n---\nA three-part series."
    ).unwrap();

    fs::write(
        temp_dir.join("series/part-1.md"),
        "---\ntitle: Part One\ndate: 2024-01-01\n---\nFirst part."
    ).unwrap();
    fs::write(
        temp_dir.join("series/part-2.md"),
        "---\ntitle: Part Two\ndate: 2024-01-02\n---\nSecond part."
    ).unwrap();
    fs::write(
        temp_dir.join("series/part-3.md"),
        "---\ntitle: Part Three\ndate: 2024-01-03\n---\nThird part."
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // Part 1 (first): should have next but no prev
    let part1 = fs::read_to_string(site_dir.join("series/part-1/index.html"))
        .expect("Failed to read part-1");
    assert!(
        part1.contains("moss-series-nav"),
        "Part 1 should have series navigation. Got:\n{}",
        &part1[..part1.len().min(3000)]
    );
    assert!(
        part1.contains("Part Two"),
        "Part 1 should have 'next' link to Part Two"
    );
    // With the two-row layout, empty placeholders are used for proper flexbox alignment
    // Check that prev is an empty placeholder (not an actual link)
    assert!(
        part1.contains(r#"series-nav-prev empty"#),
        "Part 1 (first article) should have empty prev placeholder for layout"
    );

    // Part 2 (middle): should have both prev and next
    let part2 = fs::read_to_string(site_dir.join("series/part-2/index.html"))
        .expect("Failed to read part-2");
    assert!(
        part2.contains("Part One"),
        "Part 2 should have 'prev' link to Part One"
    );
    assert!(
        part2.contains("Part Three"),
        "Part 2 should have 'next' link to Part Three"
    );

    // Part 3 (last): should have prev but no next
    let part3 = fs::read_to_string(site_dir.join("series/part-3/index.html"))
        .expect("Failed to read part-3");
    assert!(
        part3.contains("Part Two"),
        "Part 3 should have 'prev' link to Part Two"
    );
    // With the two-row layout, empty placeholders are used for proper flexbox alignment
    // Check that next is an empty placeholder (not an actual link)
    assert!(
        part3.contains(r#"series-nav-next empty"#),
        "Part 3 (last article) should have empty next placeholder for layout"
    );

    // Series name should appear in nav
    assert!(
        part2.contains("My Series"),
        "Series nav should show the series name 'My Series'"
    );
}

/// Regression test: when both comments and series-nav render on an article
/// page, the comment section must appear BEFORE series-nav in DOM order so
/// the comment toggle hugs series-nav's `border-top` divider (not the
/// footer's). See `.moss-comments + .moss-series-nav` rule in site.css and
/// the `{post_article}` placement in article.html.
#[test]
fn test_comments_precede_series_nav_in_dom_order() {
    let temp_dir = std::env::temp_dir().join(format!(
        "moss_comments_before_series_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("index.md"), "---\ntitle: My Site\n---\n# My Site").unwrap();

    fs::create_dir_all(temp_dir.join("series")).unwrap();
    fs::write(
        temp_dir.join("series/index.md"),
        "---\ntitle: My Series\nseries:\n  - part-1\n  - part-2\n  - part-3\n---\nA three-part series."
    ).unwrap();
    fs::write(
        temp_dir.join("series/part-1.md"),
        "---\ntitle: Part One\n---\nFirst part."
    ).unwrap();
    fs::write(
        temp_dir.join("series/part-2.md"),
        "---\ntitle: Part Two\n---\nSecond part."
    ).unwrap();
    fs::write(
        temp_dir.join("series/part-3.md"),
        "---\ntitle: Part Three\n---\nThird part."
    ).unwrap();

    // Enable native comments rendering via [services.comments]. This is the
    // path that emits `<section class="moss-comments">` (the Waline-style
    // toggle), which is what the new spacing/divider CSS targets. Moss-host
    // Artalk emits a different `id="artalk-comments"` widget that doesn't
    // exercise the layout under test.
    fs::create_dir_all(temp_dir.join(".moss")).unwrap();
    fs::write(
        temp_dir.join(".moss/config.toml"),
        "[services.comments]\nprovider = \"waline\"\nserver_url = \"https://example.com/comments\"\n",
    )
    .unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();
    let part2 =
        fs::read_to_string(site_dir.join("series/part-2/index.html")).expect("read part-2");

    let comments_idx = part2
        .find("class=\"moss-comments\"")
        .expect("part-2 should render moss-comments section");
    let series_idx = part2
        .find("class=\"moss-series-nav\"")
        .expect("part-2 should render moss-series-nav");

    assert!(
        comments_idx < series_idx,
        "moss-comments must precede moss-series-nav in DOM order so the \
         comment toggle hugs series-nav's border-top divider. \
         comments_idx={}, series_idx={}",
        comments_idx,
        series_idx
    );

    // Both must be siblings in <main>, not nested inside <article>: the </article>
    // closing tag must come before the moss-series-nav opening.
    let article_close_idx = part2
        .rfind("</article>")
        .expect("part-2 should have </article>");
    assert!(
        article_close_idx < series_idx,
        "moss-series-nav must be a sibling of <article>, not nested inside. \
         article_close_idx={}, series_idx={}",
        article_close_idx,
        series_idx
    );
}

/// Regression test: series navigation must work when order entries are Obsidian
/// wikilinks whose titles contain punctuation (e.g. commas). Obsidian resolves
/// `[[Title]]` by filename, and `frontmatter_ref_to_stem` extracts the raw title.
/// The render pipeline must match by filename (clean_stem), not URL slug,
/// because `generate_slug()` converts punctuation to hyphens.
#[test]
fn test_series_navigation_with_wikilink_punctuation_titles() {
    let temp_dir = std::env::temp_dir().join(format!(
        "moss_series_punct_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create homepage
    fs::write(
        temp_dir.join("index.md"),
        "---\ntitle: My Site\n---\n# My Site",
    )
    .unwrap();

    // Create series folder with wikilink series entries containing punctuation
    fs::create_dir_all(temp_dir.join("travel")).unwrap();
    fs::write(
        temp_dir.join("travel/index.md"),
        "---\ntitle: Travel Series\nseries:\n  - \"[[Departure]]\"\n  - \"[[Rivers, Mountains, and Freedom]]\"\n  - \"[[The Real Journey]]\"\n---\nA travel series.",
    )
    .unwrap();

    // Filenames match wikilink targets exactly (Obsidian convention)
    fs::write(
        temp_dir.join("travel/Departure.md"),
        "---\ntitle: Departure\ndate: 2024-01-01\n---\nFirst article.",
    )
    .unwrap();
    fs::write(
        temp_dir.join("travel/Rivers, Mountains, and Freedom.md"),
        "---\ntitle: Rivers, Mountains, and Freedom\ndate: 2024-01-02\n---\nSecond article.",
    )
    .unwrap();
    fs::write(
        temp_dir.join("travel/The Real Journey.md"),
        "---\ntitle: The Real Journey\ndate: 2024-01-03\n---\nThird article.",
    )
    .unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // The comma in "Rivers, Mountains, and Freedom" becomes a hyphen in the slug:
    // "rivers-mountains-and-freedom"
    let art2 = fs::read_to_string(
        site_dir.join("travel/rivers-mountains-and-freedom/index.html"),
    )
    .expect("Failed to read article with punctuation in filename");

    assert!(
        art2.contains("moss-series-nav"),
        "Article with punctuation in filename should have series navigation.\nGot:\n{}",
        &art2[..art2.len().min(3000)]
    );
    assert!(
        art2.contains("Departure"),
        "Middle article should have 'prev' link to Departure"
    );
    assert!(
        art2.contains("The Real Journey"),
        "Middle article should have 'next' link to The Real Journey"
    );

    // Also verify first and last articles get series nav
    let art1 = fs::read_to_string(site_dir.join("travel/departure/index.html"))
        .expect("Failed to read Departure");
    assert!(
        art1.contains("moss-series-nav"),
        "First article should have series navigation"
    );

    let art3 = fs::read_to_string(
        site_dir.join("travel/the-real-journey/index.html"),
    )
    .expect("Failed to read The Real Journey");
    assert!(
        art3.contains("moss-series-nav"),
        "Last article should have series navigation"
    );
}

/// Regression test: an explicit `order:` list on a collection's folder index
/// must control the rendered child order, EVEN WHEN the children carry `date:`
/// frontmatter (which makes the inferred sort axis `Date`). Two bugs used to
/// break this for real Obsidian vaults:
///   1. The list-rendering layer re-sorted children by date-descending whenever
///      the axis was `Date`, discarding the explicit order entirely.
///   2. `order:`/`sort:` entries written as `[[Wikilinks]]` were never stripped
///      of their brackets, so they never matched the child filename stems.
///
/// The explicit order below (Gamma, Rivers, Alpha) is deliberately distinct from
/// date-descending (Rivers, Gamma, Alpha), date-ascending (Alpha, Gamma, Rivers),
/// and alphabetical (Alpha, Gamma, Rivers) — so a pass uniquely proves the
/// explicit list won, not a coincidental axis sort. One entry carries a comma to
/// exercise punctuation handling on the order/sort path (slug != filename stem).
#[test]
fn test_collection_explicit_order_wins_over_date_axis() {
    let temp_dir = std::env::temp_dir().join(format!(
        "moss_explicit_order_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("index.md"), "---\ntitle: My Site\n---\n# My Site").unwrap();

    // Collection folder index with an explicit `order:` of `[[Wikilinks]]`.
    fs::create_dir_all(temp_dir.join("travel")).unwrap();
    fs::write(
        temp_dir.join("travel/index.md"),
        "---\ntitle: Travel\norder:\n  - \"[[Gamma]]\"\n  - \"[[Rivers, Mountains]]\"\n  - \"[[Alpha]]\"\n---\nA travel collection.",
    )
    .unwrap();

    // All children dated -> inferred axis is Date (triggers the date re-sort bug).
    fs::write(
        temp_dir.join("travel/Gamma.md"),
        "---\ntitle: Gamma\ndate: 2024-02-01\n---\nGamma.",
    )
    .unwrap();
    fs::write(
        temp_dir.join("travel/Rivers, Mountains.md"),
        "---\ntitle: Rivers, Mountains\ndate: 2024-03-01\n---\nRivers.",
    )
    .unwrap();
    fs::write(
        temp_dir.join("travel/Alpha.md"),
        "---\ntitle: Alpha\ndate: 2024-01-01\n---\nAlpha.",
    )
    .unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let collection = fs::read_to_string(
        MossPaths::new(&temp_dir).staging_dir().join("travel/index.html"),
    )
    .expect("Failed to read collection index page");

    // Locate each child by its (unique) URL slug in document order.
    let pos_gamma = collection
        .find("travel/gamma/")
        .expect("collection page should link to gamma");
    let pos_rivers = collection
        .find("travel/rivers-mountains/")
        .expect("collection page should link to rivers-mountains (comma -> hyphen slug)");
    let pos_alpha = collection
        .find("travel/alpha/")
        .expect("collection page should link to alpha");

    assert!(
        pos_gamma < pos_rivers && pos_rivers < pos_alpha,
        "Children must render in the explicit `order:` (Gamma, Rivers, Alpha), \
         not date-descending. Got positions gamma={}, rivers={}, alpha={}.\n\nPage:\n{}",
        pos_gamma,
        pos_rivers,
        pos_alpha,
        &collection[..collection.len().min(4000)]
    );
}

// =============================================================================
// Default Favicon Tests
// =============================================================================

/// When a site has no assets/favicon.svg, moss should write the default moss logo
/// and include a <link> tag in the generated HTML.
#[test]
fn test_default_favicon_when_no_user_favicon() {
    let temp_dir = std::env::temp_dir().join(format!("moss_favicon_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create minimal site with NO favicon
    fs::write(temp_dir.join("index.md"), "# Home\nWelcome.").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // Default favicon file should exist in output
    let favicon_path = site_dir.join("assets/favicon.svg");
    assert!(
        favicon_path.exists(),
        "Default favicon should be written to assets/favicon.svg when user has none"
    );

    // The fallback writes the mark on its round ground — not icon.svg verbatim.
    let favicon_content = fs::read_to_string(&favicon_path).unwrap();
    assert_eq!(
        favicon_content,
        moss_build::build::site_meta::favicon::ground_default_favicon(MOSS_MARK),
        "Default favicon should be icons/icon.svg on its round ground"
    );

    // HTML should contain a <link> tag for the favicon
    let index_html = fs::read_to_string(site_dir.join("index.html")).unwrap();
    assert!(
        index_html.contains(r#"<link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">"#),
        "Homepage HTML should contain favicon link tag"
    );

    // The raster favicons are a separate step (generate_favicons) that usvg can
    // fail on, and blocking.rs is deliberately fail-open about it -- so a build
    // that only checks the .svg above can stay green while the PNGs and their
    // <link> tags silently disappear. Assert the rasters exist too.
    for raster in ["favicon-16.png", "favicon-32.png", "favicon-180.png"] {
        assert!(
            site_dir.join("assets").join(raster).exists(),
            "Default build should also write assets/{raster}"
        );
    }
    assert!(
        index_html.contains(r#"<link rel="icon" type="image/png" sizes="32x32" href="/assets/favicon-32.png">"#),
        "Homepage HTML should link the 32x32 favicon raster"
    );
    assert!(
        index_html.contains(r#"<link rel="icon" type="image/png" sizes="16x16" href="/assets/favicon-16.png">"#),
        "Homepage HTML should link the 16x16 favicon raster"
    );
    assert!(
        index_html.contains(r#"<link rel="apple-touch-icon" sizes="180x180" href="/assets/favicon-180.png">"#),
        "Homepage HTML should link the 180x180 apple-touch-icon raster"
    );
}

/// When a site has a user-provided assets/favicon.svg, moss should use that instead
/// of the default.
#[test]
fn test_user_favicon_takes_precedence() {
    let temp_dir = std::env::temp_dir().join(format!("moss_favicon_user_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create site WITH a custom favicon
    fs::write(temp_dir.join("index.md"), "# Home\nWelcome.").unwrap();
    fs::create_dir_all(temp_dir.join("assets")).unwrap();
    fs::write(
        temp_dir.join("assets/favicon.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg"><circle r="10" fill="red"/></svg>"#,
    ).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // Favicon should exist
    let favicon_path = site_dir.join("assets/favicon.svg");
    assert!(favicon_path.exists(), "Favicon should exist in output");

    // Should be the USER's favicon, not the moss default
    let favicon_content = fs::read_to_string(&favicon_path).unwrap();
    assert!(
        favicon_content.contains("red"),
        "Output favicon should be the user's custom favicon, not the moss default"
    );
    assert_ne!(
        favicon_content, MOSS_MARK,
        "Output favicon should NOT be the moss default mark"
    );

    // HTML should contain the favicon link tag
    let index_html = fs::read_to_string(site_dir.join("index.html")).unwrap();
    assert!(
        index_html.contains(r#"<link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">"#),
        "HTML should contain favicon link tag for user-provided favicon"
    );
}

/// Favicon link tag should use root-relative paths for all pages including nested articles.
#[test]
fn test_default_favicon_root_relative_paths() {
    let temp_dir = std::env::temp_dir().join(format!("moss_favicon_depth_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Create site with a nested article but NO favicon
    fs::write(temp_dir.join("index.md"), "# Home\nWelcome.").unwrap();
    fs::write(temp_dir.join("about.md"), "---\ntitle: About\n---\n# About\nAbout us.").unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // Nested article should have root-relative favicon path
    let about_html = fs::read_to_string(site_dir.join("about/index.html")).unwrap();
    assert!(
        about_html.contains(r#"<link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">"#),
        "Nested article should have root-relative favicon path /assets/favicon.svg"
    );
}

// =============================================================================
// Images-are-not-pages Tests
// =============================================================================

/// Images are static assets, never pages of their own — a gallery is explicit
/// (the media-collection marker), never inferred from "folder of images".
#[test]
fn test_images_not_promoted_when_md_children_exist() {
    let temp_dir = std::env::temp_dir().join(format!("moss_no_image_pages_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(temp_dir.join("index.md"), "---\ntitle: Blog\nuid: bb000001\n---\n# Blog\n").unwrap();

    let posts_dir = temp_dir.join("posts");
    fs::create_dir_all(&posts_dir).unwrap();
    fs::write(posts_dir.join("posts.md"), "---\ntitle: Posts\nuid: bb000002\n---\n").unwrap();
    // This folder has a .md child article → images should NOT become pages
    fs::write(posts_dir.join("first-post.md"), "---\ntitle: First Post\nuid: bb000003\n---\nMy post.\n").unwrap();

    // Also add an image — it should stay as a static asset, NOT a page
    let jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xD9]; // Minimal JPEG stub
    fs::write(posts_dir.join("photo.jpg"), &jpeg).unwrap();

    let result = build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let site_dir = MossPaths::new(&temp_dir).staging_dir();

    // The first-post should exist as a page
    assert!(
        site_dir.join("posts/first-post/index.html").exists(),
        "Markdown child should generate a page"
    );

    // The image should NOT have generated a page
    assert!(
        !site_dir.join("posts/photo/index.html").exists(),
        "Image should NOT generate a page when folder has .md children"
    );
}

/// The `<div class="date-line">…</div>` row of a built page, up to the
/// reading-size control that ends a dated article's row (an event's row has none).
fn date_line(html: &str) -> &str {
    let start = html.find(r#"<div class="date-line">"#).expect("page has a meta line");
    let rest = &html[start..];
    let end = rest.find(r#"<div class="font-anchor""#).or_else(|| rest.find("</div>")).expect("meta line ends");
    &rest[..end]
}

/// The text a reader sees in `html`, with the tags dropped.
fn visible_text(html: &str) -> String {
    let re = regex::Regex::new(r"<[^>]*>").unwrap();
    re.replace_all(html, "").into_owned()
}

/// A page with `start` shows its event facts in the ordinary meta line under
/// the title, in place of the posted date; a dated article is unchanged.
#[test]
fn event_page_shows_event_facts_in_the_meta_line() {
    let (_cleanup, output) = build_fixture("event-meta-site");
    let page = |p: &str| fs::read_to_string(output.join(p).join("index.html")).unwrap();

    let concert = page("events/concert");
    let line = date_line(&concert);
    assert!(
        line.contains(r#"<time class="moss-event-time" datetime="2054-11-01T14:00"><span class="moss-when-weekday">Sunday</span>, <span class="moss-when-month">November</span> <span class="moss-when-day">1</span>, <span class="moss-when-year">2054</span><span class="moss-when-sep">, </span><span class="moss-when-time">2:00–4:00 PM</span></time>"#),
        "{line}"
    );
    assert!(line.contains(r#"<span class="moss-event-place">Town Hall</span>"#), "{line}");
    assert!(line.contains(r#"<a class="moss-event-link moss-event-tickets" href="https://tickets.example.org/autumn">Tickets</a>"#), "{line}");
    assert!(line.contains(r#"<a class="moss-event-link moss-event-online" href="https://stream.example.org/autumn">Online</a>"#), "{line}");
    assert!(!line.contains("October"), "the posted date is not shown beside the event time: {line}");

    let cancelled = date_line(&page("events/cancelled")).to_string();
    assert!(cancelled.contains(r#"data-status="cancelled""#), "{cancelled}");
    assert!(cancelled.contains(r#"<span class="moss-event-status">Cancelled</span>"#), "{cancelled}");
    assert!(
        cancelled.find("moss-event-status").unwrap() < cancelled.find("moss-event-time").unwrap(),
        "the status is read before the struck time: {cancelled}"
    );
    assert!(visible_text(&cancelled).contains("Sunday, March 14, 2027, 7:30 PM"), "{cancelled}");

    let festival = date_line(&page("events/festival")).to_string();
    assert!(
        festival.contains(r#"datetime="2026-12-04">"#)
            && visible_text(&festival).contains("Friday, December 4, 2026 – Sunday, December 6, 2026"),
        "{festival}"
    );

    let review = page("events/review");
    assert!(!date_line(&review).contains("moss-event"), "an ordinary dated article has no event markup");
    assert!(date_line(&review).contains("September 15, 2026"));
}

/// The reading-size control sits on a dated article, not on an event page,
/// where its "Aa" would hang off the end of the event facts.
#[test]
fn event_page_has_no_reading_size_control() {
    let (_cleanup, output) = build_fixture("event-meta-site");
    let page = |p: &str| fs::read_to_string(output.join(p).join("index.html")).unwrap();
    for event in ["events/concert", "events/cancelled", "events/festival"] {
        let html = page(event);
        assert!(!html.contains("font-anchor") && !html.contains("fontPill"), "{event} draws the size control");
    }
    assert!(page("events/review").contains(r#"class="font-anchor""#), "a dated article keeps it");
}

/// Titles of the listing items in `html`, in document order.
fn listing_titles(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"moss-prefix-link-title">(?:<a [^>]*>)?([^<]*)<"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

/// `children_group: upcoming` and the embed's `group:upcoming` put events that
/// have not ended first, soonest first, then everything else newest first; an
/// event with `start` and no `date` sorts by `start`; an item shows its `<time>`
/// with the parts in their own spans, plus its place.
#[test]
fn upcoming_group_orders_events_by_when_and_marks_the_time() {
    let (_cleanup, output) = build_fixture("event-listing-site");
    for page in ["events/index.html", "index.html"] {
        let html = fs::read_to_string(output.join(page)).unwrap();
        assert_eq!(
            listing_titles(&html),
            ["Open Day", "Spring Gala", "Programme Notes", "Old Concert", "Loose Note"],
            "{page}"
        );
        assert!(html.contains(r#"<section class="moss-cards-group" data-group="upcoming">"#), "{page}");
        assert!(html.contains(r#"<section class="moss-cards-group" data-group="earlier">"#), "{page}");
        assert!(
            html.contains(r#"<time class="moss-when" datetime="2099-03-01T19:30"><span class="moss-when-weekday">Sunday</span>, <span class="moss-when-month">March</span> <span class="moss-when-day">1</span>, <span class="moss-when-year">2099</span><span class="moss-when-sep">, </span><span class="moss-when-time">7:30–10:00 PM</span></time><span class="moss-event-sep"> · </span><span class="moss-event-upcoming">Upcoming</span><span class="moss-event-sep"> · </span><span class="moss-event-place">Grand Hall</span>"#),
            "{page}"
        );
    }
}

/// An ungrouped date-sorted listing orders by the when, newest first, and an
/// undated page comes after every dated one.
#[test]
fn ungrouped_date_listing_puts_undated_pages_last() {
    let (_cleanup, output) = build_fixture("event-listing-site");
    let html = fs::read_to_string(output.join("plain/index.html")).unwrap();
    assert_eq!(
        listing_titles(&html),
        ["Spring Gala", "Open Day", "Programme Notes", "Old Concert", "Loose Note"]
    );
}
