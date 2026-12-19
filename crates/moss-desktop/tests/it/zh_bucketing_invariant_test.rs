//! Sync test: every `starts_with("zh...")` language check must carry a
//! `// allow:zh_bucket <reason>` marker.
//!
//! ## Why this exists
//!
//! moss supports three languages: En, ZhHans (Simplified Chinese), and
//! ZhHant (Traditional Chinese). A bare `lang.starts_with("zh")` check
//! collapses the two Chinese scripts into one branch — which is how
//! Traditional Chinese sites shipped Simplified comment forms (评论/回复
//! instead of 評論/回覆) and Simplified Buttondown subscribe labels.
//! The bug pattern is always the same: a function takes `lang: &str`
//! instead of `crate::i18n::Language` and re-implements bucketing ad hoc.
//!
//! The fix is structural, not textual: pass `Language` (convert ONCE at
//! the boundary via `Language::from_bcp47_lenient`) and `match` on it —
//! the compiler then forces a ZhHant arm. This scanner exists to stop the
//! `&str` + `starts_with("zh")` pattern from creeping back in.
//!
//! ## The marker convention
//!
//! `starts_with("zh")` is not banned outright — the canonical bucketing
//! implementation (`Language::from_bcp47_lenient` in `src/i18n.rs`) has to
//! string-match tags somewhere, exactly once. Every legitimate use MUST be
//! paired with a `// allow:zh_bucket <reason>` comment on the same line OR
//! the immediately preceding line. The reason must explain why this site is
//! the canonical bucketing (or otherwise cannot take a `Language`).
//!
//! A new `starts_with("zh")` without an `allow:zh_bucket` marker fails this
//! test loudly with the recovery flow (take `crate::i18n::Language` and
//! `match`, or add the marker if this is genuinely the boundary parser).
//!
//! ## What this test does NOT catch
//!
//! - TS-side bucketing: `langBucket()` in `apps/desktop/site/subscribe/i18n.ts`
//!   is the blessed TS twin (documented sync contract with
//!   `Language::from_bcp47_lenient`); ad-hoc `/^zh/` regexes elsewhere in
//!   site JS are caught by review, not this scanner.
//! - Bucketing spelled differently (`contains("zh")`, `== "zh-cn"`). The
//!   scanner targets the idiom moss actually regressed with.

use std::fs;
use std::path::PathBuf;

/// Roots to scan, relative to the crate dir (`crates/moss-desktop/`).
const SOURCE_ROOTS: &[&str] = &["src", "tests"];

/// The call pattern. Covers `starts_with("zh")`, `starts_with("zh-hant")`,
/// etc. — any string-prefix language bucketing on a "zh" tag.
const ZH_BUCKET_PATTERN: &str = "starts_with(\"zh";

fn is_call_site_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    // Skip line comments — they're prose, not invocations.
    if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("*") {
        return false;
    }
    line.contains(ZH_BUCKET_PATTERN)
}

fn has_allow_marker(this_line: &str, prev_line: Option<&str>) -> bool {
    let marker = "allow:zh_bucket";
    this_line.contains(marker) || prev_line.map_or(false, |p| p.contains(marker))
}

fn collect_rust_files(dir: &PathBuf, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn zh_bucketing_requires_allow_marker() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut violations: Vec<String> = Vec::new();

    for root in SOURCE_ROOTS {
        let mut files = Vec::new();
        collect_rust_files(&crate_dir.join(root), &mut files);

        for file in files {
            // Don't flag this scanner's own pattern constants.
            if file.ends_with("zh_bucketing_invariant_test.rs") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&file) else { continue };
            let lines: Vec<&str> = content.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !is_call_site_line(line) {
                    continue;
                }
                let prev = if i > 0 { Some(lines[i - 1]) } else { None };
                if !has_allow_marker(line, prev) {
                    violations.push(format!(
                        "{}:{}: {}",
                        file.strip_prefix(&crate_dir).unwrap_or(&file).display(),
                        i + 1,
                        line.trim()
                    ));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "\n\nFound `starts_with(\"zh...\")` language bucketing without an \
         `// allow:zh_bucket <reason>` marker:\n\n{}\n\n\
         Ad-hoc zh prefix checks collapse Simplified and Traditional Chinese \
         into one branch — this is how zh-hant sites shipped Simplified UI. \
         Fix: take `crate::i18n::Language` (convert once at the boundary via \
         `Language::from_bcp47_lenient`) and `match` on it. If this site IS \
         the canonical boundary parser, add the marker with a reason.\n",
        violations.join("\n")
    );
}
