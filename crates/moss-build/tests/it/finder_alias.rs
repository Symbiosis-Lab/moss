//! A real Finder alias for the tests of alias publishing, made the way a
//! person makes one. Finder that cannot make it (denied, timed out) fails the
//! test: a skip there would let a broken alias path pass unseen.
//!
//! Shared by `#[path]` with moss-build's unit tests.

use std::path::{Path, PathBuf};

/// Make a Finder alias to `target` in `dir`, renamed to `name` if given, and
/// return its path.
#[track_caller]
pub fn finder_alias(target: &Path, dir: &Path, name: Option<&str>) -> PathBuf {
    let before = entries(dir);
    let make = format!(
        r#"make alias to (POSIX file "{}" as alias) at (POSIX file "{}" as alias)"#,
        target.display(),
        dir.display()
    );
    let make = match name {
        Some(name) => format!(r#"set name of ({make}) to "{name}""#),
        None => make,
    };
    let script = format!("with timeout of 30 seconds\ntell application \"Finder\" to {make}\nend timeout");
    let out = std::process::Command::new("osascript")
        .args(["-e", &script])
        .output()
        .unwrap_or_else(|e| panic!("could not run osascript: {e}"));
    assert!(out.status.success(), "Finder made no alias to {}: {}", target.display(), String::from_utf8_lossy(&out.stderr));
    let made: Vec<PathBuf> = entries(dir).into_iter().filter(|p| !before.contains(p)).collect();
    assert_eq!(made.len(), 1, "Finder reported an alias to {}, and {dir:?} gained {made:?}", target.display());
    made.into_iter().next().unwrap()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect()
}
