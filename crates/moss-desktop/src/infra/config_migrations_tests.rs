use super::*;

// --- v4_to_v5: `.moss/.gitignore` gains re-includable rules ---

/// `data/*` +
/// `!data/redirects.json` is the working pair; the trailing `data/` was
/// re-appended by an older moss on every build (it defeats the negation),
/// and `!data/` is the workaround the author added to undo it.
const SITE_SPECIMEN: &str = "\
identity/
data/*
!data/redirects.json
build/cache/
build/staging/
keys/
agents/
data/
!data/
";

/// Every line as an old moss emitted it, including `state.toml` and `deploy/`,
/// which kept publish records out of git, so a re-clone showed no ring. The v6
/// prune is verified against exactly these bytes.
const SECOND_SPECIMEN: &str = "\
identity/
data/
state.toml
build/cache/
build/staging/
keys/
deploy/
agents/
";

/// One table, because every case is the same question: given this file,
/// what comes out? `None` means "must be left alone".
#[test]
fn gitignore_rewrite_cases() {
    let cases: &[(&str, &str, Option<&str>)] = &[
            (
                "a bare `data/` from a project built before the fix — and the \
                 `deploy/` line every pre-v6 moss emitted goes with it",
                "identity/\nkeys/\ndata/\ndeploy/\n",
                Some("identity/\nkeys/\ndata/*\n"),
            ),
            ("the rooted spelling", "/data/\nkeys/\n", Some("data/*\nkeys/\n")),
            ("the doublestar spelling", "data/**\nkeys/\n", Some("data/*\nkeys/\n")),
            ("trailing whitespace", "data/   \n", Some("data/*\n")),
            ("already correct", "identity/\ndata/*\n!data/redirects.json\n", None),
            (
                "an inert `!data/` collapses with the rule above it",
                "data/\n!data/\n",
                Some("data/*\n"),
            ),
            (
                "a negation of a FILE survives, in place",
                "data/\n!data/redirects.json\n",
                Some("data/*\n!data/redirects.json\n"),
            ),
            (
                "the site specimen: one rule, the negation kept, the scar tissue gone",
                SITE_SPECIMEN,
                Some("identity/\ndata/*\n!data/redirects.json\nbuild/cache/\nbuild/staging/\nkeys/\nagents/\n"),
            ),
            (
                "`keys/` and `identity/` are non-negatable and must not be touched",
                "keys/\nidentity/\nkeys/*\n!keys/site.key\ndata/\n",
                Some("keys/\nidentity/\nkeys/*\n!keys/site.key\ndata/*\n"),
            ),
            ("no data rule at all: not ours to add", "keys/\nidentity/\n", None),
            ("no final newline", "keys/\ndata/", Some("keys/\ndata/*")),
            (
                "the second site specimen: `state.toml` and `deploy/` pruned so the \
                 publish records this vault starts writing can reach git",
                SECOND_SPECIMEN,
                Some("identity/\ndata/*\nbuild/cache/\nbuild/staging/\nkeys/\nagents/\n"),
            ),
            (
                "stale rules in every moss-recognized spelling go; lookalikes \
                 and the user's own negation stay",
                "/deploy/\ndeploy/**\nstate.toml\ndeployment/\n!deploy/live.json\nkeys/\n",
                Some("deployment/\n!deploy/live.json\nkeys/\n"),
            ),
        ];
    for (name, input, expected) in cases {
        let got = rewrite_gitignore(input).unwrap_or_else(|e| panic!("{name}: bailed: {e}"));
        assert_eq!(got.as_deref(), *expected, "{name}");
        // Idempotence: whatever came out must be a fixed point.
        let settled = got.unwrap_or_else(|| input.to_string());
        assert_eq!(
            rewrite_gitignore(&settled).unwrap(),
            None,
            "{name}: a second run must change nothing"
        );
    }
}

/// A shape moss cannot read means moss stops. Guessing here rewrites bytes
/// in a file the user may have hand-tuned.
#[test]
fn an_unrecognized_data_rule_bails_and_changes_nothing() {
    for input in [
        "data/*.json\ndata/\n",
        "data/social/\ndata/\n",
        "keys/\ndata/[abc]/\n",
    ] {
        let err = rewrite_gitignore(input).unwrap_err();
        assert!(err.contains("data"), "the reason must name the line: {err}");
    }
}

/// The file-level contract: a rewrite backs up first; a no-op writes
/// nothing at all, so a project that is already correct gains no litter.
#[test]
fn migrate_gitignore_backs_up_only_when_it_rewrites() {
    let tmp = make_tmp();
    let moss_dir = tmp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let path = moss_dir.join(".gitignore");
    let backup = moss_dir.join(".gitignore.bak-v4");

    // Missing file: clean no-op.
    assert_eq!(
        migrate_gitignore(&moss_dir, 4).unwrap(),
        GitignoreFix::Unchanged
    );
    assert!(
        !backup.exists(),
        "no backup for a project with no .gitignore"
    );

    // Already correct: clean no-op.
    fs::write(&path, "data/*\n").unwrap();
    assert_eq!(
        migrate_gitignore(&moss_dir, 4).unwrap(),
        GitignoreFix::Unchanged
    );
    assert!(!backup.exists(), "no backup when nothing changed");

    // Old shape: backed up, then rewritten.
    fs::write(&path, SITE_SPECIMEN).unwrap();
    assert_eq!(
        migrate_gitignore(&moss_dir, 4).unwrap(),
        GitignoreFix::Rewritten
    );
    assert_eq!(fs::read_to_string(&backup).unwrap(), SITE_SPECIMEN);
    assert!(!fs::read_to_string(&path)
        .unwrap()
        .lines()
        .any(|l| l.trim() == "data/"));
}

/// A bail must leave the file byte-identical — and leave no backup either.
#[test]
fn migrate_gitignore_leaves_an_unreadable_shape_alone() {
    let tmp = make_tmp();
    let moss_dir = tmp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let path = moss_dir.join(".gitignore");
    let original = "keys/\ndata/*.json\ndata/\n";
    fs::write(&path, original).unwrap();

    assert!(migrate_gitignore(&moss_dir, 4).is_err());

    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert!(!moss_dir.join(".gitignore.bak-v4").exists());
}

// --- the file-level contract: a migration edits, it does not re-emit ---

/// The persist half of the split: the crate migrates in memory,
/// this side writes the vault. A legacy `[hooks].syndicate` config must be
/// rewritten on disk with a `.bak-v0` carrying the original bytes —
/// `plugins::discovery`'s crate-side read deliberately no longer does this.
#[test]
fn only_persist_migration_saves_a_legacy_hooks_rewrite() {
    let dir = tempfile::TempDir::new().unwrap();
    let moss_dir = dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[hooks]\nsyndicate = [\"email\"]\n").unwrap();

    let mut raw = toml::from_str(&fs::read_to_string(moss_dir.join("config.toml")).unwrap()).unwrap();
    migrate(&mut raw).unwrap();
    assert!(raw.get("channels").and_then(|c| c.get("email")).is_some());
    assert_eq!(
        fs::read_to_string(moss_dir.join("config.toml")).unwrap(),
        "[hooks]\nsyndicate = [\"email\"]\n",
        "reading migrates in memory and saves nothing"
    );
    assert!(!moss_dir.join("config.toml.bak-v0").exists());

    persist_migration(dir.path().to_str().unwrap()).unwrap();
    let after = fs::read_to_string(moss_dir.join("config.toml")).unwrap();
    assert!(after.contains("[channels.email]"), "after = {after}");
    assert!(!after.contains("syndicate"), "after = {after}");

    let bak = fs::read_to_string(moss_dir.join("config.toml.bak-v0")).unwrap();
    assert!(bak.contains("syndicate"));
}

/// A `VersionAhead` config never reaches the write step at all — the error
/// closure used to claim a `.bak-v{n}` backup exists "if migration had
/// started" regardless, which for `VersionAhead` is never true (it returns
/// before touching the table). The old message also lied for every other
/// migration error, for the same reason — `migrate_to_current` runs entirely
/// in memory, so the backup+write block below it is unreachable on ANY `Err`.
/// Ablated by reverting the `match` in `migrate` back to the single
/// `format!` with the backup claim: this test goes red on the `!contains`
/// assertions (the old wording names a `.bak-v` path unconditionally).
#[test]
fn version_ahead_message_names_no_backup_and_says_to_update() {
    let dir = tempfile::TempDir::new().unwrap();
    let moss_dir = dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let future = moss_build::config::migrations::CURRENT_VERSION + 1;
    fs::write(
        moss_dir.join("config.toml"),
        format!("schema_version = {future}\n"),
    )
    .unwrap();

    let err = persist_migration(dir.path().to_str().unwrap()).unwrap_err();
    assert!(err.contains(&future.to_string()), "should name the found version: {err}");
    assert!(err.contains("newer version of moss") || err.contains("Update moss"), "should tell the user to update: {err}");
    assert!(!err.contains("preserved"), "no config was migrated, so nothing was preserved: {err}");
    assert!(!err.contains(".bak-v"), "no backup file exists — none is ever written before a migration error: {err}");

    // Prove it, not just assert the wording: no `.bak-v*` file landed.
    let baks: Vec<_> = fs::read_dir(&moss_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".bak-v"))
        .collect();
    assert!(baks.is_empty(), "no backup file should exist: {baks:?}");
}

/// The file must come back byte-identical except for the version number: a
/// whole-text comparison on purpose. Spot-checking "the comment is still
/// in there somewhere" would have passed on a re-serialized file that had
/// silently reordered every key and unquoted every string.
#[test]
fn a_migration_changes_the_version_and_nothing_else_about_the_file() {
    let original = "\
# 潮汐 — site configuration.
# Hand-written. Please keep the comments.

schema_version = 4

[site]
lang = 'zh-hant'          # single-quoted on purpose
title = \"潮汐 · Tides\"

# Captions are baked into the images by the photo editor, so letting moss
# promote a lone image into a <figure> gives us two captions stacked on top
# of each other. Revisit only if the editor stops baking
# them in.
implicit_figure = false

[services.comments]
server_url = \"https://comments.harbor.example\"
";
    let tmp = make_tmp();
    let moss_dir = tmp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let config = moss_dir.join("config.toml");
    fs::write(&config, original).unwrap();

    persist_migration(tmp.path().to_str().unwrap()).unwrap();

    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        original.replace("schema_version = 4", &format!("schema_version = {}", moss_build::config::migrations::BASE_VERSION)),
        "v4→current touches nothing in config.toml but the stamp"
    );
    // The safety net is still there, holding the pre-migration bytes.
    assert_eq!(
        fs::read_to_string(moss_dir.join("config.toml.bak-v4")).unwrap(),
        original
    );
}

/// A migration that *does* rewrite keys still only rewrites those keys.
/// Everything around the edit — comments, blank lines, the order the user
/// chose, their quoting — comes back untouched.
#[test]
fn a_rewriting_migration_leaves_the_bytes_around_the_edit_alone() {
    let original = "\
# Where comments are hosted.
[services.comments]
# Dead host: this box was decommissioned. v3→v4 drops the key.
server_url = \"https://api.moss.host/comments\"
provider = \"artalk\"

[site]
# zz sorts last so it would move if anything re-serialized this file.
zz_last = true
aa_first = 'kept'
";
    let tmp = make_tmp();
    let moss_dir = tmp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let config = moss_dir.join("config.toml");
    fs::write(&config, original).unwrap();

    persist_migration(tmp.path().to_str().unwrap()).unwrap();
    let after = fs::read_to_string(&config).unwrap();

    // The two keys v3→v4 targets are gone, with the comment that described
    // one of them.
    assert!(!after.contains("server_url"), "got:\n{after}");
    assert!(!after.contains("provider"), "got:\n{after}");
    assert!(!after.contains("Dead host"), "got:\n{after}");
    // Everything else is where the user put it.
    assert!(
        after.contains("# Where comments are hosted."),
        "got:\n{after}"
    );
    assert!(
        after.find("zz_last = true").unwrap() < after.find("aa_first = 'kept'").unwrap(),
        "key order preserved; got:\n{after}"
    );
    assert!(
        after.contains("aa_first = 'kept'"),
        "quoting preserved; got:\n{after}"
    );
    // And it is still valid, current-version TOML.
    let reparsed: toml::Value = toml::from_str(&after).unwrap();
    assert_eq!(
        reparsed.get("schema_version").and_then(|v| v.as_integer()),
        Some(moss_build::config::migrations::BASE_VERSION as i64)
    );
}

/// Create a TempDir inside the repo's `target/test-tmp/` (gitignored, per
/// project convention). `TempDir::new_in` does NOT create the parent.
fn make_tmp() -> tempfile::TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
    fs::create_dir_all(&base).expect("create target/test-tmp");
    tempfile::TempDir::new_in(&base).expect("create test tempdir")
}

// --- a save records the version on purpose ---

fn site_with(config: &str, gitignore: Option<&str>) -> tempfile::TempDir {
    let tmp = make_tmp();
    let moss_dir = tmp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), config).unwrap();
    if let Some(g) = gitignore {
        fs::write(moss_dir.join(".gitignore"), g).unwrap();
    }
    tmp
}

fn config_of(tmp: &tempfile::TempDir) -> String {
    fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap()
}

/// Ablated by making `persist_migration` stamp `CURRENT_VERSION`: a save of a
/// config with no floor then reads 7 and the released tools refuse it.
#[test]
fn a_save_records_the_last_shape_version_not_the_newest_number() {
    let tmp = site_with("schema_version = 4\n", None);
    persist_migration(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(config_of(&tmp), "schema_version = 6\n");
}

#[test]
fn a_save_of_a_config_that_names_a_floor_records_version_seven() {
    let tmp = site_with("schema_version = 4\nmin_moss_version = \"0.1.0\"\n", None);
    persist_migration(tmp.path().to_str().unwrap()).unwrap();
    assert!(config_of(&tmp).contains("schema_version = 7"));
}

/// A site already at the version a save would record has nothing to save: no
/// write, no backup. A site stamped 7 is not lowered.
#[test]
fn persisting_a_current_config_writes_nothing() {
    for original in ["schema_version = 6\n", "schema_version = 7\n"] {
        let tmp = site_with(original, None);
        persist_migration(tmp.path().to_str().unwrap()).unwrap();
        assert_eq!(config_of(&tmp), original);
        assert!(!tmp.path().join(".moss/config.toml.bak-v6").exists());
        assert!(!tmp.path().join(".moss/config.toml.bak-v7").exists());
    }
}

/// The `.gitignore` fixups run in the save, once: the version it records is
/// their ledger, so a line the author puts back afterwards survives the next
/// save. Ablated by running the fixups unconditionally in `persist_migration`.
#[test]
fn the_gitignore_fixups_run_in_the_save_and_only_once() {
    let tmp = site_with("schema_version = 4\n", Some("data/\ndeploy/\n"));
    let path = tmp.path().to_str().unwrap();
    persist_migration(path).unwrap();
    let gitignore = tmp.path().join(".moss/.gitignore");
    assert_eq!(fs::read_to_string(&gitignore).unwrap(), "data/*\n");

    fs::write(&gitignore, "data/*\ndeploy/\n").unwrap();
    fs::write(
        tmp.path().join(".moss/config.toml"),
        "schema_version = 6\nmin_moss_version = \"0.1.0\"\n",
    )
    .unwrap();
    persist_migration(path).unwrap();
    assert!(config_of(&tmp).contains("schema_version = 7"));
    assert_eq!(fs::read_to_string(&gitignore).unwrap(), "data/*\ndeploy/\n", "the author's line stays");
}
