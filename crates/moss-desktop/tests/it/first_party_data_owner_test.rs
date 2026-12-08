//! moss's own UI must not read moss's own data through the plugin door.
//!
//! # What this guards
//!
//! The plugin file commands (`readProjectFile`, `readSiteFile`, …) exist
//! for **third-party** code, and they fence off
//! `.moss/` — that folder holds the identity secret, every plugin's declared
//! capability grants, and other plugins' stored credentials. The fence is
//! correct and must stay.
//!
//! moss's **own** panels, however, keep their data in exactly that folder. When
//! a first-party module reaches for it through the plugin door, it gets a
//! refusal — and because these commands return a `Result` that a panel
//! typically treats as "no data", the refusal renders as a plausible empty
//! state rather than as an error. That is how an Analytics dashboard reading
//! `readProjectFile('.moss/data/events.jsonl')` would show "No analytics data
//! yet" on every load.
//!
//! So the rule is not "remember to use the right function". The rule is that
//! **each piece of moss's data is read by the module that owns it**, exposed as
//! its own command. If you are about to name a `.moss/` path in the frontend,
//! the file you want has an owner in Rust that should read it for you.
//!
//! # Why a scanner and not a code review
//!
//! Because "nothing legitimate uses that door" is true of plugins and was false
//! of the Analytics panel, and no test notices: every analytics test mocks
//! `commands.readProjectFile`. A rule that lives in a scanner runs on the
//! commit that would reintroduce the coupling.
//!
//! # Scope
//!
//! `apps/desktop/` only — moss's own UI. `plugins/` and `packages/moss-api/` are
//! the plugin side and use these commands legitimately. `apps/desktop/app/bindings.ts`
//! is generated (and only mentions the paths in doc comments).
//!
//! # Escape hatch
//!
//! `// allow:first-party-plugin-door <reason>` on the offending line, matching
//! the `// allow:root-name` precedent in `root_identity_owner_test.rs`. The
//! allowlist is otherwise empty and is meant to stay that way: a legitimate
//! need here is a missing command, not a missing exemption.

use std::fs;
use std::path::{Path, PathBuf};

const ALLOW_MARKER: &str = "allow:first-party-plugin-door";

/// The plugin file commands that take a project-relative path and enforce the
/// `.moss/` fence. These are the doors a first-party caller must not use.
///
/// Not listed: `readPluginFile` / `writePluginFile` / `pluginFileExists`, whose
/// paths are relative to a plugin's own storage directory and carry a different
/// policy; and the no-argument listers, which cannot name a path at all.
///
/// Deleted commands stay listed so re-introducing one is caught here.
const PLUGIN_FILE_COMMANDS: &[&str] = &[
    "readProjectFile",
    "readProjectFileBase64",
    "writeProjectFile",
    "writeProjectFileBinary",
    "readSiteFile",
    "createProjectSymlink",
];

/// The repo checkout root — `crates/moss-desktop/`'s parent.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop has a parent")
        .to_path_buf()
}

/// Every first-party frontend source file the rule applies to.
fn frontend_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(&repo_root().join("apps/desktop"), &mut files);
    files.sort();
    files
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if name == "node_modules" || name == "dist" {
                continue;
            }
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "ts" || e == "js") {
            // Generated: regenerating it is the fix for anything found there.
            if rel(&path) == "apps/desktop/app/bindings.ts" {
                continue;
            }
            out.push(path);
        }
    }
}

/// Repo-relative path with `/` separators, for stable messages.
fn rel(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Strip comments and all whitespace so a call reads as one string however it
/// is wrapped. Returns the flattened text plus, per flattened byte, the 1-based
/// source line it came from.
///
/// Both comment forms go: `//` to end of line, and `/* … */` across lines. A
/// doc comment that spells out `readProjectFile('.moss/…')` as prose is
/// documentation, not a call.
fn flatten(source: &str) -> (String, Vec<usize>) {
    let mut flat = String::with_capacity(source.len());
    let mut lines = Vec::with_capacity(source.len());
    let bytes: Vec<char> = source.chars().collect();
    let mut line = 1usize;
    let mut i = 0usize;
    let mut in_block = false;
    while i < bytes.len() {
        let c = bytes[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if in_block {
            if c == '*' && bytes.get(i + 1) == Some(&'/') {
                in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if c == '/' && bytes.get(i + 1) == Some(&'*') {
            in_block = true;
            i += 2;
            continue;
        }
        if c == '/' && bytes.get(i + 1) == Some(&'/') {
            while i < bytes.len() && bytes[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if !c.is_whitespace() {
            for _ in 0..c.len_utf8() {
                lines.push(line);
            }
            flat.push(c);
        }
        i += 1;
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

/// Whether a project-relative path's first meaningful segment is `.moss`.
///
/// Mirrors `vault::fs`'s own fence: skips `./`, normalizes `\` to `/`, and
/// compares case-insensitively — so `./.moss/x`, `.MOSS/x` and `.moss\x` are
/// all the same reach.
fn first_segment_is_moss(path: &str) -> bool {
    path.replace('\\', "/")
        .split('/')
        .find(|seg| !seg.is_empty() && *seg != ".")
        .is_some_and(|first| first.eq_ignore_ascii_case(".moss"))
}

/// Every top-level argument of the call whose `(` is at byte offset `open`,
/// each paired with the flattened byte offset it starts at.
///
/// All arguments, not just the first: `createProjectSymlink(target, link)`
/// takes two paths, and a `.moss/` reach in the second one is the same reach.
fn arguments_of(flat: &str, open: usize) -> Vec<(String, usize)> {
    let mut args = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut arg = String::new();
    let mut arg_start = open + 1;
    let mut prev = '\0';
    for (idx, c) in flat[open + 1..].char_indices() {
        let at = open + 1 + idx;
        if arg.is_empty() {
            arg_start = at;
        }
        if let Some(q) = quote {
            arg.push(c);
            if c == q && prev != '\\' {
                quote = None;
            }
            prev = c;
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                arg.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                arg.push(c);
            }
            ')' if depth == 0 => {
                if !arg.is_empty() {
                    args.push((arg.clone(), arg_start));
                }
                break;
            }
            ']' | '}' | ')' => {
                depth -= 1;
                arg.push(c);
            }
            ',' if depth == 0 => {
                if !arg.is_empty() {
                    args.push((arg.clone(), arg_start));
                }
                arg.clear();
            }
            _ => arg.push(c),
        }
        prev = c;
    }
    args
}

/// A string literal's contents, if `arg` is exactly one literal (no
/// concatenation, no interpolation before the prefix we care about).
fn literal_contents(arg: &str) -> Option<&str> {
    let mut ch = arg.chars();
    let open = ch.next()?;
    if !matches!(open, '\'' | '"' | '`') {
        return None;
    }
    let rest = &arg[open.len_utf8()..];
    let close = rest.find(open)?;
    Some(&rest[..close])
}

/// Identifiers in this file that are bound to a `.moss/`-prefixed literal, so
/// hoisting the path into a `const` does not slip past the rule.
fn moss_bound_identifiers(flat: &str) -> Vec<String> {
    let mut out = Vec::new();
    for decl in ["const", "let", "var"] {
        let mut from = 0usize;
        while let Some(pos) = flat[from..].find(decl) {
            let at = from + pos;
            from = at + decl.len();
            let after = &flat[from..];
            let Some(eq) = after.find('=') else { continue };
            let name = &after[..eq];
            if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                continue;
            }
            let value = &after[eq + 1..];
            if let Some(lit) = literal_contents(value) {
                if first_segment_is_moss(lit) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// Every violation in one file: `(line, command, argument)`.
fn violations(source: &str) -> Vec<(usize, String, String)> {
    let (flat, line_of) = flatten(source);
    let allowed = allowed_lines(source);
    let bound = moss_bound_identifiers(&flat);
    let mut found = Vec::new();

    for command in PLUGIN_FILE_COMMANDS {
        let needle = format!("{command}(");
        let mut from = 0usize;
        while let Some(pos) = flat[from..].find(&needle) {
            let at = from + pos;
            from = at + needle.len();
            let open = at + needle.len() - 1;

            // `commands.readProjectFile(` and a bare `readProjectFile(` both
            // count; `mockReadProjectFile(` does not — a different symbol.
            let preceded_by_ident = flat[..at]
                .chars()
                .last()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$');
            if preceded_by_ident {
                continue;
            }

            for (arg, arg_off) in arguments_of(&flat, open) {
                let reaches_moss = match literal_contents(&arg) {
                    Some(lit) => first_segment_is_moss(lit),
                    None => bound.iter().any(|b| *b == arg),
                };
                if !reaches_moss {
                    continue;
                }
                let line = line_of.get(arg_off).copied().unwrap_or(0);
                if allowed.contains(&line) {
                    continue;
                }
                found.push((line, (*command).to_string(), arg.clone()));
            }
        }
    }
    found
}

// ── The rule ────────────────────────────────────────────────────────────────

#[test]
fn no_first_party_module_reads_moss_data_through_the_plugin_door() {
    let mut offenders = Vec::new();
    for file in frontend_files() {
        let Ok(source) = fs::read_to_string(&file) else { continue };
        for (line, command, arg) in violations(&source) {
            offenders.push(format!("{}:{line}  {command}({arg})", rel(&file)));
        }
    }

    assert!(
        offenders.is_empty(),
        "\nmoss's own UI is reading moss's own data through the plugin door.\n\
         The plugin file commands fence off `.moss/` to keep third-party code away from\n\
         the identity secret, so these calls FAIL — and a panel that treats the failure\n\
         as \"no data\" renders a convincing empty state instead of an error.\n\n\
         Fix: have the Rust module that owns the file read it, and expose that as its own\n\
         command registered in `registry.rs` (see `read_analytics_events` for the shape).\n\n\
         Offenders:\n  {}\n",
        offenders.join("\n  ")
    );
}

// ── The scanner detects what it claims to ──────────────────────────────────

/// The shape that actually shipped, verbatim from `analytics.ts` as it once
/// stood. The rule has to be red on this line — a rule
/// that only catches the commit which introduced the fence would
/// stay green for months while the coupling sat there waiting.
#[test]
fn the_scanner_is_red_on_the_line_that_shipped() {
    let source = "const fileResult = await commands.readProjectFile('.moss/data/events.jsonl');";
    let found = violations(source);
    assert_eq!(found.len(), 1, "expected exactly one violation, got {found:?}");
    assert_eq!(found[0].1, "readProjectFile");
}

#[test]
fn the_scanner_detects_each_evasion() {
    for (label, source) in [
        ("double quotes", "commands.readProjectFile(\".moss/data/events.jsonl\");"),
        ("template literal", "commands.readProjectFile(`.moss/data/events.jsonl`);"),
        ("dot-slash prefix", "commands.readProjectFile('./.moss/data/events.jsonl');"),
        ("uppercase", "commands.readProjectFile('.MOSS/data/events.jsonl');"),
        ("backslashes", "commands.readProjectFile('.moss\\\\data\\\\events.jsonl');"),
        ("bare call", "readProjectFile('.moss/x');"),
        ("wrapped across lines", "commands.readProjectFile(\n  '.moss/data/events.jsonl',\n);"),
        ("second argument present", "commands.writeProjectFile('.moss/config.toml', body);"),
        ("base64 door", "commands.readProjectFileBase64('.moss/identity/public.json');"),
        ("binary door", "commands.writeProjectFileBinary('.moss/x.png', b64);"),
        ("site door", "commands.readSiteFile('.moss/build.nosync/current/index.html');"),
        ("symlink door", "commands.createProjectSymlink('.moss/data/x', 'public/x');"),
        (
            "hoisted into a const",
            "const EVENTS = '.moss/data/events.jsonl';\nawait commands.readProjectFile(EVENTS);",
        ),
    ] {
        assert!(
            !violations(source).is_empty(),
            "scanner missed the {label} form: {source}"
        );
    }
}

#[test]
fn the_scanner_leaves_legitimate_code_alone() {
    for (label, source) in [
        ("ordinary content path", "commands.readProjectFile(articleId);"),
        ("literal content path", "commands.readProjectFile('posts/hello.md');"),
        (
            "classifying a path, not opening one",
            "if (norm === '.moss' || norm.startsWith('.moss/')) return true;",
        ),
        (
            "a `.moss/` mention in prose",
            "/** Reads `.moss/data/events.jsonl` via commands.readProjectFile('.moss/data/events.jsonl'). */",
        ),
        (
            "a line comment mention",
            "// commands.readProjectFile('.moss/data/events.jsonl') used to live here",
        ),
        (
            "a differently-named symbol",
            "mockReadProjectFile('.moss/data/events.jsonl');",
        ),
        (
            "the owning command, which takes no path",
            "const fileResult = await commands.readAnalyticsEvents();",
        ),
        (
            "a `.moss`-prefixed name that is not the `.moss` folder",
            "commands.readProjectFile('.moss-notes/today.md');",
        ),
    ] {
        assert!(
            violations(source).is_empty(),
            "scanner false-positived on {label}: {source} → {:?}",
            violations(source)
        );
    }
}

#[test]
fn the_escape_hatch_works_and_is_line_scoped() {
    let hatched = "commands.readProjectFile('.moss/x'); // allow:first-party-plugin-door test";
    assert!(violations(hatched).is_empty(), "marker must silence its own line");

    let neighbour = "// allow:first-party-plugin-door test\ncommands.readProjectFile('.moss/x');";
    assert!(
        !violations(neighbour).is_empty(),
        "marker must not silence the following line"
    );
}

#[test]
fn the_scanner_scope_actually_finds_frontend_files() {
    let files = frontend_files();
    assert!(
        files.len() > 50,
        "expected to scan the frontend tree, found {} files — has the tree moved?",
        files.len()
    );
    assert!(
        files.iter().any(|f| rel(f) == "apps/desktop/app/settings/sections/analytics.ts"),
        "the panel this rule exists for must be in scope"
    );
    assert!(
        !files.iter().any(|f| rel(f) == "apps/desktop/app/bindings.ts"),
        "generated bindings must stay out of scope"
    );
}
