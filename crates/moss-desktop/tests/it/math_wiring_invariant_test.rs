//! Sync test: every pulldown-cmark walker must be math-aware — it either
//! handles `Event::InlineMath` / `Event::DisplayMath`, or it declares with
//! `// allow:math-events-ignored <reason>` that ignoring them is correct.
//!
//! Desktop's own `crates/moss-desktop/src` no longer constructs a pulldown-cmark walker
//! directly (all such walkers now live in moss-core/moss-build); the file-level
//! check below stays as a regression guard against that changing, scoped to
//! `crates/moss-desktop/src` only. The match-block-granularity check, its scanner, and
//! `shortcode_sub_parses_use_the_callers_config` had no desktop subject left
//! once the open/ roots were dropped — moss-core and moss-build each carry
//! their own copy of both in `crates/*/tests/math_wiring_invariant_test.rs`.
//!
//! ## Why this exists
//!
//! Turning on `Options::ENABLE_MATH` does not make math render. It makes
//! pulldown emit two NEW leaf events, `InlineMath` and `DisplayMath`. A walker
//! that does not match them does not fall back to the raw text — the events
//! carry the equation and nothing else does, so an unmatched arm **deletes the
//! author's content**. Measured on moss-core's `src/ast/parser.rs` before
//! the arms landed:
//!
//! ```text
//! Energy $E = mc^2$.   →   <p>Energy .</p>
//! ```
//!
//! Silent, total loss, in a build that reports success. Every walker in the
//! repo ends in a catch-all — `parse_inline` has two `_ => (None, 1)` arms,
//! `parse_inline_event` is a whitelist, the newsletter walkers `continue` on
//! unknown events — so this is the default behavior, not an oversight anyone
//! had to commit.
//!
//! ## Why it scans walkers, not just `ENABLE_MATH` sites
//!
//! The obvious test — "any file with `ENABLE_MATH` must have the arms" — is
//! the one that would NOT have caught the real regression shape. Math is
//! granted by a *shared constructor*, `moss_core::ast::parser_options(math)`,
//! and the stated direction of travel is that the remaining
//! hand-rolled `Options` blocks converge on it. The day someone replaces
//! `build/feeds/llms_txt.rs`'s hand-assembled block with `parser_options(true)`
//! — a tidy, obviously-correct-looking dedup — that file starts receiving math
//! events, and the string `ENABLE_MATH` never appears in the diff.
//!
//! So the trigger is the walker, not the flag: constructing a pulldown parser
//! is what obliges you to have an answer about math. The answer may well be
//! "ignoring them is right here" — but it has to be written down.
//!
//! This is the mechanism-vs-wiring lesson applied: a test that pinned only the
//! `ENABLE_MATH` line would pass while the wiring rotted underneath it.
//!
//! ## The marker convention
//!
//! Every legitimate math-blind walker MUST carry a
//! `// allow:math-events-ignored <reason>` comment somewhere in the file. The
//! reason must say why dropping math events cannot lose content — normally
//! because the walker inspects one event kind and passes the source through
//! untouched, rather than rebuilding output from the event stream.
//!
//! ## Two granularities, because file-level alone is insufficient
//!
//! A file-level check (does the file contain `InlineMath`/`DisplayMath`
//! anywhere?) is structurally blind to a SUB-COLLECTOR a few hundred lines
//! from the main walker that drops the same events without ever calling
//! `Parser::new_ext` itself — e.g. the `Tag::Image` alt-text collector
//! (`![alt with $x$](a.png)` loses the `$x$`) or `collect_heading_text`
//! (`## Energy $E=mc^2$` slugs as `energy-`, breaking every link to it).
//! Neither constructs `Options`, yet both live in a file the file-level test
//! already credits with "handling math."
//!
//! moss-core's and moss-build's own copies of this test carry a second,
//! MATCH-BLOCK-granularity check on top of the file-level one below (every
//! `match` whose own arms name `Event::` variants must, in those same arms,
//! handle both math events or carry the marker) — desktop has no walker left
//! for it to check, so only the file-level check remains here.
//!
//! ## What these tests do NOT catch
//!
//! - A walker split across two files (options built in file A, parser
//!   constructed in file B). No such site exists today; both file-level
//!   triggers would have to miss for it to slip.
//! - A walker that matches the math events but renders them WRONG. That is
//!   what `crates/moss-core/tests/it/math_parsing.rs` and the newsletter's own
//!   tests are for; these tests only prove the events are not silently
//!   dropped.
//! - Test-only walkers. Only production source is scanned — a fixture that
//!   drops math is not a user-visible hazard.
//! - Event dispatch that is not a `match` — `if let` / `let … else` chains.
//!   `llms_txt.rs` is one (`let Event::Html(h) = event else { continue };`).
//!   Deliberately out of scope: that shape reads ONE variant and ignores the
//!   rest by construction, so it cannot rebuild output from the stream and
//!   cannot lose content the way an arm-set with a catch-all can. Such files
//!   are still covered by the file-level test above.

use std::fs;
use std::path::{Path, PathBuf};

/// Production source roots, relative to the repo root. Tests are deliberately
/// excluded (see "What this test does NOT catch"). moss-core and
/// moss-build run their own copy (crates/{moss-core,moss-build}/tests).
const SOURCE_ROOTS: &[&str] = &["crates/moss-desktop/src"];

/// Trigger 1 — constructing a pulldown walker over a caller-chosen option set.
/// Whoever passes `Options` in owes an answer about the two math events.
///
/// Plain `Parser::new(` is deliberately NOT a trigger: it takes no options, so
/// `ENABLE_MATH` cannot reach it and no math event can be emitted. The day
/// someone converts such a call to `new_ext` is the day math becomes possible
/// there, and that edit trips this test on its own — so demanding a marker in
/// the meantime would buy nothing and cost every no-options walker a comment.
const WALKER_PATTERNS: &[&str] = &["Parser::new_ext("];

/// Trigger 2 — turning math ON explicitly. Redundant with trigger 1 for every
/// site that exists today, which is the point: it stays true if a future
/// option site is ever separated from its walker.
const MATH_ENABLING_PATTERNS: &[&str] = &["Options::ENABLE_MATH", "parser_options(true)"];

/// Both events must be handled. Matching only one is the half-wired state
/// (display math renders, inline math vanishes) — worse than neither, because
/// it looks like it works.
const MATH_EVENT_PATTERNS: &[&str] = &["InlineMath", "DisplayMath"];

const ALLOW_MARKER: &str = "allow:math-events-ignored";

/// Lines that merely *talk about* the patterns (doc comments, prose) are not
/// walkers. Mirrors `hardlink_invariant_test`'s `is_call_site_line`.
fn is_code_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    !(trimmed.starts_with("//") || trimmed.starts_with("*"))
}

/// Does this file construct a walker or turn math on?
fn math_relevant(content: &str) -> bool {
    content.lines().filter(|l| is_code_line(l)).any(|line| {
        WALKER_PATTERNS.iter().any(|p| line.contains(p))
            || MATH_ENABLING_PATTERNS.iter().any(|p| line.contains(p))
    })
}

/// Does this file handle both math events? Doc comments count here on purpose
/// — a file that names both events in a comment explaining its handling is
/// not the failure mode this test hunts, and requiring code-line-only matches
/// would make the test brittle against `Event::InlineMath(tex) | ...` wrapping.
fn handles_math_events(content: &str) -> bool {
    MATH_EVENT_PATTERNS.iter().all(|p| content.contains(p))
}

#[test]
fn every_pulldown_walker_is_math_aware() {
    let repo_root = repo_root();

    let mut violations: Vec<(PathBuf, String)> = Vec::new();

    for root in SOURCE_ROOTS {
        let root_path = repo_root.join(root);
        assert!(
            root_path.exists(),
            "source root {} not found — did the repo layout move? This test \
             silently passes if its roots are wrong, so the assert is the guard.",
            root_path.display()
        );

        walk_rust_files(&root_path, &mut |path| {
            let Ok(content) = fs::read_to_string(path) else {
                return;
            };
            if !math_relevant(&content) {
                return;
            }
            if handles_math_events(&content) || content.contains(ALLOW_MARKER) {
                return;
            }
            let missing: Vec<&str> = MATH_EVENT_PATTERNS
                .iter()
                .filter(|p| !content.contains(**p))
                .copied()
                .collect();
            violations.push((path.to_path_buf(), missing.join(" + ")));
        });
    }

    if !violations.is_empty() {
        let mut msg = String::from(
            "Found pulldown-cmark walker(s) that neither handle math events nor declare\n\
             that ignoring them is correct.\n\n\
             `Options::ENABLE_MATH` makes pulldown emit `Event::InlineMath` / \
             `Event::DisplayMath`\n\
             as LEAF events. A walker that does not match them DELETES the equation — it does\n\
             not fall back to the source text. Measured before the arms landed:\n\
             `Energy $E = mc^2$.` produced `<p>Energy .</p>` — silent content loss in a build\n\
             that reported success.\n\n\
             Note this fires on constructing a walker, not on the `ENABLE_MATH` string: math\n\
             arrives through the shared `moss_core::ast::parser_options(math)` constructor, so\n\
             a walker can start receiving math events in a diff that never mentions the flag.\n\n\
             Recovery:\n  \
             1. If the walker RENDERS content: add arms for both events. See\n     \
                moss-core's `src/ast/parser.rs` (typed AST) or\n     \
                `crates/moss-desktop/src/infra/newsletter.rs` (email) for the two shapes. Handle BOTH —\n     \
                matching one leaves display math working while inline math vanishes.\n  \
             2. If the walker legitimately ignores math (it inspects one event kind and passes\n     \
                the source through untouched, rather than rebuilding output from the stream):\n     \
                add `// allow:math-events-ignored <reason>` to the file, stating why no content\n     \
                can be lost.\n\nViolations:\n",
        );
        for (path, missing) in &violations {
            let rel = path.strip_prefix(&repo_root).unwrap_or(path).display();
            msg.push_str(&format!("  - {rel}: no handling for {missing}\n"));
        }
        panic!("{msg}");
    }
}

/// The exemption must stay a deliberate, reasoned declaration — not a marker
/// someone pasted to silence the test. If `llms_txt.rs` ever starts rebuilding
/// output from the event stream, its marker becomes a lie and this pins the
/// place to re-read.
#[test]
fn the_only_exemption_is_the_one_we_reasoned_about() {
    let repo_root = repo_root();

    let mut marked: Vec<String> = Vec::new();
    for root in SOURCE_ROOTS {
        walk_rust_files(&repo_root.join(root), &mut |path| {
            let Ok(content) = fs::read_to_string(path) else {
                return;
            };
            if content.contains(ALLOW_MARKER) {
                let rel = path.strip_prefix(&repo_root).unwrap_or(path);
                marked.push(rel.display().to_string().replace('\\', "/"));
            }
        });
    }
    marked.sort();

    assert_eq!(
        marked,
        Vec::<String>::new(),
        "desktop's crates/moss-desktop/src has no `allow:math-events-ignored` marker today — the marked \
         walkers (llms_txt.rs, meta.rs, parser.rs) all moved into crates/{{moss-core,\
         moss-build}}/tests/math_wiring_invariant_test.rs's own copy of this exemption list. If \
         this now finds a marker, a desktop file added one — confirm it and update this list in \
         the same commit."
    );
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/crates/moss-desktop`; the roots span both it and
    // `<repo>/crates`, so anchor at the parent.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop must have a parent (the repo root)")
        .to_path_buf()
}

fn walk_rust_files(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "target" || name.starts_with('.') {
                continue;
            }
            walk_rust_files(&path, visit);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            // Sibling unit-test files (`<name>_tests.rs`, included via
            // `#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;`) hold only test
            // code, and these walkers guard PRODUCTION content loss — a walker in a
            // test cannot silently drop math from a build. The rule also keeps this
            // check file-granular in the right unit: before the test
            // modules, a test walker inside `newsletter.rs` was covered by the math
            // arms its own file-mate declared; splitting the file would otherwise
            // orphan it from those arms and report a violation that did not exist.
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with("_tests.rs") {
                continue;
            }
            visit(&path);
        }
    }
}

// `shortcode_sub_parses_use_the_callers_config` moved outright to
// crates/moss-core/tests/it/math_wiring_invariant_test.rs — its only
// subject was crates/moss-core/src/ast/shortcode_extract.rs.
