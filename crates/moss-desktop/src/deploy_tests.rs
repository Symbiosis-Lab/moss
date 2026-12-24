use super::*;

// ── the stall bound (replaces the two DEPLOY_TIMEOUT pins) ───
//
// The deleted pins asserted `worst_case_upload_duration() (600s) < 900s` —
// a total-work inequality. It cannot be made true for every site and link
// (a large site over a slow link needs far longer), which is why the deadline it protected is
// gone. What must hold now is about *silence*, not about totals.

// ── wait_until_quiet ─────────────────────────────────────────

#[tokio::test]
async fn wait_until_quiet_returns_immediately_when_idle() {
    // Common path: watch isn't rebuilding right now, deploy proceeds without waiting.
    let start = std::time::Instant::now();
    let result = wait_until_quiet(
        || false,
        std::time::Duration::from_secs(5),
        std::time::Duration::from_millis(10),
    )
    .await;
    assert!(result.is_ok());
    assert!(
        start.elapsed() < std::time::Duration::from_millis(50),
        "idle case should not sleep",
    );
}

#[tokio::test]
async fn wait_until_quiet_waits_for_rebuild_to_settle() {
    // Simulate a rebuild that finishes after 3 polls (~30ms).
    let ticks = std::sync::atomic::AtomicU32::new(0);
    let result = wait_until_quiet(
        || {
            let n = ticks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            n < 3
        },
        std::time::Duration::from_secs(5),
        std::time::Duration::from_millis(10),
    )
    .await;
    assert!(result.is_ok());
    assert!(ticks.load(std::sync::atomic::Ordering::SeqCst) >= 3);
}

#[tokio::test]
async fn wait_until_quiet_fails_a_rebuild_that_reports_nothing() {
    // A wedged watch pipeline — flags stuck set, no build events behind them —
    // must surface as a deploy error, not hang forever.
    let _lock = crate::deploy::activity::CLOCK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let result = wait_until_quiet(
        || true,
        std::time::Duration::from_millis(50),
        std::time::Duration::from_millis(10),
    )
    .await;
    let err = result.expect_err("must return error when nothing reports progress");
    assert!(err.contains("no progress"), "message: {}", err);
}

/// The half the old 120s cap got wrong: a rebuild that keeps reporting is
/// never cancelled, however long it runs. A rebuild already close to
/// the old ceiling meant a slightly larger site could not publish.
#[tokio::test]
async fn wait_until_quiet_waits_out_a_long_but_reporting_rebuild() {
    let _lock = crate::deploy::activity::CLOCK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let polls = std::sync::atomic::AtomicU32::new(0);
    let result = wait_until_quiet(
        || {
            let n = polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // Reports progress on every poll; runs for 30 polls (~300ms)
            // against a 50ms stall window.
            crate::deploy::activity::bump();
            n < 30
        },
        std::time::Duration::from_millis(50),
        std::time::Duration::from_millis(10),
    )
    .await;
    assert!(
        result.is_ok(),
        "a rebuild that keeps reporting must never be cancelled"
    );
}

#[test]
fn symlink_verify_is_deterministic() {
    // The deploy guard compares symlink_entry(actual_target) against the sealed
    // manifest entry (also produced by symlink_entry at build time). Determinism
    // is the key invariant: same target must always hash to the same entry.
    let target = "../../articles/my-post/index.html";
    let at_build_time = crate::types::content::symlink_entry(target);
    let at_deploy_time = crate::types::content::symlink_entry(target);
    assert_eq!(at_build_time, at_deploy_time);
}

#[test]
fn symlink_verify_changed_target_differs() {
    let expected_entry = crate::types::content::symlink_entry("../../articles/my-post/index.html");
    let tampered_entry = crate::types::content::symlink_entry("../../articles/other-post/index.html");
    assert_ne!(expected_entry, tampered_entry);
}

// ── get_deploy_targets / set_deploy_target (Host row backing) ──────────

use crate::domain::types::DomainDeploymentConfig;

/// Write a plugin on disk with the given capabilities. Avoid the bundled
/// plugin names (github, matters) so `ensure_bundled_plugins_installed`
/// never overwrites the fixture with real bundled content.
fn write_plugin_with_caps(project: &Path, name: &str, caps: &[&str]) {
    let dir = project.join(".moss").join("plugins").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let caps_json = caps
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    std::fs::write(
            dir.join("manifest.json"),
            format!(
                r#"{{"name":"{name}","version":"1.0.0","entry":"main.js","capabilities":[{caps_json}]}}"#
            ),
        )
        .unwrap();
    std::fs::write(dir.join("main.js"), "// plugin").unwrap();
}

fn write_deploy_plugin(project: &Path, name: &str) {
    write_plugin_with_caps(project, name, &["deploy"]);
}

/// A deploy plugin that names its destination, the way github names "GitHub Pages".
fn write_deploy_plugin_naming_its_destination(project: &Path, name: &str, destination: &str) {
    let dir = project.join(".moss").join("plugins").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        format!(
            r#"{{"name":"{name}","version":"1.0.0","entry":"main.js","capabilities":["deploy"],
                 "contributes":{{"deploy_target":{{"display_name":"{destination}"}}}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(dir.join("main.js"), "// plugin").unwrap();
}

fn write_domain_config(path: &str, cfg: DomainDeploymentConfig) {
    crate::domain::config::save_domain_config(path, &cfg).unwrap();
    if let Some(site_id) = &cfg.site_id {
        moss_build::vault::deployment_state::record_site_id(path, site_id).unwrap();
    }
}

fn pin_deploy_hook(path: &str, plugin: &str) {
    let hooks = crate::plugins::discovery::HookConfig {
        deploy: Some(plugin.to_string()),
        ..Default::default()
    };
    crate::domain::config::save_hook_config(path, &hooks).unwrap();
}

fn read_deploy_hook(path: &str) -> Option<String> {
    crate::plugins::discovery::get_hook_config(path)
        .unwrap()
        .deploy
}

#[test]
fn deploy_targets_on_a_fresh_project_are_moss_and_your_own_server() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    let dt = resolve_deploy_targets(path);
    let ids: Vec<&str> = dt.targets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["moss", "server"], "a fresh project offers moss and your own server");
    // The id is the persisted key and must stay "moss"; the name is what the
    // Host dropdown and the Publish tooltip show.
    assert_eq!(dt.targets[0].name, "moss hosting");
    assert_eq!(dt.current, "moss");
}

#[test]
fn deploy_targets_name_moss_hosting_by_the_folders_environment() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    std::fs::write(tmp.path().join(".moss/config.toml"), "environment = \"local\"\n").unwrap();
    let dt = resolve_deploy_targets(tmp.path().to_str().unwrap());
    assert_eq!(dt.targets[0].name, "localhost");
}

#[test]
fn deploy_targets_include_installed_deploy_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    let dt = resolve_deploy_targets(path);
    let ids: Vec<&str> = dt.targets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(dt.targets[0].id, "moss", "moss is always listed first");
    assert!(
        ids.contains(&"onionpress"),
        "installed deploy plugin is a target"
    );
    // Pre-first-publish (no method, no site) still routes to moss even with a
    // plugin installed — the row must not silently claim the plugin (rule b).
    assert_eq!(dt.current, "moss");
}

#[test]
fn a_deploy_target_shows_the_destination_the_plugin_names() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin_naming_its_destination(tmp.path(), "pages-host", "GitHub Pages");
    let dt = resolve_deploy_targets(path);
    let target = dt
        .targets
        .iter()
        .find(|t| t.id == "pages-host")
        .expect("installed deploy plugin is a target");
    // The Host row showed the raw id here; the id stays the persisted key.
    assert_eq!(target.name, "GitHub Pages");
}

#[test]
fn deploy_targets_exclude_non_deploy_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_plugin_with_caps(tmp.path(), "content-tool", &["process"]);
    let dt = resolve_deploy_targets(path);
    let ids: Vec<&str> = dt.targets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["moss", "server"],
        "a process-only plugin is not a deploy target"
    );
}

// current-derivation branches a / b / c ────────────────────────────────

#[test]
fn current_target_moss_when_deploy_method_is_moss() {
    // a.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_domain_config(
        path,
        DomainDeploymentConfig {
            deploy_method: Some("moss".to_string()),
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_target(path), "moss");
}

#[test]
fn current_target_moss_pre_first_publish_even_with_plugin() {
    // b. No deploy_method, no site_id → moss wizard, NOT the installed plugin.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    assert_eq!(current_deploy_target(path), "moss");
}

#[test]
fn current_target_plugin_when_published_via_plugin() {
    // c. `[hooks] deploy` is the selector; it wins even over a site_id from
    //    an earlier moss publish.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    pin_deploy_hook(path, "onionpress");
    write_domain_config(
        path,
        DomainDeploymentConfig {
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_target(path), "onionpress");
}

#[test]
fn current_target_moss_when_registered_and_no_hook_selection() {
    // An installed plugin is not a selection: a registered site with no
    // `[hooks] deploy` is moss-hosted, whatever sits in `.moss/plugins/`.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    write_domain_config(
        path,
        DomainDeploymentConfig {
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_target(path), "moss");
}

#[test]
fn current_target_falls_back_to_moss_when_plugin_method_but_no_plugin() {
    // c. deploy_method names a plugin but none is installed and no [hooks]
    //    deploy is set → get_deploy_plugin Ok(None) → moss.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_domain_config(
        path,
        DomainDeploymentConfig {
            deploy_method: Some("github-pages".to_string()),
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_target(path), "moss");
}

// The dispatcher's own resolver ───────────────────────────────────────────
//
// `current_deploy_plugin` is what `PluginManager::execute_deploy` and the
// GitHub-Pages subpath guard ask. `get_deploy_plugin` also takes the only installed plugin, so it would
// dispatch these two cases to that while the Host row and the setup gate both say moss.

#[test]
fn nothing_selected_yet_dispatches_to_moss_not_to_the_installed_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    assert_eq!(
        crate::plugins::bundled::get_deploy_plugin(path).unwrap(),
        Some("onionpress".to_string()),
        "the narrower resolver still auto-detects the sole installed plugin"
    );
    assert_eq!(
        current_deploy_plugin(path),
        None,
        "a vault that has never published opens the moss wizard; the publish \
         must not go to a plugin nobody chose"
    );
}

#[test]
fn a_moss_hosted_vault_dispatches_to_moss_with_a_plugin_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    write_domain_config(
        path,
        DomainDeploymentConfig {
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_plugin(path), None);
}

#[test]
fn a_chosen_plugin_is_what_dispatches() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    pin_deploy_hook(path, "onionpress");
    assert_eq!(current_deploy_plugin(path), Some("onionpress".to_string()));
}

/// A pinned hook is the user's decision and needs no plugin to exist: the row
/// must name what they chose even from a folder whose `.moss/plugins/` is
/// empty, which is what a resolver that consulted the plugin list would get
/// wrong.
#[test]
fn a_pinned_hook_wins_with_no_plugin_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    pin_deploy_hook(path, "onionpress");
    assert_eq!(current_deploy_plugin(path), Some("onionpress".to_string()));
}

#[test]
fn resolving_the_current_target_never_rewrites_installed_plugins() {
    // The Host row and the serving watch both ask this on a read path. A
    // resolver that auto-updates bundled plugins on the way through would
    // have every settings-tab paint rewrite `.moss/plugins/`.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    pin_deploy_hook(path, "onionpress");
    // Older than the bundled copy, so a writing resolver would replace it.
    let manifest = tmp.path().join(".moss/plugins/onionpress/manifest.json");
    std::fs::write(
        &manifest,
        r#"{"name":"onionpress","version":"0.0.1","entry":"main.js","capabilities":["deploy"]}"#,
    )
    .unwrap();
    write_domain_config(
        path,
        DomainDeploymentConfig {
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(current_deploy_target(path), "onionpress");
    let after = std::fs::read_to_string(&manifest).unwrap();
    assert!(
        after.contains(r#""version":"0.0.1""#),
        "resolving the host rewrote an installed plugin: {after}"
    );
}

// set_deploy_target ────────────────────────────────────────────────────

#[test]
fn set_deploy_target_plugin_writes_hook_and_method() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    apply_deploy_target(path, "onionpress").unwrap();
    assert_eq!(read_deploy_hook(path).as_deref(), Some("onionpress"));
    let cfg = crate::domain::config::get_domain_config(path).unwrap();
    assert_eq!(
        cfg.deploy_method.as_deref(),
        Some("onionpress"),
        "selection takes effect immediately → hasDeployConfig true"
    );
}

#[test]
fn set_deploy_target_moss_with_site_id_sets_method_moss_and_clears_hook() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    pin_deploy_hook(path, "onionpress");
    write_domain_config(
        path,
        DomainDeploymentConfig {
            deploy_method: Some("onionpress".to_string()),
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        },
    );
    // Back to moss after a plugin host: this site was published to moss before.
    moss_build::vault::deployment_state::record_publish(path, "moss:her-blog", publish_outcome("2026-11-01T00:00:00Z", "her-blog.example.net")).unwrap();
    apply_deploy_target(path, "moss").unwrap();
    assert_eq!(
        read_deploy_hook(path),
        None,
        "moss clears the plugin deploy hook"
    );
    let cfg = crate::domain::config::get_domain_config(path).unwrap();
    assert_eq!(cfg.deploy_method.as_deref(), Some("moss"));
    assert_eq!(
        cfg.site_id.as_deref(),
        Some("her-blog"),
        "site_id is never touched"
    );
}

#[test]
fn set_deploy_target_moss_without_site_id_clears_method() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_deploy_plugin(tmp.path(), "onionpress");
    pin_deploy_hook(path, "onionpress");
    write_domain_config(
        path,
        DomainDeploymentConfig {
            deploy_method: Some("onionpress".to_string()),
            ..Default::default()
        },
    );
    apply_deploy_target(path, "moss").unwrap();
    assert_eq!(read_deploy_hook(path), None);
    let cfg = crate::domain::config::get_domain_config(path).unwrap();
    assert_eq!(
        cfg.deploy_method, None,
        "no site_id → method cleared so publish opens FirstPublishModal"
    );
    assert!(cfg.site_id.is_none());
}

#[test]
fn set_deploy_target_errors_on_unknown_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    let err = apply_deploy_target(path, "does-not-exist").unwrap_err();
    assert!(
        err.contains("does-not-exist"),
        "error names the bad id: {err}"
    );
}

#[test]
fn set_deploy_target_errors_on_non_deploy_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    write_plugin_with_caps(tmp.path(), "content-tool", &["process"]);
    let err = apply_deploy_target(path, "content-tool").unwrap_err();
    assert!(
        err.contains("content-tool"),
        "error names the rejected id: {err}"
    );
    assert_eq!(
        read_deploy_hook(path),
        None,
        "no deploy hook written on rejection"
    );
}

/// The Host row and the publish button both ask which targets this site has
/// already landed on. The answer is `[deployment.targets.<slot>]`, one record
/// per target ever published — and the slot for moss hosting carries the site
/// id (`moss:<id>`), which must map back to the "moss" target rather than to a
/// target nobody has heard of. The frontend used to rebuild an approximation of
/// this from a single bool, which could only ever learn one target.
#[test]
fn every_target_this_site_has_published_to_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let moss_dir = tmp.path().join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    std::fs::write(
        moss_dir.join("state.toml"),
        r#"
[deployment]
site_id = "mysite"

[deployment.targets."moss:mysite"]
url = "https://mysite.mosspub.com"

[deployment.targets.ipfs]
url = "https://ipfs.io/ipfs/bafyxyz"

[deployment.targets.gitless]
url = "https://gitless.example/site"
"#,
    )
    .unwrap();
    // Only an installed plugin becomes a target, so the two records are only
    // observable with the plugins behind them on disk. `gitless` has a record;
    // `nowhere` is installed and has none.
    write_deploy_plugin(tmp.path(), "gitless");
    write_deploy_plugin(tmp.path(), "nowhere");
    let folder = tmp.path().to_string_lossy().to_string();

    let targets = resolve_deploy_targets(&folder);
    let published = |id: &str| {
        targets
            .targets
            .iter()
            .find(|t| t.id == id)
            .unwrap_or_else(|| panic!("{id} must be a target"))
            .published
    };

    assert!(published(MOSS_TARGET_ID), "the moss:<site_id> slot is the moss target");
    assert!(published("gitless"), "a plugin slot is the bare plugin name");
    assert!(!published("nowhere"), "an installed plugin with no record has landed nothing");
}

/// The other half: a target with no record has not been published to. Without
/// this, every host would claim a history and no first publish would ever show
/// its addresses.
#[test]
fn a_target_with_no_record_is_not_reported_as_published() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    let folder = tmp.path().to_string_lossy().to_string();

    let targets = resolve_deploy_targets(&folder);

    assert!(
        targets.targets.iter().all(|t| !t.published),
        "a folder that has never published claims nothing"
    );
}

// ── folding the stashed page-change summary into the receipt ──────────────

fn a_page_change_summary() -> moss_build::deploy::change_record::PageChangeSummary {
    use moss_build::deploy::change_record::{PageChangeKind, PageChangeRecord, PageChangeSummary};
    PageChangeSummary {
        pages_added: 1,
        pages_moved: 0,
        pages_removed: 0,
        pages_updated: 0,
        records: vec![PageChangeRecord {
            kind: PageChangeKind::Added,
            path: "/new-page/".into(),
            title: "New Page".into(),
            old_path: None,
        }],
        removed_addresses: vec![],
    }
}

fn a_bare_receipt() -> PublishReceipt {
    PublishReceipt::from_moss_push("https://site.mosspub.com", 3, 0, false, "gen-1".into())
}

#[test]
fn fold_page_change_summary_folds_the_stashed_pages_and_counts_into_the_receipt() {
    let state = crate::infra::folder_state::DesktopFolderState::default();
    state.stash_page_change_summary("moss:site-1", a_page_change_summary());

    let mut receipt = a_bare_receipt();
    fold_page_change_summary(&mut receipt, &state, "moss:site-1");

    assert_eq!(receipt.uploaded.pages_added, 1, "the stashed count must land on the receipt");
    assert_eq!(
        receipt.pages.len(),
        1,
        "the stashed row must land on the receipt — this is the assertion the \
         missing read-and-fold step leaves red"
    );
    assert_eq!(receipt.pages[0].path, "/new-page/");
}

#[test]
fn fold_page_change_summary_carries_the_removed_addresses_to_the_receipt() {
    let state = crate::infra::folder_state::DesktopFolderState::default();
    let mut summary = a_page_change_summary();
    summary.removed_addresses = vec![moss_build::deploy::change_record::RemovedAddressRecord {
        path: "/feed.xml".into(),
        reason: moss_build::build::manifest::change_set::RemovalReason::Unexplained,
        moved_to: None,
    }];
    state.stash_page_change_summary("moss:site-1", summary);

    let mut receipt = a_bare_receipt();
    fold_page_change_summary(&mut receipt, &state, "moss:site-1");

    assert_eq!(receipt.removed_public_addresses, vec!["/feed.xml".to_string()]);
    assert_eq!(receipt.hidden_rows, 0);
}

#[test]
fn fold_page_change_summary_clears_the_stash_after_reading_it() {
    let state = crate::infra::folder_state::DesktopFolderState::default();
    state.stash_page_change_summary("moss:site-1", a_page_change_summary());

    fold_page_change_summary(&mut a_bare_receipt(), &state, "moss:site-1");
    let mut second_receipt = a_bare_receipt();
    fold_page_change_summary(&mut second_receipt, &state, "moss:site-1");

    assert!(
        second_receipt.pages.is_empty(),
        "a stash is read once — a second publish's receipt must not replay the first one's pages"
    );
}

#[test]
fn fold_page_change_summary_leaves_the_receipt_untouched_on_a_miss() {
    let state = crate::infra::folder_state::DesktopFolderState::default();
    state.stash_page_change_summary("moss:site-OTHER", a_page_change_summary());

    let mut receipt = a_bare_receipt();
    fold_page_change_summary(&mut receipt, &state, "moss:site-1");

    assert!(
        receipt.pages.is_empty(),
        "a different target's stash must never be folded into this receipt"
    );
    assert_eq!(receipt.uploaded.pages_added, 0);
}

// ── check_subscription_status: no subscription is an answer, not a failure ───

#[tokio::test]
async fn no_subscription_from_seta_is_ok_none() {
    let whoami = moss_build::seta::client::WhoamiResponse {
        pubkey: "pk".to_string(),
        email: Some("a@example.com".to_string()),
        subscription: None,
    };
    assert!(matches!(subscription_from_whoami(async { Ok(whoami) }).await, Ok(None)));
}

#[tokio::test]
async fn a_failed_whoami_is_an_error() {
    let failed = async { Err(moss_build::seta::client::SetaError::Io("down".to_string())) };
    assert!(subscription_from_whoami(failed).await.is_err());
}

/// No refusal the window shows may tell a person to run a command or name a
/// hosting service the folder isn't on.
fn assert_plain(text: &str) {
    for plumbing in ["moss publish", "--", "mosspub.com"] {
        assert!(!text.contains(plumbing), "says {plumbing:?}: {text}");
    }
}

#[test]
fn a_registration_refused_for_a_forgotten_sign_in_asks_the_window_to_sign_in_again() {
    let refusal = PublishError::NotSignedIn { host: "her-blog.example.org".into() };
    assert_eq!(MossHostSetup::from_registration(Err(refusal)), Ok(MossHostSetup::SignInAgain));
    assert_eq!(
        MossHostSetup::from_registration(Err("Could not register the site: 500".to_string().into())),
        Err("Could not register the site: 500".into()),
    );
    let taken = MossHostSetup::from_registration(Err(PublishError::NameTaken { address: "her-blog.example.org".into() }))
        .expect_err("a taken name goes back to the name field");
    assert!(taken.contains("her-blog.example.org"), "{taken}");
    assert_plain(&taken);
    assert_eq!(
        MossHostSetup::from_registration(Ok("my-blog".into())),
        Ok(MossHostSetup::Registered { site_id: "my-blog".into() }),
    );
}

/// The Publish button's path: a folder the hosting service doesn't know is
/// answered with the sign-in (the guard's Failed stage, pinned in moss-build,
/// has already said it in plain words); any other refusal reaches the window
/// as those words.
#[test]
fn a_publish_refused_for_its_sign_in_asks_the_window_for_the_sign_in() {
    let refusal = PublishError::NotSignedIn { host: "her-blog.example.org".into() };
    assert_eq!(PushAnswer::from_push(Err(refusal)), Ok(PushAnswer::SignInAgain));
    let taken = PublishError::NameTaken { address: "her-blog.example.org".into() };
    let words = PushAnswer::from_push(Err(taken.clone())).expect_err("not a sign-in");
    assert_eq!(words, taken.plain_text());
    assert_plain(&words);
}

#[test]
fn a_publish_rebuild_is_named_by_its_first_reason_and_renders_pages_unless_only_search_moved() {
    use crate::build::BuildTrigger::{Full, Unobserved};
    assert_eq!(rebuild_label(false, false, false, false), None);
    assert_eq!(rebuild_label(false, false, false, true), Some(("Updating link cards", Full)));
    assert_eq!(rebuild_label(true, false, false, true), Some(("Rebuilding site", Full)));
    assert_eq!(rebuild_label(false, true, true, true), Some(("Updating site addresses", Full)));
    assert_eq!(rebuild_label(false, false, true, true), Some(("Updating search", Full)));
    assert_eq!(rebuild_label(false, false, true, false), Some(("Updating search", Unobserved)));
}

/// Serves `body` as an HTML page to every request on a loopback port.
fn serve_page(body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    url
}

#[tokio::test]
async fn a_publish_fetches_the_link_cards_its_generation_shows_waiting() {
    let tmp = tempfile::tempdir().unwrap();
    let moss_paths = MossPaths::new(tmp.path());
    let url = serve_page("<html><head><title>Waiting card</title></head></html>");
    let waiting = moss_paths.hashes().with_file_name("link-cards-waiting.json");
    std::fs::create_dir_all(waiting.parent().unwrap()).unwrap();
    std::fs::write(&waiting, serde_json::to_vec(&[&url]).unwrap()).unwrap();

    let full = crate::build::BuildTrigger::Full;
    assert_eq!(publish_rebuild(&moss_paths, true, false, false).await, Some(("Rebuilding site", full.clone())));
    assert_eq!(publish_rebuild(&moss_paths, false, false, false).await, Some(("Updating link cards", full)));
}

// ── the publish rebuild after a search read ───

/// Holds the environment still for a test that proves a build unchanged.
/// moss seals each variable a build read at the value it read, once per
/// process, so another test's `MOSS_SETA_URL` (set, or read while set) makes
/// this folder's seal look moved and the build renders. Re-read both variables
/// under the lock so the record holds what the environment holds now.
/// A one-shot publish under the same lock ends every registered session, and
/// a build whose session ended seals nothing: hold this while a `Site` is in use.
fn env_held_still() -> std::sync::MutexGuard<'static, ()> {
    let guard = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    moss_build::seta::client::get_seta_url();
    moss_build::build::site_config::resolve_environment("");
    guard
}

/// One publish rebuild of `folder`, run to its promote the way `rebuild_if_stale` does.
async fn publish_rebuild_of(folder: &Path, session: &std::sync::Arc<crate::system::folder_session::FolderSession>, trigger: crate::build::BuildTrigger) {
    let host = crate::events::host_ports(None, session);
    crate::build::run_pipeline(publish_rebuild_config(folder, host, None, trigger)).await.expect("rebuild");
    let started = std::time::Instant::now();
    while session.has_ui_bound() {
        assert!(started.elapsed() < Duration::from_secs(30), "the rebuild's seal never finished");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    moss_build::build::seal_phase::settle(&MossPaths::new(folder)).await;
}

/// The newest build's `pages_rendered`, from the profile every build appends to.
fn pages_rendered(folder: &Path) -> u64 {
    let profile = std::fs::read_to_string(moss_build::moss_paths::MossPaths::new(&folder).profile()).unwrap();
    profile
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|record| record["counts"]["pages_rendered"].as_u64())
        .expect("a build recorded its rendered pages")
}

/// A search read publishes a bundle no build has adopted. The publish after it
/// must ship that bundle, and since no page moved, render no page to do so.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_after_a_search_read_ships_its_bundle_without_rendering_a_page() {
    use moss_build::build::feeds::search_lane::settle;
    let _env = env_held_still();
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().canonicalize().unwrap();
    for (rel, text) in [
        (".moss/config.toml", "[site]\ndomain = \"example.com\"\nsearch = true\n"),
        (".moss/redirects.json", "{}"),
        ("index.md", "---\ntitle: Home\n---\n\nWelcome.\n"),
        ("about.md", "---\ntitle: About\n---\n\nlichenword\n"),
    ] {
        let path = folder.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let session = crate::system::folder_session::FolderSession::new(folder.clone());
    let mp = MossPaths::new(&folder);
    // Two builds leave a seal a later build can prove against: the first one's
    // media are new against no manifest.
    publish_rebuild_of(&folder, &session, crate::build::BuildTrigger::Full).await;
    publish_rebuild_of(&folder, &session, crate::build::BuildTrigger::Full).await;
    assert!(settle(&mp, true).await, "the search read published a bundle current does not ship");

    let (_, trigger) = rebuild_label(false, false, true, false).expect("a stale index rebuilds");
    publish_rebuild_of(&folder, &session, trigger).await;
    assert_eq!(pages_rendered(&folder), 0, "a stale index alone moved no page");
    assert!(!settle(&mp, true).await, "current ships the bundle the search read published");
}

/// A seal of `root`, with its generation directory on disk.
fn seal_of(root: &Path) -> SealedManifest {
    let evidence = moss_build::build::cloud_ledger::InputEvidence::new(root);
    let sealed = moss_build::build::manifest::PendingManifest::for_build(Default::default(), evidence).seal();
    std::fs::create_dir_all(MossPaths::new(root).generation_dir(sealed.generation_id())).unwrap();
    sealed
}

/// The publish proves a build only when the process-wide slot cannot speak for
/// this folder: empty, or
/// holding another folder's seal, or one whose generation is gone.
#[test]
fn a_publish_proves_a_build_unless_the_slot_holds_this_folders_seal() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let paths = MossPaths::new(here.path());
    assert!(stale_slot(None, &paths).is_some(), "empty slot");
    // A copy of the site can hold the same generation id: the folder decides, not the id.
    let theirs = seal_of(there.path());
    std::fs::create_dir_all(paths.generation_dir(theirs.generation_id())).unwrap();
    assert!(stale_slot(Some(&theirs), &paths).is_some(), "another folder's seal");
    std::fs::remove_dir_all(paths.generation_dir(theirs.generation_id())).unwrap();
    let own = seal_of(here.path());
    assert!(stale_slot(Some(&own), &paths).is_none(), "this folder's seal");
    std::fs::remove_dir_all(paths.generation_dir(own.generation_id())).unwrap();
    assert!(stale_slot(Some(&own), &paths).is_some(), "this folder's seal, generation gone");
}

// ── a publish after an open that stopped at its entry ───

/// The app's process-wide manifest slot: the manifest the last seal adopted.
#[derive(Default)]
struct Slot(std::sync::Mutex<Option<SealedManifest>>);

#[async_trait::async_trait]
impl moss_build::build::ports::announcer::SealAnnouncer for Slot {
    fn promoted(&self, _generation_id: &str) {}
    async fn adopt_sealed(&self, sealed: SealedManifest) {
        *self.0.lock().unwrap() = Some(sealed);
    }
    async fn publish_change_set(&self, _project_root: &Path, _change_set: Option<moss_build::build::manifest::change_set::ChangeSet>) {}
}

/// A small site in its own folder, with a session of its own.
struct Site {
    _tmp: tempfile::TempDir,
    folder: PathBuf,
    session: std::sync::Arc<crate::system::folder_session::FolderSession>,
}

impl Site {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().canonicalize().unwrap();
        for (rel, text) in [
            (".moss/config.toml", "[site]\ndomain = \"example.com\"\n"),
            ("index.md", "---\ntitle: Home\n---\n\nWelcome.\n"),
            ("notes/alpha.md", "---\ntitle: Alpha\ndate: 2026-01-02\n---\n\nAlpha body.\n"),
            ("about.md", "---\ntitle: About\n---\n\nAbout us.\n"),
        ] {
            let path = folder.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let session = crate::system::folder_session::FolderSession::new(folder.clone());
        Self { _tmp: tmp, folder, session }
    }

    /// One build into `slot`, drained and settled like `publish_rebuild_of`.
    async fn build(&self, slot: &std::sync::Arc<Slot>, config: impl FnOnce(crate::build::HostPorts) -> crate::build::PipelineConfig) -> String {
        let mut host = crate::events::host_ports(None, &self.session);
        host.announcer = slot.clone();
        host.site_dir = Some(crate::build_shell::nothing_served().into_cell());
        host.launch_server = Some(std::sync::Arc::new(|_, _| Box::pin(async { Ok(47_313) })));
        let message = crate::build::run_pipeline(config(host)).await.expect("build");
        let started = std::time::Instant::now();
        while self.session.has_ui_bound() {
            assert!(started.elapsed() < Duration::from_secs(30), "the build's seal never finished");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        moss_build::build::seal_phase::settle(&MossPaths::new(&self.folder)).await;
        message
    }

    /// Two publish rebuilds leave a settled seal; `before_open` runs, then a
    /// fresh process opens the folder as the app does. Returns its slot and
    /// the open's message.
    async fn reopened(&self, before_open: impl FnOnce(&Path)) -> (std::sync::Arc<Slot>, String) {
        let earlier = std::sync::Arc::new(Slot::default());
        for _ in 0..2 {
            self.build(&earlier, |host| publish_rebuild_config(&self.folder, host, None, crate::build::BuildTrigger::Full)).await;
        }
        before_open(&self.folder);
        let slot = std::sync::Arc::new(Slot::default());
        let opened = self.build(&slot, |host| crate::build::PipelineConfig {
            root: crate::vault::paths::VaultRoot::resolve(&self.folder),
            progress: crate::build::null_sink(),
            plugins: crate::build::PluginMode::NonBlocking,
            watch: false,
            start_server: true,
            host,
            trigger: crate::build::BuildTrigger::Unobserved, reason: None,
            exits_after_build: false,
            site_url_override: None,
            admission_epoch: None,
            server_port: None,
            live_port: None,
            rename_pairs: Vec::new(),
        }).await;
        (slot, opened)
    }

    /// A publish's builds before its first upload: `ready_to_publish`'s, when
    /// the slot cannot speak for this folder, then the rebuild for a manifest
    /// built against another site address.
    async fn ready_to_publish(&self, slot: &std::sync::Arc<Slot>) {
        let stale = stale_slot(slot.0.lock().unwrap().as_ref(), &MossPaths::new(&self.folder));
        if let Some((_, trigger)) = stale {
            self.build(slot, |host| publish_rebuild_config(&self.folder, host, None, trigger)).await;
        }
        let built = moss_build::deploy::one_shot::require_sealed(slot.0.lock().unwrap().as_ref()).unwrap().site_url().map(str::to_string);
        let moved = site_url_moved(built, &self.folder.to_string_lossy()).unwrap().is_some();
        if let Some((_, trigger)) = rebuild_label(false, moved, false, false) {
            self.build(slot, |host| publish_rebuild_config(&self.folder, host, None, trigger)).await;
        }
    }

    fn shipped(slot: &Slot) -> std::collections::HashMap<String, String> {
        slot.0.lock().unwrap().as_ref().expect("the slot holds a manifest").files().into_owned()
    }
}

/// A publish after an open that stopped at its entry ships the files, byte for
/// byte, that it ships after an open that rendered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_after_a_stopped_open_ships_what_it_ships_after_a_rendered_open() {
    let _env = env_held_still();
    let stopped = Site::new();
    let (slot, opened) = stopped.reopened(|_| {}).await;
    assert!(opened.starts_with("Unchanged since the last build."), "{opened}");
    stopped.ready_to_publish(&slot).await;

    let rendered = Site::new();
    // A staging page gone: the open renders it instead of stopping.
    let (rendered_slot, opened) = rendered.reopened(|folder| std::fs::remove_file(moss_build::moss_paths::MossPaths::new(&folder).staging_dir().join("about/index.html")).unwrap()).await;
    assert!(!opened.starts_with("Unchanged since the last build."), "{opened}");
    rendered.ready_to_publish(&rendered_slot).await;

    assert_eq!(Site::shipped(&slot), Site::shipped(&rendered_slot));
}

/// A site address set after a stopped open, before the click: the open handed
/// over a seal built for the old address, so the publish rebuilds and ships
/// pages built for the new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_site_address_set_after_a_stopped_open_ships_pages_built_for_it() {
    let _env = env_held_still();
    let site = Site::new();
    let (slot, opened) = site.reopened(|_| {}).await;
    assert!(opened.starts_with("Unchanged since the last build."), "{opened}");
    std::fs::write(site.folder.join(".moss/config.toml"), "[site]\ndomain = \"example.org\"\n").unwrap();
    site.ready_to_publish(&slot).await;
    let shipped = slot.0.lock().unwrap().clone().expect("the publish proved a build");
    assert_eq!(shipped.site_url(), Some("https://example.org"));
    let page = std::fs::read_to_string(MossPaths::new(&site.folder).generation_dir(shipped.generation_id()).join("about/index.html")).unwrap();
    assert!(page.contains("https://example.org/about/") && !page.contains("example.com"), "the page is built for the new address");
}

fn publish_outcome(at: &str, url: &str) -> moss_build::vault::deployment_state::PublishOutcome {
    moss_build::vault::deployment_state::PublishOutcome {
        url: url.into(),
        deployed_at: at.into(),
        site_url: Some("https://example.com".into()),
        dns_target: Some(moss_build::config::deployment::DnsTarget {
            records: vec![moss_build::config::deployment::DnsRecord { record_type: "A".into(), name: "@".into(), value: url.into(), ttl: None }],
        }),
        generation_id: Some("g1".into()),
        ..Default::default()
    }
}

/// A sign-in or sign-out writes only `state.toml`; the publish after it
/// rebuilds, so identity tags carry the signed-in account. A publish whose
/// only writes are its own record rebuilds nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_rebuilds_after_a_sign_in_and_not_after_its_own_record() {
    use moss_build::vault::deployment_state as record;
    let _env = env_held_still();
    let site = Site::new();
    let folder = site.folder.to_string_lossy().to_string();
    let paths = MossPaths::new(&site.folder);
    let slot = std::sync::Arc::new(Slot::default());
    record::record_publish(&folder, "github-pages", publish_outcome("2026-11-01T00:00:00Z", "a.example.net")).unwrap();
    site.build(&slot, |host| publish_rebuild_config(&site.folder, host, None, crate::build::BuildTrigger::Unobserved)).await;
    assert!(stale_slot(slot.0.lock().unwrap().as_ref(), &paths).is_none(), "a fresh build is ready");

    record::record_publish(&folder, "github-pages", publish_outcome("2026-11-02T00:00:00Z", "b.example.net")).unwrap();
    record::record_dns_verified(&folder).unwrap();
    record::record_cdn_status(&folder, "live").unwrap();
    let generation = slot.0.lock().unwrap().as_ref().unwrap().generation_id().to_string();
    published(&site.folder, &[("index.html", generation.as_str())], &[]);
    assert!(stale_slot(slot.0.lock().unwrap().as_ref(), &paths).is_none(), "a publish's own record leaves the build ready");

    let binding = moss_build::plugins::manager::accounts::AccountBinding { id: "acct:1".into(), name: None, host: None };
    moss_build::plugins::manager::accounts::bind_account(&folder, "social", &binding).unwrap();
    assert!(stale_slot(slot.0.lock().unwrap().as_ref(), &paths).is_some(), "a sign-in needs a rebuild");
    site.ready_to_publish(&slot).await;
    assert!(stale_slot(slot.0.lock().unwrap().as_ref(), &paths).is_none(), "the rebuild catches up");
}

/// What a publish leaves for the next one to compare against: the files it
/// served and the page each came from.
fn published(folder: &Path, files: &[(&str, &str)], pages: &[(&str, &str)]) {
    use moss_build::build::manifest::change_set::PublishedSnapshot;
    let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let snapshot = PublishedSnapshot { target: "moss:test".into(), published_at: "2026-11-01T00:00:00Z".into(), files: map(files), source_to_output: map(pages), ..Default::default() };
    moss_build::build::manifest::published_record::save(&MossPaths::new(folder), &snapshot).unwrap();
}

/// A redirect written into the settings and Publish pressed at once, before
/// any build has seen the edit: the gates read a record that has it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_right_after_a_settings_edit_reads_the_record_built_from_it() {
    let _env = env_held_still();
    let site = Site::new();
    let folder = site.folder.to_string_lossy().to_string();
    let slot = std::sync::Arc::new(Slot::default());
    published(&site.folder, &[("index.html", "h"), ("old/index.html", "h")], &[("about.md", "old/index.html")]);
    site.build(&slot, |host| publish_rebuild_config(&site.folder, host, None, crate::build::BuildTrigger::Unobserved)).await;
    let pending = || moss_build::system::build_records::records().pending_removals(&folder).into_iter().map(|p| p.path).collect::<Vec<_>>();
    assert_eq!(pending(), ["old/index.html"], "the page that moved holds the publish");

    let config = site.folder.join(".moss/config.toml");
    let edited = std::fs::read_to_string(&config).unwrap() + "\n[redirects]\n\"/old/\" = \"/about/\"\n";
    std::fs::write(&config, edited).unwrap();
    site.ready_to_publish(&slot).await;
    assert!(pending().is_empty(), "the redirect explains the move: {:?}", pending());
}

/// A build that renders and cannot write its site leaves the slot on the one
/// before it, and nothing retries: the publish builds again and ships the edit.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_publish_after_a_build_that_could_not_write_its_site_ships_the_edit() {
    use std::os::unix::fs::PermissionsExt;
    let _env = env_held_still();
    let site = Site::new();
    let folder = site.folder.to_string_lossy().to_string();
    let paths = MossPaths::new(&site.folder);
    let slot = std::sync::Arc::new(Slot::default());
    let rebuild = |host| publish_rebuild_config(&site.folder, host, None, crate::build::BuildTrigger::Unobserved);
    site.build(&slot, rebuild).await;

    std::fs::write(site.folder.join("about.md"), "---\ntitle: About\n---\n\nlichenword\n").unwrap();
    let writable = |mode| std::fs::set_permissions(paths.generations_dir(), std::fs::Permissions::from_mode(mode)).unwrap();
    writable(0o555);
    site.build(&slot, rebuild).await;
    writable(0o755);
    assert!(moss_build::deploy::refuse_publish(&folder).is_err(), "premise: the build with the edit could not write its site");

    site.ready_to_publish(&slot).await;
    assert_eq!(moss_build::deploy::refuse_publish(&folder), Ok(()));
    let generation = slot.0.lock().unwrap().as_ref().unwrap().generation_id().to_string();
    let page = std::fs::read_to_string(paths.generation_dir(&generation).join("about/index.html")).unwrap();
    assert!(page.contains("lichenword"), "the publish ships the edit");
}

// ── the readiness drain reports through its sink, and only there ───

/// A drain that waits reports `Preparing` to the sink it was given and emits no
/// other event, so a publish's real sink shows the wait and `silent()` shows none.
#[tokio::test]
async fn waiting_on_in_flight_work_reports_preparing_to_its_sink() {
    let session = crate::system::folder_session::FolderSession::new(std::path::PathBuf::from("/nonexistent-drain-folder"));
    let hold = session.hold_ui_bound();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(hold);
    });
    let recording = std::sync::Arc::new(progress::RecordingSink::default());
    let sink: std::sync::Arc<dyn progress::DeploySink> = recording.clone();

    crate::build_shell::wait_for_in_flight_work(&session, &sink, Duration::from_secs(30)).await.unwrap();
    release.await.unwrap();

    let stages: Vec<_> = recording.drain().into_iter().map(|(stage, _)| stage).collect();
    assert!(!stages.is_empty() && stages.iter().all(|s| *s == progress::DeployStage::Preparing), "{stages:?}");
}

#[tokio::test]
async fn opening_a_hosted_site_brings_its_records_home() {
    let mut server = mockito::Server::new_async().await;
    let _probe = server
        .mock("GET", "/api/sites/site-1/data")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body("{}")
        .create_async()
        .await;
    let _events = server
        .mock("GET", mockito::Matcher::Regex(r"^/api/sites/site-1/events\?".into()))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"events":[{"id":7,"type":"view"}],"cursor":7,"more":false}"#)
        .create_async()
        .await;
    let identity = crate::identity::Identity::generate().expect("generate identity");
    let client = crate::domain::seta::client::MossSetaClient::with_identity_and_url(&identity, &server.url());
    let folder = tempfile::tempdir().unwrap();

    let summary = sync_hosted_site(&client, &crate::domain::types::HostingEnvironment::Production, folder.path(), "site-1", None)
        .await
        .expect("a 404 on another part must not fail the hook")
        .expect("summary");

    let events = std::fs::read_to_string(folder.path().join(".moss/data/events.jsonl")).unwrap();
    assert!(events.contains(r#""id":7"#), "{events}");
    assert!(summary.contains("1 records home"), "{summary}");
}

/// The list an older moss kept may hold an address the CSVs lack.
#[tokio::test]
async fn opening_a_hosted_site_keeps_the_list_an_older_moss_wrote() {
    let mut server = mockito::Server::new_async().await;
    let _probe = server
        .mock("GET", "/api/sites/site-1/data")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body("{}")
        .create_async()
        .await;
    let identity = crate::identity::Identity::generate().expect("generate identity");
    let client = crate::domain::seta::client::MossSetaClient::with_identity_and_url(&identity, &server.url());
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join(".moss/data");
    std::fs::create_dir_all(data.join("email")).unwrap();
    let kept = r#"{"subscribers":["only-here@example.com"]}"#;
    std::fs::write(data.join("site-data.json"), kept).unwrap();
    std::fs::write(data.join("email/subscribers.csv"), "email,lang,status,subscribedAt\nalice@example.com,en,confirmed,2026-04-01\n").unwrap();

    sync_hosted_site(&client, &crate::domain::types::HostingEnvironment::Production, folder.path(), "site-1", None).await.expect("sync");

    assert_eq!(std::fs::read_to_string(data.join("site-data.json")).unwrap(), kept);
}

/// Runs `work` with `server` as the hosting service.
async fn hosted_by<T>(server: &mockito::Server, work: impl std::future::Future<Output = T>) -> T {
    let _env = crate::ENV_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let before = std::env::var("MOSS_SETA_URL").ok();
    std::env::set_var("MOSS_SETA_URL", server.url());
    let done = work.await;
    match before {
        Some(url) => std::env::set_var("MOSS_SETA_URL", url),
        None => std::env::remove_var("MOSS_SETA_URL"),
    }
    done
}

/// Registers `her-blog` from the first-publish window against a service that
/// gives `status` and `body` to the registration.
async fn first_publish_registration(status: usize, body: &str) -> (tempfile::TempDir, Result<String, PublishError>) {
    let mut server = mockito::Server::new_async().await;
    let _register = server.mock("POST", "/api/sites").with_status(status).with_body(body).create_async().await;
    let _owner = server.mock("GET", "/api/sites/her-blog/generation").with_body(r#"{"generation_id":null,"deployed_at":null}"#).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let identity = moss_build::identity::Identity::generate().unwrap();
    let registered = hosted_by(&server, register_on_moss(tmp.path(), "her-blog", &identity)).await;
    (tmp, registered)
}

/// The upload after the registration was refused, so no publish is on record.
#[tokio::test]
async fn publish_goes_on_at_the_chosen_address_after_a_refused_first_upload() {
    let (tmp, registered) = first_publish_registration(201, r#"{"id":"her-blog"}"#).await;
    assert_eq!(registered.ok().as_deref(), Some("her-blog"));
    let path = tmp.path().to_str().unwrap();
    let config = crate::domain::config::get_domain_config(path).unwrap();
    assert_eq!((config.site_id.as_deref(), config.deploy_method.as_deref()), (Some("her-blog"), Some("moss")));
    assert_eq!(resolve_deploy_targets(path).current, "moss");
    let state = moss_build::build::site_config::read_deployment_state(path).unwrap();
    assert_eq!(state.deploy_method(None), None, "a choice of host is no publish");
}

#[tokio::test]
async fn an_account_at_its_site_limit_goes_on_with_the_site_it_holds() {
    let (_tmp, registered) = first_publish_registration(403, r#"{"error":"site_limit_reached","limit":1}"#).await;
    assert_eq!(registered.ok().as_deref(), Some("her-blog"));
}

#[tokio::test]
async fn checking_a_name_in_a_folder_without_a_key_answers_and_makes_none() {
    let mut server = mockito::Server::new_async().await;
    let asked = server.mock("GET", "/api/sites/her-blog/available").with_body(r#"{"available":true}"#).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let state = crate::state::AppState::new();
    state.set_project(tmp.path().to_path_buf());

    assert_eq!(hosted_by(&server, name_is_usable(&state, Some(tmp.path()), "her-blog")).await, Ok(true));
    asked.assert_async().await;
    assert!(!moss_build::identity::Identity::exists(tmp.path()));
}

#[tokio::test]
async fn a_held_name_is_usable_in_the_open_folder_whose_account_holds_it() {
    let mut server = mockito::Server::new_async().await;
    let _public = server.mock("GET", "/api/sites/her-blog/available").with_body(r#"{"available":false}"#).create_async().await;
    let _owner = server.mock("GET", "/api/sites/her-blog/generation").with_body(r#"{"generation_id":null,"deployed_at":null}"#).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let state = crate::state::AppState::new();
    state.set_project(tmp.path().to_path_buf());
    state.resolve_identity().unwrap();

    assert_eq!(hosted_by(&server, name_is_usable(&state, Some(tmp.path()), "her-blog")).await, Ok(true));
}
