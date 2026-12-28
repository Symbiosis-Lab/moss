use super::*;
use std::fs;
use std::path::Path;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

#[test]
fn scan_finds_wikilink_ref_to_target() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "target.md", "# Target");
    write(root, "other.md", "# Other\n\nSee [[target]] for details.");
    write(root, "unrelated.md", "# Unrelated\n\nNo refs here.");

    let target = root.join("target.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    let hit_texts: Vec<_> = hits.iter().map(|h| h.ref_text.as_str()).collect();
    assert!(
        hit_texts.contains(&"target"),
        "should find [[target]] wikilink"
    );
    // unrelated.md should NOT appear
    let unrelated: Vec<_> = hits
        .iter()
        .filter(|h| h.referencing_file.contains("unrelated"))
        .collect();
    assert!(unrelated.is_empty(), "no false positive from unrelated.md");
}

#[test]
fn scan_finds_markdown_link_ref() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "doc.md", "# Doc");
    write(root, "index.md", "See [the doc](doc.md) here.");

    let target = root.join("doc.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find [the doc](doc.md)");
}

#[test]
fn scan_finds_angle_bracket_destination_ref() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "my note.md", "# My note");
    write(root, "index.md", "See [it](<my note.md>) here.");

    let target = root.join("my note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find [it](<my note.md>)");
}

#[test]
fn scan_finds_query_suffixed_ref() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");
    write(root, "index.md", "See [it](note.md?v=1) here.");

    let target = root.join("note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find [it](note.md?v=1)");
}

#[test]
fn scan_finds_reference_style_definition() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");
    write(root, "index.md", "See [it][id] here.\n\n[id]: note.md\n");

    let target = root.join("note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find the [id]: note.md definition");
}

#[test]
fn scan_finds_definition_inside_a_list_item() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");
    write(root, "index.md", "- [id]: note.md\n");

    let target = root.join("note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find the definition inside the list item");
}

#[test]
fn scan_finds_definition_inside_a_blockquote() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");
    write(root, "index.md", "> [id]: note.md\n");

    let target = root.join("note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find the definition inside the blockquote");
}

#[test]
fn scan_ignores_definition_inside_code_fence() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");
    write(root, "index.md", "```\n[id]: note.md\n```\n");

    let target = root.join("note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(hits.is_empty(), "a definition inside a code fence must not be found");
}

#[test]
fn scan_finds_percent_encoded_destination_ref() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "my note.md", "# My note");
    write(root, "index.md", "See [it](my%20note.md) here.");

    let target = root.join("my note.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find [it](my%20note.md)");
}

#[test]
fn scan_no_false_positives() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "alpha.md", "# Alpha");
    write(root, "beta.md", "# Beta");
    write(root, "index.md", "See [[beta]] here.");

    let target = root.join("alpha.md");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(
        hits.is_empty(),
        "should not match [[beta]] when scanning for alpha.md"
    );
}

#[test]
fn scan_finds_embed_ref_to_target() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "photo.png", "fake-png-bytes");
    write(root, "page.md", "# Page\n\n![[photo.png]] embedded.");

    let target = root.join("photo.png");
    let hits = scan_project_references_to(&target, root).expect("scan").hits;
    assert!(!hits.is_empty(), "should find ![[photo.png]] embed");
}

#[test]
fn scan_dedups_overlapping_folder_and_file_hits() {
    // The same reference is matched once by the folder target and once by
    // the file-inside-folder target. After dedup, scan_project_references_to
    // for each target returns one hit each; the command-level dedup folds
    // identical (file, ref_text, line) hits across targets. Here we assert
    // the per-target scan does not itself emit duplicates for one ref.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "posts/note.md", "# Note");
    write(root, "index.md", "See [[posts/note]] once.");

    let folder = root.join("posts");
    let hits = scan_project_references_to(&folder, root).expect("scan").hits;
    assert_eq!(
        hits.len(),
        1,
        "one ref should yield exactly one hit, got: {:?}",
        hits
    );
}
#[test]
fn rewrite_for_removal_empties_token() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "note.md", "# Note");

    let canonical_root = fs::canonicalize(root).unwrap();
    let (fs_assets, fs_folders, article_idx) = build_indexes(&canonical_root);
    let ctx = ReferenceContext {
        assets: &fs_assets,
        folders: &fs_folders,
        urls: &article_idx,
    };
    let source = "Before ![[note.md]] after.";
    let result = rewrite_for_removal(source, "index.md", "note.md", &ctx, false);
    assert_eq!(result, "Before  after.");
}


#[test]
fn removal_deletes_whole_gallery_line_for_both_syntaxes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "x.png", "bytes");
    let canonical_root = fs::canonicalize(root).unwrap();
    let (fs_assets, fs_folders, article_idx) = build_indexes(&canonical_root);
    let ctx = ReferenceContext {
        assets: &fs_assets,
        folders: &fs_folders,
        urls: &article_idx,
    };

    let src = ":::gallery\nx.png\n![](x.png)\nkeep.png\n:::\n";
    let out = rewrite_for_removal(src, "index.md", "x.png", &ctx, false);
    assert_eq!(
        out, ":::gallery\nkeep.png\n:::\n",
        "both lines vanish whole — no blank residue, no orphan attrs"
    );
}

#[test]
fn scan_finds_bare_gallery_path_reference() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "關於/x.png", "bytes");
    write(root, "page.md", ":::gallery\n關於/x.png\n:::\n");

    let hits = scan_project_references_to(&root.join("關於/x.png"), root).expect("scan").hits;
    assert_eq!(hits.len(), 1, "got: {hits:?}");
    assert_eq!(hits[0].ref_text, "關於/x.png");
    assert_eq!(hits[0].line, 2);
}

#[test]
fn scan_finds_frontmatter_cover_reference() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "cover.png", "bytes");
    write(root, "page.md", "---\ncover: cover.png\n---\n\nBody\n");

    let hits = scan_project_references_to(&root.join("cover.png"), root).expect("scan").hits;
    assert_eq!(hits.len(), 1, "got: {hits:?}");
    assert_eq!(hits[0].ref_text, "cover.png");
}

#[test]
fn every_page_the_build_reads_and_the_root_agent_files_are_scanned_and_rewritten() {
    // A nested site and a hidden folder are not this site's pages. The root
    // agent instructions are not published but are the author's own files, so
    // their links are kept current too.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "doc.md", "# Doc");
    for page in ["index.md", "Post.MD", "notes.mdown", "AGENTS.md"] {
        write(root, page, "See [[doc]].");
    }
    write(root, "shop/.moss/config.toml", "");
    write(root, "shop/page.md", "See [[doc]].");
    write(root, ".drafts/page.md", "See [[doc]].");

    let hits = scan_project_references_to(&root.join("doc.md"), root).expect("scan").hits;
    let mut files: Vec<&str> = hits.iter().map(|h| h.referencing_file.rsplit('/').next().unwrap_or("")).collect();
    files.sort();
    assert_eq!(files, ["AGENTS.md", "Post.MD", "index.md", "notes.mdown"], "{hits:?}");

    clean_references_to_paths(root, &[root.join("doc.md").to_string_lossy().into_owned()]).expect("clean");
    for rel in ["index.md", "Post.MD", "notes.mdown", "AGENTS.md"] {
        assert_ne!(fs::read_to_string(root.join(rel)).unwrap(), "See [[doc]].", "{rel} was not rewritten");
    }
    for rel in ["shop/page.md", ".drafts/page.md"] {
        assert_eq!(fs::read_to_string(root.join(rel)).unwrap(), "See [[doc]].", "{rel}");
    }
}

#[test]
fn a_root_agent_file_is_never_the_file_a_reference_names() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "AGENTS.md", "# Agents");
    write(root, "index.md", "See [[AGENTS]] and [x](AGENTS.md).");
    let hits = scan_project_references_to(&root.join("AGENTS.md"), root).expect("scan").hits;
    assert!(hits.is_empty(), "{hits:?}");
}

/// A batch of loose moves whose second move fails puts the first back.
#[test]
fn a_failed_loose_move_puts_back_what_already_moved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for page in ["a.md", "b.md"] {
        // allow:raw_write test fixture pages in a temp folder
        std::fs::write(root.join(page), "# page").unwrap();
    }
    let p = |n: &str| root.join(n).to_string_lossy().to_string();
    let plan = plan_loose(&root, &[(p("a.md"), p("c.md")), (p("b.md"), p("missing-dir/b.md"))]).unwrap();
    assert!(plan.apply().is_err());
    assert!(root.join("a.md").exists() && !root.join("c.md").exists());
}

// A page still in the cloud may hold a reference: the delete confirmation names
// it rather than reporting nothing, and deleting leaves it as it was.
#[test]
fn a_page_in_the_cloud_is_named_for_a_delete_and_left_as_it_was() {
    use crate::build::icloud::pretend;
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    write(&root, "target.md", "# Target");
    write(&root, "away.md", "See [[target]].");
    let away = root.join("away.md");
    let _away = pretend::evicted(&away);

    let scan = scan_project_references_to(&root.join("target.md"), &root).expect("scan");

    assert_eq!(scan.in_cloud, vec![away.to_string_lossy().into_owned()], "{scan:?}");
    assert!(scan.hits.is_empty(), "an unread page is not a break: {scan:?}");
    assert!(pretend::requests_for(&away) > 0);
    clean_references_to_paths(&root, &[root.join("target.md").to_string_lossy().into_owned()]).unwrap();
    assert_eq!(fs::read_to_string(&away).unwrap(), "See [[target]].");
}

#[test]
fn scan_and_removal_follow_the_note_a_shared_name_shows() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    write(&root, "a/dup.md", "# A");
    write(&root, "b/dup.md", "# B");
    let unbound = "[[wrong/dup]] ![[./dup]] [[b/dup]]";
    write(&root, "post.md", &format!("{unbound}\n[[dup]]![[dup.md]][[/a/dup#Section|See]]![[a/dup.md]][read](dup.md)"));
    let target = root.join("a/dup.md");
    let hits = scan_project_references_to(&target, &root).unwrap().hits;
    assert_eq!(hits.len(), 5);
    assert!(hits.iter().all(|hit| hit.line == 2));
    clean_references_to_paths(&root, &[target.to_string_lossy().into_owned()]).unwrap();
    assert_eq!(fs::read_to_string(root.join("post.md")).unwrap(), format!("{unbound}\n"));
}
