//! Verification tests: tokens.json is the runtime source of the :root token block.
//!
//! Group 1 (site.css source checks) moved to
//! `crates/moss-build/tests/it/token_emit_test.rs` — those tests only ever
//! read this crate's own `src/assets/css/site.css`.
//! What remains here drives `moss::build_sync`, a desktop-crate-only entry
//! point with no moss-build equivalent, so it stays desktop-only.
//!
//! Tests assert:
//! 1. The emitted `_moss/style.<hash>.css` from a smoke build contains the generated
//!    @layer order declaration first, then `@layer tokens` with :root and dark blocks
//!    including expected token values.

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

// ---- Group 2: smoke build emits tokens in generated stylesheet ----

/// Create a temp directory under target/test-tmp/ (never in $HOME or /tmp per policy).
fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("test-tmp")
        .join("token_emit")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// Build a tiny smoke site and assert the emitted `_moss/style.<hash>.css`
/// contains the generated token layer prefix (layer order + :root blocks).
#[test]
fn smoke_build_stylesheet_contains_generated_token_layer() {
    let tmp = repo_local_temp("smoke");
    let dir = tmp.path();

    // Create a minimal index.md so the build has content to render.
    fs::write(dir.join("index.md"), b"# Smoke\n\nHello world.\n")
        .expect("write index.md");

    // Build the site headlessly.
    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed for smoke site: {:?}", result);

    // Locate the emitted stylesheet under .moss/build.nosync/staging/_moss/
    let staging = MossPaths::new(&dir).staging_dir();
    let moss_dir = staging.join("_moss");
    assert!(moss_dir.exists(), "_moss/ dir must exist after build at {:?}", moss_dir);

    // Find style.<hash>.css
    let style_file = fs::read_dir(&moss_dir)
        .expect("read _moss/")
        .filter_map(|e| e.ok())
        .find(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        });
    let style_file = style_file.expect("must find style.<hash>.css in _moss/");
    let css = fs::read_to_string(style_file.path())
        .expect("read style.<hash>.css");

    // 1. The @layer order declaration must appear near the start.
    // The `plugins` layer sits between `shortcodes` and `themes`.
    assert!(
        css.contains("@layer reset,tokens,base,layout,shortcodes,plugins,themes") ||
        css.contains("@layer reset, tokens, base, layout, shortcodes, plugins, themes"),
        "emitted CSS must contain @layer order declaration (with plugins layer)\nCSS start:\n{}",
        &css[..css.len().min(500)]
    );

    // 2. Light-mode token value for --moss-color-bg must be present.
    assert!(
        css.contains("--moss-color-bg:#faf8f5") || css.contains("--moss-color-bg: #faf8f5"),
        "emitted CSS must contain --moss-color-bg light value (#faf8f5)\nCSS excerpt:\n{}",
        find_excerpt(&css, "--moss-color-bg")
    );

    // 3. Dark-mode token value for --moss-color-bg must be present (in data-theme="dark" block).
    assert!(
        css.contains("--moss-color-bg:#1c1914") || css.contains("--moss-color-bg: #1c1914"),
        "emitted CSS must contain --moss-color-bg dark value (#1c1914)\nCSS excerpt:\n{}",
        find_excerpt(&css, "--moss-color-bg")
    );

    // 4. The generated @layer tokens block must contain the [data-theme="dark"] dark-override
    //    selector (emitted by format_dark_root_block). This is distinct from the
    //    `:root[data-theme="dark"]` selectors in site.css (unrelated rule-level overrides).
    //    We verify that [data-theme="dark"] appears *after* the @layer tokens opening brace
    //    so the assertion cannot be satisfied by site.css content that precedes the token block.
    let layer_tokens_pos = css.find("@layer tokens").expect(
        "emitted CSS must contain @layer tokens block"
    );
    let after_layer_tokens = &css[layer_tokens_pos..];
    assert!(
        after_layer_tokens.contains("[data-theme=\"dark\"]") || after_layer_tokens.contains("[data-theme=dark]"),
        "generated @layer tokens block must contain [data-theme=\"dark\"] dark-override selector\n\
         (format_dark_root_block emits this selector — check tokens.json has dark values)\n\
         Layer tokens excerpt:\n{}",
        &after_layer_tokens[..after_layer_tokens.len().min(500)]
    );

    // 5. No system-preference arm. A built site decides its theme by one key:
    //    shell.html's pre-paint always sets data-theme, so a `@media
    //    (prefers-color-scheme: dark)` twin can never contribute a declaration
    //    and the generator that emitted one was deleted (the
    //    one-key model).
    //    A site keeps its sticky two-state choice and does not follow the OS.
    assert!(
        !css.contains("prefers-color-scheme"),
        "emitted CSS must not carry a prefers-color-scheme arm: data-theme is \
         always set, so the arm is dead under one theme and wrong under the other\n\
         excerpt:\n{}",
        find_excerpt(&css, "prefers-color-scheme")
    );
}

/// Return a short excerpt from `css` around the first occurrence of `needle`
/// (for helpful assertion messages).
fn find_excerpt(css: &str, needle: &str) -> String {
    if let Some(pos) = css.find(needle) {
        let start = pos.saturating_sub(50);
        let end = (pos + needle.len() + 100).min(css.len());
        format!("...{}...", &css[start..end])
    } else {
        format!("(needle '{}' not found)", needle)
    }
}
