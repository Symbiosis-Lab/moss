//! A generation copied into a folder its promotion made, straight to the final
//! names, checked against the tree the serial copy makes.

use super::tests::{full_copy, promote_sealed, stage_and_seal, tree};
use crate::build::io_utils::pending_names;
use crate::build::manifest::{HashBucket, PendingManifest, SealedManifest};
use crate::build::served_path::ServedPath;
use crate::types::content::SiteHashes;
use tempfile::tempdir;

fn page(n: usize) -> (String, Vec<u8>) {
    (format!("p{n}/index.html"), format!("<p data-source-line=\"{n}\">page {n}</p>").into_bytes())
}

/// Forty pages, each of them rewritten on the way, and a stylesheet copied as it is.
fn site(mp: &crate::moss_paths::MossPaths) -> SealedManifest {
    let mut entries: Vec<_> = (0..40).map(page).collect();
    entries.push(("site.css".into(), b"body{}".to_vec()));
    stage_and_seal(mp, &entries.iter().map(|(rel, bytes)| (rel.as_str(), bytes.as_slice())).collect::<Vec<_>>())
}

fn lock_file(mp: &crate::moss_paths::MossPaths, sealed: &SealedManifest) -> std::path::PathBuf {
    mp.generations_dir().join(format!(".{}.writing", sealed.generation_id()))
}

#[test]
fn a_first_generation_is_the_serial_copy_without_a_temporary_name() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let sealed = site(&mp);
    promote_sealed(&mp, &sealed);
    let gen_dir = mp.generation_dir(sealed.generation_id());
    assert_eq!(tree(&gen_dir), full_copy(&mp, &sealed));
    assert_eq!(pending_names::under(&gen_dir), Vec::<std::path::PathBuf>::new());
    assert!(!lock_file(&mp, &sealed).exists(), "the copy is marked complete");
}

/// Held bytes, a link and a file copied as it is, each with a name already
/// taken and each without: what another process landed first is replaced.
#[cfg(unix)]
#[test]
fn a_name_already_taken_is_replaced_and_fails_nothing() {
    let stage = tempdir().unwrap();
    let mut pending = PendingManifest::new(SiteHashes::default());
    let path = |rel: &str| ServedPath::from_source(rel).unwrap();
    for n in ["taken", "free"] {
        std::fs::write(stage.path().join(format!("{n}.css")), b"whole").unwrap();
        pending.register(&path(&format!("{n}.css")), b"whole", HashBucket::Files);
        let (_, bytes) = page(1);
        std::fs::write(stage.path().join(format!("{n}.html")), &bytes).unwrap();
        pending.register(&path(&format!("{n}.html")), &bytes, HashBucket::Files);
        pending.register_held(&path(&format!("{n}.xml")), b"<urlset/>".to_vec(), HashBucket::Files).unwrap();
        std::os::unix::fs::symlink("free.css", stage.path().join(format!("{n}-link"))).unwrap();
        pending.register_hashed(&path(&format!("{n}-link")), &crate::types::content::symlink_entry("free.css"), HashBucket::Files);
    }
    let sealed = pending.seal();
    let site = tempdir().unwrap();
    for rel in ["taken.css", "taken.html", "taken.xml", "taken-link"] {
        std::fs::write(site.path().join(rel), b"sh").unwrap();
    }

    super::ship_first_copy(stage.path(), site.path(), &sealed, None).unwrap();

    let reference = tempdir().unwrap();
    super::ship_phase(stage.path(), reference.path(), &sealed, None, None).unwrap();
    assert_eq!(tree(site.path()), tree(reference.path()));
    for rel in ["taken-link", "free-link"] {
        assert_eq!(std::fs::read_link(site.path().join(rel)).unwrap(), std::path::Path::new("free.css"));
    }
    assert_eq!(pending_names::under(site.path()).len(), 4, "only the names already taken go through a temporary one");
}

/// A copy cut off in the middle of a file leaves it short under its final
/// name, and its lock file. The folder then holds every name, yet is copied again.
#[test]
fn a_short_file_from_a_cut_off_copy_is_made_whole() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let sealed = site(&mp);
    promote_sealed(&mp, &sealed);
    let gen_dir = mp.generation_dir(sealed.generation_id());
    std::fs::write(gen_dir.join("p7/index.html"), b"<p>pa").unwrap();
    std::fs::write(lock_file(&mp, &sealed), b"").unwrap();
    crate::build::lifecycle::forget_whole(&mp);

    promote_sealed(&mp, &sealed);
    assert_eq!(tree(&gen_dir), full_copy(&mp, &sealed));
    assert!(!lock_file(&mp, &sealed).exists());
}

/// One file among many cannot be shipped: the promotion fails, `current` stays,
/// and the lock file stays to mark the folder. The next try makes it whole.
#[test]
fn one_failed_file_fails_the_first_copy_and_leaves_it_marked() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let sealed = site(&mp);
    let staged = mp.staging_dir().join("p7/index.html");
    std::fs::remove_file(&staged).unwrap();

    let result = super::materialize_and_promote(
        &sealed, &mp, &mp.staging_dir(), super::next_promotion_epoch(), None, super::ShipVerdict::Ship, None,
    );
    assert!(result.is_err(), "{result:?}");
    assert!(!mp.current_generation_marker().exists(), "nothing is promoted");
    assert!(lock_file(&mp, &sealed).exists(), "the folder is marked as cut off");

    std::fs::write(&staged, page(7).1).unwrap();
    promote_sealed(&mp, &sealed);
    assert_eq!(tree(&mp.generation_dir(sealed.generation_id())), full_copy(&mp, &sealed));
}
