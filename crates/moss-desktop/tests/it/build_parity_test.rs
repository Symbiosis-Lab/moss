//! Byte-identical build-parity harness.
//!
//! The idea in plain words: build the SAME vault twice, from two independent
//! copies, and require the two output trees to be byte-for-byte identical.
//! No recorded snapshots, no normalization. The snapshot suite
//! (`snapshot_tests.rs`) compares against *recorded* output through a
//! normalizer that redacts timestamps, LQIP bytes, OG-card metadata and more —
//! good for regressions, but a refactor that changes output inside a
//! normalized-away or platform-variant region slips through it. This harness
//! is the complement: an A/B comparison with a full-tree byte diff, so any
//! divergence at all — ordering, encoder bytes, a config migration that one
//! leg applied to the build and the other did not — fails loudly. The claim
//! is over `.moss/build.nosync/staging/`, the site output: what each leg writes back
//! into the vault is out of scope, and does differ by design (the app binary
//! rewrites a legacy `.moss/config.toml` on disk, `moss-cli` migrates it in
//! memory only; `legacy_layout_vault_was_actually_migrated` pins the former).
//!
//! ## A/B legs
//!
//! Leg A is the app binary cargo built for this test (`CARGO_BIN_EXE_moss`);
//! leg B is the open `moss-cli` beside it (built here if need be — see
//! `support/moss_cli_bin.rs`). Two binaries, two vault copies, one output: the
//! harness is the proof that the open binary builds what the app builds,
//! the open-binary claim, over every vault shape below.
//!
//! Either leg can be overridden — for a pre/post-refactor comparison of one
//! binary, or to pin a released artifact:
//!
//! ```bash
//! MOSS_PARITY_BIN_A=/path/to/pre-refactor/moss \
//! MOSS_PARITY_BIN_B=/path/to/post-refactor/moss \
//!   xvfb-run -a cargo test --test build_parity_test
//! ```
//!
//! A missing leg is a **failure**, never a skip — this harness is the proof
//! that a refactor preserved output, and a proof that quietly declines to run
//! is worse than none.
//!
//! ## The vault manifest
//!
//! Mostly REUSED fixture inputs (`tests/fixtures/<name>/input`), plus two
//! vaults that existed nowhere else:
//!
//! - `basic-site`            — plain markdown (reused; snapshot fixture)
//! - `media-site`            — image-bearing pages (reused; snapshot fixture)
//! - `hooks-site`            — plugin-bearing config + installed test plugin
//!                             (reused). Built with plugins ON: both legs must
//!                             run the process hook, and the harness checks the
//!                             marker it writes on each side — presence, not
//!                             bytes, since it carries a timestamp and lives
//!                             under `.moss/plugins/`, outside site output.
//! - `parity-cjk-site`       — NEW. CJK/unicode filenames (Simplified filenames,
//!                             Traditional body), a self-named folder note, and an
//!                             EXIF-rotated JPEG (Orientation=6).
//! - `parity-legacy-layout-site` — "Legacy layout"
//!                             derived from the migration runner's FROM state
//!                             (`infra::config_migrations`): a v0 config (no
//!                             `schema_version`, pre-v2 `[features]` /
//!                             `[analytics]` shapes), a pre-v5 `.moss/.gitignore`
//!                             (bare `data/` + a `!data/redirects.json`
//!                             negation), and the pre-generations output roots
//!                             `.moss/site/` + `.moss/cache/`, which every
//!                             build now retires
//!                             (`moss_paths::retire_legacy_roots`). Every build of it must
//!                             run the migration first; if one leg migrates and
//!                             the other doesn't, the analytics slot and the
//!                             RSS footer diverge and the diff names them.
//!
//! ## What is compared, and the exclusion list
//!
//! Compared: every file under `.moss/build.nosync/staging/`, byte-for-byte, plus the
//! two file SETS. `staging/` and not `current/` because staging is what a
//! headless build materializes synchronously — `current/` is a symlink a
//! detached seal task re-points, so reading it races the build (same reasoning
//! as `dot_path_build_equivalence_test`).
//!
//! Exclusions — each entry must carry its reason, and the list stays minimal:
//!
//! - `_moss/og/*.png` — OG-card bytes come out of resvg rasterizing text with
//!   whatever fonts the host has; the bytes are not part of the user-facing
//!   contract (the snapshot suite excludes the same class via
//!   `is_platform_variant_path`). Their content-hashed *filenames* still reach
//!   the compared HTML, so a real cross-leg divergence is still caught there —
//!   this exclusion only stops the PNG bytes from double-reporting it.
//!
//! Deliberately NOT excluded: LQIP base64 (same encoder, same input ⇒ same
//! bytes; a binary-vs-binary encoder change is a real finding, not
//! noise), feed/sitemap dates (they derive from frontmatter, not build time),
//! and uid values (fixture pages carry explicit `uid:` frontmatter, because
//! `generate_uid()` is random and written back — a page without one would give
//! the two vault copies different uids by design; see
//! `build/render/blocking.rs` uid write-back).
//!
//! ## Running on this box
//!
//! ```bash
//! xvfb-run -a cargo test --test build_parity_test -j 4
//! ```

use std::fs;
use std::path::{Path, PathBuf};

use crate::copy_dir;
use copy_dir::copy_dir_recursive;
use std::process::Command;
use moss_build::moss_paths::MossPaths;

/// Vault manifest: (slot name, fixture input path relative to `tests/fixtures`,
/// whether the build runs its plugins).
const VAULTS: &[(&str, &str, bool)] = &[
    ("plain-markdown", "basic-site/input", false),
    ("media", "media-site/input", false),
    ("plugin-bearing", "hooks-site/input", true),
    ("cjk-unicode-filenames", "parity-cjk-site/input", false),
    ("legacy-layout", "parity-legacy-layout-site/input", false),
];

/// What the hooks-site plugin writes when its process hook ran.
const HOOK_MARKER: &str = ".moss/plugins/test-hook-plugin/hook-executed.marker";

/// Path prefixes excluded from BOTH the file-set and the byte comparison.
/// Every entry needs a reason in the module doc above.
const EXCLUDED_PREFIXES: &[&str] = &[
    // resvg + host-font raster bytes; hashed filenames still compared via HTML.
    "_moss/og/",
];

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("apps/desktop/tests")
        .join("fixtures")
}

use crate::moss_cli_bin;

/// Leg binary: the `MOSS_PARITY_BIN_A` / `MOSS_PARITY_BIN_B` override, else
/// `default` (the app binary for A, the open `moss-cli` for B).
fn leg_binary(var: &str, default: fn() -> PathBuf) -> PathBuf {
    match std::env::var_os(var) {
        Some(p) => {
            let p = PathBuf::from(p);
            assert!(p.is_file(), "{var}={} is not a file", p.display());
            p
        }
        None => default(),
    }
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Run one leg: `moss build <vault>` as a child process, `--no-plugins`
/// unless the slot runs them — and then `--allow-plugins`, since the fixture's
/// plugin came with the folder and nothing has approved it.
fn build_leg(binary: &Path, vault: &Path, run_plugins: bool) {
    let id = crate::socket_id::next();
    let socket = format!("/tmp/moss-parity-test-{}-{}.sock", std::process::id(), id);
    let mut args = vec!["build".to_string(), vault.to_string_lossy().into_owned()];
    args.push(if run_plugins { "--allow-plugins" } else { "--no-plugins" }.to_string());
    let output = Command::new(binary)
        .env("MOSS_MCP_SOCKET", &socket)
        .args(&args)
        .output()
        .expect("spawn moss build");
    assert!(
        output.status.success(),
        "moss build failed for {} using {}:\n--- stdout ---\n{}\n--- stderr ---\n{}",
        vault.display(),
        binary.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn is_excluded(rel: &str) -> bool {
    EXCLUDED_PREFIXES.iter().any(|p| rel.starts_with(p))
}

/// Every emitted file under `.moss/build.nosync/staging/`, relative `/`-form path →
/// raw bytes. Raw bytes, not hashes: the failure report needs the first
/// differing offset.
fn staged_tree(vault: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if let Ok(bytes) = fs::read(&path) {
                let rel = path
                    .strip_prefix(base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if !is_excluded(&rel) {
                    out.insert(rel, bytes);
                }
            }
        }
    }
    let root = MossPaths::new(&vault).staging_dir();
    let mut out = std::collections::BTreeMap::new();
    walk(&root, &root, &mut out);
    out
}

/// First differing byte offset between two buffers (or the shorter length).
fn first_diff_offset(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()))
}

/// Short hex+ascii context window around an offset, for the failure report.
fn context(bytes: &[u8], offset: usize) -> String {
    let start = offset.saturating_sub(24);
    let end = (offset + 40).min(bytes.len());
    String::from_utf8_lossy(&bytes[start..end]).into_owned()
}

const MAX_REPORTED: usize = 10;

/// Build the same fixture vault through leg A and leg B (independent copies)
/// and require byte-identical staging trees.
fn assert_parity((slot, fixture_rel, run_plugins): (&str, &str, bool)) {
    let input = fixtures_dir().join(fixture_rel);
    assert!(input.is_dir(), "fixture missing: {}", input.display());

    let bin_a = leg_binary("MOSS_PARITY_BIN_A", moss_cli_bin::app_binary);
    let bin_b = leg_binary("MOSS_PARITY_BIN_B", moss_cli_bin::cli_binary);
    assert!(bin_a.exists(), "parity[{slot}]: leg A missing at {}", bin_a.display());
    assert!(bin_b.exists(), "parity[{slot}]: leg B missing at {}", bin_b.display());

    let base = std::env::temp_dir().join(format!("moss_parity_{}_{}", slot, uuid::Uuid::new_v4()));
    let _cleanup = Cleanup(base.clone());
    // The vault's *folder name* is the site name, so both copies must share it
    // — and it must not carry a per-run UUID, which would land in <title>.
    let vault_a = base.join("a").join("parity-vault");
    let vault_b = base.join("b").join("parity-vault");
    copy_dir_recursive(&input, &vault_a).expect("copy vault A");
    copy_dir_recursive(&input, &vault_b).expect("copy vault B");

    build_leg(&bin_a, &vault_a, run_plugins);
    build_leg(&bin_b, &vault_b, run_plugins);

    if run_plugins {
        for (leg, vault) in [("A", &vault_a), ("B", &vault_b)] {
            assert!(
                vault.join(HOOK_MARKER).is_file(),
                "parity[{slot}]: leg {leg} did not run the process hook (no {HOOK_MARKER})"
            );
        }
    }

    let tree_a = staged_tree(&vault_a);
    let tree_b = staged_tree(&vault_b);
    assert!(!tree_a.is_empty(), "parity[{slot}]: leg A emitted nothing");

    let mut report: Vec<String> = Vec::new();
    for (path, bytes_a) in &tree_a {
        match tree_b.get(path) {
            None => report.push(format!("only in A: {path}")),
            Some(bytes_b) if bytes_a != bytes_b => {
                let off = first_diff_offset(bytes_a, bytes_b);
                report.push(format!(
                    "differs: {path} (A {} bytes, B {} bytes, first diff at byte {off})\n    A: …{}…\n    B: …{}…",
                    bytes_a.len(),
                    bytes_b.len(),
                    context(bytes_a, off),
                    context(bytes_b, off),
                ));
            }
            Some(_) => {}
        }
        if report.len() > MAX_REPORTED {
            break;
        }
    }
    for path in tree_b.keys() {
        if report.len() > MAX_REPORTED {
            break;
        }
        if !tree_a.contains_key(path) {
            report.push(format!("only in B: {path}"));
        }
    }

    assert!(
        report.is_empty(),
        "parity[{slot}]: {} files in A, {} in B, first {} divergences:\n{}",
        tree_a.len(),
        tree_b.len(),
        report.len().min(MAX_REPORTED),
        report.join("\n")
    );
}

// One test per manifest slot, so a red run names the vault.

#[test]
fn parity_plain_markdown() {
    assert_parity(VAULTS[0]);
}

#[test]
fn parity_media() {
    assert_parity(VAULTS[1]);
}

#[test]
fn parity_plugin_bearing() {
    assert_parity(VAULTS[2]);
}

#[test]
fn parity_cjk_unicode_filenames() {
    assert_parity(VAULTS[3]);
}

#[test]
fn parity_legacy_layout() {
    assert_parity(VAULTS[4]);
}

/// True when the TOML declares a `schema_version` KEY — not merely contains
/// the word.
///
/// The distinction is load-bearing here. The legacy fixture's own header
/// comment explains, in prose, that it must ship *without* `schema_version`,
/// so a plain `contains()` matches that comment and reports the opposite of
/// the truth twice over: it fails the precondition against a perfectly correct
/// fixture, and — worse — it satisfies the post-build assertion for a build
/// that never migrated anything, because the comment survives into the
/// rewritten file. A guard against vacuity that is itself vacuous is the one
/// failure mode this test exists to rule out.
fn declares_schema_version(toml: &str) -> bool {
    toml.lines()
        // Only the part before any `#` can hold a key.
        .map(|line| line.split('#').next().unwrap_or(""))
        .any(|line| line.trim_start().starts_with("schema_version"))
}

/// The legacy-layout vault's builds must have RUN the migration, not merely
/// matched each other — parity of two un-migrated builds would be vacuous.
/// The migration runs in memory: the v1→v2 analytics
/// promotion reaches the emitted HTML, while the config file on disk stays as
/// the author left it, since a build never saves the config.
#[test]
fn legacy_layout_vault_was_actually_migrated() {
    let input = fixtures_dir().join("parity-legacy-layout-site/input");
    let bin = leg_binary("MOSS_PARITY_BIN_A", moss_cli_bin::app_binary);
    assert!(bin.exists(), "leg A missing at {}", bin.display());
    let base = std::env::temp_dir().join(format!("moss_parity_migr_{}", uuid::Uuid::new_v4()));
    let _cleanup = Cleanup(base.clone());
    let vault = base.join("parity-vault");
    copy_dir_recursive(&input, &vault).expect("copy vault");

    // Precondition: the fixture really is at v0 (no schema_version).
    let before = fs::read_to_string(vault.join(".moss/config.toml")).unwrap();
    assert!(
        !declares_schema_version(&before),
        "fixture drifted: the legacy vault must ship WITHOUT schema_version"
    );

    build_leg(&bin, &vault, false);

    let after = fs::read_to_string(vault.join(".moss/config.toml")).unwrap();
    assert_eq!(after, before, "a build must not save the config it read");
    // The same build retires the pre-generations output roots this fixture
    // ships. Asserted here because the unit test beside `retire_legacy_roots`
    // cannot see whether anything calls it.
    //
    // `.moss/cache` is NOT one of them: `retire_legacy_roots`'s own doc
    // comment (moss_paths.rs) says it is the shared store's home:
    // `.moss/cache/` is the content-addressed store's permanent location, so a
    // build leaves it in place rather than deleting it.
    for legacy in [".moss/site"] {
        assert!(
            !vault.join(legacy).exists(),
            "the build did not retire the legacy output root {legacy}"
        );
    }
    // `.moss/cache` is NOT vacuously present: a build recreates that
    // directory itself (it's the live content-addressed store), so `is_dir()`
    // alone would pass even if `retire_legacy_roots` deleted the fixture's
    // copy first. Plant a file the build never writes and confirm IT
    // survives — that is what proves the directory was never retired.
    let sentinel = vault.join(".moss/cache/stale.txt");
    assert!(
        sentinel.exists(),
        "the build tree split made .moss/cache the synced store's permanent home; \
         it should never be retired, but the fixture's pre-existing {} is gone",
        sentinel.display()
    );

    let home = fs::read_to_string(MossPaths::new(&vault).staging_dir().join("index.html")).unwrap();
    assert!(
        home.contains("stats.example.org"),
        "the migrated [services.analytics] script must reach the emitted HTML"
    );
}
