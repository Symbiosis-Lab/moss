use super::*;
use moss_build::nested_roots::{CopyEvidence, NestedRootInfo, NestedRootsReport, RootClass};
use std::fs;

fn make_root(dir: &Path, state: Option<&str>) {
    let moss = dir.join(".moss");
    fs::create_dir_all(&moss).unwrap();
    if let Some(body) = state {
        fs::write(moss.join("state.toml"), body).unwrap();
    }
}

fn published(dir: &Path, site_id: &str) {
    make_root(
        dir,
        Some(&format!("[deployment]\nsite_id = \"{site_id}\"\ndeploy_method = \"moss\"\n")),
    );
}

fn info(rel: &str, published: Option<bool>) -> NestedRootInfo {
    NestedRootInfo {
        rel_path: rel.to_string(),
        abs_path: format!("/scan/{rel}"),
        name: rel.rsplit('/').next().unwrap().to_string(),
        published,
        site_id: if published == Some(true) { Some("some-id".into()) } else { None },
        data_in: None,
    }
}

fn report(class: RootClass, nested: Vec<NestedRootInfo>, truncated: bool) -> NestedRootsReport {
    NestedRootsReport {
        root: "/scan".to_string(),
        root_class: class,
        nested,
        truncated,
        dirs_visited: 42,
        moss_copies: Vec::new(),
        root_listing_complete: true,
    }
}

// ---- a folder that is not a site, pure ----

#[test]
fn normal_clean_empty_proceeds() {
    let r = report(RootClass::Normal, vec![], false);
    assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Proceed);
}

#[test]
fn truncated_normal_empty_asks_and_offers_only_after_a_complete_root_listing() {
    // The cap never degrades to "proceed"; set-up is offered only when the
    // folder's own listing was complete.
    let mut r = report(RootClass::Normal, vec![], true);
    assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Confirm { offer_create_anyway: true });
    r.root_listing_complete = false;
    assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Confirm { offer_create_anyway: false });
}

#[test]
fn a_found_site_never_offers_create_anyway() {
    for published in [Some(false), Some(true), None] {
        let r = report(RootClass::Normal, vec![info("draft", published)], false);
        assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Confirm { offer_create_anyway: false });
    }
}

// ---- the one site inside an ordinary folder opens without asking ----

#[test]
fn one_site_in_an_ordinary_finished_walk_opens_directly() {
    let r = report(RootClass::Normal, vec![info("site/input", Some(false))], false);
    assert_eq!(opens_directly(&r).map(|s| s.abs_path.as_str()), Some("/scan/site/input"));
}

#[test]
fn a_drive_home_or_desktop_class_root_still_asks() {
    for class in [
        RootClass::CloudProviderRoot { provider: "GoogleDrive".into() },
        RootClass::HomeDir,
        RootClass::SystemSpecial("Desktop".into()),
        RootClass::FilesystemRoot,
    ] {
        let r = report(class.clone(), vec![info("site", Some(false))], false);
        assert_eq!(opens_directly(&r), None, "{class:?}");
    }
}

#[test]
fn the_icloud_drive_root_a_volume_root_and_the_users_folder_still_ask() {
    let home = Path::new("/Users/alice");
    for path in [
        home.join("Library/Mobile Documents/com~apple~CloudDocs"),
        PathBuf::from("/Volumes/Archive"),
        PathBuf::from("/Users"),
    ] {
        let r = report(classify_root(&path, Some(home)), vec![info("site", Some(false))], false);
        assert_eq!(opens_directly(&r), None, "{path:?}");
    }
}

#[test]
fn a_truncated_walk_still_asks() {
    let r = report(RootClass::Normal, vec![info("site", Some(false))], true);
    assert_eq!(opens_directly(&r), None);
}

#[test]
fn two_sites_still_ask() {
    let r = report(RootClass::Normal, vec![info("a", Some(false)), info("b", Some(true))], false);
    assert_eq!(opens_directly(&r), None);
}

#[test]
fn an_unread_root_listing_or_a_copy_of_moss_still_asks() {
    let mut unread = report(RootClass::Normal, vec![info("site", Some(false))], false);
    unread.root_listing_complete = false;
    assert_eq!(opens_directly(&unread), None);

    let mut copy = with_copy(true);
    copy.nested = vec![info("site", Some(false))];
    assert!(copy.moss_copies.iter().any(|c| c.is_site_data()));
    assert_eq!(opens_directly(&copy), None);
}

/// The open itself, on real folders: one site below goes straight in; two,
/// or a folder whose listing has not arrived, get the question.
#[tokio::test]
async fn an_open_goes_into_the_one_site_below_and_asks_otherwise() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(&tmp.path().join("input"), None);
    let site = tmp.path().join("input").to_string_lossy().into_owned();
    let (_, request) = recording_request();
    let step = settle_open(tmp.path(), None, async { true }, std::time::Instant::now(), request).await;
    assert_eq!(step, OpenStep::Inside { site });
    assert!(!tmp.path().join(".moss").exists());

    let (_, request) = recording_request();
    let listing = settle_open(tmp.path(), None, async { false }, std::time::Instant::now(), request).await;
    assert!(matches!(listing, OpenStep::Confirm { .. }), "{listing:?}");

    make_root(&tmp.path().join("notes"), None);
    let (_, request) = recording_request();
    let two = settle_open(tmp.path(), None, async { true }, std::time::Instant::now(), request).await;
    assert!(matches!(two, OpenStep::Confirm { .. }), "{two:?}");
}

#[test]
fn the_landing_toast_names_the_site_and_the_folder_and_offers_the_picker() {
    use crate::infra::app_config::AppLanguage;
    for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
        let toast = opened_inside_toast(lang, Path::new("/d/学术"), Path::new("/d/学术/潮汐"));
        assert!(toast.what.contains("潮汐") && toast.what.contains("学术"), "{}", toast.what);
        let actions = toast.actions.unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].event, CHOOSE_FOLDER_ACTION);
    }
}

#[test]
fn opening_a_folder_inside_a_site_says_the_whole_site_opened() {
    use crate::infra::app_config::AppLanguage;
    for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
        let toast = open_notice(lang, None, Some(Path::new("/d/潮汐/笔记")), Path::new("/d/潮汐")).expect("a notice");
        assert!(toast.what.contains("潮汐") && toast.what.contains("笔记"), "{}", toast.what);
    }
    assert!(open_notice(AppLanguage::En, None, None, Path::new("/d/潮汐")).is_none());
}

#[test]
fn many_nested_never_offers_create_anyway() {
    let r = report(
        RootClass::Normal,
        vec![info("a", Some(false)), info("b", Some(false))],
        false,
    );
    assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Confirm { offer_create_anyway: false });
}

#[test]
fn suspicious_root_asks_even_with_nothing_found() {
    for class in [
        RootClass::CloudProviderRoot { provider: "GoogleDrive".into() },
        RootClass::HomeDir,
        RootClass::SystemSpecial("Desktop".into()),
        RootClass::FilesystemRoot,
    ] {
        let r = report(class.clone(), vec![], false);
        assert_eq!(
            plan_unowned_open(&r, Listing::Settled),
            UnownedPlan::Confirm { offer_create_anyway: false },
            "class {class:?} must require confirmation"
        );
        // N=0 because the walk was truncated before it
        // reached anything. The class alone must still stop the open.
        let r = report(class.clone(), vec![], true);
        assert_eq!(
            plan_unowned_open(&r, Listing::Settled),
            UnownedPlan::Confirm { offer_create_anyway: false },
            "class {class:?} + truncated must require confirmation without create-anyway"
        );
    }
}

#[test]
fn suspicious_root_with_a_nested_site_never_offers_create_anyway() {
    let r = report(
        RootClass::CloudProviderRoot { provider: "GoogleDrive".into() },
        vec![info("文档/site", Some(false))],
        false,
    );
    assert_eq!(plan_unowned_open(&r, Listing::Settled), UnownedPlan::Confirm { offer_create_anyway: false });
}

#[test]
fn pick_primary_prefers_shallowest_then_path() {
    let sites = vec![info("a/b/deep", Some(false)), info("shallow-z", None), info("other-a", Some(true))];
    assert_eq!(pick_primary(&sites).unwrap().rel_path, "other-a");
    assert!(pick_primary(&[]).is_none());
}

// ---- The question leads with a guess ----

#[test]
fn one_published_nested_site_is_suggested() {
    // Drive-shaped outer + pristine outer + one published nested: the
    // shape must suggest the nested site.
    let r = report(
        RootClass::CloudProviderRoot { provider: "GoogleDrive".into() },
        vec![info("文档/site", Some(true))],
        false,
    );
    assert_eq!(suggest_site(&r, true, &[false]), Some(SiteSuggestion::Nested(0)));
    // Shape alone is enough — pristineness does not matter then.
    assert_eq!(suggest_site(&r, false, &[false]), Some(SiteSuggestion::Nested(0)));
}

#[test]
fn many_nested_picks_the_uniquely_published_one() {
    let class = RootClass::HomeDir;
    let r = report(class.clone(), vec![info("a", Some(false)), info("b", Some(true))], false);
    assert_eq!(suggest_site(&r, true, &[true, true]), Some(SiteSuggestion::Nested(1)));

    // Zero published, or two published: no suggestion among them — and the
    // ambiguity does NOT fall through to the pristineness rule.
    let r = report(class.clone(), vec![info("a", Some(false)), info("b", Some(false))], false);
    assert_eq!(suggest_site(&r, true, &[true, false]), None);
    let r = report(class, vec![info("a", Some(true)), info("b", Some(true))], false);
    assert_eq!(suggest_site(&r, true, &[true, true]), None);
}

#[test]
fn exactly_one_non_pristine_side_wins() {
    // Normal-shaped outer, so shape stays out of it.
    let r = report(RootClass::Normal, vec![info("inner", Some(false))], false);
    // Outer is the real site: outer non-pristine, nested scaffolding.
    assert_eq!(suggest_site(&r, false, &[true]), Some(SiteSuggestion::Outer));
    // Nested is the real site.
    assert_eq!(suggest_site(&r, true, &[false]), Some(SiteSuggestion::Nested(0)));
    // With several nested, the single non-pristine one is picked.
    let r2 = report(RootClass::Normal, vec![info("a", Some(false)), info("b", Some(false))], false);
    assert_eq!(suggest_site(&r2, true, &[true, false]), Some(SiteSuggestion::Nested(1)));
}

#[test]
fn ambiguous_sides_suggest_nothing() {
    let r = report(RootClass::Normal, vec![info("inner", Some(false))], false);
    // Both non-pristine, or both pristine: peers, no default.
    assert_eq!(suggest_site(&r, false, &[false]), None);
    assert_eq!(suggest_site(&r, true, &[true]), None);
}

// ---- CLI guard ----

#[test]
fn guard_cli_open_proceeds_when_clean() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    assert!(guard_cli_open(tmp.path().to_str().unwrap(), "build").is_ok());
}

#[test]
fn guard_cli_open_proceeds_on_an_existing_root() {
    let tmp = tempfile::tempdir().unwrap();
    published(tmp.path(), "outer");
    published(&tmp.path().join("inner"), "inner");
    assert!(guard_cli_open(tmp.path().to_str().unwrap(), "build").is_ok());
}

#[test]
fn guard_cli_open_refuses_preview_only_nested_site() {
    // A previewed-but-never-deployed nested root refuses too.
    let tmp = tempfile::tempdir().unwrap();
    make_root(&tmp.path().join("draft"), None);

    let err = guard_cli_open(tmp.path().to_str().unwrap(), "build").unwrap_err();
    assert!(err.contains("draft"), "msg: {err}");
    assert!(err.contains("moss build"), "subcommand must be parametrized: {err}");
}

#[test]
fn guard_cli_open_refuses_with_parametrized_hint() {
    let tmp = tempfile::tempdir().unwrap();
    published(&tmp.path().join("tide"), "tide");

    let err = guard_cli_open(tmp.path().to_str().unwrap(), "deploy").unwrap_err();
    assert!(err.contains("'tide'"), "site id named: {err}");
    assert!(err.contains("moss deploy"), "subcommand must be parametrized: {err}");
    assert!(err.contains("tide"), "msg: {err}");
}

#[test]
fn guard_cli_open_refuses_a_subdir_of_an_existing_vault() {
    // `moss build ~/vault/subdir` used to mint a nested root; it now refuses
    // and names the owning root instead of silently re-rooting the script.
    let tmp = tempfile::tempdir().unwrap();
    published(tmp.path(), "outer");
    let sub = tmp.path().join("posts");
    fs::create_dir_all(&sub).unwrap();

    let err = guard_cli_open(sub.to_str().unwrap(), "build").unwrap_err();
    assert!(err.contains("belongs to the site at"), "msg: {err}");
    assert!(err.contains(tmp.path().to_str().unwrap()), "root hint: {err}");
    assert!(err.contains("moss build"), "subcommand must be parametrized: {err}");
}

#[test]
fn cli_refusal_message_for_suspicious_empty_report_names_the_shape() {
    let r = report(RootClass::CloudProviderRoot { provider: "GoogleDrive".into() }, vec![], false);
    let msg = cli_refusal_message(&r, Listing::Settled, "/Volumes/GoogleDrive", "build");
    assert!(msg.contains("GoogleDrive drive"), "msg: {msg}");
    assert!(msg.contains("moss build"), "msg: {msg}");

    let r = report(RootClass::HomeDir, vec![], false);
    let msg = cli_refusal_message(&r, Listing::Settled, "/Users/alice", "deploy");
    assert!(msg.contains("home folder"), "msg: {msg}");
}

// ---- a folder inside a vault ----

#[test]
fn owning_vault_redirect_re_roots_a_subdir_and_threads_the_rel_path() {
    let tmp = tempfile::tempdir().unwrap();
    published(tmp.path(), "outer");
    let sub = tmp.path().join("posts/2026");
    fs::create_dir_all(&sub).unwrap();

    let (root, rel) = owning_vault_redirect(sub.to_str().unwrap()).unwrap();
    assert_eq!(root, tmp.path().to_string_lossy());
    assert_eq!(rel, "posts/2026");

    // The caller's target was relative to the ORIGINAL folder.
    assert_eq!(redirected_target(&rel, Some("draft.md")), "posts/2026/draft.md");
    assert_eq!(redirected_target(&rel, None), "posts/2026");
}

#[test]
fn owning_vault_redirect_leaves_roots_and_unowned_folders_alone() {
    let tmp = tempfile::tempdir().unwrap();
    published(tmp.path(), "site");
    // The vault root itself: no redirect (the guard handles it).
    assert!(owning_vault_redirect(tmp.path().to_str().unwrap()).is_none());

    // An unowned folder: no redirect (the guard handles it).
    let free = tempfile::tempdir().unwrap();
    assert!(owning_vault_redirect(free.path().to_str().unwrap()).is_none());
}

#[test]
fn a_cli_refusal_writes_nothing() {
    // The prevention promise: until a decision commits, no `.moss` exists
    // and the tree is untouched.
    let tmp = tempfile::tempdir().unwrap();
    make_root(&tmp.path().join("draft"), None);

    assert!(guard_cli_open(tmp.path().to_str().unwrap(), "build").is_err());
    assert!(!tmp.path().join(".moss").exists(), "a refusal must not mint a root");
}

// ---- remediation ----

#[test]
fn remediate_deletes_a_pristine_moss() {
    let tmp = tempfile::tempdir().unwrap();
    // Deployment-free bookkeeping state, regenerable build junk, empty
    // user dirs, blank config: everything on the whitelist.
    make_root(tmp.path(), Some("last_build = \"2026-08-19\"\n"));
    fs::create_dir_all(tmp.path().join(".moss/build.nosync/cache")).unwrap();
    fs::write(tmp.path().join(".moss/build.nosync/hashes.json"), "{}").unwrap();
    fs::create_dir_all(tmp.path().join(".moss/theme")).unwrap();
    fs::write(tmp.path().join(".moss/config.toml"), "\n").unwrap();
    fs::write(tmp.path().join(".moss/.gitignore"), "build/\n").unwrap();

    let outcome = remediate_accidental_root(tmp.path()).unwrap();
    assert_eq!(outcome, RemediationOutcome::Deleted);
    assert!(!tmp.path().join(".moss").exists());
}

/// The pristine check is a WHITELIST: anything it has never heard of is not
/// moss's to delete. A future version's directory, or the user's own file
/// parked inside `.moss/`, must take the recoverable rename.
#[test]
fn remediate_renames_on_an_unrecognized_moss_entry() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    fs::create_dir_all(tmp.path().join(".moss/foo")).unwrap();
    assert!(matches!(
        remediate_accidental_root(tmp.path()).unwrap(),
        RemediationOutcome::RenamedTo(_)
    ));
}

/// `deploy/` holds publish records and the deployed-article-map snapshot —
/// proof a publish happened, and exactly what the old blacklist never looked
/// at.
#[test]
fn remediate_renames_when_deploy_records_exist() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    fs::create_dir_all(tmp.path().join(".moss/deploy")).unwrap();
    assert!(matches!(
        remediate_accidental_root(tmp.path()).unwrap(),
        RemediationOutcome::RenamedTo(_)
    ));
}

/// A plugin publish records `deploy_method` + `site_url` with NO `site_id`
/// (`DomainDeploymentConfig::publish_target`). Any recorded deployment half,
/// even a lone `site_url` or `deploy_method`, is a published site: kept.
#[test]
fn remediate_keeps_every_recorded_publish() {
    for state in [
        "[deployment]\nsite_id = \"real-site\"\n",
        "[deployment]\ndeploy_method = \"github\"\nsite_url = \"https://u.github.io\"\n",
        "[deployment]\nsite_url = \"https://u.github.io\"\n",
        "[deployment]\ndeploy_method = \"moss\"\n",
    ] {
        let tmp = tempfile::tempdir().unwrap();
        make_root(tmp.path(), Some(state));
        assert_eq!(remediate_accidental_root(tmp.path()).unwrap(), RemediationOutcome::KeptPublished, "{state}");
        assert!(tmp.path().join(".moss/state.toml").exists(), "{state}: .moss untouched");
    }
}

/// Keep this whole folder: the outer root stays, and of the sites inside it
/// only the unpublished one is set aside.
#[test]
fn keep_outer_leaves_a_published_nested_site_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    published(&tmp.path().join("real-site"), "real-site");
    make_root(&tmp.path().join("draft"), None);
    fs::create_dir_all(tmp.path().join("draft/.moss/identity")).unwrap();
    fs::write(tmp.path().join("draft/.moss/identity/secret-key"), "key").unwrap();

    let report = scan_below(tmp.path(), None, &default_limits());
    assert_eq!(report.nested.len(), 2);
    for site in &report.nested {
        let _ = remediate_accidental_root(Path::new(&site.abs_path)).unwrap();
    }
    assert!(tmp.path().join("real-site/.moss/state.toml").exists(), "the published site keeps its .moss");
    assert!(!tmp.path().join("draft/.moss").exists(), "the unpublished site is set aside");
}

/// Error paths must fail toward RENAME, not delete: an unreadable `.moss/`
/// (or an unreadable user dir inside it) is "cannot tell", never "empty".
#[test]
#[cfg(unix)]
fn remediate_renames_when_moss_or_a_user_dir_is_unreadable() {
    use std::os::unix::fs::PermissionsExt;
    let unreadable = |p: &Path| {
        fs::set_permissions(p, fs::Permissions::from_mode(0o000)).unwrap();
        // Root (some CI sandboxes) ignores modes; only assert where the
        // denial is real.
        fs::read_dir(p).is_err()
    };
    let restore = |p: &Path| {
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    };

    // Unreadable `.moss/` itself.
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    let moss = tmp.path().join(".moss");
    if unreadable(&moss) {
        assert!(!moss_dir_is_pristine(tmp.path()), "unreadable is not pristine");
        restore(&moss);
    } else {
        restore(&moss);
    }

    // Unreadable `theme/` inside an otherwise pristine `.moss/`: the old
    // code read this as "empty" and deleted around it.
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    let theme = tmp.path().join(".moss/theme");
    fs::create_dir_all(&theme).unwrap();
    fs::write(theme.join("style.css"), "body{}").unwrap();
    if unreadable(&theme) {
        let outcome = remediate_accidental_root(tmp.path()).unwrap();
        let RemediationOutcome::RenamedTo(target) = outcome else {
            restore(&theme);
            panic!("an unreadable user dir must never be deleted");
        };
        restore(&target.join("theme"));
        assert!(target.join("theme/style.css").exists(), "the user's file survived");
    } else {
        restore(&theme);
    }
}

#[test]
fn remediate_renames_when_identity_exists() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    fs::create_dir_all(tmp.path().join(".moss/identity")).unwrap();
    fs::write(tmp.path().join(".moss/identity/secret-key"), "key").unwrap();

    let outcome = remediate_accidental_root(tmp.path()).unwrap();
    let RemediationOutcome::RenamedTo(target) = outcome else {
        panic!("identity must never be deleted");
    };
    assert!(target.file_name().unwrap().to_string_lossy().starts_with(".moss.removed-"));
    assert!(target.join("identity/secret-key").exists(), "key survives the rename");
    assert!(!tmp.path().join(".moss").exists());
}

#[test]
fn remediate_renames_when_user_authored_data_exists() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    fs::create_dir_all(tmp.path().join(".moss/theme")).unwrap();
    fs::write(tmp.path().join(".moss/theme/grain.png"), "png").unwrap();
    assert!(matches!(
        remediate_accidental_root(tmp.path()).unwrap(),
        RemediationOutcome::RenamedTo(_)
    ));

    // A non-empty config.toml is user intent too.
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    fs::write(tmp.path().join(".moss/config.toml"), "[site]\nlang = \"en\"\n").unwrap();
    assert!(matches!(
        remediate_accidental_root(tmp.path()).unwrap(),
        RemediationOutcome::RenamedTo(_)
    ));
}

#[test]
fn remediate_never_clobbers_an_earlier_removal() {
    let tmp = tempfile::tempdir().unwrap();
    let identity = |dir: &Path| {
        make_root(dir, None);
        fs::create_dir_all(dir.join(".moss/identity")).unwrap();
        fs::write(dir.join(".moss/identity/secret-key"), "key").unwrap();
    };
    identity(tmp.path());
    let RemediationOutcome::RenamedTo(first) = remediate_accidental_root(tmp.path()).unwrap()
    else {
        panic!()
    };
    identity(tmp.path());
    let RemediationOutcome::RenamedTo(second) = remediate_accidental_root(tmp.path()).unwrap()
    else {
        panic!()
    };
    assert_ne!(first, second);
    assert!(first.exists() && second.exists());
}

#[test]
fn remediate_errors_without_a_moss_dir() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(remediate_accidental_root(tmp.path()).is_err());
}

/// When the rename itself cannot succeed, remediation reports the failure
/// and the vault is left exactly as it was — this is the Err branch
/// `unvault` surfaces to the user and does NOT strip recents on.
#[test]
#[cfg(unix)]
fn remediate_failure_leaves_the_vault_untouched() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), Some("last_build = \"x\"\n"));
    fs::create_dir_all(tmp.path().join(".moss/identity")).unwrap();
    // A read-only parent forbids the rename (rename(2) writes both dirents).
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let denied = fs::rename(
        tmp.path().join(".moss"),
        tmp.path().join(".probe"),
    )
    .is_err();
    if denied {
        assert!(remediate_accidental_root(tmp.path()).is_err());
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(tmp.path().join(".moss").is_dir(), "the vault is untouched on failure");
        assert!(
            tmp.path().join(".moss/identity").is_dir(),
            "its contents are untouched too"
        );
    } else {
        // Root ignores modes; undo the probe rename, nothing to assert.
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::rename(tmp.path().join(".probe"), tmp.path().join(".moss"));
    }
}

/// A truncated scan that found nothing must not read like a
/// verified-clean one. With a site deeper than the default depth cap, the
/// raised-limits retry has to find it.
#[test]
fn a_truncated_empty_scan_of_a_suspicious_root_rescans_deeper() {
    let tmp = tempfile::tempdir().unwrap();
    // Default max_depth is 6; park the site at depth 8 so the first pass is
    // truncated-empty and only the 2x-depth retry can reach it.
    let deep = tmp.path().join("a/b/c/d/e/f/g/site");
    published(&deep, "deep-site");

    let default_report =
        moss_build::nested_roots::scan_below(tmp.path(), None, &ScanLimits::default());
    assert!(default_report.truncated && default_report.nested.is_empty(), "fixture premise");

    let report = scan_suspicious_root(tmp.path(), None);
    assert_eq!(report.nested.len(), 1, "the retry must find the deep site");
    assert!(report.nested[0].rel_path.ends_with("site"));
}

#[test]
fn after_removal_find_containing_resolves_to_the_inner_site_again() {
    // With the outer `.moss` in place, a loose
    // file resolved to the whole-Drive vault. Removal repairs resolution.
    use crate::vault::paths::VaultRoot;
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None); // accidental outer root, pristine
    let inner = tmp.path().join("文档/site");
    published(&inner, "real");
    let inner_file = inner.join("sub");
    fs::create_dir_all(&inner_file).unwrap();
    let inner_note = inner_file.join("note.md");
    fs::write(&inner_note, "# note\n").unwrap();
    let loose = tmp.path().join("loose.md");
    fs::write(&loose, "# loose\n").unwrap();

    assert_eq!(
        VaultRoot::find_containing(&loose).unwrap().path(),
        tmp.path(),
        "before removal the outer vault swallows a loose file"
    );

    assert_eq!(remediate_accidental_root(tmp.path()).unwrap(), RemediationOutcome::Deleted);

    assert!(
        VaultRoot::find_containing(&loose).is_none(),
        "a loose file is a loose document again"
    );
    assert_eq!(
        VaultRoot::find_containing(&inner_note).unwrap().path(),
        inner,
        "a file inside the inner site resolves to the inner site"
    );
}

// ---- recents strip ----

#[test]
fn remove_recent_in_dir_strips_only_the_matching_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let base = std::env::current_dir().unwrap();
    let drive_root = base.join("drive-root");
    let blog = base.join("blog");
    let entries = vec![
        crate::startup::recent_folders::RecentFolderEntry {
            path: drive_root.to_str().unwrap().into(),
            name: "drive-root".into(),
            last_opened: "2026-08-19T00:00:00.000Z".into(),
            bookmark: None,
        },
        crate::startup::recent_folders::RecentFolderEntry {
            path: blog.to_str().unwrap().into(),
            name: "blog".into(),
            last_opened: "2026-08-18T00:00:00.000Z".into(),
            bookmark: None,
        },
    ];
    crate::startup::recent_folders::save_recent_entries(tmp.path(), entries).unwrap();

    // The guard hands the caller's raw spelling; entries were recorded
    // root-resolved. A trailing separator must still strip the entry.
    crate::startup::recent_folders::remove_recent_in_dir(
        tmp.path(),
        &format!("{}{}", drive_root.display(), std::path::MAIN_SEPARATOR),
    )
    .unwrap();
    let remaining = crate::startup::recent_folders::load_recent_entries(tmp.path());
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].path, blog.to_str().unwrap());
}

/// Nothing found: set-up is asked only where the table offers it; a folder
/// whose own listing was incomplete is refused and told why.
#[test]
fn nothing_found_asks_only_when_offered_and_refuses_an_unread_folder() {
    use crate::infra::app_config::AppLanguage;
    use crate::infra::app_strings::app_t;
    for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
        let mut unread = report(RootClass::Normal, vec![], true);
        unread.root_listing_complete = false;
        let NothingFound::Refuse(notice) = nothing_found(lang, &unread, false) else { panic!("asked about an unread folder") };
        assert_eq!(notice.body, app_t(lang, "guard_scan_incomplete"));

        let large = report(RootClass::Normal, vec![], true);
        let NothingFound::Ask(q) = nothing_found(lang, &large, true) else { panic!("refused a fully listed folder") };
        assert_eq!(q.button, app_t(lang, "guard_setup"));
    }
    let NothingFound::Refuse(home) = nothing_found(AppLanguage::En, &report(RootClass::HomeDir, vec![], true), false) else { panic!() };
    assert!(home.body.contains("your home folder"), "{}", home.body);
}

fn picked(path: &str) -> GuardDecision {
    GuardDecision::OpenNested { path: path.into(), unasked: false }
}

/// Only a site nobody picked is announced: the folder first opened is kept
/// through a second unasked step, and a pick along the way clears it.
#[tokio::test]
async fn an_open_names_the_folder_it_came_from_only_while_nobody_picked() {
    let unasked = |path: &str| GuardDecision::OpenNested { path: path.into(), unasked: true };
    for (first, second, expected) in [
        (unasked("/d/a"), unasked("/d/a/b"), Some("/d")),
        (unasked("/d/a"), picked("/d/a/b"), None),
        (picked("/d/a"), unasked("/d/a/b"), Some("/d/a")),
    ] {
        let mut answers = vec![first, second, GuardDecision::OpenHere].into_iter();
        let opened = settle("/d".into(), move |_| std::future::ready(answers.next().unwrap())).await.unwrap();
        assert_eq!(opened, GuardOpen { path: "/d/a/b".into(), asked_for: expected.map(PathBuf::from) });
    }
}

#[test]
fn the_dialog_names_the_folder_and_its_sites_in_the_persons_language() {
    use crate::infra::app_config::AppLanguage;
    for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
        let mut r = report(RootClass::Normal, vec![info("a/blog", Some(false)), info("notes", None)], true);
        let q = sites_inside_question(lang, "/d/学术", &r, &r.nested[0]);
        assert_eq!(q.title, "学术");
        assert!(q.body.starts_with("a/blog\nnotes\n\n"), "{}", q.body);
        assert!(q.button.contains("blog"), "{}", q.button);
        r.truncated = false;
        assert_eq!(sites_inside_question(lang, "/d/学术", &r, &r.nested[0]).body, "a/blog\nnotes");
    }
}

/// A redirect is opened only once the guard has looked at the folder it
/// redirects to: a site below whose data sits in `.moss 2` is asked about
/// there, never opened as is.
#[tokio::test]
async fn a_redirect_is_guarded_again_before_it_opens() {
    let asked = std::sync::Mutex::new(Vec::new());
    let script = |answers: Vec<(&'static str, GuardDecision)>| {
        let asked = &asked;
        move |path: String| {
            asked.lock().unwrap().push(path.clone());
            let answer = answers.iter().find(|(p, _)| *p == path).map(|(_, d)| d.clone()).unwrap_or(GuardDecision::Cancel);
            async move { answer }
        }
    };

    let opened = settle("/drive/site".into(), script(vec![
        ("/drive/site", picked("/drive/site/inner")),
        ("/drive/site/inner", GuardDecision::OpenHere),
    ])).await;
    assert_eq!(opened, Some(GuardOpen { path: "/drive/site/inner".into(), asked_for: None }));
    assert_eq!(*asked.lock().unwrap(), ["/drive/site", "/drive/site/inner"]);

    asked.lock().unwrap().clear();
    let opened = settle("/drive/site".into(), script(vec![
        ("/drive/site", picked("/drive/site/inner")),
        ("/drive/site/inner", GuardDecision::Cancel),
    ])).await;
    assert_eq!(opened, None, "cancelling the inner folder's question opens nothing");

    let opened = settle("/drive/site".into(), script(vec![
        ("/drive/site", picked("/drive/other")),
        ("/drive/other", GuardDecision::OpenHere),
    ])).await;
    assert_eq!(opened, None, "a redirect out of the folder is never followed");
}

/// A cloud folder whose listing had not arrived: `.moss` appears only once
/// the folder is listed, and the open must then see a site, not an empty
/// folder to set up.
#[tokio::test]
async fn a_moss_that_appears_once_the_folder_is_listed_is_found() {
    let tmp = tempfile::tempdir().unwrap();
    let listing = async { fs::create_dir_all(tmp.path().join(".moss")).unwrap() };
    assert!(owns_moss_once_listed(tmp.path(), listing).await);

    let other = tempfile::tempdir().unwrap();
    assert!(!owns_moss_once_listed(other.path(), async {}).await, "still no .moss: unowned");
}

/// A folder that already owns a `.moss` never waits on a listing.
#[tokio::test]
async fn an_owned_folder_never_lists() {
    let tmp = tempfile::tempdir().unwrap();
    make_root(tmp.path(), None);
    let listing = async { panic!("listed a folder that already owns .moss") };
    assert!(owns_moss_once_listed(tmp.path(), listing).await);
}

/// One copy of `.moss`: a question whose button puts it back. Several: a
/// refusal that names every one.
#[test]
fn a_moss_copy_is_offered_back_and_several_are_named() {
    use crate::infra::app_config::AppLanguage;
    use crate::infra::app_strings::app_t;
    for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
        let one = copy_question(lang, ".moss.removed-20261030");
        assert_eq!(one.button, app_t(lang, "guard_copy_use"));
        assert!(one.body.contains(".moss.removed-20261030"), "{}", one.body);

        let arriving = arriving_notice(lang, ".moss 2");
        assert_eq!(arriving.button, app_t(lang, "guard_ok"));
        assert!(arriving.body.contains(".moss 2") && arriving.title != "guard_arriving_title", "{}", arriving.body);

        let several = copies_refusal(lang, &[".moss 2".to_string(), ".moss (1)".to_string()]);
        assert_eq!(several.button, app_t(lang, "guard_ok"));
        assert!(several.body.contains("“.moss 2”, “.moss (1)”"), "{}", several.body);
    }
}

type Requested = std::sync::Arc<std::sync::Mutex<Vec<std::path::PathBuf>>>;

fn recording_request() -> (Requested, impl FnOnce(std::path::PathBuf) + Send + 'static) {
    let requested = Requested::default();
    let sink = requested.clone();
    (requested, move |dir| sink.lock().unwrap().push(dir))
}

#[tokio::test]
async fn an_open_puts_the_one_copy_back_once_the_folder_has_listed() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(".moss 2/cache")).unwrap();
    let (requested, request) = recording_request();
    let step = settle_open(tmp.path(), None, async { true }, std::time::Instant::now(), request).await;
    assert_eq!(step, OpenStep::Open);
    assert!(tmp.path().join(".moss/cache").is_dir());
    assert!(!tmp.path().join(".moss 2").exists());
    assert!(requested.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_open_still_listing_requests_the_copy_and_renames_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(".moss 2/cache")).unwrap();
    let (requested, request) = recording_request();
    let step = settle_open(tmp.path(), None, async { false }, std::time::Instant::now(), request).await;
    assert_eq!(step, OpenStep::Arriving { copy: ".moss 2".into() });
    assert!(tmp.path().join(".moss 2/cache").is_dir());
    assert!(!tmp.path().join(".moss").exists());
    assert_eq!(*requested.lock().unwrap(), [tmp.path().join(".moss 2")]);
}

/// A set-aside that is here but does not parse: no download can change it.
#[tokio::test]
async fn an_unreadable_set_aside_is_asked_about_at_once_and_requests_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let copy = ".moss.removed-20261030";
    fs::create_dir_all(tmp.path().join(copy)).unwrap();
    fs::write(tmp.path().join(copy).join("state.toml"), "not toml [").unwrap();
    let (requested, request) = recording_request();
    let step = settle_open(tmp.path(), None, async { true }, std::time::Instant::now(), request).await;
    assert_eq!(step, OpenStep::AskCopy { copy: copy.into() });
    assert!(requested.lock().unwrap().is_empty());
    assert!(tmp.path().join(copy).is_dir(), "the question renames nothing by itself");
}

#[tokio::test]
async fn an_open_still_listing_with_no_copy_waits_and_then_offers_set_up() {
    let tmp = tempfile::tempdir().unwrap();
    let t0 = std::time::Instant::now();
    let (requested, request) = recording_request();
    assert_eq!(settle_open(tmp.path(), None, async { false }, t0, request).await, OpenStep::FolderArriving);
    assert!(requested.lock().unwrap().is_empty());
    assert!(!tmp.path().join(".moss").exists());
    let (_, request) = recording_request();
    let later = settle_open(tmp.path(), None, async { false }, t0 + ARRIVAL_DEADLINE, request).await;
    assert!(matches!(later, OpenStep::Confirm { offer_create_anyway: true, .. }), "{later:?}");
}

fn with_copy(readable: bool) -> NestedRootsReport {
    let mut r = report(RootClass::Normal, vec![], false);
    let evidence = if readable { CopyEvidence::Listed } else { CopyEvidence::Arriving };
    r.moss_copies = vec![moss_build::nested_roots::MossCopy { name: ".moss 2".into(), evidence }];
    r
}

#[test]
fn a_copy_still_undecided_is_waited_for_then_asked_about_at_a_later_open() {
    let tmp = tempfile::tempdir().unwrap();
    let plan = |r: &NestedRootsReport, listed, at| plan_with_arrival_wait(tmp.path(), r, listed, at);
    let wait = UnownedPlan::AwaitCopy { copy: ".moss 2".into() };
    let ask = UnownedPlan::AskCopy { copy: ".moss 2".into() };
    let t0 = std::time::Instant::now();
    assert_eq!(plan(&with_copy(true), false, t0), wait, "the folder is still listing");
    assert_eq!(plan(&with_copy(true), false, t0 + ARRIVAL_DEADLINE / 2), wait, "the wait counts from the first open");
    assert_eq!(plan(&with_copy(true), false, t0 + ARRIVAL_DEADLINE), ask);
    assert_eq!(plan(&with_copy(true), true, t0 + ARRIVAL_DEADLINE), UnownedPlan::HealCopy { copy: ".moss 2".into() });
    assert_eq!(plan(&with_copy(true), false, t0 + ARRIVAL_DEADLINE * 2), wait, "an arrival starts the wait over");
}

#[test]
fn a_listed_folder_whose_copy_never_arrives_is_still_asked_about() {
    let tmp = tempfile::tempdir().unwrap();
    let t0 = std::time::Instant::now();
    assert_eq!(plan_with_arrival_wait(tmp.path(), &with_copy(false), true, t0), UnownedPlan::AwaitCopy { copy: ".moss 2".into() });
    assert_eq!(plan_with_arrival_wait(tmp.path(), &with_copy(false), true, t0 + ARRIVAL_DEADLINE), UnownedPlan::AskCopy { copy: ".moss 2".into() });
}
