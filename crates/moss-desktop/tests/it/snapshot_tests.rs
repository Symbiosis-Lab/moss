//! Snapshot Tests for moss Build Output
//!
//! This suite holds the two sites no engine suite builds: `shortcodes-site` and
//! `link-preview-site`. Every other site's recorded output lives at
//! `crates/moss-build/tests/snapshot_tests.rs`; `build_parity_test.rs` holds
//! the app to the same bytes as the command line.
//!
//! These tests verify that moss build produces consistent, deterministic output.
//!
//! ## Test Strategy
//! - **Full content comparison** for HTML files (with normalization)
//! - **Structure-only comparison** for assets (presence check)
//!
//! ## Running Tests
//! ```bash
//! cargo test -p moss-desktop --test it snapshot_tests::
//! ```
//!
//! ## Updating Snapshots
//! ```bash
//! SNAPSHOTS=overwrite cargo test -p moss-desktop --test it snapshot_tests::
//! ```
//!
//! ## Parallel-safety and determinism
//!
//! Each `run_snapshot_test` call copies its fixture input to a fresh
//! `$TMPDIR/moss_snapshot_test_<uuid>/` directory before building, so
//! concurrent tests cannot share `.moss/build.nosync/` state via the fixture
//! input path. Tests are safe to run with the default `--test-threads`
//! value (number of logical CPUs).
//!
//! Extra/Missing file failures mean stale expected output, not a concurrency
//! bug: re-run
//! `SNAPSHOTS=overwrite cargo test -p moss-desktop --test it snapshot_tests:: -- --test-threads=1`
//! after any output-affecting change.
//!
//! ### Env-var discipline
//!
//! A `[channels.email]` config in a fixture just adds the subscribe form +
//! email CSS to the output — no build path performs network fetches
//! (`fetch_buttondown_username` has no production caller),
//! so snapshot tests stay deterministic and offline.
//!
//! One process-global env var is still read during some code paths:
//!
//! - `MOSS_WATCH_NO_GATE` — read by `build::watch::evaluate_gate` (only
//!   reached from the file-watcher path, never from `build_sync`). Tests
//!   that mutate this var hold `KILL_SWITCH_ENV_LOCK` (private to
//!   `build::watch` tests) for the full set→call→unset sequence.
//!
//! No current snapshot fixture exercises it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::copy_dir;
use copy_dir::copy_dir_recursive;
use walkdir::WalkDir;
use moss_build::moss_paths::MossPaths;

/// What moss writes as a site's favicon when the site has none of its own —
/// the same bytes `shell.rs` includes as `DEFAULT_FAVICON`, read through
/// moss-build's compiled API.
const MOSS_MARK: &str = moss_build::build::page::shell::DEFAULT_FAVICON;

/// Get the project root directory (where Cargo.toml is)
fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Get the test fixtures directory
fn fixtures_dir() -> PathBuf {
    project_root().join("../../apps/desktop/tests").join("fixtures")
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
    // data-source-none, and data-moss-preview for editor scroll-sync.
    // ship_phase strips them for deploy-ready output; normalize_html must
    // strip them too so snapshots are portable between staging/ and deploy.
    let anno_line_re = regex::Regex::new(r#" data-source-line="\d+""#).unwrap();
    normalized = anno_line_re.replace_all(&normalized, "").to_string();
    let anno_fm_re = regex::Regex::new(r#" data-source-fm="[^"]*""#).unwrap();
    normalized = anno_fm_re.replace_all(&normalized, "").to_string();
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
/// This used to be `html` and `css` only, and everything else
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
                // Find first difference position for debugging
                let first_diff = normalized_expected
                    .chars()
                    .zip(normalized_actual.chars())
                    .enumerate()
                    .find(|(_, (a, b))| a != b)
                    .map(|(i, _)| i);

                let diff_info = if let Some(pos) = first_diff {
                    // Slice by char index: byte offsets would split multi-byte UTF-8.
                    let snippet = |s: &str| s.chars().skip(pos.saturating_sub(20)).take(70).collect::<String>();
                    format!(
                        "\n  First diff at char {}: expected '{}' vs actual '{}'",
                        pos,
                        snippet(&normalized_expected),
                        snippet(&normalized_actual)
                    )
                } else if normalized_expected.len() != normalized_actual.len() {
                    format!("\n  Length differs: {} vs {}", normalized_expected.len(), normalized_actual.len())
                } else {
                    String::new()
                };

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
        // Everything else (raster images) is presence-only — see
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
/// to it. Stored raw they could never fail a test, so they would accumulate and
/// every `SNAPSHOTS=overwrite` would produce a huge diff unrelated to the change
/// under review. Writing the compared form makes a regen's diff mean something.
///
/// Two rules, both mirroring the compare side:
///
///   - `is_platform_variant_path` files are NOT written. `_moss/og/<hash>.png`
///     is the case that matters: resvg's output is not byte-stable and the
///     filename is a content hash of it. The card's existence, not its bytes,
///     is the contract.
///   - Every file that reads as UTF-8 is normalized, not just `.html`/`.css`
///     (the extension filter is a compare-side detail). Otherwise `llms.txt`
///     and `_moss/previews.json` keep the per-run site name — the title-less
///     homepage falls back to the temp-dir folder name. Binary files fail
///     `read_to_string` and fall through to a byte copy.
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
        match fs::read_to_string(&path) {
            Ok(content) => fs::write(&dst_path, normalize_html(&content))?,
            Err(_) => {
                fs::copy(&path, &dst_path)?;
            }
        }
    }
    Ok(())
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

/// Run a snapshot test for a given fixture.
fn run_snapshot_test(fixture_name: &str) {
    let fixture_dir = fixtures_dir().join(fixture_name);
    let input_dir = fixture_dir.join("input");
    let expected_dir = fixture_dir.join("expected");

    assert!(input_dir.exists(), "{fixture_name}: no input directory at {input_dir:?}");

    // Create temp directory with unique name
    let temp_dir = std::env::temp_dir().join(format!("moss_snapshot_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    // Cleanup on drop
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp_dir.clone());

    // Copy input to temp directory
    copy_dir_recursive(&input_dir, &temp_dir).expect("Failed to copy input files");

    // Run build using build_sync
    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);

    // Check build succeeded
    assert!(result.is_ok(), "Build failed for {}: {:?}", fixture_name, result);

    let output_dir = MossPaths::new(&temp_dir).staging_dir();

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

// shortcodes-site has a render-gate consumer (card-grid.spec.js).
#[test]
fn snapshot_shortcodes_site() { run_snapshot_test("shortcodes-site"); }

#[test]
fn snapshot_link_preview_site() {
    // Cold-cache snapshot. A one-shot build does fetch link-meta for external
    // grid links, so the fixture's hosts are `.invalid` (never resolve) —
    // with real hosts the output depended on which fetch beat its budget. Each
    // bare-URL card must render as a single `[favicon] domain.com` row,
    // never duplicating the URL as a fake title. This is the regression
    // case observed on a link-list page when the link-meta cache was empty.
    run_snapshot_test("link-preview-site");
}
