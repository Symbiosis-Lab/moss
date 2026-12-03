//! Source-scanner sync tests for the moss component contract.
//!
//! Three complementary checks — one per consumer of the contract. Rust emits
//! the classes, `site.css` styles them, and the site JavaScript *reads* them.
//! All three have to agree.
//!
//! 1. `emitter_classes_match_components_table` (Rust → COMPONENTS):
//!    walks emitter Rust source for `class="..."` string literals and
//!    verifies every emitted class is declared in `COMPONENTS`. Scoped to
//!    this crate's own `crates/moss-desktop/src/build` — moss-core's own copy of this
//!    scan (crates/moss-core/tests/it/components_sync_test.rs) covers its
//!    own `src`.
//!
//! 2. `css_selectors_match_components_table` (site.css → COMPONENTS): moved
//!    wholesale to moss-core's own copy of this test — it only ever touched
//!    open/ files (site.css + COMPONENTS), per the same doc.
//!
//! 3. `site_js_selectors_match_components_table` (site JS → COMPONENTS):
//!    walks `apps/desktop/site/**/*.ts` — the JavaScript moss ships *into built
//!    sites* — for the selector strings handed to `querySelector`,
//!    `querySelectorAll`, `closest` and `matches`, and verifies every class
//!    they look for is either a live `COMPONENTS` entry or an explicitly
//!    justified entry in `SITE_JS_ALLOWLIST` (a class the JS creates itself).
//!    A selector that matches nothing fails silently at runtime: the site
//!    still renders, the feature just never happens, and the module's own
//!    tests stay green because they build the element they want to find.
//!
//! ## Limitations
//!
//! These are best-effort scanners, not structural-completeness guarantees.
//! False negatives include:
//! - Classes assembled via `format!("moss-{kind}")`
//! - Classes in lol_html rewriters whose strings don't match `class="..."`
//! - Classes in test fixtures (skipped by the scanner)
//!
//! The site-JS scanner reads only the string handed *directly* to the call, so
//! it does not see:
//! - a selector held in a `const` and passed by name (`querySelectorAll(SEGMENT)`
//!   in `nav/breadcrumb-hint.ts`, `closest(JUNK_SELECTOR)` in `block-text.ts`) —
//!   in both current cases the same classes are also queried inline elsewhere,
//!   so nothing is lost today, but a new const-only selector would go unchecked
//! - a template literal containing `${…}`, which is assembled at runtime and is
//!   not a selector until it runs
//! - element identity: it checks that a class *exists* in the contract, not that
//!   the emitted element it names is the one the script expects to find
//!
//! PR review is the backstop.

use moss_core::contract::components::COMPONENTS;
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use walkdir::WalkDir;

use crate::open_crate;
use open_crate::open_crate_dir;

/// Classes moss emits that are deliberately NOT part of the site contract.
///
/// The bar is high: the class must belong to a self-contained document moss
/// generates whole, carrying its own scoped styles, where no site stylesheet
/// and no theme can reach it. A class that appears in a page moss builds is
/// contract, however short its name.
const EMITTER_ALLOWLIST: &[(&str, &str)] = &[
    (
        "d",
        "notebook.rs: loading-dots element in the standalone Jupyter iframe wrapper, styled only by that document's own inline `#ld .d` rule",
    ),
    (
        "f",
        "notebook.rs: filename element in the same wrapper, styled only by its inline `#ld .f` rule",
    ),
];

/// Directories to scan for emitter source (paths relative to workspace root).
/// moss-core's own copy of this scan covers its own `src`.
const EMITTER_ROOTS: &[&str] = &["crates/moss-desktop/src/build"];

/// Files / paths to skip even within scan roots (substring matches).
const SKIP_PATHS: &[&str] = &[
    // The components table itself contains class names in string literals.
    "contract/components.rs",
    // Test fixtures aren't emitters — they're sample data.
    "tests/fixtures",
    // Sibling unit-test files (`<name>_tests.rs`, included via
    // `#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;`) hold ONLY test
    // code, so their HTML is sample data for the same reason `tests/fixtures`
    // is. Until the test modules were extracted, this rule was true only by accident: the
    // fixtures sat inline in the emitter file, where an earlier unterminated
    // `class="` fragment in the prod half would consume the `class=` of a
    // later fixture and hide it from this non-overlapping scan. Extraction
    // removed that masking and surfaced `moss-gridxyz` — a deliberately
    // INVALID class asserted by `grid_start_re_rejects_non_grid`, which must
    // never be added to COMPONENTS. Skipping the file makes the intent above
    // ("test fixtures aren't emitters") hold by rule instead of by luck.
    "_tests.rs",
];

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // CARGO_MANIFEST_DIR is crates/moss-desktop/. Workspace root is parent.
    manifest_dir.parent().and_then(std::path::Path::parent).expect("workspace root").to_path_buf()
}

/// Every `.css` file the custom-prop scanners below should read: the flat
/// sheets directly under `css_dir` (site.css, email.css, …) plus the
/// `site/` partials (vertical.css, callouts.css, …) that `emit/stylesheet.rs`
/// concatenates in for `typesetting = "vertical"` sites. A one-level, non-css
/// `fs::read_dir` here used to miss `site/` entirely, so a hook read only from
/// a partial (`--moss-vertical-grid-card-outdent` in vertical.css) came back
/// "undeclared" from one test and "dead" from the other, whichever way it
/// was written first — CUSTOM_PROPS and the CSS agreed and both tests still
/// disagreed with them.
fn custom_prop_scan_paths(css_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for dir in [css_dir.to_path_buf(), css_dir.join("site")] {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|e| e.to_str()) == Some("css") {
                paths.push(path);
            }
        }
    }
    paths
}

/// Returns `true` if `s` is plausibly a real CSS class identifier.
///
/// CSS class names (per CSS Syntax Module L3) are sequences of name code
/// points: ASCII letters, digits, `-`, `_`, U+0080+, and CSS escapes. They
/// cannot start with a digit (after an optional leading `-`).
///
/// This filter is intentionally narrow: it rejects anything containing
/// regex/grammar metacharacters or trailing `-` (a typical runtime-concat
/// fragment), which is the only way false positives reach the matcher in
/// practice (`r#"<div class="moss-grid(?: ..."#` and
/// `r#"<div class="moss-callout moss-callout-"#` + `{kind}`).
fn is_valid_css_class(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    // Reject runtime-concat fragments like `moss-callout-` (the literal
    // ends with `-` because the variant is appended via `push_str(&kind)`).
    if s.ends_with('-') {
        return false;
    }
    // Reject anything outside the plausible identifier alphabet. We don't
    // need to handle CSS escapes — moss never emits them.
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[test]
fn emitter_classes_match_components_table() {
    // Pattern: class="<one-or-more-classes>"  capturing the inside.
    // We grab the whole quote contents, then split on whitespace.
    let class_re = Regex::new(r#"class="([^"]+)""#).unwrap();
    let workspace_root = workspace_root();
    let mut emitted: HashSet<String> = HashSet::new();

    for root in EMITTER_ROOTS {
        let scan_dir = workspace_root.join(root);
        if !scan_dir.exists() {
            continue;
        }
        for entry in WalkDir::new(&scan_dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            // Normalize so the `/`-separated SKIP_PATHS match on Windows too.
            let path_str = path.to_string_lossy().replace('\\', "/");
            if SKIP_PATHS.iter().any(|skip| path_str.contains(skip)) {
                continue;
            }
            let Ok(raw_content) = fs::read_to_string(path) else { continue };
            // Strip #[cfg(test)] blocks so that class literals used in
            // negative/regression test fixtures (e.g. `moss-gridxyz` in
            // `grid_post.rs`) don't get reported as emitted classes.
            let content =
                unescape_quotes(&strip_line_comments(&strip_cfg_test_blocks(&raw_content)));
            for cap in class_re.captures_iter(&content) {
                for class in cap[1].split_whitespace() {
                    if !is_valid_css_class(class) {
                        // Skip regex patterns (`moss-grid(?:`), runtime concat
                        // fragments (`moss-callout-` followed by `{kind}`), and
                        // other non-literal strings the naive `class="..."`
                        // grep can pick up. These are not real emitted classes.
                        continue;
                    }
                    if EMITTER_ALLOWLIST.iter().any(|(c, _)| *c == class) {
                        // Private to a self-contained document moss generates
                        // (see the allowlist for the justification).
                        continue;
                    }
                    // Every class moss emits is governed, whatever it is
                    // called. The prefix used to decide this, which meant the
                    // gate checked 92 of the 189 classes moss actually ships
                    // and the other 97 — `comment-*`, `review-*`, `lightbox*`,
                    // `link-preview*` and the bare co-classes — could be
                    // renamed or dropped with every test still green. The
                    // table is the authority, not the prefix.
                    emitted.insert(class.to_string());
                }
            }
        }
    }

    let declared: HashSet<String> = COMPONENTS.iter().map(|e| e.class.to_string()).collect();

    // Every emitted class must be in COMPONENTS.
    let missing_from_table: Vec<&String> = emitted.difference(&declared).collect();
    if !missing_from_table.is_empty() {
        let list = missing_from_table
            .iter()
            .map(|s| format!("  - {}", s))
            .collect::<Vec<_>>()
            .join("\n");
        panic!(
            "Emitter source emits classes not declared in COMPONENTS:\n{}\n\nAdd them to crates/moss-core/src/contract/components.rs",
            list
        );
    }

    // Every COMPONENTS entry without an emitter call site gets a warning, not a failure.
    // Known false-negative case for runtime-assembled classes.
    let unused_in_emitter: Vec<&String> = declared.difference(&emitted).collect();
    if !unused_in_emitter.is_empty() {
        eprintln!(
            "WARNING: COMPONENTS entries with no emitter call site (may be runtime-assembled or CSS-only):\n  {}",
            unused_in_emitter
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("\n  ")
        );
    }
}

// `css_selectors_match_components_table` moved wholesale to
// crates/moss-core/tests/it/components_sync_test.rs — it only ever read
// open/ files (site.css + COMPONENTS).

/// The site runtime: the TypeScript moss bundles into every built site.
///
/// Deliberately *not* `apps/desktop/app`, the (now-gone) `apps/desktop/bridge`, or the
/// editor. Those drive moss's own windows, whose markup is written in the same
/// repo as the code that queries it — a different contract, checked by a
/// different means. Only the site bundle reads HTML that the Rust build emitted.
///
/// moss-build's site sources, beside their generated outputs.
fn site_js_root() -> PathBuf {
    open_crate_dir("moss-build").join("src/js-src/site")
}

/// Paths skipped inside [`site_js_root`] (substring matches).
const SITE_JS_SKIP_PATHS: &[&str] = &[
    // A unit test builds the DOM it then queries, so its selectors describe
    // the fixture, not moss's output. Including them would let a test that
    // hand-builds `.article-cover` vouch for the production selector that
    // reads it — exactly the circularity that hid the bug this check exists
    // for.
    "__tests__",
];

/// Classes the site JS looks for that moss never emits because the site JS
/// **creates them itself** at runtime. Every entry needs the file that builds
/// the element, so the claim can be checked in one grep.
///
/// This is not a place to park an unexplained failure. If moss emits the class,
/// the fix is a `ComponentEntry`, not a line here — the whole point of the
/// contract is that a theme author can discover the name.
const SITE_JS_ALLOWLIST: &[(&str, &str)] = &[
    // — Selection actions: the share/copy/comment buttons, built in JS on first
    //   selection because they exist only while text is selected.
    ("sel-copy", "button in .sel-popover, created by selection-actions.ts `createPopover()`"),
    ("sel-share", "button in .sel-popover / .mobile-bar, created by selection-actions.ts"),
    ("sel-comment", "button in .sel-popover / .mobile-bar, created by selection-actions.ts"),
    // — Comments: the floating quote card is assembled client-side around a
    //   selection, so nothing in the build emits it.
    ("comment-float-inner", "created by comments/quote-float.ts `ensureShell()`"),
    // — Immersive mode: the fullscreen button is built in JS; places-explorer/embed.ts
    //   only measures it to keep the map clear of it.
    ("immersive-fullscreen-btn", "button created by immersive-mode.ts, queried by places-explorer/embed.ts"),
    // — Phone menu: the open state is a class theme.ts `setMobileMenuOpen()` sets
    //   on `.nav-links`; the build never emits it.
    ("mobile-open", "state class set on .nav-links by theme.ts `setMobileMenuOpen()`"),
    // — Subscribe: the address the confirmation went to, added to the status
    //   after the build.
    ("moss-subscribe-status__to", "span created in .moss-subscribe-status by subscribe/questions.ts `showAddress()`"),
    // — Not JS-created, but deliberately outside the contract: the base-layer
    //   utility moss stamps on a hidden title, shared with theme markup. The
    //   headerless-controls code only reads it to skip a hidden `h1`.
    ("visually-hidden", "base-layer utility from site.css, emitted on a hidden title; queried by nav/nav-island.ts `pageTitle()`"),
];

/// Extracts the class tokens from one CSS selector string.
///
/// Attribute selectors are removed first: `[src^="../"]` contains a `.` that
/// would otherwise read as the start of a class name. What survives is scanned
/// for `.ident` runs, which also splits compound selectors correctly —
/// `.moss-preview-popup.visible` yields both names, and `svg.moss-math` yields
/// only the class.
fn classes_in_selector(selector: &str) -> Vec<String> {
    let attr_re = Regex::new(r"\[[^\]]*\]").unwrap();
    let stripped = attr_re.replace_all(selector, " ");
    let class_re = Regex::new(r"\.([A-Za-z_-][A-Za-z0-9_-]*)").unwrap();
    class_re
        .captures_iter(&stripped)
        .map(|c| c[1].to_string())
        .filter(|c| is_valid_css_class(c))
        .collect()
}

#[test]
fn site_js_selectors_match_components_table() {
    // `.querySelector<HTMLImageElement>(` — the generic argument is optional and
    // routinely present, which is how the original `.article-cover` call site
    // dodged a naive grep. `\s*` spans newlines, so a selector wrapped onto its
    // own line still matches; the literal must follow the paren with nothing but
    // whitespace between, which is what keeps `querySelector(SOME_CONST)` from
    // matching at all. Three quote alternatives rather than one backreference —
    // the `regex` crate has no backreferences.
    let call_re = Regex::new(
        r#"\.(?:querySelectorAll|querySelector|closest|matches)\s*(?:<[^<>()]*>)?\s*\(\s*(?:'([^']*)'|"([^"]*)"|`([^`]*)`)"#,
    )
    .unwrap();

    let workspace_root = workspace_root();
    let scan_dir = site_js_root();
    assert!(scan_dir.is_dir(), "{} must exist", scan_dir.display());

    // class -> the files that query it, for a failure message that says where
    // to go rather than just what is wrong.
    let mut queried: Vec<(String, String)> = Vec::new();
    let mut files_scanned = 0usize;
    for entry in WalkDir::new(&scan_dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ts") {
            continue;
        }
        let path_str = path.to_string_lossy();
        if SITE_JS_SKIP_PATHS.iter().any(|skip| path_str.contains(skip)) {
            continue;
        }
        let Ok(content) = fs::read_to_string(path) else { continue };
        files_scanned += 1;
        let rel = path
            .strip_prefix(&workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        for cap in call_re.captures_iter(&content) {
            // Group 3 is the backtick form. A template literal with an
            // interpolation is assembled at runtime; the fragments around
            // `${…}` are not a selector we can check, so skip the whole call.
            let backticked = cap.get(3);
            if backticked.is_some_and(|m| m.as_str().contains("${")) {
                continue;
            }
            let selector = cap
                .get(1)
                .or_else(|| cap.get(2))
                .or(backticked)
                .expect("one quote alternative matched")
                .as_str();
            for class in classes_in_selector(selector) {
                queried.push((class, rel.clone()));
            }
        }
    }
    assert!(files_scanned > 10, "scanner found only {files_scanned} site TS files — wrong root?");

    let declared_live: HashSet<&str> = COMPONENTS.iter().map(|e| e.class).collect();
    let allowlisted: HashSet<&str> = SITE_JS_ALLOWLIST.iter().map(|(k, _)| *k).collect();

    let mut unknown: Vec<String> = queried
        .iter()
        .filter(|(class, _)| {
            !declared_live.contains(class.as_str()) && !allowlisted.contains(class.as_str())
        })
        .map(|(class, file)| format!("  - .{class}  (queried in {file})"))
        .collect();
    unknown.sort();
    unknown.dedup();

    // The allowlist must not outlive what it excuses. An entry for a class
    // nobody queries any more silently pre-authorises re-adding that selector
    // without justification — the same failure mode `no_exemption_outlives_its_
    // entry` guards for `UNPREFIXED_LEGACY_CLASSES`.
    let queried_names: HashSet<&str> = queried.iter().map(|(c, _)| c.as_str()).collect();
    let stale: Vec<&str> = SITE_JS_ALLOWLIST
        .iter()
        .map(|(k, _)| *k)
        .filter(|k| !queried_names.contains(k))
        .collect();
    assert!(
        stale.is_empty(),
        "SITE_JS_ALLOWLIST excuses classes the site JS no longer queries: {stale:?}\n\
         Drop them — an unused entry pre-authorises a selector nobody has audited."
    );

    if !unknown.is_empty() {
        panic!(
            "Site JavaScript queries classes with no live contract entry:\n{}\n\n\
             A selector that matches nothing does not throw — the feature just \
             never runs, on every page, forever. Decide which of these three it is:\n\
             \x20 1. moss emits the class -> add a ComponentEntry to \
             `crates/moss-core/src/contract/components.rs` (and to \
             UNPREFIXED_LEGACY_CLASSES if it carries no `moss-` prefix), then run \
             `cd crates/moss-desktop && cargo run --bin generate-artifacts --features dev-tools -- contract-docs`.\n\
             \x20 2. the site JS creates the element itself -> add it to \
             SITE_JS_ALLOWLIST in this file, naming the file that creates it.\n\
             \x20 3. neither -> the selector is dead. Delete it, and whatever \
             code it guards.",
            unknown.join("\n")
        );
    }
}

#[test]
fn classes_in_selector_ignores_attribute_values_and_splits_compounds() {
    assert_eq!(classes_in_selector("svg.moss-math, code.moss-math"), ["moss-math", "moss-math"]);
    assert_eq!(classes_in_selector(".moss-preview-popup.visible"), ["moss-preview-popup", "visible"]);
    // The `.` in `../` is part of a path, not a class.
    assert!(classes_in_selector(r#"iframe[src^="../"]"#).is_empty());
    assert_eq!(classes_in_selector(":scope > .comment-replies"), ["comment-replies"]);
}

/// Rewrites `\"` to `"` so the `class="..."` matcher can see markup emitted
/// through an ordinary (non-raw) Rust string literal.
///
/// moss emits HTML two ways. In a raw literal the attribute reads
/// `class="moss-card"` and the matcher finds it; in a normal literal the same
/// attribute is written `class=\"moss-card\"` and the matcher — anchored on a
/// bare `"` — cannot match it at all. That is not a narrow gap: 20 emitter
/// files use the escaped form, and it is the sole reason the `comment-*` and
/// `review-*` families, plus `moss-embed-pending` and `moss-subscribe-script`,
/// were invisible to this test for its whole life. Unescaping first means the
/// scanner reads what the browser will receive, whichever literal form the
/// emitter happened to use.
fn unescape_quotes(src: &str) -> String {
    src.replace("\\\"", "\"")
}

/// Drops whole-line `//` comments (including `///` and `//!` doc comments).
///
/// Documentation quotes markup — `/// Each token is wrapped in `<span
/// class="hl-TYPE">`` — and without this the scanner reports those illustrative
/// names as emitted classes. `hl-TYPE` and a placeholder `X` both reached the
/// missing-from-table list that way.
///
/// Deliberately conservative: only lines whose first non-whitespace is `//` are
/// dropped, never a trailing comment after code. A trailing-comment rule would
/// have to decide whether a `//` sits inside a string literal, and getting that
/// wrong truncates a real emitter line — several are single long raw strings
/// that contain URLs. Every false positive observed in practice came from a
/// whole-line comment, so the cheap rule is also the sufficient one.
fn strip_line_comments(src: &str) -> String {
    src.lines()
        .map(|line| if line.trim_start().starts_with("//") { "" } else { line })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Strips `#[cfg(test)]` blocks from Rust source so that class literals
/// inside test modules don't pollute the emitter scanner.
///
/// Algorithm: scan for the token `#[cfg(test)]`, then from that position
/// skip whitespace + optional `mod <ident>` or other attribute text until
/// the next `{`, track brace depth, and excise the entire span from the
/// `#[cfg(test)]` marker through the matching `}`. Nested braces are
/// handled correctly. Non-test code before or after the block is
/// preserved verbatim.
///
/// Limitations (sufficient for our use-case):
/// - `#[cfg(test)]` inside a string literal would be incorrectly stripped.
///   In practice, emitter source never embeds such strings.
/// - Only the immediate outer block is stripped; inner cfg(test) usages
///   inside a non-test module are not handled (also not a real case in
///   moss emitter code).
fn strip_cfg_test_blocks(src: &str) -> String {
    let marker = "#[cfg(test)]";
    let mut out = String::with_capacity(src.len());
    let mut rest = src;

    while let Some(marker_pos) = rest.find(marker) {
        // Flush everything before the marker.
        out.push_str(&rest[..marker_pos]);
        rest = &rest[marker_pos + marker.len()..];

        // Decide what this attribute applies to. A statement-form item
        // (`#[cfg(test)] use …;` / `const …;` / `static …;` / `type …;`) has no
        // block of its own and ends at the first `;`. We must strip ONLY that
        // statement — scanning to the first `{` would jump past it into a later
        // real block and silently drop emitter `class="moss-…"` literals.
        let next_brace = rest.find('{');
        if let Some(semi) = rest.find(';') {
            if next_brace.map_or(true, |b| semi < b) {
                rest = &rest[semi + 1..];
                continue;
            }
        }
        // Braced item (mod / fn / impl): strip through the matching `}`.
        let brace_start = match next_brace {
            Some(pos) => pos,
            None => {
                // No brace and no statement terminator — keep remainder as-is.
                out.push_str(rest);
                return out;
            }
        };

        // Walk from brace_start tracking depth until the matching `}`.
        let bytes = rest.as_bytes();
        let mut depth = 0usize;
        let mut end = brace_start;
        for (i, &b) in bytes[brace_start..].iter().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = brace_start + i;
                        break;
                    }
                }
                _ => {}
            }
        }

        // Skip past the closing `}`.
        rest = &rest[end + 1..];
    }

    // Flush any remainder after the last stripped block.
    out.push_str(rest);
    out
}

#[test]
fn unescape_quotes_exposes_classes_emitted_through_a_normal_string_literal() {
    // The escaped form, exactly as it appears in emitter source bytes.
    let src = r#"format!("<div class=\"moss-embed moss-embed-pending\">{}</div>", msg)"#;
    let re = Regex::new(r#"class="([^"]+)""#).unwrap();
    // Anchored on a bare quote, the matcher is blind to it...
    assert!(re.captures(src).is_none(), "raw matcher should not see the escaped form");
    // ...and sees both classes once the escapes are removed.
    let unescaped = unescape_quotes(src);
    let caps = re.captures(&unescaped).expect("unescaped form must match");
    assert_eq!(&caps[1], "moss-embed moss-embed-pending");
}

#[test]
fn strip_line_comments_drops_documented_markup_but_keeps_code() {
    let src = concat!(
        "/// Each token is wrapped in `<span class=\"hl-TYPE\">`.\n",
        "    // main_class_attr expands to ` class=\"X\"` when non-empty\n",
        "    let html = r#\"<div class=\"moss-card\">\"#;\n"
    );
    let stripped = strip_line_comments(src);
    assert!(!stripped.contains("hl-TYPE"), "doc-comment markup must be dropped");
    assert!(!stripped.contains("class=\\\"X"), "line-comment markup must be dropped");
    assert!(stripped.contains("moss-card"), "real emitter code must survive");
}

#[test]
fn strip_line_comments_keeps_a_trailing_comment_line_intact() {
    // Conservative by design: a `//` after code is left alone, because
    // deciding whether it sits inside a string literal is what would
    // truncate real emitter lines.
    let src = r#"    let x = "https://example.com"; // note"#;
    assert_eq!(strip_line_comments(src), src);
}

#[test]
fn strip_cfg_test_blocks_removes_test_module_class_literals() {
    let src = "fn a(){ let x=\"class=\\\"moss-real\\\"\"; }\n#[cfg(test)]\nmod tests { let y = \"class=\\\"moss-gridxyz\\\"\"; }\n";
    let stripped = strip_cfg_test_blocks(src);
    assert!(stripped.contains("moss-real"));
    assert!(!stripped.contains("moss-gridxyz"), "cfg(test) class literals must be stripped");
}

#[test]
fn strip_cfg_test_blocks_handles_statement_form_cfg_test() {
    // A statement-form `#[cfg(test)] use …;` has no block of its own. Scanning
    // to the first `{` would jump into the real fn below and over-strip it,
    // silently dropping `moss-real`. The `;`-before-`{` guard prevents that.
    let src = "#[cfg(test)]\nuse foo::Bar;\nfn real() { let s = \"class=\\\"moss-real\\\"\"; }\n";
    let stripped = strip_cfg_test_blocks(src);
    assert!(stripped.contains("moss-real"), "real fn after a cfg(test) use must survive");
    // And a real cfg(test) mod is still stripped.
    let src2 = "#[cfg(test)]\nmod t { let y=\"class=\\\"moss-fake\\\"\"; }\nfn keep(){ let z=\"class=\\\"moss-keep\\\"\"; }\n";
    let s2 = strip_cfg_test_blocks(src2);
    assert!(!s2.contains("moss-fake") && s2.contains("moss-keep"));
}

/// Strips `/* ... */` comments from CSS source. Matches the simple
/// minifier in `build/page/template.rs` — moss never emits CSS with
/// nested or unterminated comments, so this is sufficient.
///
/// Slices the source by byte index rather than pushing `char`-by-`char`
/// from a `&[u8]` cast (which would corrupt multi-byte UTF-8 — site.css
/// genuinely contains em-dashes and other non-ASCII glyphs in comments
/// and value strings, even if the `.moss-*` selector regex never matches
/// them today).
fn strip_css_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(css.len());
    let mut copy_from = 0;
    let mut i = 0;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            // Flush the run before the comment, then skip the comment span.
            out.push_str(&css[copy_from..i]);
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2; // skip closing */
            copy_from = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&css[copy_from..len.min(css.len())]);
    out
}

/// Every escape-hatch custom property moss's stylesheets read must be declared
/// in `CUSTOM_PROPS`.
///
/// These are the theming API in practice. An audit found the two most heavily customized moss sites
/// overrode zero design tokens between them and set six of these — none of which appeared in
/// `moss describe --json` or in any published doc. A property moss reads and
/// nothing declares is a hook no agent can discover.
///
/// Scans every stylesheet under `css_dir`, not just `site.css`: the flat
/// sheets (`email.css` contributes `--moss-radius-md`, `comments.css`
/// re-reads `--moss-error`) and the `site/` partials alike — a hook is no
/// less invisible for living in a sheet the scanner skipped.
///
/// Comments are stripped first, so a property *named* in prose (there is one:
/// `--moss-gallery-share`, discussed and never implemented) does not have to be
/// declared. Only a real `var()` read counts.
#[test]
fn every_escape_hatch_is_declared() {
    // `var(--moss-x, <fallback>)` where the fallback may itself contain
    // balanced parens — `var(--moss-cover-color, var(--moss-bg, …))`.
    let read = Regex::new(r"var\(\s*(--moss-[a-z0-9-]+)\s*,").unwrap();
    // A property with a value somewhere in the sheet is declared, not a hatch.
    let declared_in_css = Regex::new(r"(?m)^\s*(--moss-[a-z0-9-]+)\s*:").unwrap();

    let token_names: HashSet<String> = moss_core::contract::tokens::load_tokens()
        .expect("load tokens")
        .groups
        .iter()
        .flat_map(|g| g.entries.iter())
        .map(|t| format!("--{}", t.name))
        .collect();

    let declared: HashSet<&str> = moss_core::contract::custom_props::CUSTOM_PROPS
        .iter()
        .map(|p| p.name)
        .collect();

    let css_dir = open_crate_dir("moss-build").join("src/assets/css");
    let mut undeclared: Vec<String> = Vec::new();
    for path in custom_prop_scan_paths(&css_dir) {
        let sheet = path.file_name().unwrap().to_string_lossy().to_string();
        let css = strip_css_comments(&fs::read_to_string(&path).expect("read css"));
        let set_here: HashSet<&str> = declared_in_css
            .captures_iter(&css)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        for cap in read.captures_iter(&css) {
            let name = cap.get(1).unwrap().as_str();
            if token_names.contains(name) || set_here.contains(name) || declared.contains(name) {
                continue;
            }
            undeclared.push(format!("{name} (read in {sheet})"));
        }
    }
    undeclared.sort();
    undeclared.dedup();

    assert!(
        undeclared.is_empty(),
        "moss reads custom properties that CUSTOM_PROPS does not declare: {undeclared:#?}\n\
         Add a CustomProp in crates/moss-core/src/contract/components.rs — take the \
         `default` verbatim from the var() call site, and say in `description` what a \
         theme author would be trying to achieve by setting it."
    );
}

/// The inverse: a declared property that moss no longer reads is a lie in the
/// contract, and worse than an omission — an agent that sets it gets silence.
#[test]
fn every_declared_custom_prop_is_read() {
    let css_dir = open_crate_dir("moss-build").join("src/assets/css");
    let mut all = String::new();
    for path in custom_prop_scan_paths(&css_dir) {
        all.push_str(&strip_css_comments(&fs::read_to_string(&path).expect("read css")));
    }

    // Declared for themes to read; moss itself only writes it (the pinned
    // CustomProp description says so). Remove the entry if a stylesheet reads it.
    // --moss-place-land is read by markup moss emits, not by a stylesheet: the
    // place map's SVG land fill (`place_map/svg.rs`) and the places explorer's tiles.
    // --moss-place-focus is the focus ring a linked dot draws in that same SVG
    // (`place_map/svg/dots.rs`).
    // --moss-marquee-speed is read by marquee.js, and --moss-nav-phone by
    // nav-split.ts, through getComputedStyle.
    // The --moss-share-card-* colours, picture and logo are read from the theme by the
    // link-preview card renderer (`og_card/theme.rs`).
    const UNREAD_BY_DESIGN: &[&str] = &[
        "--moss-section-color",
        "--moss-place-land",
        "--moss-place-focus",
        "--moss-marquee-speed",
        "--moss-nav-phone",
        "--moss-share-card-bg",
        "--moss-share-card-ink",
        "--moss-share-card-muted",
        "--moss-share-card-picture",
        "--moss-share-card-logo",
    ];
    let dead: Vec<&str> = moss_core::contract::custom_props::CUSTOM_PROPS
        .iter()
        .map(|p| p.name)
        .filter(|n| !UNREAD_BY_DESIGN.contains(n))
        .filter(|n| !all.contains(&format!("var({n}")) && !all.contains(&format!("var( {n}")))
        .collect();

    assert!(
        dead.is_empty(),
        "CUSTOM_PROPS declares properties no stylesheet reads: {dead:?}\n\
         Remove them, or restore the var() read they document."
    );
}

/// `--moss-nav-width` must stay a component property and never become a token.
///
/// It is guarded from the token side by `test_css_nav_width_not_aliased_in_root`;
/// this asserts the other half of the same rule, so the distinction that guard
/// protects is visible from the contract side too.
#[test]
fn nav_width_is_a_custom_prop_not_a_token() {
    let token_names: HashSet<String> = moss_core::contract::tokens::load_tokens()
        .expect("load tokens")
        .groups
        .iter()
        .flat_map(|g| g.entries.iter())
        .map(|t| format!("--{}", t.name))
        .collect();
    assert!(!token_names.contains("--moss-nav-width"));
    assert!(moss_core::contract::custom_props::CUSTOM_PROPS
        .iter()
        .any(|p| p.name == "--moss-nav-width"));
}
