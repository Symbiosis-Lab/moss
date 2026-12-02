//! Two computers, each with its own home, build one folder through the real
//! binary. What a build writes into the folder's shared store follows edits and
//! settings, never the number of builds. The folder is too small to be swept.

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

/// Puts `count` blobs nothing names into `objects`, each in its own shard.
fn put_unnamed(objects: &Path, count: usize) -> BTreeSet<PathBuf> {
    (0..count)
        .map(|n| {
            let shard = objects.join(format!("{:02x}", n / 256)).join(format!("{:02x}", n % 256));
            std::fs::create_dir_all(&shard).unwrap();
            let path = shard.join(format!("{:02x}{:02x}{n:060x}", n / 256, n % 256));
            std::fs::write(&path, b"another computer's").unwrap();
            path
        })
        .collect()
}

fn find_dir(root: &Path, name: &str) -> Option<PathBuf> {
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if dir.file_name().is_some_and(|n| n == name) {
            return Some(dir);
        }
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        dirs.extend(entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }
    None
}

/// Both stores are past the size that starts a sweep, as a folder shared for
/// months is when one computer opens it.
#[test]
fn a_sweep_empties_this_computers_store_and_leaves_the_folders() {
    let dir = tempfile::tempdir().unwrap();
    let site = std::fs::canonicalize(dir.path()).unwrap().join("site");
    let a = dir.path().join("a");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("photo.jpg"), PHOTO).unwrap();
    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\n![Harbour](photo.jpg)\n").unwrap();
    build(&site, &a);
    let facts = find_dir(&a, "facts").expect("this computer's facts about the folder");
    let own = put_unnamed(&facts.join("local-objects"), 2_100);
    put_unnamed(&site.join(".moss/cache/objects"), 2_100);
    let shared = names(&site);

    std::fs::write(site.join("index.md"), "---\ntitle: Home\n---\n\n![Harbour](photo.jpg)\n\nOther words.\n").unwrap();
    build(&site, &a);

    let left = own.iter().filter(|p| p.exists()).count();
    assert_eq!(left, 0, "the sweep did not run over this computer's store");
    let gone = shared.difference(&names(&site)).count();
    assert_eq!(gone, 0, "the sweep removed names from the folder's store");
}
