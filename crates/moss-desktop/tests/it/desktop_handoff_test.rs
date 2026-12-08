//! The handoff's binary-level behaviour: `moss-cli edit`/`preview` when no
//! moss desktop is installed. `crates/moss-cli/src/desktop_tests.rs` covers
//! the pure halves (`locate_in`, `executable`, `hint`) in-process; this file
//! covers what only a subprocess can show — `locate()`'s real env reads and
//! `hand_off`'s `eprintln!` to real stderr — without mutating the shared
//! process environment `cargo test`'s parallel threads would otherwise fight
//! over.

use std::process::Command;

use crate::moss_cli_bin;
use moss_cli_bin::cli_binary;
use crate::desktop_search_env;
use desktop_search_env::NoDesktopFound;

/// With no moss desktop findable — `MOSS_DESKTOP_SEARCH_ROOT` pointed at an
/// empty directory, so the real `/Applications` and `$HOME/Applications` are
/// never consulted — the CLI exits 2 and names the way to get the app rather
/// than repeating the old dead-end refusal.
#[test]
fn the_handoff_hint_names_moss_desktop_when_no_app_is_found() {
    let target = tempfile::tempdir().expect("tempdir");
    let no_desktop = NoDesktopFound::new();

    let mut cmd = Command::new(cli_binary());
    cmd.args(["preview", &target.path().to_string_lossy()]);
    let out = no_desktop.apply(&mut cmd).output().expect("run moss-cli preview");

    assert_eq!(out.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("moss desktop"), "{stderr}");
    assert!(stderr.contains("moss desktop install"), "{stderr}");
}

/// On macOS, `desktop install` with stdin that is not a terminal refuses
/// before a download starts — an unattended pipe must never start a download
/// it cannot ask permission for. Proven by an empty stdout: the refusal on
/// stderr itself says "before downloading", while a real download announces
/// itself only on stdout, after the terminal check.
#[test]
#[cfg(target_os = "macos")]
fn install_refuses_when_stdin_is_not_a_terminal() {
    use std::process::Stdio;

    let out = Command::new(cli_binary())
        .args(["desktop", "install"])
        .stdin(Stdio::null())
        .output()
        .expect("run moss-cli desktop install");

    assert_eq!(out.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("terminal"), "{stderr}");
    assert_eq!(
        out.stdout,
        b"",
        "a download announcement reached stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// On a platform with no desktop build, `desktop install` refuses with
/// exactly `hint()` — the platform check runs BEFORE the terminal check, so
/// a piped stdin (as in `cargo test`, or any CI invocation) cannot turn this
/// into the "needs a terminal" refusal instead.
#[test]
#[cfg(not(target_os = "macos"))]
fn install_refuses_on_a_platform_with_no_desktop_build() {
    use std::process::Stdio;

    let out = Command::new(cli_binary())
        .args(["desktop", "install"])
        .stdin(Stdio::null())
        .output()
        .expect("run moss-cli desktop install");

    assert_eq!(out.status.code(), Some(2), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("moss desktop install"), "{stderr}");
    assert!(!stderr.contains("terminal"), "{stderr}");
}
