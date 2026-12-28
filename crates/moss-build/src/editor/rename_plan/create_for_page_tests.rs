use super::*;
use std::fs;

fn site() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap().join("site");
    fs::create_dir_all(root.join(".moss")).unwrap();
    (tmp, root)
}

fn w(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn r(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn page(name: &str) -> NewEntry<'_> {
    NewEntry { kind: NewKind::Page, name, frontmatter: Default::default() }
}

fn tree(root: &Path) -> std::collections::BTreeMap<String, String> {
    walk_all_files(root).into_iter().map(|p| (p.clone(), r(root, &p))).collect()
}

fn address(root: &Path, page: &str) -> String {
    let files = walk_all_files(root);
    served_address(root, &files, page).unwrap()
}

#[test]
fn a_folders_own_page_gets_the_new_page_in_its_folder() {
    let (_tmp, root) = site();
    w(&root, "notes/notes.md", "Notes\n");
    w(&root, "notes/Other.md", "o\n");
    let made = create_for_page(&root, &abs(&root, "notes/notes.md"), &page("Idea"), None).unwrap();
    assert_eq!(made.path, "notes/Idea.md");
    assert_eq!(made.reference, "[[Idea]]");
    assert!(made.applied.moves.is_empty());
    assert!(root.join("notes/notes.md").exists());
}

#[test]
fn an_index_and_a_marked_page_are_their_folders_own_page() {
    let (_tmp, root) = site();
    w(&root, "index.md", "i\n");
    w(&root, "docs/start.md", "---\nhome: true\n---\n");
    assert!(!destination_for_page(&root, "index.md").unwrap().becomes_folder);
    assert_eq!(destination_for_page(&root, "docs/start.md").unwrap(), PageDestination { dir: "docs".into(), becomes_folder: false });
}

#[test]
fn a_plain_page_becomes_a_folder_keeping_its_address_and_links() {
    let (_tmp, root) = site();
    w(&root, "index.md", "home\n");
    w(&root, "About.md", "About us\n");
    w(&root, "Other.md", "See [about](About.md) and [[About]].\n");
    let before = address(&root, "About.md");
    assert_eq!(before, "/about/");

    let made = create_for_page(&root, &abs(&root, "About.md"), &page("Team"), None).unwrap();

    assert_eq!(made.path, "About/Team.md");
    assert!(root.join("About/About.md").exists() && !root.join("About.md").exists());
    assert_eq!(address(&root, "About/About.md"), before);
    let other = r(&root, "Other.md");
    assert!(other.contains("](About/About.md)"), "{other}");
    assert_eq!(made.applied.moves.len(), 1);
}

#[test]
fn one_undo_restores_the_tree_and_the_text() {
    let (_tmp, root) = site();
    w(&root, "index.md", "home\n");
    w(&root, "About.md", "About us\n\n[[?]]\n");
    w(&root, "Other.md", "See [about](About.md).\n");
    let original = tree(&root);
    let slot = ReferenceSlot { from: 10, to: 15 };

    let made = create_for_page(&root, &abs(&root, "About.md"), &page("Team"), Some(slot)).unwrap();
    assert_eq!(r(&root, "About/About.md"), "About us\n\n[[Team]]\n");

    let undone = undo_applied(&root, &made.applied).unwrap();
    assert!(undone.skipped.is_empty(), "{:?}", undone.skipped);
    assert_eq!(tree(&root), original);
    assert!(!root.join("About").exists());
}

#[test]
fn the_slot_is_found_after_the_move_rewrites_a_link_before_it() {
    let (_tmp, root) = site();
    w(&root, "index.md", "home\n");
    w(&root, "pic.png", "png");
    w(&root, "About.md", "[pic](pic.png)\n\n[[?]]\n");
    let slot = ReferenceSlot { from: 16, to: 21 };
    create_for_page(&root, &abs(&root, "About.md"), &page("Team"), Some(slot)).unwrap();
    assert_eq!(r(&root, "About/About.md"), "[pic](../pic.png)\n\n[[Team]]\n");
}

#[test]
fn a_slot_the_move_rewrites_is_refused_and_nothing_changes() {
    let (_tmp, root) = site();
    w(&root, "index.md", "home\n");
    w(&root, "pic.png", "png");
    w(&root, "About.md", "[pic](pic.png)\n");
    let original = tree(&root);
    let err = create_for_page(&root, &abs(&root, "About.md"), &page("Team"), Some(ReferenceSlot { from: 0, to: 14 })).unwrap_err();
    assert!(err.contains("changed since the line was chosen"), "{err}");
    assert_eq!(tree(&root), original);
}

#[test]
fn undo_keeps_a_page_that_was_typed_into() {
    let (_tmp, root) = site();
    w(&root, "About.md", "About us\n");
    let made = create_for_page(&root, &abs(&root, "About.md"), &page("Team"), None).unwrap();
    w(&root, "About/Team.md", "typed\n");
    let undone = undo_applied(&root, &made.applied).unwrap();
    assert_eq!(undone.skipped.len(), 1);
    assert_eq!(r(&root, "About/Team.md"), "typed\n");
}

#[test]
fn a_folder_row_makes_the_folder_with_its_own_page() {
    let (_tmp, root) = site();
    w(&root, "index.md", "home\n");
    let entry = NewEntry { kind: NewKind::Folder, name: "Essays", frontmatter: Default::default() };
    let made = create_for_page(&root, &abs(&root, "index.md"), &entry, None).unwrap();
    assert_eq!(made.path, "Essays/Essays.md");
    assert_eq!(made.reference, "![[Essays/]]");
}

#[test]
fn a_name_that_would_take_over_the_address_is_refused_and_nothing_changes() {
    let (_tmp, root) = site();
    w(&root, "About.md", "About us\n");
    let original = tree(&root);
    let err = create_for_page(&root, &abs(&root, "About.md"), &page("index"), None).unwrap_err();
    assert!(err.contains("would move"), "{err}");
    assert_eq!(tree(&root), original);
    assert!(!root.join("About").exists());
}

#[test]
fn a_sort_list_naming_the_page_still_matches_its_folder() {
    let name = |is_folder, path: &'static str| moss_core::sort::order_match_name(is_folder, Some(path), "about/index.html", "About");
    assert_eq!(name(false, "About.md"), name(true, "About/About.md"));
}

#[test]
fn a_new_note_needs_a_unique_suffix_even_beside_its_author() {
    let files = ["notes/Idea.md", "other/Idea.md", "sub/notes/Idea.md"].map(String::from);
    assert_eq!(shortest_spelling(&files[..2], "notes/index.md", &files[0], false).as_deref(), Some("notes/Idea"));
    assert_eq!(shortest_spelling(&files, "notes/index.md", &files[0], false).as_deref(), Some("/notes/Idea.md"));
}
