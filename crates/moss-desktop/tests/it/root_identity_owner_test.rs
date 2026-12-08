//! Regression guard: only `vault::paths` derives a vault root or its name.
//!
//! Independent root resolvers and basename algorithms disagree on `.`, `..` and
//! trailing slashes, so `moss preview ..` or `moss://deploy?path=.` would build a
//! different site than the same folder given by absolute path.
//!
//! A newtype alone does not hold that line: the next entry point can always type
//! `Path::new(folder_path).file_name()` and be back where we started. This test is
//! what holds it.
//!
//! Four rules, guarding the two halves of "which folder is the root, and what is it
//! called": three catch a re-derived NAME (`file_name()` on a root ident, a second
//! basename algorithm, the deleted `canonicalize(...).file_name()` fallback); the
//! fourth catches a re-derived ROOT (a second `.moss/` walk-up), which is the input
//! the name is taken from.
//!
//! ## What is NOT in scope
//!
//! Only ROOT identity. Deliberately untouched, because they are different jobs:
//!   * per-FILE basenames (`item.source_path.file_name()` in the media pipelines) —
//!     the scanner requires the ident to be the bare receiver, so `item.source_path`
//!     does not match;
//!   * containment canonicalization (~20 `starts_with` guards in `editor/`) and
//!     canonical registry KEYS (plugin manager, preview server, folder session) —
//!     the canonicalize rule matches only the FALLBACK shape, a
//!     `canonicalize(...)` whose result feeds `.file_name()`;
//!   * path abbreviation (`system/utils.rs::get_short_path`, last TWO components) and
//!     sub-folder basenames (`plugins/commands.rs`).
//!
//! ## Scope
//!
//! `crates/moss-desktop/src` only. The engine crates (moss-core, moss-build, moss-cli) each
//! carry their own copy of these four rules over their own `crates/*/src`
//! (`crates/moss-build/tests/it/root_identity_owner_test.rs`).
//!
//! Escape hatch: `// allow:root-name <reason>` on the offending line, matching the
//! `// allow:served-path-url-construct` precedent in `build/served_path.rs`. There
//! are ZERO uses today and adding one should be a review conversation, not a reflex.

use std::fs;
use std::path::{Path, PathBuf};

/// The one module allowed to answer "which folder, and what is it called".
/// The real owner moved to `crates/moss-build`; `src/vault/paths.rs`
/// remains as a re-export shim on the desktop side and stays owner-exempt here.
const OWNER_PREFIXES: &[&str] = &["src/vault/paths"];

fn is_owner(name: &str) -> bool {
    OWNER_PREFIXES.iter().any(|p| name.contains(p))
}

const ALLOW_MARKER: &str = "allow:root-name";

/// Identifiers that name a vault root. `.file_name()` on any of them outside the
/// owner is a re-derivation of a name that already exists on `VaultRoot`.
const ROOT_IDENTS: &[&str] = &[
    // The most common vault-root identifier — `AppState.project_path`,
    // `list_project_tree_impl(project_path)`, `MossPaths::from_project_path`, every
    // `plugins/*`. Its omission was the guard's central hole: a bare
    // `project_path.file_name()` at any entry point slipped straight through the one
    // rule meant to stop exactly that.
    "project_path",
    "folder_path",
    "source_path",
    "project_root",
    "folder_arg",
    "vault_root",
    "root_path",
];

/// Basename algorithms that must not exist a second time in any scanned tree.
///
/// Each is a (opener, finisher) pair matched against the FLATTENED source: the
/// opener starts the walk, the finisher takes the LAST segment. Both must appear in
/// the same statement (no `;` between them). The pair form is what keeps the rule
/// about NAMING a folder rather than about walking a path at all — `i18n/path.rs`
/// walks `components()` to find a language ancestor, `media_collection.rs` takes the
/// second-to-last segment, and `email/drafts.rs` splits on separators to reject a
/// `..` segment. None of those answers "what is this folder called".
const BANNED_ALGORITHMS: &[(&str, &str)] = &[
    // lib.rs's site-ID walk — answers `/a/b/..` with "b", the folder walked OUT of.
    ("components().filter_map", ".last()"),
    // recent_folders' non-Path split — yields "" for a trailing slash, and the
    // fallback then stored the entire absolute path as the display name.
    ("split(['/','\\\\'])", ".next_back()"),
    ("split(['/','\\\\'])", ".last()"),
    ("split(['/','\\\\'])", ".pop()"),
    // `plugins/commands.rs`'s home-election basename — `path.rfind('/')` then a
    // `[idx+1..]` tail. A THIRD basename algorithm, and a WRONG one:
    // it hands `""` as the folder name for a ROOT-level file, so
    // `list_project_tree`'s `is_home` never fires on a self-named root home. Two
    // discriminators keep it about NAMING a folder: the slash in the opener excludes
    // `rfind('.')` (a file extension) and `rfind(':')` (a URL scheme); the `+1..]`
    // finisher — slicing PAST the separator — excludes the `[..idx]` PREFIX slice that
    // takes the DIRECTORY (`scrape/writer.rs` computing parent dirs, a different job
    // that stays legal).
    ("rfind('/')", "+1..]"),
    ("rfind(\"/\")", "+1..]"),
    // The same "index the last slash, take the trailing segment" via a reverse split.
    // Zero sites today (like the walk-up rule) and deliberately narrow: a bare
    // `rsplit('/').next()` is the ubiquitous per-FILE / per-URL basename idiom — 30+
    // legal uses incl. `moss-core`'s own `path_ext`, all excluded by scope — so
    // matching it would flood the guard with exactly the basenames the scope doc keeps
    // out. Only the `rsplitn(_, '/')` form, which no per-file site uses, is a tripwire:
    // a future ROOT-name derivation that reaches for it trips; everyday file basenames
    // do not.
    ("rsplitn(2,'/')", ".next()"),
];

/// Longest statement a basename chain may span before the finisher stops counting as
/// part of the same expression. Generous enough for the deleted 10-line closure.
const CHAIN_WINDOW: usize = 300;

/// The repo checkout root — `crates/moss-desktop/`'s parent.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop has a parent")
        .to_path_buf()
}

/// Every Rust source tree the rules apply to: the app crate's own `src`. The open
/// crates each carry this same scanner over their own `crates/*/src` in the public
/// repo — see the module doc comment.
fn scan_roots() -> Vec<PathBuf> {
    vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")]
}

/// Every Rust file under every scan root.
fn all_rust_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in scan_roots() {
        rust_files(&root, &mut files);
    }
    files
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Repo-relative path with `/` separators, for stable messages and prefix tests.
/// Rooted at the CHECKOUT, not at `crates/moss-desktop/`, so a violation in a workspace crate
/// names the crate (`crates/moss-build/src/…`) instead of an absolute path.
fn rel(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Strip `//` line comments and ALL whitespace, so a method chain reads as one
/// string however it is wrapped or spaced: `Path::new(source_path)\n .file_name()`
/// and `split(['/', '\\'])` collapse to canonical forms the patterns can match.
/// Returns the flattened text plus, for each flattened byte offset, the 1-based
/// source line it came from.
fn flatten(source: &str) -> (String, Vec<usize>) {
    let mut flat = String::with_capacity(source.len());
    let mut lines = Vec::with_capacity(source.len());
    for (idx, raw) in source.lines().enumerate() {
        let code = match raw.find("//") {
            Some(pos) => &raw[..pos],
            None => raw,
        };
        for ch in code.chars().filter(|c| !c.is_whitespace()) {
            for _ in 0..ch.len_utf8() {
                lines.push(idx + 1);
            }
            flat.push(ch);
        }
    }
    (flat, lines)
}

/// Lines carrying the escape hatch, 1-based. Read from the RAW source, because
/// `flatten` strips the comment the marker lives in.
fn allowed_lines(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains(ALLOW_MARKER))
        .map(|(i, _)| i + 1)
        .collect()
}

/// True when `flat[..end]` ends with `<ident>.file_name(` for a bare root ident —
/// i.e. the ident IS the receiver. `item.source_path.file_name()` (a per-file
/// basename) is excluded, because the char before the ident is `.`.
fn ends_with_root_file_name(flat: &str, end: usize) -> Option<&'static str> {
    let head = &flat[..end];
    for ident in ROOT_IDENTS {
        for form in [
            format!("Path::new({ident})"),
            format!("Path::new(&{ident})"),
            format!("&{ident}"),
            (*ident).to_string(),
        ] {
            if !head.ends_with(&form) {
                continue;
            }
            // Reject a longer identifier or a field access: `item.source_path`,
            // `my_folder_path`. `&` and `(` are legitimate leading characters.
            let before = head[..head.len() - form.len()].chars().next_back();
            let bare = form == *ident || form == format!("&{ident}");
            if bare && matches!(before, Some(c) if c == '.' || c.is_alphanumeric() || c == '_') {
                continue;
            }
            return Some(ident);
        }
    }
    None
}

/// Flattened offsets of every `ancestors()` walk in a file that ALSO probes for the
/// `.moss` marker — the `VaultRoot::containing` shape.
///
/// The window is the WHOLE FILE, not a statement: the two halves are a loop header and
/// a loop body, and a re-implementation is free to put the probe in a helper below. A
/// plain `root.join(".moss")` on an already-resolved root (the `.moss/build.nosync` path
/// builders, ~40 sites) has no `ancestors()` walk and is never matched; an
/// `ancestors()` walk that is not hunting the vault marker (`i18n/path.rs` looks for a
/// language ancestor) has no `.moss` probe and is never matched. Only the pair is the
/// second resolver.
fn walk_up_offsets(flat: &str) -> Vec<usize> {
    if !flat.contains("join(\".moss") {
        return Vec::new();
    }
    flat.match_indices("ancestors()").map(|(o, _)| o).collect()
}

#[test]
fn no_file_name_derivation_of_a_vault_root_outside_the_owner() {
    let files = all_rust_files();
    let mut violations = Vec::new();

    for file in &files {
        let name = rel(file);
        if is_owner(&name) {
            continue;
        }
        let source = fs::read_to_string(file).expect("read source");
        let allowed = allowed_lines(&source);
        let (flat, line_of) = flatten(&source);

        for (offset, _) in flat.match_indices(".file_name(") {
            let Some(ident) = ends_with_root_file_name(&flat, offset) else {
                continue;
            };
            let line = line_of.get(offset).copied().unwrap_or(0);
            if allowed.contains(&line) {
                continue;
            }
            violations.push(format!(
                "{name}:{line}: `{ident}.file_name()` re-derives a root name — \
                 read `VaultRoot::name()` instead (the root is already resolved)"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "vault-root names must come from `vault::paths::VaultRoot`, not `Path::file_name`:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_second_basename_algorithm() {
    let files = all_rust_files();
    let mut violations = Vec::new();

    for file in &files {
        let name = rel(file);
        if is_owner(&name) {
            continue;
        }
        let source = fs::read_to_string(file).expect("read source");
        let allowed = allowed_lines(&source);
        // `flatten` drops `//` comments, so a doc comment naming a deleted algorithm
        // — the history this branch wants kept — is never a violation. It also joins
        // continuation lines, so `split(…)\n    .next_back()` cannot hide.
        let (flat, line_of) = flatten(&source);

        for (opener, finisher) in BANNED_ALGORITHMS {
            for (offset, _) in flat.match_indices(opener) {
                // Same statement only: a `.last()` after the next `;` belongs to
                // different code.
                let end = (offset + CHAIN_WINDOW).min(flat.len());
                let stmt = flat[offset..end].split(';').next().unwrap_or("");
                if !stmt.contains(finisher) {
                    continue;
                }
                let line = line_of.get(offset).copied().unwrap_or(0);
                if allowed.contains(&line) {
                    continue;
                }
                violations.push(format!(
                    "{name}:{line}: second basename algorithm `{opener}…{finisher}`"
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "one basename algorithm, in `vault::paths`:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_canonicalize_of_a_root_ident_outside_the_owner() {
    // The fallback shape: `canonicalize(source_path).file_name()` at a
    // CONSUMER. A defensive fallback at one consumer cannot hold an invariant with
    // seventeen others — and this one silently disagreed with `compute_home_overrides`
    // eight lines away, producing a half-canonicalized pair neither function was
    // tested for. Containment guards and registry keys also canonicalize; they are a
    // different job and are not matched, because their result never feeds `file_name`.
    let files = all_rust_files();
    let mut violations = Vec::new();

    for file in &files {
        let name = rel(file);
        if is_owner(&name) {
            continue;
        }
        let source = fs::read_to_string(file).expect("read source");
        let allowed = allowed_lines(&source);
        let (flat, line_of) = flatten(&source);

        for (start, _) in flat.match_indices("canonicalize(") {
            // Bound the window so an unrelated `.file_name()` far below cannot pair
            // with this call: the fallback shape is a single chained expression.
            let end = (start + 240).min(flat.len());
            let Some(hit) = flat[start..end].find(".file_name(") else {
                continue;
            };
            let window = &flat[start..start + hit];
            if window.contains(';') || window.contains('}') {
                continue;
            }
            let line = line_of.get(start).copied().unwrap_or(0);
            if allowed.contains(&line) {
                continue;
            }
            violations.push(format!(
                "{name}:{line}: `canonicalize(...).file_name()` is the deleted \
                 per-consumer fallback — resolve at the entry point and read `VaultRoot::name()`"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "a root name must never be recovered by canonicalizing at a consumer:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_second_moss_marker_walk_up_outside_the_owner() {
    // The OTHER half of "which folder is the root". `VaultRoot::containing` resolves its
    // input before walking, because `Path::new("/a/b/..").parent()` is `/a/b` — an
    // unresolved `ancestors()` walk over `/x/blog/..` silently re-enters the folder the
    // user asked to LEAVE, and a second walk-up that forgets this is the same bug with a
    // new address. The two rules above catch a re-derived NAME; this one catches a
    // re-derived ROOT, which is the input the name is taken from. Zero sites today: the
    // shape lives at `vault/paths.rs` and nowhere else, so this baselines empty and any
    // growth is a new resolver.
    let files = all_rust_files();
    let mut violations = Vec::new();

    for file in &files {
        let name = rel(file);
        if is_owner(&name) {
            continue;
        }
        let source = fs::read_to_string(file).expect("read source");
        let allowed = allowed_lines(&source);
        let (flat, line_of) = flatten(&source);

        for offset in walk_up_offsets(&flat) {
            let line = line_of.get(offset).copied().unwrap_or(0);
            if allowed.contains(&line) {
                continue;
            }
            violations.push(format!(
                "{name}:{line}: a second `.moss/` walk-up — call \
                 `vault::paths::VaultRoot::containing()`, which resolves its input first"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "only `vault::paths` may decide which ancestor owns a path:\n{}",
        violations.join("\n")
    );
}

// `the_scanner_scope_follows_the_code_into_crates` (asserted the app crate plus
// `crates/*/src` were both scanned) had no remaining desktop subject once
// scan_roots() narrowed to crates/moss-desktop/src only — the engine crates' own copy of
// this scanner has no equivalent desktop-boundary assertion to carry either
// (see crates/moss-build/tests/it/root_identity_owner_test.rs's module doc).

/// The guard is only as good as its ability to SEE a violation. Each rule is
/// exercised against synthetic source so a future refactor of the scanner cannot
/// silently turn it into a no-op.
#[test]
fn the_scanner_actually_detects_each_banned_shape() {
    let (flat, _) = flatten("let n = Path::new(source_path)\n    .file_name()\n    .unwrap();");
    let offset = flat.find(".file_name(").expect("chain flattened");
    assert_eq!(
        ends_with_root_file_name(&flat, offset),
        Some("source_path"),
        "a multi-line chain off a root ident must be detected"
    );

    let (flat, _) = flatten("let n = item.source_path.file_name();");
    let offset = flat.find(".file_name(").expect("present");
    assert_eq!(
        ends_with_root_file_name(&flat, offset),
        None,
        "a per-FILE basename off a struct field must NOT be flagged"
    );

    let (flat, _) = flatten("let n = folder_path.file_name();");
    let offset = flat.find(".file_name(").expect("present");
    assert_eq!(ends_with_root_file_name(&flat, offset), Some("folder_path"));

    // The deleted `recent_folders` split, in the spacing it actually shipped with.
    let (flat, _) = flatten("match folder_path.split(['/', '\\\\']).next_back() {");
    assert!(
        BANNED_ALGORITHMS.iter().any(|(o, f)| flat.contains(o) && flat.contains(f)),
        "the shipped spacing of the recents split must still be recognised: {flat}"
    );

    // …but a separator split that is NOT taking a basename stays legal: that is how
    // `email/drafts.rs` rejects a `..` segment in an article ID, and how
    // `i18n/path.rs` finds a language ancestor.
    let (flat, _) = flatten("article_id.split(['/', '\\\\']).any(|seg| seg == \"..\")");
    assert!(
        !BANNED_ALGORITHMS.iter().any(|(o, f)| flat.contains(o) && flat.contains(f)),
        "path-safety validation is a different job and must not be flagged: {flat}"
    );

    // `plugins/commands.rs`'s home-election basename — `rfind('/')` then a `[idx+1..]`
    // tail — is the one that hands `""` for a root-level
    // file and mis-elects the root home. It must be seen, in the spacing it ships with.
    let (flat, _) = flatten(
        "let folder_name = match folder.rfind('/') { Some(idx) => &folder[idx + 1..], None => folder.as_str() };",
    );
    assert!(
        BANNED_ALGORITHMS.iter().any(|(o, f)| flat.contains(o) && flat.contains(f)),
        "the rfind('/') + trailing-slice basename must be recognised: {flat}"
    );

    // …but `rfind` on a NON-path string is a different job: taking the patch component
    // off a version, or an extension off a filename. No slash in the opener, so nothing
    // trips even with the same `[i+1..]` tail — the slash is the whole point.
    let (flat, _) = flatten("let patch = version.rfind('.').map(|i| &version[i + 1..]);");
    assert!(
        !BANNED_ALGORITHMS.iter().any(|(o, f)| flat.contains(o) && flat.contains(f)),
        "rfind on a non-path separator must NOT be flagged: {flat}"
    );

    // …and a `rfind('/')` that slices the PREFIX (`[..idx]`) takes the DIRECTORY, not
    // the basename — that is `scrape/writer.rs` computing parent dirs. The finisher is
    // what separates a name from a dirname, so this slash-bearing rfind stays legal.
    let (flat, _) = flatten("let dirs = relative.rfind('/').map(|i| &relative[..i]);");
    assert!(
        !BANNED_ALGORITHMS.iter().any(|(o, f)| flat.contains(o) && flat.contains(f)),
        "rfind('/') slicing the directory prefix must NOT be flagged: {flat}"
    );

    assert_eq!(allowed_lines("a\n// allow:root-name because X\nb"), vec![2]);

    // The walk-up, in the spacing `VaultRoot::containing` actually ships with.
    let (flat, _) = flatten(
        "for ancestor in start_dir.ancestors() {\n    if ancestor.join(\".moss\").is_dir() {\n",
    );
    assert_eq!(
        walk_up_offsets(&flat).len(),
        1,
        "the `.moss/` walk-up must be detected across lines: {flat}"
    );

    // A `.moss` path built from an ALREADY-resolved root is not a walk-up — that
    // shape is everywhere (`root.join(\".moss\").join(\"build\")`) and must stay legal.
    let (flat, _) = flatten("let dir = root.join(\".moss\").join(\"build\");");
    assert!(
        walk_up_offsets(&flat).is_empty(),
        "joining `.moss` onto a resolved root must NOT be flagged: {flat}"
    );

    // An ancestors() walk that is not looking for a vault root stays legal too.
    let (flat, _) = flatten("let depth = p.ancestors().count();");
    assert!(
        walk_up_offsets(&flat).is_empty(),
        "walking ancestors without probing for the vault marker must NOT be flagged: {flat}"
    );
}
