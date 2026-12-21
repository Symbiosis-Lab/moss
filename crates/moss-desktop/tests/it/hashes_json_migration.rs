//! Tests for the one-time `hashes.json` migration that runs inside
//! `load_previous_hashes`. Existing sites built before the ServedPath
//! chokepoint landed have capital-cased entries; on first read after
//! upgrade those keys are lowercased to match what the new build emits.

use moss::build::load_previous_hashes;

fn write_hashes(folder: &std::path::Path, json: &str) {
    std::fs::create_dir_all(folder.join(".moss")).unwrap();
    let hashes = moss_build::moss_paths::MossPaths::new(folder).hashes();
    std::fs::create_dir_all(hashes.parent().unwrap()).unwrap();
    std::fs::write(hashes, json).unwrap();
}

#[test]
fn migration_lowercases_capital_keys() {
    let temp = tempfile::tempdir().unwrap();
    let stale = r#"{
      "files": {
        "Resources/tidal-range.html": "100644:abc123",
        "resources/foo.html": "100644:def456",
        "Notebooks/Lite/Index.html": "100644:789abc"
      },
      "sources": {},
      "image_outputs": ["Images/Hero.webp"],
      "video_outputs": [],
      "notebook_outputs": ["Notebooks/Lite/Index.html"],
      "plugin_fingerprint": null,
      "builder_fingerprint": null,
      "source_to_output": {
        "Resources/intro-tidal-range.md": "Resources/intro-tidal-range/index.html"
      }
    }"#;
    write_hashes(temp.path(), stale);

    let migrated = load_previous_hashes(temp.path().to_str().unwrap());

    // Keys lowercased
    assert!(migrated.files.contains_key("resources/tidal-range.html"));
    assert!(!migrated.files.contains_key("Resources/tidal-range.html"));
    // Members of a recorded SET are lowercased too.
    assert!(migrated.image_outputs.contains("images/Hero.webp"));
    assert!(!migrated.image_outputs.contains("Images/Hero.webp"));
    // The notebook bundle is the exception: its runtime loads
    // files by exact name, so the migration leaves its set and its file keys alone.
    assert!(migrated.notebook_outputs.contains("Notebooks/Lite/Index.html"));
    assert!(migrated.files.contains_key("Notebooks/Lite/Index.html"));
    // CRITICAL: source_to_output VALUES must also normalize. Source-side keys
    // (left side) keep source case; output values (right side) must be lowercase.
    assert_eq!(
        migrated.source_to_output.get("Resources/intro-tidal-range.md"),
        Some(&"resources/intro-tidal-range/index.html".to_string()),
        "source_to_output value must be normalized; key keeps source case"
    );
}

#[test]
fn migration_collision_last_writer_wins() {
    // Both "Resources/foo.html" and "resources/foo.html" normalize to "resources/foo.html".
    // The HashMap insert is last-writer-wins; non-deterministic but acceptable
    // since the next build re-derives state.
    let temp = tempfile::tempdir().unwrap();
    let stale = r#"{
      "files": {
        "Resources/foo.html": "100644:111111",
        "resources/foo.html": "100644:222222"
      },
      "sources": {},
      "image_outputs": [],
      "video_outputs": [],
      "notebook_outputs": [],
      "plugin_fingerprint": null,
      "builder_fingerprint": null,
      "source_to_output": {}
    }"#;
    write_hashes(temp.path(), stale);
    let migrated = load_previous_hashes(temp.path().to_str().unwrap());
    assert_eq!(migrated.files.len(), 1);
    assert!(migrated.files.contains_key("resources/foo.html"));
}

#[test]
fn migration_idempotent_on_already_lowercase() {
    let temp = tempfile::tempdir().unwrap();
    let clean = r#"{
      "files": { "resources/foo.html": "100644:abc" },
      "sources": {},
      "image_outputs": [],
      "video_outputs": [],
      "notebook_outputs": [],
      "plugin_fingerprint": null,
      "builder_fingerprint": null,
      "source_to_output": { "Resources/foo.md": "resources/foo/index.html" }
    }"#;
    write_hashes(temp.path(), clean);
    let migrated = load_previous_hashes(temp.path().to_str().unwrap());
    assert_eq!(migrated.files.len(), 1);
    assert_eq!(migrated.source_to_output.len(), 1);
    assert_eq!(
        migrated.source_to_output.get("Resources/foo.md"),
        Some(&"resources/foo/index.html".to_string()),
    );
}

#[test]
fn migration_handles_empty_hashes_file() {
    let temp = tempfile::tempdir().unwrap();
    // No hashes.json at all → load_previous_hashes returns default
    let migrated = load_previous_hashes(temp.path().to_str().unwrap());
    assert!(migrated.files.is_empty());
    assert!(migrated.notebook_outputs.is_empty());
}
