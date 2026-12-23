//! App-shell token drift detection.
//!
//! `@symbiosis-lab/moss-ui/ui/styles/shared/tokens.css` defines CSS custom properties consumed
//! by the Tauri app shell. A subset of those properties share their name with
//! tokens in `crates/moss-core/src/contract/tokens.json` (the site-token SSOT).
//!
//! The two contexts are intentionally separate rendering surfaces (the app shell
//! needs its own dark palette, shorter font stacks without CJK fallbacks, etc.),
//! so the values MUST NOT be force-unified. Instead, this test enforces:
//!
//!   For every token name that appears in BOTH files:
//!   - If it is listed in `INTENTIONALLY_DIVERGENT` (bucket B), no value check.
//!   - Otherwise (bucket A — mirrored), its light-mode value in tokens.css must
//!     exactly equal the tokens.json `$value` (or `$value.light` for dual-mode).
//!
//! A guard rather than a generated block, because the app shell has pervasive
//! intentional dark-mode divergences that a generated block would overwrite; the
//! allow-list IS the specification of intentional divergences.
//!
//! Buckets:
//!   A — mirrored: light values match tokens.json exactly.
//!   B — intentionally divergent: listed in INTENTIONALLY_DIVERGENT.
//!   C — app-only: not present in tokens.json at all; not checked here.
//!
//! When a tokens.json token value changes, the CI will catch accidental drift here.
//! When an intentional divergence is introduced, add the name to the allow-list
//! with a comment explaining why.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::open_crate;
use open_crate::open_crate_dir;

/// Token names (without `--` prefix) that share a name with a tokens.json token
/// but carry intentionally different values in tokens.css (bucket B).
///
/// Each entry documents WHY the value diverges — review these on any change.
const INTENTIONALLY_DIVERGENT: &[(&str, &str)] = &[
    // --- Font stacks ---
    // tokens.json body stack includes CJK fallbacks (PingFang SC, Microsoft YaHei,
    // Noto Sans SC, etc.) for site readers. The app-shell editor chrome does not
    // render multilingual reader text, so uses a compact system-ui stack.
    ("moss-font-body", "app-shell uses compact system-ui stack; site uses full CJK fallback stack"),
    // tokens.json mono stack includes many named monospace faces (Cascadia Code,
    // SF Mono, JetBrains Mono, Menlo, Consolas, Liberation Mono, Courier New).
    // App-shell editor already has a minimal set that covers macOS + Linux; the
    // extra faces add bundle size for no visual difference in the app.
    ("moss-font-mono", "app-shell uses compact 3-face mono stack; site stack includes Cascadia/JetBrains/Menlo/Consolas"),

    // --- Accent hover ---
    // tokens.json uses color-mix(in oklch, ...) which is supported by all modern
    // browsers. The app-shell historically used a hardcoded pre-computed value
    // (#1e3d1e light / #5a8c5a dark). Both are intentionally darker/lighter
    // versions of the accent; the exact shade may diverge over time as the site
    // token evolves its color-mix formula while the app-shell keeps its fixed swatch.
    ("moss-color-accent-hover", "app-shell hardcodes computed swatch; tokens.json uses color-mix(oklch)"),

    // --- Focus ---
    // The site token is the colour a focused text field draws on its own edge;
    // the app shell's is the box-shadow ring its controls draw. Different
    // documents, one name.
    ("moss-focus-ring", "app-shell: box-shadow ring for its controls; site: the text-field edge colour"),

    // --- Dark palette (app-shell calibrated separately from site palette) ---
    // The app-shell dark palette was tuned for WKWebView rendering on macOS
    // (different gamma from browser engines rendering the published site).
    // Light values often match; dark values diverge by a shade or two.
    // The site palette dark values live in tokens.json; the app-shell dark block
    // is hand-tuned for the Artalk and glass-pill dark work.
    ("moss-color-accent", "site has no dark variant in tokens.json (single-value token); app-shell dark block adds one"),
    ("moss-color-bg", "app-shell dark: #1a1816; site dark: #1c1914 (WKWebView gamma calibration)"),
    ("moss-color-text", "app-shell dark: #c8c3bc; site dark: #d4cbba (contrast tuned for app chrome)"),
    ("moss-color-muted", "app-shell dark is tuned to 4.5:1 on its raised surface; site dark #9a9080 (light values match)"),
    ("moss-color-surface", "app-shell dark: #242018; site dark: #252017 (one shade difference)"),
    ("moss-color-text-secondary", "app-shell dark: #a8a39c; site dark: #b0a696 (app chrome has lighter bg)"),
    ("moss-border-light", "app-shell dark: #3a362f; site dark: #332e25 (different border depth)"),
    ("moss-border-medium", "app-shell dark: #4a453c; site dark: #443d32 (different border depth)"),
];

fn tokens_json_path() -> PathBuf {
    open_crate_dir("moss-core")
        .join("src")
        .join("contract")
        .join("tokens.json")
}

/// Path to tokens.css from the workspace root.
fn tokens_css_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css")
}

/// Parse tokens.json and return a map of token-name → light-mode value string.
///
/// For dual-mode tokens (`$value` is an object with `light`/`dark` keys), returns
/// the `light` value. For single-mode tokens, returns the `$value` string directly.
fn parse_tokens_json() -> HashMap<String, String> {
    let json_str =
        std::fs::read_to_string(tokens_json_path()).expect("tokens.json must exist");
    let json: serde_json::Value =
        serde_json::from_str(&json_str).expect("tokens.json must be valid JSON");

    let mut result = HashMap::new();

    let obj = json.as_object().expect("tokens.json root must be an object");
    for (group_key, group_val) in obj {
        if group_key.starts_with('$') {
            continue;
        }
        let group_obj = group_val.as_object().expect("each group must be an object");
        for (token_key, token_val) in group_obj {
            if token_key.starts_with('$') {
                continue;
            }
            let token_obj = token_val.as_object().expect("each token must be an object");
            let value = token_obj.get("$value").expect("token must have $value");

            let light = if value.is_object() {
                // Dual-mode: extract the "light" field.
                value["light"]
                    .as_str()
                    .unwrap_or("")
                    .to_string()
            } else {
                // Single-mode: the $value itself is the (light) value.
                value.as_str().unwrap_or("").to_string()
            };

            result.insert(token_key.clone(), light);
        }
    }
    result
}

/// Extract all `--moss-*: <value>` definitions from the `:root` block in tokens.css.
///
/// This only picks up direct `:root { --moss-...: ...; }` definitions (light mode),
/// not dark-mode overrides in `[data-theme="dark"]` or `@media` blocks.
///
/// Returns a map of token-name (without `--`) → raw value string (trimmed).
fn parse_tokens_css_root() -> HashMap<String, String> {
    let css = std::fs::read_to_string(tokens_css_path()).expect("tokens.css must exist");
    let mut result = HashMap::new();

    // Walk the CSS line-by-line. Track whether we are inside the `:root { }` block
    // (depth=1 means we are inside :root). Stop counting once we leave :root.
    let mut in_root = false;
    let mut depth: i32 = 0;
    'outer: for line in css.lines() {
        let trimmed = line.trim();

        // Detect `:root {` opening
        if !in_root && trimmed.contains(":root") && trimmed.contains('{') {
            in_root = true;
            depth += trimmed.chars().filter(|&c| c == '{').count() as i32;
            depth -= trimmed.chars().filter(|&c| c == '}').count() as i32;
            continue;
        }

        if in_root {
            depth += trimmed.chars().filter(|&c| c == '{').count() as i32;
            depth -= trimmed.chars().filter(|&c| c == '}').count() as i32;

            if depth <= 0 {
                break 'outer;
            }

            // Extract --moss-*: value pairs (depth == 1 means we are in :root directly)
            if depth == 1 {
                if let Some(pos) = trimmed.find(":") {
                    let prop = trimmed[..pos].trim();
                    if prop.starts_with("--moss-") {
                        // Value: everything after the first ':' up to ';' or end-of-value
                        let raw_value = trimmed[pos + 1..].trim();
                        // Strip trailing ';' and any inline comment
                        let value = raw_value
                            .split(';')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .split("/*")
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        // Strip the leading '--'
                        let name = prop.trim_start_matches('-').trim_start_matches('-');
                        result.insert(name.to_string(), value);
                    }
                }
            }
        }
    }
    result
}

/// The main guard test.
///
/// For every token name that appears in BOTH tokens.json AND tokens.css :root,
/// assert either:
///   (a) It is listed in INTENTIONALLY_DIVERGENT (bucket B — value divergence is
///       documented and accepted), or
///   (b) Its tokens.css light value equals the tokens.json light value (bucket A —
///       the mirror must not silently drift).
#[test]
fn app_shell_mirrored_tokens_match_tokens_json() {
    let json_tokens = parse_tokens_json();
    let css_tokens = parse_tokens_css_root();

    let divergent_names: std::collections::HashSet<&str> =
        INTENTIONALLY_DIVERGENT.iter().map(|(n, _)| *n).collect();

    let mut failures: Vec<String> = Vec::new();

    // Collect names present in both
    let mut shared_names: Vec<&str> = json_tokens
        .keys()
        .filter(|name| css_tokens.contains_key(*name))
        .map(|s| s.as_str())
        .collect();
    shared_names.sort();

    for name in &shared_names {
        if divergent_names.contains(*name) {
            // Bucket B — intentional divergence; skip value check.
            continue;
        }

        // Bucket A — must match.
        let json_light = json_tokens[*name].trim().to_string();
        let css_light = css_tokens[*name].trim().to_string();

        if json_light != css_light {
            // Find the documented reason for the divergence to give a helpful message.
            let hint = INTENTIONALLY_DIVERGENT
                .iter()
                .find(|(n, _)| *n == *name)
                .map(|(_, reason)| format!(" (reason: {})", reason))
                .unwrap_or_default();
            failures.push(format!(
                "  --{}: tokens.json=`{}` vs tokens.css=`{}`{}",
                name, json_light, css_light, hint
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "app-shell tokens.css has UNDOCUMENTED drift from tokens.json.\n\
         These token names appear in both files but have different light values,\n\
         and are NOT listed in INTENTIONALLY_DIVERGENT in app_shell_token_guard_test.rs:\n\n\
         {}\n\n\
         Fix options:\n\
         (a) Update tokens.css to match tokens.json (bucket A — intended mirror), or\n\
         (b) Add the name + reason to INTENTIONALLY_DIVERGENT in the test (bucket B).",
        failures.join("\n")
    );

    // Vacuous-pass guard: at least 10 bucket-A tokens must have been checked.
    let bucket_a_count = shared_names
        .iter()
        .filter(|name| !divergent_names.contains(**name))
        .count();
    assert!(
        bucket_a_count >= 10,
        "Expected at least 10 bucket-A (mirrored) tokens to be checked, found {}. \
         This may indicate a test misconfiguration (tokens.css or tokens.json not found).",
        bucket_a_count
    );
}

/// Parse tokens.json and return a map of token-name → dark-mode value string,
/// for tokens that have a dual-mode `$value` object with a `dark` key.
fn parse_tokens_json_dark() -> HashMap<String, String> {
    let json_str =
        std::fs::read_to_string(tokens_json_path()).expect("tokens.json must exist");
    let json: serde_json::Value =
        serde_json::from_str(&json_str).expect("tokens.json must be valid JSON");

    let mut result = HashMap::new();

    let obj = json.as_object().expect("tokens.json root must be an object");
    for (group_key, group_val) in obj {
        if group_key.starts_with('$') {
            continue;
        }
        let group_obj = group_val.as_object().expect("each group must be an object");
        for (token_key, token_val) in group_obj {
            if token_key.starts_with('$') {
                continue;
            }
            let token_obj = token_val.as_object().expect("each token must be an object");
            let value = token_obj.get("$value").expect("token must have $value");
            if value.is_object() {
                // Dual-mode token: extract the "dark" field.
                if let Some(dark) = value["dark"].as_str() {
                    result.insert(token_key.clone(), dark.to_string());
                }
            }
        }
    }
    result
}

/// Extract all `--moss-*: <value>` definitions from the `[data-theme="dark"]` block
/// in tokens.css (the explicit dark-mode override block).
///
/// Returns a map of token-name (without `--`) → raw value string (trimmed).
fn parse_tokens_css_dark() -> HashMap<String, String> {
    let css = std::fs::read_to_string(tokens_css_path()).expect("tokens.css must exist");
    let mut result = HashMap::new();

    // Walk line-by-line. Enter the [data-theme="dark"] block, collect tokens.
    let mut in_dark = false;
    let mut depth: i32 = 0;
    'outer: for line in css.lines() {
        let trimmed = line.trim();

        if !in_dark
            && (trimmed.contains("[data-theme=\"dark\"]") || trimmed.contains("[data-theme=dark]"))
            && trimmed.contains('{')
        {
            in_dark = true;
            depth += trimmed.chars().filter(|&c| c == '{').count() as i32;
            depth -= trimmed.chars().filter(|&c| c == '}').count() as i32;
            continue;
        }

        if in_dark {
            depth += trimmed.chars().filter(|&c| c == '{').count() as i32;
            depth -= trimmed.chars().filter(|&c| c == '}').count() as i32;

            if depth <= 0 {
                break 'outer;
            }

            if depth == 1 {
                if let Some(pos) = trimmed.find(':') {
                    let prop = trimmed[..pos].trim();
                    if prop.starts_with("--moss-") {
                        let raw_value = trimmed[pos + 1..].trim();
                        let value = raw_value
                            .split(';')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .split("/*")
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let name = prop.trim_start_matches('-').trim_start_matches('-');
                        result.insert(name.to_string(), value);
                    }
                }
            }
        }
    }
    result
}

/// Guard: bucket-A tokens that have a dark value in tokens.json must also match
/// the `[data-theme="dark"]` block in tokens.css.
///
/// The tokens.css comments claim some mirrored (bucket-A) tokens' dark values also
/// match tokens.json ("verified"). This test makes that claim machine-checkable.
#[test]
fn app_shell_dark_block_tokens_match_tokens_json() {
    let json_dark = parse_tokens_json_dark();
    let css_dark = parse_tokens_css_dark();

    let divergent_names: std::collections::HashSet<&str> =
        INTENTIONALLY_DIVERGENT.iter().map(|(n, _)| *n).collect();

    let mut failures: Vec<String> = Vec::new();

    // For each token that has a dark value in tokens.json AND appears in the
    // tokens.css dark block AND is NOT in INTENTIONALLY_DIVERGENT, assert the
    // dark values match.
    let mut shared_dark: Vec<&str> = json_dark
        .keys()
        .filter(|name| css_dark.contains_key(*name))
        .map(|s| s.as_str())
        .collect();
    shared_dark.sort();

    let mut checked = 0usize;
    for name in &shared_dark {
        if divergent_names.contains(*name) {
            // Bucket B — intentional divergence; skip.
            continue;
        }
        // Bucket A with dark value — dark must also match.
        let json_d = json_dark[*name].trim().to_string();
        let css_d = css_dark[*name].trim().to_string();
        checked += 1;

        if json_d != css_d {
            failures.push(format!(
                "  --{}: tokens.json dark=`{}` vs tokens.css dark=`{}`",
                name, json_d, css_d
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "app-shell tokens.css [data-theme=\"dark\"] block has UNDOCUMENTED drift from tokens.json.\n\
         These token dark values appear in both but differ, and are NOT in INTENTIONALLY_DIVERGENT:\n\n\
         {}\n\n\
         Fix options:\n\
         (a) Update tokens.css dark block to match tokens.json (bucket A — intended mirror), or\n\
         (b) Add the name + reason to INTENTIONALLY_DIVERGENT in the test (bucket B).",
        failures.join("\n")
    );

    // Vacuous-pass guard: at least 3 bucket-A dark tokens must be checked
    // (currently: moss-hl-keyword/string/comment/attr/operator all have matching dark values).
    assert!(
        checked >= 3,
        "Expected at least 3 bucket-A tokens with dark values to be checked, found {}. \
         This may indicate a parser misconfiguration.",
        checked
    );
}

/// Smoke test: verify the test infrastructure can read both files.
#[test]
fn tokens_files_are_readable() {
    let json_tokens = parse_tokens_json();
    let css_tokens = parse_tokens_css_root();

    assert!(
        json_tokens.len() >= 30,
        "tokens.json should define >= 30 tokens, found {}",
        json_tokens.len()
    );
    assert!(
        css_tokens.len() >= 20,
        "tokens.css :root should define >= 20 --moss-* properties, found {}",
        css_tokens.len()
    );
}
