//! Two computers, each with its own home, build one folder through the real
//! binary. What a build writes into the folder's shared store follows edits and
//! settings, never the number of builds: nothing there is swept.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const PHOTO: &[u8] = include_bytes!("../../../moss-build/tests/fixtures/layer-plate/95abed283977b2cc.jpg");

/// The folder is outside `TMPDIR`, or the two would share the store moss gives
/// every folder under it.
fn build(site: &Path, computer: &Path) {
    let tmp = computer.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .arg("build")
        .arg(site)
        .env("HOME", computer)
        .env("MOSS_HOME", computer.join("moss"))
        .env("TMPDIR", &tmp)
        .env_remove("XDG_CACHE_HOME")
        .env_remove("XDG_DATA_HOME")
        .output()
        .expect("run moss-cli");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn names(site: &Path) -> BTreeSet<PathBuf> {
    fn walk(dir: &Path, out: &mut BTreeSet<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() { walk(&entry.path(), out) } else { out.insert(entry.path()); }
        }
    }
    let mut out = BTreeSet::new();
    walk(&site.join(".moss/cache"), &mut out);
    walk(&site.join(".moss/history"), &mut out);
    out
}

#[test]
fn builds_with_no_edit_add_no_names_and_take_none_away() {
    let dir = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(dir.path()).unwrap().join("site");
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("photo.jpg"), PHOTO).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\n![Harbour](photo.jpg)\n\n$x^2$\n").unwrap();
    std::fs::write(site.join("second.md"), "---\ntitle: Second\n---\n\nWords.\n").unwrap();

    build(&site, &a);
    build(&site, &b);
    let first = names(&site);
    assert!(!first.is_empty(), "the photograph's copies are kept in the folder");
    for computer in [&a, &b, &a, &b] {
        build(&site, computer);
        assert_eq!(names(&site), first, "a build with no edit");
    }
    let page = std::fs::File::options().append(true).open(site.join("second.md")).unwrap();
    page.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    for computer in [&a, &b] {
        build(&site, computer);
        assert_eq!(names(&site), first, "a page touched and not edited");
    }
    std::fs::write(site.join("second.md"), "---\ntitle: Second\n---\n\nOther words.\n").unwrap();
    for computer in [&a, &b] {
        build(&site, computer);
        assert!(names(&site).is_superset(&first), "an edit removed a name");
    }
    println!("names: {} at first, {} after a text edit", first.len(), names(&site).len());
}
