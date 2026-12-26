//! The publish gate's fourth rule: a publish that would take addresses offline
//! for a reason other than the author removing them. The records are
//! process-global, so every case keys on its own folder.

use super::refuse_publish;
use super::removal_gate::refusal_text as render_refusal;
use crate::build::manifest::change_set::pending_removals;
use crate::build::served_path::served_address;
use crate::build::manifest::change_set::{PendingRemoval, RemovalCause, RemovalReason, RemovedAddress};
use crate::system::build_records::records;

fn address(path: &str, reason: RemovalReason) -> RemovedAddress {
    RemovedAddress { path: path.into(), reason, moved_to: None, source: None }
}

fn moved(path: &str, to: &str, source: &str) -> RemovedAddress {
    RemovedAddress {
        path: path.into(),
        reason: RemovalReason::Unexplained,
        moved_to: Some(to.into()),
        source: Some(source.into()),
    }
}

/// The refusal text for `removed`, from the pending list the way production
/// builds it.
fn refusal_text(removed: &[RemovedAddress]) -> String {
    render_refusal(&pending_removals(removed, None))
}

fn seal(folder: &str, removed: Vec<RemovedAddress>) {
    records().record_removed_addresses(folder, removed);
}

#[test]
fn an_unexplained_removal_refuses_the_publish() {
    seal("/removal-refuses", vec![address("feed.html", RemovalReason::Unexplained)]);
    let err = refuse_publish("/removal-refuses").expect_err("an unexplained removal must stop the publish");
    assert!(err.contains("/feed.html"), "{err}");
}

#[test]
fn accepting_that_set_lets_the_publish_through_and_a_rebuild_of_it_does_not_ask_again() {
    let removed = vec![address("feed.html", RemovalReason::Unexplained)];
    seal("/removal-accepted", removed.clone());
    assert!(refuse_publish("/removal-accepted").is_err());

    records().accept_all_pending_removals("/removal-accepted");
    assert!(refuse_publish("/removal-accepted").is_ok());

    seal("/removal-accepted", removed);
    assert!(refuse_publish("/removal-accepted").is_ok(), "an identical rebuild must not ask again");
}

#[test]
fn a_different_unexplained_address_after_an_acceptance_refuses_again() {
    seal("/removal-new-one", vec![address("feed.html", RemovalReason::Unexplained)]);
    records().accept_all_pending_removals("/removal-new-one");

    seal(
        "/removal-new-one",
        vec![address("feed.html", RemovalReason::Unexplained), address("a/index.html", RemovalReason::Unexplained)],
    );
    let err = refuse_publish("/removal-new-one").expect_err("a new address needs its own acceptance");
    assert!(err.contains("/a/") && !err.contains("/feed.html"), "only the new address is asked about: {err}");
}

/// The acceptance covers the addresses it named, not a count: fewer is still
/// inside it.
#[test]
fn an_accepted_set_with_one_address_fewer_still_passes() {
    seal(
        "/removal-fewer",
        vec![address("a.html", RemovalReason::Unexplained), address("b.html", RemovalReason::Unexplained)],
    );
    records().accept_all_pending_removals("/removal-fewer");

    seal("/removal-fewer", vec![address("b.html", RemovalReason::Unexplained)]);
    assert!(refuse_publish("/removal-fewer").is_ok());
}

#[test]
fn removals_the_author_made_never_refuse() {
    seal("/removal-author", vec![address("gone/index.html", RemovalReason::AuthorRemoved)]);
    assert!(refuse_publish("/removal-author").is_ok());
}

#[test]
fn a_rebuild_that_restores_the_address_clears_the_refusal() {
    seal("/removal-restored", vec![address("feed.html", RemovalReason::Unexplained)]);
    assert!(refuse_publish("/removal-restored").is_err());
    seal("/removal-restored", Vec::new());
    assert!(refuse_publish("/removal-restored").is_ok());
}

/// A moved page: the line the author can paste, and both ways out, in text a
/// caller with no accept button shows as it stands.
#[test]
fn the_refusal_for_a_moved_page_names_the_redirect_and_both_ways_out() {
    let text = refusal_text(&[moved("old/index.html", "new/index.html", "old.md")]);
    assert_eq!(
        text,
        "Nothing published — 1 page would go offline, and you did not remove it:\n\
         \x20 /old/ now lives at /new/. To keep the old link working, add \"/old/\" = \"/new/\" under [redirects] in .moss/config.toml.\n\
         Either keep the page working (for a moved page, add the redirect shown), or accept losing it.\n\
         To accept everything listed, publish with `moss publish --accept-removals`."
    );
}

#[test]
fn the_refusal_for_a_page_with_no_recorded_source_says_it_is_no_longer_published() {
    let text = refusal_text(&[address("old.html", RemovalReason::Unexplained)]);
    assert!(text.contains("  /old.html is no longer published.\n"), "{text}");
    assert!(text.contains("--accept-removals"), "{text}");
}

#[test]
fn the_refusal_for_a_file_still_in_the_folder_names_it() {
    let text = refusal_text(&[RemovedAddress {
        source: Some("files/a.html".into()),
        ..address("files/a.html", RemovalReason::Unexplained)
    }]);
    assert!(text.contains("  /files/a.html is still in your folder (files/a.html) but is no longer published.\n"), "{text}");
}

#[test]
fn the_list_is_capped_at_twenty_with_the_rest_counted() {
    let many: Vec<RemovedAddress> =
        (0..23).map(|i| address(&format!("f{i:02}.html"), RemovalReason::Unexplained)).collect();
    let text = refusal_text(&many);
    assert!(text.contains("23 pages"), "{text}");
    assert!(text.contains("/f19.html") && !text.contains("/f20.html"), "{text}");
    assert!(text.contains("  and 3 more; `moss publish --dry-run --json` lists every one\n"), "{text}");
}

/// Only an `index.html` is served at its directory. Every other output keeps
/// its full path, so the address printed (and the redirect suggested) is the
/// one the redirect table matches.
#[test]
fn only_an_index_page_prints_as_its_directory() {
    assert_eq!(served_address("index.html"), "/");
    assert_eq!(served_address("a/index.html"), "/a/");
    assert_eq!(served_address("a/b/index.html"), "/a/b/");
    assert_eq!(served_address("scale-compare.html"), "/scale-compare.html");
    assert_eq!(served_address("notes/x.html"), "/notes/x.html");
    assert_eq!(served_address("LICENSE"), "/LICENSE");
    assert_eq!(served_address("feed.html"), "/feed.html");
}

#[test]
fn a_moved_hand_made_page_suggests_the_redirect_the_table_matches() {
    let text = refusal_text(&[RemovedAddress {
        path: "scale-compare.html".into(),
        reason: RemovalReason::Unexplained,
        moved_to: Some("compare/index.html".into()),
        source: Some("scale-compare.html".into()),
    }]);
    assert!(text.contains("add \"/scale-compare.html\" = \"/compare/\" under [redirects]"), "{text}");
}

// ── Acceptance: the truth table ──

fn unexplained(path: &str) -> RemovedAddress {
    address(path, RemovalReason::Unexplained)
}

fn paths(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

fn pending_paths(folder: &str) -> Vec<String> {
    records().pending_removals(folder).into_iter().map(|p| p.path).collect()
}

/// nothing removed: nothing pending, the publish passes.
#[test]
fn row_nothing_removed() {
    seal("/row-none", Vec::new());
    assert!(pending_paths("/row-none").is_empty());
    assert!(refuse_publish("/row-none").is_ok());
}

/// unexplained and not accepted: pending, refused.
#[test]
fn row_unexplained_not_accepted() {
    seal("/row-unaccepted", vec![unexplained("a.html")]);
    assert_eq!(pending_paths("/row-unaccepted"), ["a.html"]);
    assert!(refuse_publish("/row-unaccepted").is_err());
}

/// accepted: not pending, passes.
#[test]
fn row_accepted() {
    seal("/row-accepted", vec![unexplained("a.html")]);
    assert!(records().accept_unexplained_removals("/row-accepted", &paths(&["a.html"])).is_empty());
    assert!(pending_paths("/row-accepted").is_empty());
    assert!(refuse_publish("/row-accepted").is_ok());
}

/// accept A, then a new B appears: refused, naming B only.
#[test]
fn row_accept_a_then_b_appears() {
    seal("/row-a-then-b", vec![unexplained("a.html")]);
    records().accept_unexplained_removals("/row-a-then-b", &paths(&["a.html"]));
    seal("/row-a-then-b", vec![unexplained("a.html"), unexplained("b.html")]);

    assert_eq!(pending_paths("/row-a-then-b"), ["b.html"]);
    let err = refuse_publish("/row-a-then-b").unwrap_err();
    assert!(err.contains("/b.html") && !err.contains("/a.html"), "{err}");
}

/// accept A, then accept B: both accepted (acceptance adds).
#[test]
fn row_accept_a_then_accept_b() {
    seal("/row-both", vec![unexplained("a.html"), unexplained("b.html")]);
    records().accept_unexplained_removals("/row-both", &paths(&["a.html"]));
    records().accept_unexplained_removals("/row-both", &paths(&["b.html"]));

    assert!(pending_paths("/row-both").is_empty());
    assert!(refuse_publish("/row-both").is_ok());
}

/// accept A, A is fixed, A goes offline again: asked again.
#[test]
fn row_accepted_then_fixed_then_offline_again_asks_again() {
    seal("/row-again", vec![unexplained("a.html")]);
    records().accept_unexplained_removals("/row-again", &paths(&["a.html"]));
    seal("/row-again", Vec::new());
    seal("/row-again", vec![unexplained("a.html")]);

    assert_eq!(pending_paths("/row-again"), ["a.html"]);
    assert!(refuse_publish("/row-again").is_err());
}

/// A path that is not a current unexplained removal is ignored, and the call
/// reports it back so a caller can tell.
#[test]
fn row_a_path_that_is_not_a_current_removal_is_ignored_and_reported() {
    seal("/row-ignored", vec![unexplained("a.html"), address("gone/index.html", RemovalReason::AuthorRemoved)]);
    let ignored = records().accept_unexplained_removals("/row-ignored", &paths(&["nope.html", "gone/index.html", "a.html"]));

    assert_eq!(ignored, ["nope.html", "gone/index.html"]);
    assert!(records().accepted_removals("/row-ignored").iter().eq(["a.html"].iter()));
    assert!(pending_paths("/row-ignored").is_empty());
}

/// an identical rebuild after acceptance: passes.
#[test]
fn row_identical_rebuild_after_acceptance_passes() {
    seal("/row-identical", vec![unexplained("a.html")]);
    records().accept_unexplained_removals("/row-identical", &paths(&["a.html"]));
    seal("/row-identical", vec![unexplained("a.html")]);
    assert!(refuse_publish("/row-identical").is_ok());
}

/// The race: a caller shows the list, a rebuild adds B before the person's
/// "accept" arrives, and the acceptance covers what was shown, not B.
#[test]
fn accepting_what_was_shown_does_not_accept_what_appeared_after() {
    seal("/race", vec![unexplained("a.html")]);
    let shown: Vec<String> = pending_paths("/race");
    seal("/race", vec![unexplained("a.html"), unexplained("b.html")]);

    records().accept_unexplained_removals("/race", &shown);

    assert_eq!(pending_paths("/race"), ["b.html"]);
    assert!(refuse_publish("/race").is_err());
}

/// The pending list in served form, with each cause's data.
#[test]
fn pending_removals_carry_the_served_address_and_the_cause() {
    seal(
        "/pending-causes",
        vec![
            RemovedAddress { path: "legacy.html".into(), reason: RemovalReason::Unexplained, moved_to: None, source: None },
            RemovedAddress {
                path: "old/index.html".into(),
                reason: RemovalReason::Unexplained,
                moved_to: Some("new/index.html".into()),
                source: Some("moved.md".into()),
            },
            RemovedAddress {
                path: "files/a.html".into(),
                reason: RemovalReason::Unexplained,
                moved_to: None,
                source: Some("files/a.html".into()),
            },
        ],
    );
    let pending = records().pending_removals("/pending-causes");
    let by_path = |p: &str| pending.iter().find(|r| r.path == p).unwrap().clone();

    assert_eq!(
        by_path("legacy.html"),
        PendingRemoval { path: "legacy.html".into(), address: "/legacy.html".into(), cause: RemovalCause::Generated }
    );
    assert_eq!(by_path("old/index.html").address, "/old/");
    assert_eq!(by_path("old/index.html").cause, RemovalCause::Moved { to: "/new/".into() });
    assert_eq!(by_path("files/a.html").cause, RemovalCause::StillInFolder { source: "files/a.html".into() });
}

#[test]
fn each_cause_serializes_with_a_kind_tag() {
    assert_eq!(serde_json::to_value(RemovalCause::Generated).unwrap(), serde_json::json!({"kind": "generated"}));
    assert_eq!(
        serde_json::to_value(RemovalCause::Moved { to: "/new/".into() }).unwrap(),
        serde_json::json!({"kind": "moved", "to": "/new/"})
    );
    assert_eq!(
        serde_json::to_value(RemovalCause::StillInFolder { source: "a.html".into() }).unwrap(),
        serde_json::json!({"kind": "still_in_folder", "source": "a.html"})
    );
    assert_eq!(
        serde_json::to_value(RemovalCause::InInbox { source: "inbox/a.md".into() }).unwrap(),
        serde_json::json!({"kind": "in_inbox", "source": "inbox/a.md"})
    );
}

/// `inbox` can name a folder of the author's own pages, so the words claim only
/// that the page is in an inbox and public, and give both ways out.
#[test]
fn a_public_page_in_a_forms_inbox_can_go_offline_or_be_moved_out() {
    let pending = |path: &str, cause| PendingRemoval { path: path.into(), address: crate::build::served_path::served_address(path), cause };
    let essay = pending("essays/on-rivers/index.html", RemovalCause::InInbox { source: "essays/on-rivers.md".into() });
    let inbox_text = "Nothing published — 1 page in a form's inbox is public on your site:\n  \
         /essays/on-rivers/ is public, and its file is in a form's inbox (essays/on-rivers.md).\n\
         An inbox is private. Accept this to take it offline, or move its file out of the inbox to keep it public.\n";
    let accept = "To accept everything listed, publish with `moss publish --accept-removals`.";
    assert_eq!(render_refusal(std::slice::from_ref(&essay)), format!("{inbox_text}{accept}"));

    let mixed = render_refusal(&[
        pending("a/index.html", RemovalCause::Generated),
        pending("b/index.html", RemovalCause::Opened),
        essay,
    ]);
    let rest = mixed.strip_prefix(inbox_text).expect("the inbox comes first");
    let (opened, lost) = (rest.find("for members only").unwrap(), rest.find("1 page would go offline").unwrap());
    assert!(opened < lost, "{rest}");
    assert!(rest.ends_with(accept), "{rest}");
    for once in ["Nothing published", "--accept-removals"] {
        assert_eq!(mixed.matches(once).count(), 1, "{once}: {mixed}");
    }
}

/// Two threads, one accepting and one sealing, with the invariant checked under
/// the records' own lock after every seal: nothing accepted that the last seal
/// does not report as an unexplained removal. An acceptance that read the old
/// build's list, then wrote after a seal had pruned, would leave such a path;
/// with the removals and the accepted set under one lock that cannot happen.
/// Without the fix the check fails within a few thousand rounds (the
/// accept/seal interleaving is the scheduler's, so this is a loop, not a
/// proof).
#[test]
fn an_acceptance_cannot_straddle_a_seal() {
    let folder = "/race-threads";
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let accepter = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                records().accept_unexplained_removals(folder, &paths(&["a.html"]));
            }
        })
    };
    for round in 0..20_000 {
        // Alternate a build that loses `a.html` with one that has it back.
        seal(folder, if round % 2 == 0 { Vec::new() } else { vec![unexplained("a.html")] });
        let stray = records().accepted_but_not_removed(folder);
        assert!(stray.is_empty(), "round {round}: accepted but no longer a removal: {stray:?}");
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    accepter.join().unwrap();
}

/// Moved files under one folder, its subfolders included, are one line: the
/// folder redirect that keeps them all. A file moved alone keeps its own line.
#[test]
fn files_moved_with_their_folder_print_one_folder_line() {
    let text = refusal_text(&[
        moved("review/old/index.html", "review/client/old/index.html", "review/old/index.html"),
        moved("review/old/plan.html", "review/client/old/plan.html", "review/old/plan.html"),
        moved("review/old/notes/a.png", "review/client/old/notes/a.png", "review/old/notes/a.png"),
        moved("review/old/notes/b.png", "review/client/old/notes/b.png", "review/old/notes/b.png"),
        moved("files/x.html", "archive/x.html", "files/x.html"),
    ]);
    assert!(text.starts_with("Nothing published — 5 pages"), "{text}");
    assert!(
        text.contains("  4 pages under /review/old/ now live under /review/client/old/. To keep them working, add \"/review/old/\" = \"/review/client/old/\" under [redirects]"),
        "{text}"
    );
    assert!(text.contains("add \"/files/x.html\" = \"/archive/x.html\""), "{text}");
    assert_eq!(text.matches("under [redirects]").count(), 2, "{text}");
}

/// Files moved out of the site root share no folder line: one would name the
/// root, which a folder line cannot.
#[test]
fn files_moved_out_of_the_root_keep_their_own_lines() {
    let text = refusal_text(&[moved("a.html", "files/a.html", "a.html"), moved("b.html", "files/b.html", "b.html")]);
    assert!(!text.contains("\"/\" ="), "{text}");
    assert_eq!(text.matches("under [redirects]").count(), 2, "{text}");
}

/// Files moved up into the folder that held their folder share no folder
/// line either: it would move a folder into one that contains it.
#[test]
fn files_moved_up_into_the_surrounding_folder_keep_their_own_lines() {
    let text = refusal_text(&[moved("docs/x/a.html", "docs/a.html", "docs/x/a.html"), moved("docs/x/b.html", "docs/b.html", "docs/x/b.html")]);
    assert!(!text.contains("\"/docs/x/\" = \"/docs/\""), "{text}");
    assert_eq!(text.matches("under [redirects]").count(), 2, "{text}");
}

/// The lines that keep every moved address working, as they go in the config:
/// one per folder moved together, one per other move, nothing for an address
/// that did not move.
#[test]
fn redirect_lines_are_the_config_lines_for_every_move() {
    let removed = [
        moved("review/old/a.html", "review/new/a.html", "review/old/a.html"),
        moved("review/old/b.html", "review/new/b.html", "review/old/b.html"),
        moved("files/x.html", "archive/x.html", "files/x.html"),
        address("feed.html", RemovalReason::Unexplained),
    ];
    let lines = super::removal_gate::redirect_lines(&pending_removals(&removed, None));
    assert_eq!(lines, [r#""/review/old/" = "/review/new/""#, r#""/files/x.html" = "/archive/x.html""#]);
}

/// Each proposed redirect names the removals it keeps, so the app can draw one
/// row per line without grouping them again.
#[test]
fn a_proposed_redirect_names_the_removals_it_keeps() {
    let removed = [
        moved("review/old/a.html", "review/new/a.html", "review/old/a.html"),
        moved("review/old/b.html", "review/new/b.html", "review/old/b.html"),
        moved("files/x.html", "archive/x.html", "files/x.html"),
        address("feed.html", RemovalReason::Unexplained),
    ];
    let proposed = super::removal_gate::proposed_redirects(&pending_removals(&removed, None));
    let kept: Vec<(&str, Vec<&str>)> =
        proposed.iter().map(|r| (r.from.as_str(), r.paths.iter().map(String::as_str).collect())).collect();
    assert_eq!(kept, [("/review/old/", vec!["review/old/a.html", "review/old/b.html"]), ("/files/x.html", vec!["files/x.html"])]);
}

/// A file name with a quote still gives a line TOML reads back as written.
#[test]
fn a_redirect_line_quotes_an_address_toml_can_read_back() {
    let line = super::removal_gate::redirect_line("/say \"hi\".pdf", "/new.html");
    let table: toml::Table = toml::from_str(&line).unwrap();
    assert_eq!(table["/say \"hi\".pdf"].as_str(), Some("/new.html"));
}

fn source_version(hash: &str, mtime: Option<(u64, u32)>) -> crate::build::manifest::SealedManifest {
    source_version_of(hash, mtime, None)
}

fn source_version_of(hash: &str, mtime: Option<(u64, u32)>, uid: Option<&str>) -> crate::build::manifest::SealedManifest {
    use crate::build::manifest::{HashBucket, PendingManifest};
    use crate::build::served_path::ServedPath;
    let mut pending = PendingManifest::new(Default::default());
    let output = ServedPath::from_source("note/index.html").unwrap();
    pending.register(&output, hash.as_bytes(), HashBucket::Files);
    pending.register_source_mapping("note.md".into(), &output);
    pending.register_page_source_hash("note.md".into(), crate::build::types::SourceMetadata {
        hash: hash.into(),
        stat: crate::build::stat::FileStat {
            mtime_nanos: mtime.map(|t| t.1),
            ..crate::build::stat::FileStat::whole_second(1, mtime.map_or(0, |t| t.0))
        },
    });
    let meta = crate::types::content::PageMeta { title: "Note".into(), uid: uid.map(String::from), ..Default::default() };
    pending.register_page_meta("note.md".into(), meta);
    pending.seal()
}

fn publish_version(folder: &std::path::Path, hash: &str, mtime: Option<(u64, u32)>, day: u32) {
    let sealed = source_version(hash, mtime);
    crate::deploy::history::HistoryStore::in_vault(folder)
        .snapshot(folder, &crate::deploy::history::tree::SourceTree::from_sealed(&sealed), "moss:example", &format!("2026-01-{day:02}T00:00:00Z")).unwrap();
}

fn check_version(folder: &std::path::Path, hash: &str, mtime: Option<(u64, u32)>) -> Result<(), String> {
    super::removal_gate::refuse_stale_generation(folder, &source_version(hash, mtime))
}

fn accept_version(folder: &std::path::Path, hash: &str, mtime: Option<(u64, u32)>) {
    let stale = super::removal_gate::stale_content(folder, &source_version(hash, mtime));
    records().accept_stale_content(folder.to_str().unwrap(), stale);
}

#[test]
fn stale_content_uses_source_time_not_publish_time_and_round_trips_it() {
    let dir = tempfile::tempdir().unwrap();
    publish_version(dir.path(), "latest", Some((100, 20)), 1);
    let history = crate::deploy::history::HistoryStore::in_vault(dir.path());
    assert_eq!(history.list_records()[0].1.entries["note.md"].source_mtime, Some((100, 20)));
    let error = check_version(dir.path(), "restored", Some((100, 10))).unwrap_err();
    assert!(error.contains("note.md") && error.contains("--accept-stale-content"), "{error}");
    assert!(check_version(dir.path(), "latest", Some((1, 0))).is_ok(), "unchanged bytes pass");
    assert!(check_version(dir.path(), "new edit", Some((101, 0))).is_ok(), "an edit can predate publish time");
    assert!(check_version(dir.path(), "clone", Some((200, 0))).is_ok(), "checkout timestamps pass");
    assert!(check_version(dir.path(), "unknown time", None).is_ok());
}

#[test]
fn stale_content_old_published_hash_needs_acceptance_even_with_a_fresh_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    publish_version(dir.path(), "old", Some((100, 0)), 1);
    publish_version(dir.path(), "latest", Some((200, 0)), 2);
    let error = check_version(dir.path(), "old", Some((300, 0))).unwrap_err();
    assert!(error.contains("deliberate revert"), "{error}");
    accept_version(dir.path(), "old", Some((300, 0)));
    assert!(check_version(dir.path(), "old", Some((300, 0))).is_ok());
    assert!(check_version(dir.path(), "other rollback", Some((50, 0))).is_err(), "acceptance names content");
}

#[test]
fn a_source_lacking_only_the_note_id_stamped_after_its_publish_is_not_older_content() {
    let dir = tempfile::tempdir().unwrap();
    let hash = |text: &str| crate::build::render::blocking::source_metadata(None, text.as_bytes()).hash;
    let older = "---\ntitle: Note\n---\nFirst draft.\n";
    let unstamped = "---\ntitle: Note\n---\nFinal words.\n";
    let stamped = super::landed::with_uid_stamp(unstamped, "a1b2c3d4").unwrap().unwrap();
    publish_version(dir.path(), &hash(older), Some((100, 0)), 1);
    publish_version(dir.path(), &hash(unstamped), Some((200, 0)), 2);
    publish_version(dir.path(), &hash(&stamped), Some((300, 0)), 3);
    let check = |text: &str| {
        std::fs::write(dir.path().join("note.md"), text).unwrap();
        super::removal_gate::refuse_stale_generation(dir.path(), &source_version_of(&hash(text), Some((400, 0)), Some("a1b2c3d4")))
    };
    assert!(check(unstamped).is_ok(), "the published page without moss's own stamp");
    let error = check(older).unwrap_err();
    assert!(error.contains("note.md"), "{error}");
}

#[test]
fn a_source_carrying_only_the_note_id_stamped_after_its_publish_is_not_older_content() {
    // A checkout that dropped the stamp was published; moss stamped it again after that publish,
    // so the stamped bytes match an earlier publish.
    let dir = tempfile::tempdir().unwrap();
    let hash = |text: &str| crate::build::render::blocking::source_metadata(None, text.as_bytes()).hash;
    let unstamped = "---\ntitle: Note\n---\nFinal words.\n";
    let stamped = super::landed::with_uid_stamp(unstamped, "a1b2c3d4").unwrap().unwrap();
    publish_version(dir.path(), &hash(&stamped), Some((100, 0)), 1);
    publish_version(dir.path(), &hash(unstamped), Some((200, 0)), 2);
    let check = |text: &str| {
        std::fs::write(dir.path().join("note.md"), text).unwrap();
        super::removal_gate::refuse_stale_generation(dir.path(), &source_version_of(&hash(text), Some((300, 0)), Some("a1b2c3d4")))
    };
    assert!(check(&stamped).is_ok(), "the published page with moss's own stamp");
    let other = super::landed::with_uid_stamp(unstamped, "ffff0000").unwrap().unwrap();
    std::fs::write(dir.path().join("note.md"), &other).unwrap();
    publish_version(dir.path(), &hash(&other), Some((50, 0)), 3);
    publish_version(dir.path(), &hash(unstamped), Some((200, 0)), 4);
    assert!(check(&other).is_err(), "a stamp naming another uid is not this publish's");
}

/// The latest publish recorded the page before moss stamped it, and an earlier
/// publish already holds the stamped bytes.
fn stamped_after_its_publish_is_not_older_content(unstamped: &str, stamped_shape: &str) {
    let dir = tempfile::tempdir().unwrap();
    let hash = |text: &str| crate::build::render::blocking::source_metadata(None, text.as_bytes()).hash;
    let stamped = super::landed::with_uid_stamp(unstamped, "a1b2c3d4").unwrap().unwrap();
    assert_eq!(stamped, stamped_shape);
    publish_version(dir.path(), &hash(&stamped), Some((100, 0)), 1);
    publish_version(dir.path(), &hash(unstamped), Some((200, 0)), 2);
    let check = |text: &str| {
        std::fs::write(dir.path().join("note.md"), text).unwrap();
        super::removal_gate::refuse_stale_generation(dir.path(), &source_version_of(&hash(text), Some((300, 0)), Some("a1b2c3d4")))
    };
    assert!(check(&stamped).is_ok(), "the published page with moss's own stamp");
    let older = super::landed::with_uid_stamp("Another page.\n", "a1b2c3d4").unwrap().unwrap();
    publish_version(dir.path(), &hash(&older), Some((50, 0)), 3);
    publish_version(dir.path(), &hash(unstamped), Some((200, 0)), 4);
    assert!(check(&older).is_err(), "other stamped content is still older");
}

#[test]
fn a_page_whose_empty_uid_moss_filled_after_its_publish_is_not_older_content() {
    stamped_after_its_publish_is_not_older_content(
        "---\ntitle: Note\nuid:\ndate: 2024-01-01\n---\nFinal words.\n",
        "---\ntitle: Note\nuid: a1b2c3d4\ndate: 2024-01-01\n---\nFinal words.\n",
    );
}

#[test]
fn a_page_moss_gave_front_matter_for_its_uid_after_its_publish_is_not_older_content() {
    stamped_after_its_publish_is_not_older_content("Final words.\n", "---\nuid: a1b2c3d4\n---\nFinal words.\n");
}

#[test]
fn stale_content_first_publish_new_pages_and_legacy_records_have_no_timestamp_opinion() {
    let dir = tempfile::tempdir().unwrap();
    assert!(check_version(dir.path(), "first", Some((1, 0))).is_ok());
    publish_version(dir.path(), "latest", None, 1);
    assert!(check_version(dir.path(), "edited", Some((1, 0))).is_ok());
    let legacy: crate::deploy::history::Entry = serde_json::from_str(r#"{"mode":"100644","hash":"old"}"#).unwrap();
    assert_eq!(legacy.source_mtime, None);
    let history = crate::deploy::history::HistoryStore::in_vault(dir.path());
    let (id, mut record) = history.list_records().pop().unwrap();
    record.entries.clear();
    std::fs::write(history.store_dir().join("publishes").join(format!("{id}.json")), serde_json::to_vec(&record).unwrap()).unwrap();
    assert!(check_version(dir.path(), "new page", Some((1, 0))).is_ok());
}

#[test]
fn stale_content_ignores_manual_saves_and_other_publish_targets() {
    let dir = tempfile::tempdir().unwrap();
    let history = crate::deploy::history::HistoryStore::in_vault(dir.path());
    history.snapshot_manual(dir.path(), &crate::deploy::history::tree::SourceTree::from_sealed(&source_version("manual", Some((900, 0)))), "moss:example", None).unwrap();
    assert!(check_version(dir.path(), "first", Some((1, 0))).is_ok());
    publish_version(dir.path(), "latest", Some((100, 0)), 1);
    assert!(check_version(dir.path(), "manual", Some((101, 0))).is_ok());
    history.snapshot(dir.path(), &crate::deploy::history::tree::SourceTree::from_sealed(&source_version("other", Some((900, 0)))), "moss:other", "2026-01-02T00:00:00Z").unwrap();
    crate::vault::deployment_state::save_domain_config(dir.path().to_str().unwrap(), &crate::config::deployment::DomainDeploymentConfig {
        site_id: Some("example".into()), ..Default::default()
    }).unwrap();
    assert!(check_version(dir.path(), "other", Some((101, 0))).is_ok());
}

async fn collision_push(plugin: bool) {
    use crate::build::manifest::PendingManifest;
    use crate::deploy::{plugin_push, push};
    let folder = tempfile::tempdir().unwrap();
    let sink = crate::deploy::progress::silent();
    let ports = crate::deploy::one_shot::HeadlessDeployPorts;
    let managers = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());
    let identity = crate::identity::Identity::generate().unwrap();
    let events_lock = std::sync::Arc::new(tokio::sync::Mutex::new(()));
    let messages = vec![
        "one.md and two.md both publish to /shared/. Give each source a unique address.".into(),
        "`docs.md` and `docs/index.html` both publish to /docs/. Give each source a unique address.".into(),
    ];
    let mut pending = PendingManifest::new(Default::default());
    pending.record_output_collisions(messages.clone());
    let sealed = pending.seal();
    let error = if plugin {
        plugin_push::run_plugin_deploy_inner(&plugin_push::PluginDeployContext {
            folder: folder.path(), sealed: Some(&sealed), managers: &managers, sink: &sink, ports: &ports,
        }).await.unwrap_err()
    } else {
        push::push_without_rebuild(&sealed, &push::PushContext {
            folder_path: folder.path(), identity: &identity, site_id: "collision-test",
            sink: &sink, ports: &ports, events_lock: &events_lock,
        }).await.unwrap_err().to_string()
    };
    assert_eq!(error, messages.join("\n"));
}

#[tokio::test]
async fn output_collisions_refuse_hosted_push() {
    collision_push(false).await;
}

#[tokio::test]
async fn output_collisions_refuse_plugin_push() {
    collision_push(true).await;
}

/// A folder 0.15.21 refused to build, two pictures published as one WebP
/// and a `url` and `domain` naming different hosts, now builds with one of
/// each pair, and every build of it, the second included, refuses publish
/// naming both.
#[tokio::test]
async fn a_folder_with_colliding_names_builds_and_refuses_publish() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(".moss")).unwrap();
    std::fs::write(folder.path().join(".moss/config.toml"), "[site]\nurl = \"https://example.org/\"\ndomain = \"example.net\"\n").unwrap();
    std::fs::write(folder.path().join("index.md"), "---\ntitle: Home\n---\n\n![[photo.jpg]]\n").unwrap();
    for (name, rgb) in [("photo.jpg", [200, 30, 30]), ("photo.png", [30, 30, 200])] {
        ::image::RgbImage::from_pixel(8, 8, ::image::Rgb(rgb)).save(folder.path().join(name)).unwrap();
    }
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    for build in ["first", "second"] {
        let sealed = crate::deploy::one_shot::require_sealed(
            crate::deploy::one_shot::build_and_seal(&root, crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(root.as_str()))), crate::build::PluginMode::Skip, false).await.unwrap(),
        ).unwrap();
        let refusal = super::removal_gate::refuse_output_collisions(&sealed).unwrap_err();
        assert!(refusal.contains("leaves out `photo.png`") && refusal.contains("rename `photo.jpg` or `photo.png`"), "{build}: {refusal}");
        assert!(refusal.contains("[site] url") && refusal.contains("[site] domain"), "{build}: {refusal}");
        assert!(sealed.files().keys().any(|path| path.ends_with("photo.webp")), "{build}: the kept picture is published");
    }
}

/// The cloud renames a guest folder while the site is read, and back before the
/// publish: the build holds what strangers wrote as the owner's pages. A folder
/// nobody has written in yet is there. A named folder inside a guest folder
/// that a visitor deleted stops nothing, so one visitor cannot stop every publish.
#[tokio::test]
async fn a_guest_folder_missing_from_the_build_refuses_publish_and_an_empty_one_does_not() {
    let folder = tempfile::tempdir().unwrap();
    let at = |rel: &str| folder.path().join(rel);
    std::fs::create_dir_all(at(".moss")).unwrap();
    std::fs::create_dir_all(at("gifts/new")).unwrap();
    std::fs::write(at(".moss/config.toml"), "[build]\nguest = [\"gifts/new\", \"gifts/new/unsafe\"]\n").unwrap();
    std::fs::write(at("index.md"), "Home\n").unwrap();
    let root = crate::vault::paths::VaultRoot::resolve(folder.path());
    let build = || async {
        crate::deploy::one_shot::require_sealed(
            crate::deploy::one_shot::build_and_seal(&root, crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(root.as_str()))), crate::build::PluginMode::Skip, false).await.unwrap(),
        ).unwrap()
    };
    assert_eq!(super::removal_gate::refuse_output_collisions(&build().await), Ok(()));
    std::fs::write(at("gifts/new/a.md"), "<script>x()</script>\n").unwrap();
    std::fs::rename(at("gifts/new"), at("gifts/neu")).unwrap();
    let sealed = build().await;
    std::fs::rename(at("gifts/neu"), at("gifts/new")).unwrap();
    let refusal = super::removal_gate::refuse_output_collisions(&sealed).unwrap_err();
    assert!(refusal.contains("not in the site: gifts/new."), "{refusal}");
}
