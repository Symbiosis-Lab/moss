use super::*;

/// The source copy, lists files
/// in composed name order, so an accented name spelled either way on disk
/// lands in the same place.
#[test]
fn the_source_copy_lists_files_in_composed_name_order() {
    let root = tempfile::tempdir().unwrap();
    let page = |path: &str| crate::types::content::FileInfo { path: path.into(), file_type: "md".into(), size: 1, modified: None };
    let structure = ProjectStructure {
        root_path: root.path().to_string_lossy().into_owned(),
        markdown_files: vec![page("e\u{301}clair.md"), page("f.md")],
        ..Default::default()
    };
    assert_eq!(source_files(&structure, &Default::default(), &[]), ["f.md", "e\u{301}clair.md"]);
}

/// A map layer's plates are listed in composed name order.
#[test]
fn map_layer_plates_are_listed_in_composed_name_order() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join(".moss")).unwrap();
    std::fs::write(root.path().join(".moss/config.toml"), "schema_version = 6\n\n[map.layers.atlas]\nkind = \"historical\"\nsource = \"maps/atlas\"\n").unwrap();
    let plates = root.path().join("maps/atlas");
    std::fs::create_dir_all(&plates).unwrap();
    for id in ["e\u{301}clair", "f"] {
        std::fs::write(plates.join(format!("{id}.region.json")), "{}").unwrap();
    }
    let text = layer_sections(root.path());
    let (f, eclair) = (text.find("- `f`").expect("plate f listed"), text.find("- `e\u{301}clair`").expect("plate éclair listed"));
    assert!(f < eclair, "{text}");
}

/// A map layer's files join the source copy under their composed names, so a
/// folder a sync client stored decomposed is copied to the same address on
/// every machine.
#[test]
fn a_decomposed_map_layer_joins_the_source_copy_composed() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join(".moss")).unwrap();
    std::fs::write(root.path().join(".moss/config.toml"), "schema_version = 6\n\n[map.layers.atlas]\nkind = \"historical\"\nsource = \"caf\u{e9}\"\n").unwrap();
    std::fs::create_dir_all(root.path().join("cafe\u{301}")).unwrap();
    std::fs::write(root.path().join("cafe\u{301}/cre\u{300}me.region.json"), "{}").unwrap();
    let structure = ProjectStructure { root_path: root.path().to_string_lossy().into_owned(), ..Default::default() };
    assert_eq!(source_files(&structure, &Default::default(), &[]), ["caf\u{e9}/cr\u{e8}me.region.json"]);
}

/// A private comment that touches code is still private, and the code it
/// touches is still published.
#[test]
fn a_comment_touching_code_stays_out_of_the_source_copy() {
    let public = |source: &str| public_text(&SourcePolicy::default(), "page.md", source, true);
    for (source, kept) in [
        ("Run `moss build`<!-- secret --> now.\n", "Run `moss build` now.\n"),
        ("Run <!-- secret -->`moss build` now.\n", "Run `moss build` now.\n"),
        ("Run `a`<!-- secret -->`b`<!-- secret --> now.\n", "Run `a``b` now.\n"),
        ("```\ncode\n```\n<!-- secret -->\nAfter.\n", "```\ncode\n```\n\nAfter.\n"),
        ("Write `<!-- shown -->` so.\n", "Write `<!-- shown -->` so.\n"),
        ("- item\n  ```\n  <!-- shown -->\n\nAfter <!-- secret -->\n", "- item\n  ```\n  <!-- shown -->\n\nAfter \n"),
        ("- ```\n  code\n\nAfter <!-- secret -->\n", "- ```\n  code\n\nAfter \n"),
        ("Term\n: text\n\n  ```\n  code\n\nAfter <!-- secret -->\n", "Term\n: text\n\n  ```\n  code\n\nAfter \n"),
        ("<div>\n```\n\n<!-- secret -->After\n", "<div>\n```\n\nAfter\n"),
        ("<div>\n\\<!-- secret -->\n</div>\n", "<div>\n\\\n</div>\n"),
        // Only the parser reads the first comment of these two as code: a doubt drops it.
        ("> ```\n> <!-- shown -->\n\n<!-- secret -->After\n", "> ```\n> \n\nAfter\n"),
        ("Term\n: ```\n  <!-- shown -->\n\nAfter <!-- secret -->\n", "Term\n: ```\n  \n\nAfter \n"),
        ("- item\n  ```\n```\n:::grid\n:::grid\n<!-- secret -->After\n", "- item\n  ```\n```\n:::grid\n:::grid\nAfter\n"),
        ("Let $a ` b$ <!-- secret --> and ` end\n", "Let $a ` b$  and ` end\n"),
        ("Let $a <!-- secret --> b$ end\n", "Let $a  b$ end\n"),
        ("Let $a \\<!-- secret --> b$ end\n", "Let $a \\ b$ end\n"),
        ("$$\na \\<!-- secret --> b\n$$\n", "$$\na \\ b\n$$\n"),
    ] {
        assert_eq!(public(source), kept, "{source:?}");
    }
}
