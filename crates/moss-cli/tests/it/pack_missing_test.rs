//! A build without a data file still writes its site, names each missing file
//! on stderr as `moss: pack-missing <file>`, and exits 4, so a job that
//! uploads the output with another tool can tell the site lacks a feature.

use std::process::{Command, Stdio};

use moss_build::infra::packs::Pack;

const PACK_MISSING_EXIT_CODE: i32 = 4;

fn build(site: &std::path::Path, packs: &std::path::Path) -> std::process::Output {
    let moss_home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .args(["build", site.to_str().unwrap(), "--no-plugins"])
        .env("MOSS_HOME", moss_home.path())
        .env("MOSS_SITE_URL", "https://example.com")
        .env("MOSS_PACK_DIR", packs)
        .stdin(Stdio::null())
        .output()
        .expect("run moss-cli")
}

#[test]
fn a_missing_pack_is_named_on_stderr_and_has_its_own_exit_code() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\n```mermaid\nflowchart TD\n  A --> B\n```\n").unwrap();
    let packs = tempfile::tempdir().unwrap();

    let out = build(&site, packs.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    let pele = Pack::Pele.file_name();
    let line = format!("moss: pack-missing {pele}");
    assert_eq!(stderr.lines().filter(|l| *l == line).count(), 1, "{stderr}");
    assert_eq!(out.status.code(), Some(PACK_MISSING_EXIT_CODE), "{stderr}");
    assert_eq!(moss_build::ops::serve::ownership::PACK_MISSING_EXIT_CODE, PACK_MISSING_EXIT_CODE);
    assert!(stderr.contains("Output:"), "the site is still written:\n{stderr}");
}

#[test]
fn a_build_with_its_packs_exits_clean() {
    let tmp = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\nWelcome.\n").unwrap();
    let packs = tempfile::tempdir().unwrap();
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../moss-build/src/assets/fonts");
    for (pack, source) in [(Pack::InterRegular, "Inter-Regular.otf.br"), (Pack::InterBold, "Inter-Bold.otf.br")] {
        std::fs::copy(fonts.join(source), packs.path().join(pack.file_name())).unwrap();
    }

    let out = build(&site, packs.path());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("pack-missing"), "{}", String::from_utf8_lossy(&out.stderr));
}
