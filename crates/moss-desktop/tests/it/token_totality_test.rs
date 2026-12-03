//! Bidirectional token totality test.
//!
//! Builds a smoke site, extracts every `--moss-*` custom-property DEFINITION
//! from the emitted `_moss/style.<hash>.css` (scoped to the `@layer tokens`
//! block, which contains only the generated token prefix — NOT the DEFAULT_CSS
//! rule blocks).
//!
//! Asserts (bidirectional totality):
//!   (a) Every token name defined in the emitted CSS appears in
//!       `describe.tokens`.
//!   (b) Every token name in `describe.tokens` is defined in the emitted CSS.
//!   (c) `describe.tokens` has at least 35 entries (vacuous-pass guard).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use moss_build::moss_paths::MossPaths;

/// Create a temp directory under target/test-tmp/ (repo-local, never $HOME or /tmp).
fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("test-tmp")
        .join("token_totality")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// Build a smoke site and return the contents of the emitted `_moss/style.<hash>.css`.
fn build_smoke_site_and_read_css() -> String {
    let tmp = repo_local_temp("smoke");
    let dir = tmp.path();

    // Minimal site — just an index.md so the pipeline has something to render.
    fs::write(dir.join("index.md"), b"# Token Totality Smoke\n\nHello world.\n")
        .expect("write index.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(
        result.is_ok(),
        "build_sync failed for smoke site: {:?}",
        result
    );

    // The emitted stylesheet lives under .moss/build.nosync/staging/_moss/
    let staging = MossPaths::new(&dir).staging_dir();
    let moss_dir = staging.join("_moss");
    assert!(
        moss_dir.exists(),
        "_moss/ dir must exist after build at {:?}",
        moss_dir
    );

    let style_entry = fs::read_dir(&moss_dir)
        .expect("read _moss/")
        .filter_map(|e| e.ok())
        .find(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy().into_owned();
            s.starts_with("style.") && s.ends_with(".css")
        });

    let style_entry = style_entry.expect("must find style.<hash>.css in _moss/");
    fs::read_to_string(style_entry.path()).expect("read style.<hash>.css")
}

/// Extract the `@layer tokens { … }` block from the (possibly minified) CSS.
///
/// Returns the substring from `@layer tokens{` up to and including its matching `}`.
/// Panics if the block is not found (build must emit it).
fn extract_tokens_layer(css: &str) -> &str {
    let start_needle = "@layer tokens{";
    // Also accept a space-after-keyword variant in case minification varies.
    let start = css
        .find(start_needle)
        .unwrap_or_else(|| {
            css.find("@layer tokens {")
                .expect("emitted CSS must contain @layer tokens{ block")
        });

    // Walk forward to find the matching closing brace (brace depth tracking).
    let mut depth = 0usize;
    for (offset, ch) in css[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &css[start..start + offset + 1];
                }
            }
            _ => {}
        }
    }
    panic!("@layer tokens block has unmatched braces in emitted CSS");
}

/// Extract all unique `--moss-*` custom-property DEFINITION names from `block`.
///
/// A "definition" is matched by the pattern `--moss-[a-z0-9-]+:` which matches
/// the property declaration inside any selector. Values are not captured.
fn extract_css_defined_names(block: &str) -> HashSet<String> {
    // Simple byte-scan: find every occurrence of "--moss-" followed by
    // [a-z0-9-]+ and a colon.
    let mut result = HashSet::new();
    let needle = "--moss-";
    let mut search_from = 0;
    while let Some(pos) = block[search_from..].find(needle) {
        let abs = search_from + pos;
        // Consume the name characters after "--moss-".
        let rest = &block[abs + needle.len()..];
        let name_len = rest
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        if name_len == 0 {
            search_from = abs + needle.len();
            continue;
        }
        // The next character after the name must be ':' for this to be a definition.
        let after_name = rest[name_len..].chars().next();
        if after_name == Some(':') {
            let full_name = format!("moss-{}", &rest[..name_len]);
            result.insert(full_name);
        }
        search_from = abs + needle.len() + name_len;
    }
    result
}

/// Collect all token names from `moss describe --json`.
///
/// Returns a flat `HashSet` of names (without `--` prefix, e.g. `"moss-color-bg"`).
fn collect_describe_token_names() -> HashSet<String> {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss describe --json");

    assert!(
        output.status.success(),
        "moss describe --json failed with stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("describe output must be utf8");
    let json: serde_json::Value =
        serde_json::from_str(&stdout).expect("describe output must be valid JSON");

    let tokens_map = json["tokens"]
        .as_object()
        .expect("describe JSON must have a 'tokens' object");

    let mut names = HashSet::new();
    for (_group, entries) in tokens_map {
        for entry in entries.as_array().expect("token group must be an array") {
            let name = entry["name"]
                .as_str()
                .expect("each token entry must have a string 'name'");
            names.insert(name.to_string());
        }
    }
    names
}

// ---------------------------------------------------------------------------
// The totality test
// ---------------------------------------------------------------------------

#[test]
fn bidirectional_token_totality() {
    // ---- Step 1: Build smoke site, get emitted CSS -------------------------
    let css = build_smoke_site_and_read_css();

    // ---- Step 2: Extract CSS-defined names (scoped to @layer tokens) -------
    let tokens_layer = extract_tokens_layer(&css);
    // Every name defined here must be a real token: the v1.2→v1.3 deprecated
    // aliases are no longer emitted, so the emitted set and describe.tokens must match exactly.
    let css_defined: HashSet<String> = extract_css_defined_names(tokens_layer);

    // ---- Step 3: Collect describe.tokens names -----------------------------
    let describe_names = collect_describe_token_names();

    // ---- Step 4: (c) vacuous-pass guard — minimum token count --------------
    assert!(
        describe_names.len() >= 35,
        "describe.tokens has only {} entries — expected >= 35. \
         This may indicate the binary was not rebuilt or tokens.json was truncated.",
        describe_names.len()
    );

    // ---- Step 5: (a) Every CSS-defined name (minus aliases) must be in describe ----
    let mut css_not_in_describe: Vec<&str> = css_defined
        .iter()
        .filter(|name| !describe_names.contains(*name))
        .map(|s| s.as_str())
        .collect();
    css_not_in_describe.sort();

    assert!(
        css_not_in_describe.is_empty(),
        "Token(s) DEFINED in emitted CSS (@layer tokens) \
         but MISSING from `moss describe --json`:\n  {}\n\n\
         Fix: add the token to tokens.json.",
        css_not_in_describe.join("\n  ")
    );

    // ---- Step 6: (b) Every describe name must be defined in the CSS --------
    let mut describe_not_in_css: Vec<&str> = describe_names
        .iter()
        .filter(|name| !css_defined.contains(*name))
        .map(|s| s.as_str())
        .collect();
    describe_not_in_css.sort();

    assert!(
        describe_not_in_css.is_empty(),
        "Token(s) present in `moss describe --json` but NOT DEFINED in emitted CSS \
         (@layer tokens):\n  {}\n\n\
         Fix: add the token to tokens.json so it is emitted in the generated prefix.",
        describe_not_in_css.join("\n  ")
    );
}
