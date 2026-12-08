//! Sync test: a function that exists only to push state to the frontend must
//! actually be called.
//!
//! ## Why this exists
//!
//! `detached_registry::spawn_frontend_forwarder` is the ONLY emitter of the
//! `detached-tasks` event. It was written, documented, and unit-tested — and
//! never called. The registry dutifully recorded progress that nothing read,
//! so an OnionPress stack install sat at the 0% the frontend paints before the
//! invoke and jumped straight to done. Both ends had tests; the wire between
//! them had none, so nothing was red.
//!
//! A unit test
//! proves a function works. Only a call site proves it runs.
//!
//! ## What this asserts
//!
//! Every `fn spawn_*_forwarder` defined under `src/` has at least one call
//! site in a DIFFERENT file. A forwarder referenced only from the module that
//! defines it (or only from its own `#[cfg(test)]` block) is dead by the same
//! mechanism as the original bug.

use std::path::{Path, PathBuf};

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Strip `#[cfg(test)]` modules crudely: a call from inside the defining
/// file's own test module is exactly the false confidence this test exists to
/// remove, and it lives in the same file anyway, so the cross-file rule below
/// already excludes it. This only guards against a stray same-name helper.
fn defines_forwarders(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("pub fn ").or_else(|| line.trim().strip_prefix("fn "))?;
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            (name.starts_with("spawn_") && name.ends_with("_forwarder")).then_some(name)
        })
        .collect()
}

#[test]
fn every_frontend_forwarder_has_a_call_site() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src_root, &mut files);
    assert!(!files.is_empty(), "found no Rust sources under {}", src_root.display());

    let loaded: Vec<(PathBuf, String)> = files
        .into_iter()
        .filter_map(|p| std::fs::read_to_string(&p).ok().map(|s| (p, s)))
        .collect();

    let mut unwired = Vec::new();
    for (def_path, def_src) in &loaded {
        for name in defines_forwarders(def_src) {
            let called_elsewhere = loaded.iter().any(|(other_path, other_src)| {
                other_path != def_path && other_src.contains(&format!("{name}("))
            });
            if !called_elsewhere {
                unwired.push(format!("{}::{name}", def_path.display()));
            }
        }
    }

    assert!(
        unwired.is_empty(),
        "These forwarders are defined but never called from another module, so \
         whatever they push to the frontend never arrives:\n  {}\n\n\
         This is how the stack-install progress bar shipped frozen at 0%: \
         `spawn_frontend_forwarder` was the sole emitter of `detached-tasks` \
         and had no call site. Wire it into `lib::run`'s setup (or delete it \
         if it is genuinely obsolete).",
        unwired.join("\n  ")
    );
}
