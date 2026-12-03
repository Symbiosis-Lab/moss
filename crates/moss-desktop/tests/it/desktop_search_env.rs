//! Shared "no moss desktop findable" env for the desktop-handoff test seam.
//!
//! `desktop::locate()` reads `MOSS_DESKTOP_SEARCH_ROOT` (debug builds only,
//! see its doc comment) in place of the real `/Applications` +
//! `$HOME/Applications`, and `HOME` itself so a real `~/Applications/moss.app`
//! cannot leak in through the second root either. Every test that exercises
//! the handoff on a Mac where moss desktop might actually be installed needs
//! both redirected to empty directories — the tempdir-plus-two-env
//! boilerplate was duplicated at three call sites (`desktop_handoff_test.rs`
//! and twice in `cli_binary_parity_test.rs`) before this.

use std::path::Path;
use std::process::Command;

pub struct NoDesktopFound {
    home: tempfile::TempDir,
    search_root: tempfile::TempDir,
}

impl NoDesktopFound {
    pub fn new() -> Self {
        Self {
            home: tempfile::tempdir().expect("tempdir"),
            search_root: tempfile::tempdir().expect("tempdir"),
        }
    }

    pub fn home(&self) -> &Path {
        self.home.path()
    }

    pub fn search_root(&self) -> &Path {
        self.search_root.path()
    }

    /// Set both env vars on a `Command` under construction.
    pub fn apply<'a>(&self, cmd: &'a mut Command) -> &'a mut Command {
        cmd.env("HOME", self.home()).env("MOSS_DESKTOP_SEARCH_ROOT", self.search_root())
    }

    /// The same two vars as `(&str, &str)` pairs, for callers that build env
    /// lists instead of a `Command` directly (`cli_binary_parity_test.rs`'s
    /// `run_env`).
    pub fn env_pairs(&self) -> [(&str, &str); 2] {
        [
            ("HOME", self.home.path().to_str().expect("utf8 path")),
            ("MOSS_DESKTOP_SEARCH_ROOT", self.search_root.path().to_str().expect("utf8 path")),
        ]
    }
}
