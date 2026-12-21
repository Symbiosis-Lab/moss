//! `.moss/config.toml` is a file advanced users hand-write, and moss has to
//! give it back to them the way they wrote it.
//!
//! That is a ruling, not a nicety:
//! the app owns config.toml through its settings modals, the CLI reads it, and
//! **advanced users may hand-edit it instead of using the modals**. Comments,
//! key order, quoting style and spacing are theirs.
//!
//! The reader is in `moss-build` and the writers are the app's, so
//! nothing exercises both halves in one place except a test that drives them
//! end to end: read the user's file through the real eviction-aware read and
//! moss-build's parser, then write one setting through the real modal
//! writer, and compare the bytes.
//!
//! The unit-level halves live where each half does — the read side in
//! `crates/moss-build/src/config_tests.rs`, the migration-save side in
//! `crates/moss-desktop/src/infra/config_migrations_tests.rs`. This file is the seam.

use std::fs;
use tempfile::tempdir;

/// Written the way a person writes one, not the way a serializer emits one:
/// a file-level comment, a comment attached to a section, a trailing comment
/// on a key, single AND double quotes, aligned `=` signs, a multi-line array
/// with its own comment inside, and sections in the order the author cared
/// about rather than alphabetical.
///
/// Already at the current schema version, so nothing here is a migration —
/// this is the ordinary day, which is the case that has to hold.
const HAND_WRITTEN: &str = "\
# 潮汐 — site configuration.
# Hand-written; the modals are for people in a hurry.

schema_version = 5
environment = 'staging'   # local when the VPS is down

[build]
passthrough = [
  \"static\",       # served verbatim
  \"!drafts\",
]
keep_generations = 3

[site]
search   = true
math     = false
lang     = 'zh-hans'
# Captions are baked into the images by the photo editor, so a lone image
# must not become a <figure> with a second one under it.
implicit_figure = false

[services.comments]
server_url = \"https://comments.harbor.example\"
";

fn project_with_hand_written_config() -> tempfile::TempDir {
    let tmp = tempdir().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), HAND_WRITTEN).unwrap();
    tmp
}

#[test]
fn every_reader_understands_a_hand_written_config_and_none_of_them_touch_it() {
    let tmp = project_with_hand_written_config();
    let path = tmp.path().to_str().unwrap();
    let config_file = tmp.path().join(".moss").join("config.toml");

    // The scalar readers, through the app's eviction-aware read into
    // moss-build's parser.
    assert_eq!(
        moss::domain::config::get_site_lang(path).unwrap().as_deref(),
        Some("zh-hans")
    );
    assert_eq!(moss::domain::config::get_site_search(path).unwrap(), Some(true));
    assert_eq!(moss::domain::config::get_site_math(path).unwrap(), Some(false));
    assert_eq!(
        moss::domain::config::read_project_config(path)
            .unwrap()
            .site_bool("implicit_figure"),
        Some(false)
    );
    assert_eq!(
        moss::domain::config::get_environment_field(path)
            .unwrap()
            .as_deref(),
        Some("staging")
    );
    assert_eq!(
        moss::domain::config::get_build_passthrough(path).unwrap(),
        vec!["static", "!drafts"]
    );
    assert_eq!(
        moss::domain::config::get_build_keep_generations(path),
        Some(3)
    );

    // A key the user never wrote reads as absent, not as false — the callers
    // of these knobs default most of them to ON.
    assert_eq!(
        moss::domain::config::read_project_config(path)
            .unwrap()
            .site_bool("heading_anchors"),
        None
    );

    // And the typed projection that still deserializes app-side.
    let services = moss::domain::config::get_services_config(path).unwrap();
    assert_eq!(
        services.comments.unwrap().server_url.as_deref(),
        Some("https://comments.harbor.example")
    );

    assert_eq!(
        fs::read_to_string(&config_file).unwrap(),
        HAND_WRITTEN,
        "reading a config must not rewrite it"
    );
}

#[test]
fn a_settings_write_changes_one_value_and_not_one_other_byte() {
    let tmp = project_with_hand_written_config();
    let path = tmp.path().to_str().unwrap();
    let config_file = tmp.path().join(".moss").join("config.toml");

    // The exact call the Site Settings modal makes when the user turns search
    // off. A writer that re-serialized the value tree would come back with
    // alphabetized keys, doubled quotes, a one-line array and no comments at
    // all — and every assertion below would still pass if it were spot-checks
    // instead of a whole-text comparison, which is why this is one.
    moss::domain::config::save_site_bool(path, "search", false).unwrap();

    assert_eq!(
        fs::read_to_string(&config_file).unwrap(),
        HAND_WRITTEN.replace("search   = true", "search   = false"),
        "a settings write is an edit of the user's bytes, not a re-emission"
    );

    // Round trip: the reader sees the new value, and everything the write did
    // not touch still reads exactly as before.
    assert_eq!(moss::domain::config::get_site_search(path).unwrap(), Some(false));
    assert_eq!(
        moss::domain::config::get_site_lang(path).unwrap().as_deref(),
        Some("zh-hans")
    );
    assert_eq!(
        moss::domain::config::get_build_passthrough(path).unwrap(),
        vec!["static", "!drafts"]
    );
}

#[test]
fn a_key_the_user_never_wrote_is_appended_without_disturbing_the_rest() {
    let tmp = project_with_hand_written_config();
    let path = tmp.path().to_str().unwrap();
    let config_file = tmp.path().join(".moss").join("config.toml");

    moss::domain::config::save_site_bool(path, "heading_anchors", false).unwrap();

    let after = fs::read_to_string(&config_file).unwrap();
    assert!(
        after.starts_with("# 潮汐 — site configuration.\n# Hand-written;"),
        "the file's own comments stay at the top: {after}"
    );
    assert!(
        after.contains("# Captions are baked into the images"),
        "a comment inside the section being edited survives: {after}"
    );
    assert!(
        after.contains("lang     = 'zh-hans'"),
        "alignment and single quotes survive an insert into the same table: {after}"
    );
    assert_eq!(
        moss::domain::config::read_project_config(path)
            .unwrap()
            .site_bool("heading_anchors"),
        Some(false)
    );
}

/// Every line of `before` still appears in `after`, in the same order, except
/// the ones matching `touched`. Weaker than a whole-text comparison — which is
/// only computable when the edit's exact rendering is known — and strong enough
/// to catch the failure that matters: a writer that re-serializes the value
/// tree loses comments and alignment, so the untouched lines stop matching.
fn assert_only_touched_lines_changed(before: &str, after: &str, touched: &str) {
    let mut remaining = after.lines();
    for line in before.lines().filter(|l| !l.contains(touched)) {
        assert!(
            remaining.any(|a| a == line),
            "a line the write never touched was rewritten or dropped: {line:?}\n\nafter:\n{after}"
        );
    }
}

#[test]
fn the_other_settings_writers_edit_bytes_too() {
    // Coverage, not ceremony: `save_site_bool` above is one of eight writers,
    // and a whole-text assertion on it says nothing about the other seven. The
    // three here are the ones a user is most likely to have hand-written
    // around — a value inside a nested table they wrote, a section moss
    // creates for them, and a nested table that did not exist before.
    for (name, write, touched) in [
        (
            "save_comments_enabled",
            Box::new(|p: &str| moss::domain::config::save_comments_enabled(p, true))
                as Box<dyn Fn(&str) -> Result<(), String>>,
            "enabled",
        ),
        (
            "save_editor_attachment_folder",
            Box::new(|p: &str| moss::domain::config::save_editor_attachment_folder(p, "media")),
            "attachment_folder",
        ),
        (
            "save_email_send_mode",
            Box::new(|p: &str| {
                moss::domain::config::save_email_send_mode(
                    p,
                    moss::domain::config::EmailSendMode::All,
                )
            }),
            "mode",
        ),
    ] {
        let tmp = project_with_hand_written_config();
        let path = tmp.path().to_str().unwrap();
        let config_file = tmp.path().join(".moss").join("config.toml");

        write(path).unwrap_or_else(|e| panic!("{name} failed: {e}"));

        let after = fs::read_to_string(&config_file).unwrap();
        assert!(
            after.starts_with("# 潮汐 — site configuration.\n# Hand-written;"),
            "{name} dropped the file's own header comment:\n{after}"
        );
        assert_only_touched_lines_changed(HAND_WRITTEN, &after, touched);
    }
}
