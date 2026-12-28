use super::*;

fn site(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    root
}

fn text(root: &tempfile::TempDir, path: &str) -> String {
    std::fs::read_to_string(root.path().join(path)).unwrap()
}

#[test]
fn a_new_list_holds_the_header_alone_and_a_taken_key_is_refused() {
    let root = site(&[]);
    create_list(root.path(), "申请人").unwrap();
    assert_eq!(std::fs::read(root.path().join(".moss/lists/申请人.csv")).unwrap(), b"email\n");
    let err = create_list(root.path(), "Applicants").and_then(|_| create_list(root.path(), "applicants")).unwrap_err();
    assert_eq!(err, fmt("list_exists", &[("name", "applicants")]));
    assert!(create_list(root.path(), "a/b").is_err());
    assert!(create_list(root.path(), "con").is_err());
    assert!(root.path().join(".moss/lists/Applicants.csv").exists());
}

#[test]
fn the_lists_are_read_with_their_people_pages_and_refused_files() {
    let root = site(&[
        (".moss/lists/Friends.csv", "email\na@example.org\nb@example.org\nnope\n"),
        (".moss/lists/old.csv", "name\nAda\n"),
        (".moss/lists/con.csv", "email\n"),
        ("a.md", "---\naccess: friends\n---\nA"),
        ("b.md", "Open"),
    ]);
    let read = read_lists(root.path());
    assert_eq!(read.lists.len(), 1);
    let friends = &read.lists[0];
    assert_eq!((friends.name.as_str(), friends.key.as_str(), friends.people), ("Friends", "friends", 2));
    assert_eq!(friends.pages, ["a.md"]);
    let refused: Vec<_> = read.refused.iter().map(|r| (r.file.as_str(), r.reason.as_str())).collect();
    assert_eq!(refused, [("con.csv", "name"), ("old.csv", "file")]);
}

#[test]
fn renaming_a_list_renames_the_file_and_the_access_of_every_page_and_rule_naming_it() {
    let root = site(&[
        (".moss/lists/Friends.csv", "email\na@example.org\n"),
        ("a.md", "---\ntitle: A # keep\naccess: friends\n---\nA"),
        ("notes/index.md", "---\ncascade:\n  access: Friends\n---\nNotes"),
        ("notes/x.md", "X"),
        ("b.md", "---\naccess: subscribers\n---\nB"),
    ]);
    rename_list(root.path(), "Friends", "Close Friends").unwrap();
    assert!(!root.path().join(".moss/lists/Friends.csv").exists());
    assert_eq!(text(&root, ".moss/lists/Close Friends.csv"), "email\na@example.org\n");
    assert_eq!(text(&root, "a.md"), "---\ntitle: A # keep\naccess: Close Friends\n---\nA");
    assert_eq!(text(&root, "notes/index.md"), "---\ncascade:\n  access: Close Friends\n---\nNotes");
    assert_eq!(text(&root, "b.md"), "---\naccess: subscribers\n---\nB");
    let read = read_lists(root.path());
    assert_eq!(read.lists[0].pages, ["a.md", "notes/x.md"]);
}

#[test]
fn a_rename_that_cannot_be_completed_changes_nothing() {
    let root = site(&[
        (".moss/lists/a.csv", "email\n"),
        (".moss/lists/b.csv", "email\n"),
        ("p.md", "---\naccess: a\n---\nP"),
    ]);
    assert_eq!(rename_list(root.path(), "a", "B").unwrap_err(), fmt("list_exists", &[("name", "B")]));
    assert!(rename_list(root.path(), "a", "x:y").is_err());
    assert_eq!(rename_list(root.path(), "ghost", "c").unwrap_err(), fmt("list_missing", &[("name", "ghost")]));
    assert_eq!(text(&root, "p.md"), "---\naccess: a\n---\nP");
    assert!(root.path().join(".moss/lists/a.csv").exists());
}

#[test]
fn a_rename_to_another_case_of_the_same_key_is_a_rename_in_place() {
    let root = site(&[(".moss/lists/applicants.csv", "email\n"), ("p.md", "---\naccess: applicants\n---\nP")]);
    rename_list(root.path(), "applicants", "Applicants").unwrap();
    let read = read_lists(root.path());
    assert_eq!((read.lists[0].name.as_str(), read.lists[0].pages.len()), ("Applicants", 1));
    assert_eq!(text(&root, "p.md"), "---\naccess: applicants\n---\nP");
}

#[test]
fn a_list_pages_are_for_is_not_deleted_and_the_refusal_names_them() {
    let root = site(&[
        (".moss/lists/Friends.csv", "email\n"),
        (".moss/lists/spare.csv", "email\n"),
        ("apply/index.md", "---\ncascade: {access: friends}\n---\nApply"),
        ("apply/thanks.md", "Thanks"),
    ]);
    let bin = tempfile::tempdir().unwrap();
    let trash = |_: &Path, path: &str| {
        let path = Path::new(path);
        std::fs::rename(path, bin.path().join(path.file_name().unwrap())).map_err(|e| e.to_string())
    };
    let refusal = delete_list_with(root.path(), "friends", trash).unwrap();
    assert!(!refusal.deleted);
    assert_eq!(refusal.pages, ["apply/thanks.md"]);
    assert!(root.path().join(".moss/lists/Friends.csv").exists());
    assert!(delete_list_with(root.path(), "SPARE", trash).unwrap().deleted);
    assert!(!root.path().join(".moss/lists/spare.csv").exists());
    assert_eq!(std::fs::read(bin.path().join("spare.csv")).unwrap(), b"email\n");
    assert_eq!(delete_list_with(root.path(), "spare", trash).unwrap_err(), fmt("list_missing", &[("name", "spare")]));
}

#[test]
fn a_list_the_trash_will_not_take_stays_where_it_is() {
    let root = site(&[(".moss/lists/Spare.csv", "email\n")]);
    let err = delete_list_with(root.path(), "spare", |_, path| Err(format!("Couldn't move '{path}' to the Trash"))).unwrap_err();
    assert_eq!(err, fmt("list_not_trashed", &[("name", "Spare")]));
    assert!(!err.contains(".moss") && !err.contains(".csv"), "{err}");
    assert!(root.path().join(".moss/lists/Spare.csv").exists());
}

#[test]
fn a_rename_leaves_a_plain_folder_page_as_it_is() {
    let kept = "---\naccess: friends\n---\nKept plain";
    let root = site(&[
        (".moss/config.toml", "schema_version = 7\n[build]\nplain = [\"letters\"]\n"),
        (".moss/lists/Friends.csv", "email\n"),
        ("letters/note.md", kept),
        ("a.md", "---\naccess: friends\n---\nA"),
    ]);
    rename_list(root.path(), "Friends", "Pals").unwrap();
    assert_eq!(text(&root, "letters/note.md"), kept);
    assert_eq!(text(&root, "a.md"), "---\naccess: Pals\n---\nA");
}

#[cfg(unix)]
#[test]
fn a_page_that_cannot_be_written_puts_the_folder_back_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let root = site(&[
        (".moss/lists/Friends.csv", "email\na@example.org\n"),
        ("a.md", "---\naccess: friends\n---\nA"),
        ("z/b.md", "---\naccess: friends\n---\nB"),
    ]);
    let locked = root.path().join("z");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let err = rename_list(root.path(), "Friends", "Pals");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(err.unwrap_err().contains("z/b.md"));
    assert_eq!(text(&root, "a.md"), "---\naccess: friends\n---\nA");
    assert_eq!(text(&root, "z/b.md"), "---\naccess: friends\n---\nB");
    assert_eq!(text(&root, ".moss/lists/Friends.csv"), "email\na@example.org\n");
    assert!(!root.path().join(".moss/lists/Pals.csv").exists());
}
