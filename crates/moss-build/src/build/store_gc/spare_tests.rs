//! What a promotion makes from the spare generation, checked against the tree
//! a full copy makes.

use super::tests::{full_copy, promote_sealed, stage_and_seal, tree, SEED_BASE, SEED_NEXT};
use crate::build::manifest::SealedManifest;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

/// Remove all but the `n` latest generations and the one just promoted.
fn retire(mp: &crate::moss_paths::MossPaths, current: &SealedManifest, n: usize) {
    let roots = std::collections::HashSet::from([current.generation_id().to_string()]);
    crate::build::store_gc::gc_old_generations(&mp.generations_dir(), &mp.current_generation_marker(), &roots, n).unwrap();
}

fn inode(path: &Path) -> Option<u64> {
    std::fs::symlink_metadata(path).ok().map(|meta| std::os::unix::fs::MetadataExt::ino(&meta))
}

fn beside_generations(mp: &crate::moss_paths::MossPaths, name: &str) -> PathBuf {
    mp.generations_dir().with_file_name(name)
}

/// A site of `pages` pages, those named in `edited` with their own text.
fn site_of(mp: &crate::moss_paths::MossPaths, pages: std::ops::Range<usize>, theme: &str, edited: &[(usize, &str)]) -> SealedManifest {
    let entries: Vec<(String, Vec<u8>)> = pages
        .map(|i| {
            let text = edited.iter().rev().find(|(page, _)| *page == i).map_or("as first written", |(_, text)| text);
            (format!("p{i}/index.html"), format!("{theme}: {text}").into_bytes())
        })
        .collect();
    stage_and_seal(mp, &entries.iter().map(|(rel, bytes)| (rel.as_str(), bytes.as_slice())).collect::<Vec<_>>())
}

/// Edits past retention are made from the generation retention retired,
/// so none is deleted. The tree is a full copy's all the same: with a page
/// added, one removed, and a file of the spare changed by hand.
#[test]
fn an_edit_past_retention_is_made_from_the_generation_retention_retired() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let first = stage_and_seal(&mp, SEED_BASE);
    promote_sealed(&mp, &first);
    let retired = inode(&mp.generation_dir(first.generation_id()));
    let second = site_of(&mp, 0..3, "a", &[]);
    promote_sealed(&mp, &second);
    retire(&mp, &second, 1);
    let spare = beside_generations(&mp, "generations-spare/tree");
    assert_eq!(inode(&spare), retired, "the retired generation is kept");
    std::fs::write(spare.join("kept.css"), b"changed by hand").unwrap();
    crate::build::lifecycle::forget_whole(&mp);

    let third = stage_and_seal(&mp, SEED_NEXT);
    promote_sealed(&mp, &third);
    let gen_dir = mp.generation_dir(third.generation_id());
    assert_eq!(inode(&gen_dir), retired, "made from the spare");
    assert_eq!(tree(&gen_dir), full_copy(&mp, &third));
    assert!(!beside_generations(&mp, "generations-spare").exists(), "the slot is free again");

    retire(&mp, &third, 1);
    assert!(!mp.generation_dir(second.generation_id()).exists());
    assert!(!beside_generations(&mp, "generations-gone").exists(), "no tree was left to delete");
}

/// The store size counts the spare. The generation made from it is the
/// newest to the next cleanup, though the edit changes nothing at its top
/// level, which would date the folder by itself.
#[test]
fn a_spare_is_counted_and_what_is_made_from_it_is_the_newest() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let size = || {
        crate::build::store_gc::record_store_size(&mp.build_dir());
        crate::build::store_gc::recorded_store_size(&mp.build_dir()).unwrap()
    };
    promote_sealed(&mp, &site_of(&mp, 0..3, "t", &[(0, "a")]));
    let second = site_of(&mp, 0..3, "t", &[(0, "b")]);
    promote_sealed(&mp, &second);
    let before = size();
    retire(&mp, &second, 1);
    let spare = beside_generations(&mp, "generations-spare/tree");
    assert!(spare.exists());
    assert_eq!(size(), before, "retired, but still on the disk");

    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::open(&spare).unwrap().set_modified(long_ago).unwrap();
    let third = site_of(&mp, 0..3, "t", &[(0, "c")]);
    promote_sealed(&mp, &third);
    assert!(!spare.exists(), "taken");
    let roots = Default::default();
    crate::build::store_gc::gc_old_generations(&mp.generations_dir(), &beside_generations(&mp, "none"), &roots, 1).unwrap();
    assert_eq!(crate::build::store_gc::list_generations(&mp.generations_dir()), [third.generation_id()]);
}

/// A copy cut off while rewriting a finished generation leaves its record
/// beside files the record no longer describes: it is deleted, not kept.
#[test]
fn a_generation_whose_rewrite_was_cut_off_is_no_spare() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let first = site_of(&mp, 0..3, "t", &[(0, "a")]);
    promote_sealed(&mp, &first);
    let second = site_of(&mp, 0..3, "t", &[(0, "b")]);
    promote_sealed(&mp, &second);
    drop(crate::build::store_gc::GenerationWriteLock::acquire(&mp.generations_dir(), first.generation_id()).unwrap());
    retire(&mp, &second, 1);
    assert!(!mp.generation_dir(first.generation_id()).exists());
    assert!(!beside_generations(&mp, "generations-spare").exists());
}

/// A spare from before a site-wide change lacks every page. Taking it
/// would rewrite the site once for each of the edits that follow.
#[test]
fn no_edit_after_a_site_wide_change_rewrites_the_site() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let pages = 60;
    let steps: [(&str, &[(usize, &str)]); 7] = [
        ("old", &[]), ("old", &[(0, "a")]), ("old", &[(0, "b")]),
        ("new", &[(0, "b")]), ("new", &[(0, "c")]), ("new", &[(0, "d")]), ("new", &[(0, "e")]),
    ];
    let mut kept: Option<std::time::SystemTime> = None;
    for (step, (theme, edited)) in steps.into_iter().enumerate() {
        let sealed = site_of(&mp, 0..pages, theme, edited);
        promote_sealed(&mp, &sealed);
        let page = mp.generation_dir(sealed.generation_id()).join("p30/index.html");
        let written = std::fs::metadata(page).unwrap().modified().unwrap();
        if step > 3 {
            assert_eq!(Some(written), kept, "step {step} wrote a page it did not change");
        }
        kept = Some(written);
        retire(&mp, &sealed, 3);
    }
}

/// A spare whose record is lost cannot be checked. It must not block the
/// slot for good: the next cleanup sends it to the sweep and fills the slot
/// again.
#[test]
fn a_spare_without_its_record_is_swept_and_the_slot_filled_again() {
    for swapped in [false, true] {
        let tmp = tempdir().unwrap();
        let mp = crate::moss_paths::MossPaths::new(tmp.path());
        let _record = crate::build::lifecycle::lock_for(&mp);
        for text in ["a", "b"] {
            let sealed = site_of(&mp, 0..3, "t", &[(0, text)]);
            promote_sealed(&mp, &sealed);
            retire(&mp, &sealed, 1);
        }
        let spare = beside_generations(&mp, "generations-spare/tree");
        assert!(spare.exists(), "sanity");
        if swapped {
            // Another folder under the name, with the record of the one that was there.
            std::fs::rename(&spare, beside_generations(&mp, "elsewhere")).unwrap();
            std::fs::create_dir(&spare).unwrap();
        } else {
            std::fs::remove_file(beside_generations(&mp, "generations-spare/whole.json")).unwrap();
        }
        let lost = inode(&spare);

        let next = site_of(&mp, 0..3, "t", &[(0, "c")]);
        promote_sealed(&mp, &next);
        assert_ne!(inode(&mp.generation_dir(next.generation_id())), lost, "swapped: {swapped}");
        assert_eq!(tree(&mp.generation_dir(next.generation_id())), full_copy(&mp, &next));
        retire(&mp, &next, 1);
        assert_eq!(std::fs::read_dir(beside_generations(&mp, "generations-gone")).unwrap().count(), 1, "left for the sweep");
        assert!(spare.exists());
        assert_ne!(inode(&spare), lost, "swapped: {swapped}");
    }
}

/// One-shot builds exit before their sweep is done. The two generations a
/// site-wide change makes useless both wait for it, and neither it nor the
/// two edits after it delete one inside the build. The third edit has to
/// delete one, and it is one no later build can use: the site-wide generation
/// it retires is the spare, and the fourth edit is made from it.
#[test]
fn a_site_wide_change_costs_one_delete_before_edits_reuse_again() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let steps: [(&str, &[(usize, &str)]); 8] = [
        ("old", &[]), ("old", &[(0, "a")]), ("old", &[(0, "b")]),
        ("new", &[(0, "b")]), ("new", &[(0, "c")]), ("new", &[(0, "d")]),
        ("new", &[(0, "e")]), ("new", &[(0, "f")]),
    ];
    let trees = || {
        let within = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| inode(&e.path()));
        let gone = within(beside_generations(&mp, "generations-gone")).count();
        // A spare that was moved out waits inside its slot, under the slot's name.
        within(mp.generations_dir()).count() + within(beside_generations(&mp, "generations-spare")).count() + gone
    };
    let mut reused = 0;
    for (step, (theme, edited)) in steps.into_iter().enumerate() {
        let sealed = site_of(&mp, 0..60, theme, edited);
        let spare = inode(&beside_generations(&mp, "generations-spare/tree"));
        promote_sealed(&mp, &sealed);
        reused += usize::from(spare.is_some() && inode(&mp.generation_dir(sealed.generation_id())) == spare);
        retire(&mp, &sealed, 3);
        let deleted = usize::from(step >= 6);
        assert_eq!(trees() + reused + deleted, step + 1, "step {step} deleted a generation in place");
    }
    assert_eq!(reused, 1, "the fourth edit was not made from the site-wide generation");
    assert_eq!(std::fs::read_dir(beside_generations(&mp, "generations-gone")).unwrap().count(), 2);
}

/// With no room left for the sweep, the build that replaces the spare deletes
/// the old one itself, so site-wide changes in a row do not pile trees up.
/// Where trees cannot wait at all, the spare stays and the retired one goes.
#[test]
fn a_spare_replaced_while_the_sweep_is_behind_does_not_wait_for_it() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let (spare, gone) = (beside_generations(&mp, "generations-spare/tree"), beside_generations(&mp, "generations-gone"));
    let change = |theme: &str| {
        let retired = std::fs::read_to_string(mp.current_generation_marker()).ok().map(|id| mp.generation_dir(id.trim()));
        let retired_inode = retired.as_deref().and_then(inode);
        let sealed = site_of(&mp, 0..60, theme, &[]);
        promote_sealed(&mp, &sealed);
        retire(&mp, &sealed, 1);
        (retired, retired_inode)
    };
    ["a", "b"].into_iter().for_each(|theme| drop(change(theme)));
    for tree in ["unswept", "unswept too"] {
        std::fs::create_dir_all(gone.join(tree)).unwrap();
    }
    for theme in ["c", "d"] {
        // Without its record the spare is never taken.
        std::fs::remove_file(beside_generations(&mp, "generations-spare/whole.json")).unwrap();
        let (_, retired) = change(theme);
        assert_eq!(inode(&spare), retired, "the retired generation is the spare");
        assert_eq!(std::fs::read_dir(&gone).unwrap().count(), 2, "the old spare was left to a sweep that is behind");
    }

    std::fs::remove_dir_all(&gone).unwrap();
    let elsewhere = tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), &gone).unwrap();
    std::fs::remove_file(beside_generations(&mp, "generations-spare/whole.json")).unwrap();
    let waiting = inode(&spare);
    let (retired, _) = change("e");
    assert_eq!(inode(&spare), waiting, "the spare moved through a link");
    assert!(!retired.unwrap().exists());
}

/// The sweep can finish a tree between a promotion that found no room and the
/// cleanup after it. The good generation retired then is the spare all the
/// same, and not the one that was turned down.
#[test]
fn room_that_appears_after_the_take_does_not_cost_the_next_edit_its_spare() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let gone = beside_generations(&mp, "generations-gone");
    let first = site_of(&mp, 0..60, "old", &[]);
    promote_sealed(&mp, &first);
    let second = site_of(&mp, 0..60, "new", &[]);
    promote_sealed(&mp, &second);
    retire(&mp, &second, 1);
    for tree in ["unswept", "unswept too"] {
        std::fs::create_dir_all(gone.join(tree)).unwrap();
    }

    let third = site_of(&mp, 0..60, "new", &[(0, "a")]);
    promote_sealed(&mp, &third);
    std::fs::remove_dir(gone.join("unswept")).unwrap();
    let retired = inode(&mp.generation_dir(second.generation_id()));
    retire(&mp, &third, 1);

    let fourth = site_of(&mp, 0..60, "new", &[(0, "b")]);
    promote_sealed(&mp, &fourth);
    assert_eq!(inode(&mp.generation_dir(fourth.generation_id())), retired, "the edit was not made from the good generation");
    assert_eq!(tree(&mp.generation_dir(fourth.generation_id())), full_copy(&mp, &fourth));
}

/// A deploy pins a generation past its turn, so the one retired is not always
/// the newer. The newer one that can be taken is the spare.
#[test]
fn an_older_or_unrecorded_generation_does_not_replace_a_good_spare() {
    // Which of the first two a deploy pins, whether it loses its record, and which is the spare in the end.
    for (pinned, recorded, spare) in [(0, true, 1), (1, true, 1), (1, false, 0)] {
        let tmp = tempdir().unwrap();
        let mp = crate::moss_paths::MossPaths::new(tmp.path());
        let _record = crate::build::lifecycle::lock_for(&mp);
        let sealed = ["a", "b", "c"].map(|text| {
            let sealed = site_of(&mp, 0..3, "t", &[(0, text)]);
            promote_sealed(&mp, &sealed);
            sealed
        });
        let trees = [0, 1].map(|i| inode(&mp.generation_dir(sealed[i].generation_id())));
        let id = sealed[pinned].generation_id();
        let roots = std::collections::HashSet::from([id.to_string(), sealed[2].generation_id().to_string()]);
        crate::build::store_gc::gc_old_generations(&mp.generations_dir(), &mp.current_generation_marker(), &roots, 1).unwrap();
        let slot = beside_generations(&mp, "generations-spare/tree");
        assert_eq!(inode(&slot), trees[1 - pinned], "sanity");
        if !recorded {
            std::fs::remove_file(crate::build::store_gc::WholeGeneration::record_path(&mp.generations_dir(), id)).unwrap();
        }

        retire(&mp, &sealed[2], 1);
        assert!(!mp.generation_dir(id).exists());
        assert_eq!(inode(&slot), trees[spare], "pinned {pinned}, recorded {recorded}");
    }
}

/// A trim frees the disk: it removes the spare, and makes none.
#[test]
fn a_trim_leaves_no_spare() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let spare = beside_generations(&mp, "generations-spare");
    for with_spare in [false, true] {
        let mut last = None;
        for text in ["a", "b", "c"] {
            let sealed = site_of(&mp, 0..3, "t", &[(0, text), (1, if with_spare { "x" } else { "y" })]);
            promote_sealed(&mp, &sealed);
            if with_spare {
                retire(&mp, &sealed, 1);
            }
            last = Some(sealed);
        }
        assert_eq!(spare.exists(), with_spare, "sanity");
        crate::build::store_gc::trim_to_current(&mp.build_dir(), None).unwrap();
        assert!(!spare.exists());
        assert_eq!(crate::build::store_gc::list_generations(&mp.generations_dir()), [last.unwrap().generation_id()]);
    }
}

/// A promotion cut off after the take leaves its lock file behind: the
/// next cleanup removes the folder, and never as a new spare.
#[test]
fn a_take_cut_off_is_removed_and_current_is_untouched() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let mut current = site_of(&mp, 0..3, "t", &[]);
    promote_sealed(&mp, &current);
    current = site_of(&mp, 0..3, "t", &[(0, "a")]);
    promote_sealed(&mp, &current);
    retire(&mp, &current, 1);
    let next = site_of(&mp, 0..3, "t", &[(0, "b")]);
    let gen_dir = mp.generation_dir(next.generation_id());
    let lock = crate::build::store_gc::GenerationWriteLock::acquire(&mp.generations_dir(), next.generation_id()).unwrap();
    assert!(lock.take_spare(&gen_dir, next.all_files(), None).is_some());
    drop(lock); // the process exits mid-copy

    retire(&mp, &current, 3);
    assert!(!gen_dir.exists());
    assert!(!beside_generations(&mp, "generations-spare").exists());
    assert_eq!(mp.current_generation_id().unwrap(), current.generation_id());
    assert_eq!(tree(&mp.generation_dir(current.generation_id())).len(), 6);
}

/// One process takes the spare while another discards it, many times: a
/// generation made from it is whole, whoever wins. The race is not forced,
/// so a pass does not show that both orders were met.
#[test]
fn a_take_and_a_discard_at_once_leave_the_new_generation_whole() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    for round in 0..20 {
        for text in ["a", "b"] {
            let sealed = site_of(&mp, 0..40, "t", &[(0, &format!("{text}{round}"))]);
            promote_sealed(&mp, &sealed);
            retire(&mp, &sealed, 1);
        }
        let next = site_of(&mp, 0..40, "t", &[(0, &format!("c{round}"))]);
        std::thread::scope(|scope| {
            scope.spawn(|| crate::build::store_gc::trim_to_current(&mp.build_dir(), Some(next.generation_id())).unwrap());
            promote_sealed(&mp, &next);
        });
        assert_eq!(tree(&mp.generation_dir(next.generation_id())), full_copy(&mp, &next), "round {round}");
    }
}

/// A page the spare has under another name costs a write and a removal, and
/// one the site no longer has costs a removal. Enough of either, and the
/// latest generation is cloned instead.
#[test]
fn a_spare_with_many_files_to_remove_is_not_taken() {
    for (case, pages, taken) in [("removed", 0..20, false), ("renamed", 12..72, false), ("a few renamed", 3..63, true)] {
        let tmp = tempdir().unwrap();
        let mp = crate::moss_paths::MossPaths::new(tmp.path());
        let _record = crate::build::lifecycle::lock_for(&mp);
        promote_sealed(&mp, &site_of(&mp, 0..60, "t", &[]));
        let latest = site_of(&mp, pages.clone(), "t", &[]);
        promote_sealed(&mp, &latest);
        retire(&mp, &latest, 1);
        let spare = inode(&beside_generations(&mp, "generations-spare/tree"));
        assert!(spare.is_some(), "sanity");

        let next = site_of(&mp, pages, "t", &[(15, "edited")]);
        promote_sealed(&mp, &next);
        let gen_dir = mp.generation_dir(next.generation_id());
        assert_eq!(inode(&gen_dir) == spare, taken, "{case}");
        assert_eq!(tree(&gen_dir), full_copy(&mp, &next), "{case}");
    }
}

/// A slot another process is filling does not load yet, so cleanup replaces
/// it. The other then finds a tree in its place, gives up and removes the
/// record there: the next edit is whole, and the next cleanup fills the slot.
#[test]
fn a_slot_taken_over_from_another_process_ends_safely() {
    let tmp = tempdir().unwrap();
    let mp = crate::moss_paths::MossPaths::new(tmp.path());
    let _record = crate::build::lifecycle::lock_for(&mp);
    let first = site_of(&mp, 0..3, "t", &[(0, "a")]);
    promote_sealed(&mp, &first);
    let second = site_of(&mp, 0..3, "t", &[(0, "b")]);
    promote_sealed(&mp, &second);
    let (slot, record) = (beside_generations(&mp, "generations-spare"), beside_generations(&mp, "generations-spare/whole.json"));
    std::fs::create_dir(&slot).unwrap();
    std::fs::write(&record, "the other process's").unwrap();
    let others = tmp.path().join("others");
    std::fs::create_dir_all(others.join("p0")).unwrap();

    retire(&mp, &second, 1);
    assert!(!mp.generation_dir(first.generation_id()).exists());
    assert!(slot.join("tree").exists());
    std::fs::rename(&others, slot.join("tree")).expect_err("the other process put its tree over the spare");
    std::fs::remove_file(&record).unwrap();
    std::fs::remove_dir(&slot).expect_err("the slot holds the spare");

    let third = site_of(&mp, 0..3, "t", &[(0, "c")]);
    promote_sealed(&mp, &third);
    assert_eq!(tree(&mp.generation_dir(third.generation_id())), full_copy(&mp, &third));
    retire(&mp, &third, 1);
    assert!(record.exists() && slot.join("tree").exists(), "the slot is filled again");
}
