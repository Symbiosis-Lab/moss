//! Sync test: moss must not launch another application's UI.
//!
//! ## Why this exists
//!
//! moss drives OnionPress's CLI. It does not open OnionPress's windows: progress
//! "surfaces from `~/.onionpress/*.log`", parsed by moss and re-rendered on
//! moss's own surfaces. The rule has been broken before, which is why it is a
//! test and not a comment.
//!
//! Launching the app is wrong on two counts. The vendor's LAUNCH SPLASH
//! (`menubar.py` builds it unconditionally in `__init__`) is a floating panel
//! with no close button, shown over moss on every stack start. And `onionpress
//! start` already revives the menu bar app itself in `ensure_menubar_running()`,
//! so a second launch starts two instances and the loser dies with
//! `[Errno 48] Address already in use`.
//!
//! The rule is NOT "hide the vendor app". The menu bar app is the advanced-user
//! surface and stays available — the launcher starts it, so it is running
//! either way. The rule is that moss does not put another app's window in front
//! of a user who asked moss for something.
//!
//! ## The marker convention
//!
//! Launching is not banned outright — a "Reveal in Finder" or an `open` of a
//! user-chosen document is a legitimate thing moss does on the user's explicit
//! request. Every such call MUST carry `// allow:vendor_ui <reason>` on the same
//! line or the line immediately before, and the reason must say what user action
//! asked for it.
//!
//! ## What this does NOT catch
//!
//! - `NSWorkspace` / `LSOpenCFURLRef` via objc bindings, if a future change
//!   reaches past `std::process::Command`.
//! - A path assembled at runtime and handed to a shell.
//!
//! The scanner targets the form the two regressions actually took.

use std::fs;
use std::path::PathBuf;

use crate::scanned_roots_nonempty as support;
use support::scanned_roots_nonempty;

/// Production code only. Tests may shell out to `open` in scaffolding without
/// any of this mattering — nothing a test spawns reaches a user. The
/// moss-build half of this lint (the stack executor) runs in
/// crates/moss-build/tests.
const SOURCE_ROOTS: &[&str] = &["src"];

/// The call shapes that launch a GUI application on macOS. `NSWorkspace` alone
/// is deliberately NOT here — moss uses it for `setIcon_forFile_options`, which
/// launches nothing, so matching the class name would train people to add
/// markers to calls the rule has no opinion about.
const LAUNCH_CALL_PATTERNS: &[&str] = &[
    "Command::new(\"open\")",
    "launchApplication",
    "openApplicationAtURL",
];

fn is_call_site_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with('*') {
        return false;
    }
    LAUNCH_CALL_PATTERNS.iter().any(|p| line.contains(p))
}

fn has_allow_marker(this_line: &str, prev_line: Option<&str>) -> bool {
    let marker = "allow:vendor_ui";
    this_line.contains(marker) || prev_line.is_some_and(|p| p.contains(marker))
}

#[test]
fn app_launches_carry_allow_marker() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut violations: Vec<(PathBuf, usize, String)> = Vec::new();
    let mut scanned = 0usize;

    for root in SOURCE_ROOTS {
        let root_path = crate_root.join(root);
        if !root_path.exists() {
            continue;
        }
        walk_rust_files(&root_path, &mut |_| scanned += 1);
        walk_rust_files(&root_path, &mut |path| {
            let Ok(content) = fs::read_to_string(path) else {
                return;
            };
            let lines: Vec<&str> = content.lines().collect();
            for (idx, line) in lines.iter().enumerate() {
                if !is_call_site_line(line) {
                    continue;
                }
                let prev = if idx > 0 { Some(lines[idx - 1]) } else { None };
                if !has_allow_marker(line, prev) {
                    violations.push((path.to_path_buf(), idx + 1, line.trim().to_string()));
                }
            }
        });
    }

    scanned_roots_nonempty(&crate_root, SOURCE_ROOTS, scanned);

    if !violations.is_empty() {
        let mut msg = String::from(
            "Found a call that launches another application, with no\n\
             `// allow:vendor_ui <reason>` marker.\n\n\
             moss drives vendor binaries through their CLI and re-renders what the user\n\
             needs on moss's own surfaces. It does not open their windows. This has\n\
             regressed once already: an `open -a OnionPress.app` in `bring_up` popped the\n\
             vendor's launch splash over moss on every stack start, and raced the vendor's\n\
             own launcher for the same process.\n\n\
             Recovery:\n  \
             1. If moss is starting a vendor service: drive its CLI and surface progress\n     \
                yourself. `stack_install/start_progress.rs` is the worked example — it\n     \
                tails the launcher's log and reports into moss's task UI.\n  \
             2. If the user explicitly asked to open something (Reveal in Finder, open a\n     \
                document they chose): add `// allow:vendor_ui <reason>` naming that action.\n\n\
             Violations:\n",
        );
        for (path, line_num, line) in &violations {
            let rel = path.strip_prefix(&crate_root).unwrap_or(path).display();
            msg.push_str(&format!("  - {rel}:{line_num}: {line}\n"));
        }
        panic!("{msg}");
    }
}

fn walk_rust_files(dir: &std::path::Path, visit: &mut dyn FnMut(&std::path::Path)) {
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
            visit(&path);
        }
    }
}
