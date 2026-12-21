//! The two binaries, for harnesses that run both: the app binary cargo built
//! for the test, and `moss-cli` beside it.
//!
//! `moss-cli` has no integration tests, so `cargo test` never links its
//! binary. The resolver builds it once per test process, so it is never stale.
//! A missing binary fails the test and never skips it: a parity harness that
//! can disable itself is cited as proof while running nothing.

use std::path::PathBuf;
use std::process::Command;

#[path = "open_crate.rs"]
pub mod open_crate;

/// The app binary. Cargo sets this and guarantees it is built.
pub fn app_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_moss"))
}

/// The open binary: `MOSS_CLI_BIN` if set, else built into this test's own
/// target directory.
pub fn cli_binary() -> PathBuf {
    if let Some(p) = std::env::var_os("MOSS_CLI_BIN") {
        let p = PathBuf::from(p);
        assert!(p.is_file(), "MOSS_CLI_BIN={} is not a file", p.display());
        return p;
    }
    // CARGO_TARGET_TMPDIR is `<target dir>/tmp`, with or without CARGO_TARGET_DIR.
    let target_dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .expect("CARGO_TARGET_TMPDIR sits inside the target dir");
    static BUILT: std::sync::Once = std::sync::Once::new();
    BUILT.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "-p", "moss-cli", "--target-dir"])
            .arg(target_dir)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("run cargo to build moss-cli");
        assert!(status.success(), "`cargo build -p moss-cli` failed");
    });
    let bin = target_dir.join("debug").join(format!("moss-cli{}", std::env::consts::EXE_SUFFIX));
    assert!(bin.is_file(), "no moss-cli at {} after building it", bin.display());
    bin
}
