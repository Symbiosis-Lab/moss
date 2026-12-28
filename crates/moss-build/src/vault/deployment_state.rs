//! Writing `.moss/state.toml`'s `[deployment]` — the machine-managed record of
//! what a publish did.
//!
//! Its sibling [`super::config`] writes `config.toml`, the file a person
//! hand-edits; this one is written only by moss and read back only by moss.
//! They share the same write frame (`load_managed_toml` / `write_managed_toml`)
//! because a rewrite that re-emits a whole TOML document is the bug this
//! design was written about, and that lesson does not stop being true because the
//! file is machine-owned.
//!
//! Crossed here 2026-09-07 ahead of track C4c, which gives `moss-cli` a
//! `deploy` verb: a terminal publish has to record what it did the way the app
//! does, or the two binaries disagree about what a folder's last publish was.
//! Until that verb lands the only consumer is the app, through the re-exports
//! in `domain::config`.

use crate::config::deployment::{
    DeployAddress, DeploymentState, DnsTarget, DomainDeploymentConfig, DomainObservation,
};
use crate::vault::config::{load_managed_toml, write_managed_toml, ManagedToml};
use std::path::Path;

/// Held from a writer's read of `state.toml` to its write, as `hold_config` is for
/// `config.toml`. Not re-entrant: an update never starts another.
pub fn hold_state() -> std::sync::MutexGuard<'static, ()> {
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The write frame for `.moss/state.toml`: load, refuse a version-ahead
/// file, mutate the loaded document, serialize back over the original bytes.
/// moss-build's state writers go through here ([`update_deployment_state`],
/// the account binding in `plugins::manager::accounts`), and each keeps the
/// tables it does not own. An app's own setup tables may be written through
/// the app's own frame, which also keeps every other table.
///
/// Stamps the top-level `schema_version` at
/// [`crate::config::migrations::STATE_CURRENT_VERSION`] on every save, giving
/// `state.toml` the same version-ahead guard `config.toml` already has.
/// `apply_changes` diffs the value tree, so restamping an already-current
/// file changes nothing and the write is skipped by the byte-identity check;
/// the very first save under a binary that knows this schema adds exactly the
/// one `schema_version` line.
///
/// The version-ahead check runs here, against the document exactly as
/// loaded, and refuses before the mutation. It cannot live only in
/// `write_managed_toml` (as `config.toml`'s writers rely on): this function
/// unconditionally overwrites `schema_version` with the current value before
/// calling it, which would silently erase a newer-than-supported stamp and
/// make the guard down there never fire.
pub(crate) fn update_state<F>(project_path: &str, mutate: F) -> Result<(), String>
where
    F: FnOnce(&mut toml::Table) -> Result<(), String>,
{
    let _held = hold_state();
    let state_path = Path::new(project_path).join(".moss").join("state.toml");
    let ManagedToml { original, mut root } = load_managed_toml(&state_path)?;
    if let Some(found) = crate::config::migrations::version_ahead(
        &root,
        crate::config::migrations::STATE_CURRENT_VERSION,
    ) {
        return Err(format!(
            "{} is at schema_version {found}, newer than this build of moss supports (up to {}). \
             Refusing to write — update moss before changing this site's state.",
            state_path.display(),
            crate::config::migrations::STATE_CURRENT_VERSION,
        ));
    }
    mutate(&mut root)?;
    root.insert(
        "schema_version".to_string(),
        toml::Value::Integer(crate::config::migrations::STATE_CURRENT_VERSION as i64),
    );
    write_managed_toml(
        &state_path,
        &original,
        &root,
        crate::config::migrations::STATE_CURRENT_VERSION,
    )
}

/// `[deployment]`'s view of [`update_state`]: parse the standing persisted
/// shape out of the loaded document, mutate it, put it back. Every writer
/// changes its own fields inside `mutate`: a flat view read before the call and
/// saved in it would undo what another writer did in between.
fn update_deployment_state<F>(project_path: &str, mutate: F) -> Result<(), String>
where
    F: FnOnce(&mut DeploymentState),
{
    update_state(project_path, |root| {
        let mut state = DeploymentState::from_toml(root.get("deployment"))?;
        mutate(&mut state);
        let deployment_value = toml::Value::try_from(&state)
            .map_err(|e| format!("Failed to serialize deployment config: {}", e))?;
        root.insert("deployment".to_string(), deployment_value);
        Ok(())
    })
}

/// Update `[deployment].observed` in state.toml — the ONE writer for the
/// [`DomainObservation`] record. `mutate` receives the current record
/// (default-fresh when none exists) and returns the record to store, or
/// `None` to delete it. Every caller replaces the record as a unit; there is
/// no field-at-a-time write path, which is what made the old scattered
/// `dns_*` fields able to disagree.
pub fn update_domain_observation<F>(project_path: &str, mutate: F) -> Result<(), String>
where
    F: FnOnce(DomainObservation) -> Option<DomainObservation>,
{
    update_deployment_state(project_path, |state| {
        state.observed = mutate(state.observed.take().unwrap_or_default());
    })
}

/// Set up a folder's deployment state from the flat view, for tests. It replaces the whole record
/// of the active host with one the caller read earlier, so nothing that ships may use it.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn save_domain_config(
    project_path: &str,
    config: &DomainDeploymentConfig,
) -> Result<(), String> {
    // Absorb into the standing persisted shape so sibling targets' records
    // survive the round-trip — the flat view only ever carries the active
    // target's.
    update_deployment_state(project_path, |state| state.absorb(config))
}

/// What one successful publish reports back.
///
/// Every field is written to that target's deployment record, so this
/// struct is the answer to "what does a publish know that the record keeps".
/// Construct it with struct-update syntax — `PublishOutcome { url,
/// deployed_at, ..Default::default() }` — and set only what the path
/// actually produces. `last_verified_generation` is deliberately absent: it
/// records a later check, not this publish, and is preserved untouched.
#[derive(Debug, Clone, Default)]
pub struct PublishOutcome {
    /// Where the site went live. Required.
    pub url: String,
    /// RFC 3339. Required.
    pub deployed_at: String,
    /// Where the target said the site lives: a plugin's own canonical url
    /// (e.g. an OnionPress onion address), or the address moss hosting
    /// answered with. `None` clears what an earlier publish stored, and the
    /// next build derives the address from site_id.
    pub site_url: Option<String>,
    pub dns_target: Option<DnsTarget>,
    pub metadata: Option<std::collections::HashMap<String, String>>,
    /// Every way to reach the published site — see
    /// [`DeployAddress`].
    pub addresses: Vec<DeployAddress>,
    /// The sealed build this publish shipped, by the name of its folder here,
    /// never the host's id for it (`PublishedSnapshot::live_generation_id`). `None` from callers with no
    /// generation context, which must NOT erase a previously-persisted id.
    pub generation_id: Option<String>,
}

/// Names the build the host turned out to be serving already, where the state
/// names another or none: a folder published by an older moss holds the host's
/// id there. `slot` is [`record_publish`]'s.
///
/// A record that lost the address and time of its publish gets `address` and this moment, since
/// without an address a live site reads as never published. Those it has stay.
pub fn record_live_build(project_path: &str, slot: &str, generation_id: &str, address: &str) -> Result<(), String> {
    update_deployment_state(project_path, |state| {
        let record = state.targets.entry(slot.to_string()).or_default();
        record.last_deployed_generation_id = Some(generation_id.to_string());
        record.last_deployment_url.get_or_insert_with(|| address.to_string());
        record.last_deployment_at.get_or_insert_with(|| chrono::Utc::now().to_rfc3339());
    })
}

/// Record that a check found `generation_id` live at `slot`. The check ran beside other writers,
/// so it changes this one field of the record as it stands now, never a copy it read earlier.
pub fn record_verified(project_path: &str, slot: &str, generation_id: &str) -> Result<(), String> {
    update_deployment_state(project_path, |state| {
        if let Some(record) = state.targets.get_mut(slot) {
            record.last_verified_generation = Some(generation_id.to_string());
        }
    })
}

/// Record the site id moss's service gave this folder, the one writer of it.
/// Only the id: it says nothing about where the site is published, and a
/// publish may be writing its own record meanwhile.
///
/// It goes in `config.toml` (`[deploy.moss] site`), which travels with the
/// folder, so a copy without this computer's `state.toml` still names its site.
pub fn record_site_id(project_path: &str, site_id: &str) -> Result<(), String> {
    crate::vault::config::edit_config(Path::new(project_path), |root| {
        use crate::vault::config::subtable;
        let table = subtable(subtable(root, "deploy")?, "moss")?;
        table.insert("site".into(), toml::Value::String(site_id.to_string()));
        Ok(())
    })?;
    // Also in `state.toml`, for an older moss that reads it only there; goes
    // with the `state.toml` fallback in `site_config::deployment_state_for`.
    update_deployment_state(project_path, |state| state.site_id = Some(site_id.to_string()))
}

/// Forget the site a folder came with, as a starter copied into a new folder
/// does: `[deploy.moss] site` and `state.toml`'s `[deployment]`, so the new
/// folder's first publish registers a site of its own.
pub fn forget_site(project_path: &str) -> Result<(), String> {
    crate::vault::config::edit_config(Path::new(project_path), |root| {
        if let Some(deploy) = root.get_mut("deploy").and_then(toml::Value::as_table_mut) {
            if let Some(moss) = deploy.get_mut("moss").and_then(toml::Value::as_table_mut) {
                moss.remove("site");
                if moss.is_empty() {
                    deploy.remove("moss");
                }
            }
            if deploy.is_empty() {
                root.remove("deploy");
            }
        }
        Ok(())
    })?;
    if !Path::new(project_path).join(".moss").join("state.toml").exists() {
        return Ok(());
    }
    update_state(project_path, |root| {
        root.remove("deployment");
        Ok(())
    })
}

/// Record what one publish did, preserving every field it does not report.
///
/// This is the single writer all three publish paths reach, which is what makes
/// it the one place that sees every successful publish regardless of deploy
/// target. A terminal publish records here and decorates nothing; the app also
/// stamps the folder's Finder icon, which is objc2/AppKit and cannot cross.
///
/// The app stamps at each of its call sites, which
/// `publish_record_ordering_test::every_app_publish_path_stamps_the_folder`
/// scans: add an app-side publish path and extend it.
///
/// `slot` names the publish that ran ([`crate::config::deployment::slot_for`]),
/// never the one the folder's settings name now: a first publish to moss is
/// what makes moss the host, so before this write nothing names it.
pub fn record_publish(
    project_path: &str,
    slot: &str,
    outcome: PublishOutcome,
) -> Result<(), String> {
    let PublishOutcome {
        url,
        deployed_at,
        site_url,
        dns_target,
        metadata,
        addresses,
        generation_id,
    } = outcome;

    let mut only_in_state = None;
    update_deployment_state(project_path, |state| {
        only_in_state = state.site_id.clone();
        // The records describe the domain, which is the project's, not the target's.
        if let Some(target) = dns_target {
            let observed = state.observed.get_or_insert_with(Default::default);
            observed.dns_target = Some(target);
            observed.checked_at = deployed_at.clone();
        }
        let record = state.targets.entry(slot.to_string()).or_default();
        record.last_deployment_url = Some(url);
        record.last_deployment_at = Some(deployed_at);
        record.metadata = metadata;
        record.addresses = addresses;
        record.site_url = site_url;
        // Non-clobbering: see PublishOutcome::generation_id.
        if generation_id.is_some() {
            record.last_deployed_generation_id = generation_id;
        }
    })?;
    // A folder published before its id moved to `config.toml` moves it there.
    let config = crate::build::site_config::read_project_config(project_path)?;
    match only_in_state {
        Some(id) if crate::build::site_config::moss_site(&config).is_none() => record_site_id(project_path, &id),
        _ => Ok(()),
    }
}

/// Record that the DNS-verification flow just found the records serving —
/// the one mutation both verification paths (the command and the
/// orchestrator) make, stamped with now.
pub fn record_dns_verified(project_path: &str) -> Result<(), String> {
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = chrono::Utc::now().to_rfc3339();
        Some(o)
    })
}

/// Record seta's newest CDN word for the domain, so the next launch can seed
/// the pill's resting state without a network round trip. Does not touch
/// `checked_at`: that stamp belongs to the connect verdict, which the probe
/// refreshes on the same beat the CDN is read on.
pub fn record_cdn_status(project_path: &str, status: &str) -> Result<(), String> {
    update_domain_observation(project_path, |mut o| {
        o.cdn_status = Some(status.to_string());
        Some(o)
    })
}


/// Persist a plugin-supplied canonical `site_url` into `[deployment]`.
///
/// Used by the OnionPress name flow: registering the onionname yields the
/// `<addr>.onion` URL, which must land in state.toml BEFORE the pre-deploy
/// rebuild so the first published generation bakes the onion canonical/OG,
/// not localhost. The deploy result re-persists it as a backstop.
pub fn set_site_url(project_path: &str, url: Option<String>) -> Result<(), String> {
    let Some(slot) = crate::build::site_config::get_domain_config(project_path)?.publish_target() else {
        log::warn!("deployment state: an address with no host to file it under; dropped");
        return Ok(());
    };
    update_deployment_state(project_path, |state| {
        let record = state.targets.entry(slot.clone()).or_default();
        record.site_url = url;
        // An empty record would read as a publish that happened.
        if record.is_empty() {
            state.targets.remove(&slot);
        }
    })
}

/// Ask seta for a domain's CDN status and persist a recognized word into
/// `[deployment].observed.cdn_status` — the one pairing `get_domain_cdn`
/// (desktop) and `moss domain link` (CLI) both need, moved here so neither
/// call site re-types it (2026-09-15).
///
/// Best-effort, full stop: returns `None` — after a `log::warn!` — on either
/// the seta call failing or the persist failing, and never distinguishes the
/// two to the caller. A caller that must turn a *read* failure into a
/// user-visible error (`get_domain_cdn`'s `Result` surface for the frontend)
/// makes its own `client.get_domain_cdn` call for that and does not use this
/// helper for it; this one is for callers — `moss domain link` today — that
/// only want the observation recorded if it's cheap, and must never fail on
/// its account.
pub async fn observe_and_record_cdn(
    client: &crate::seta::client::MossSetaClient,
    host: &str,
    config_path: &str,
) -> Option<crate::seta::cdn::DomainCdn> {
    let cdn = match client.get_domain_cdn(host).await {
        Ok(cdn) => cdn,
        Err(e) => {
            log::warn!(target: "domain", "failed to read cdn status for {}: {}", host, e);
            return None;
        }
    };
    if let Some(word) = cdn.cdn_status.wire_word() {
        if let Err(e) = record_cdn_status(config_path, word) {
            log::warn!(target: "domain", "failed to persist cdn status: {}", e);
            return None;
        }
    }
    Some(cdn)
}

/// Persist the claimed OnionPress name into `[deployment]`.
///
/// Called after a successful `onionpress_name_register`, alongside
/// `set_site_url`. Never called on skip, so a skipped claim simply leaves
/// this field unset.
pub fn set_onion_name(project_path: &str, name: Option<String>) -> Result<(), String> {
    update_deployment_state(project_path, |state| state.onion_name = name)
}

#[cfg(test)]
mod schema_version_tests {
    use super::*;
    use crate::config::deployment::DomainDeploymentConfig;
    use std::fs;

    fn vault_with_state(body: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        fs::write(moss.join("state.toml"), body).unwrap();
        dir
    }

    /// The very first save under a binary that knows this schema adds
    /// exactly the one `schema_version` line — a re-save that changes no
    /// `[deployment]` field is untouched otherwise, since `apply_changes`
    /// only touches changed keys.
    #[test]
    fn first_save_under_the_new_binary_adds_exactly_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap();
        let config = DomainDeploymentConfig {
            site_id: Some("blog".to_string()),
            ..Default::default()
        };

        // One save to get the canonical `[deployment]` shape for this
        // config, then strip the stamp to simulate a state.toml a binary
        // before this guard wrote.
        save_domain_config(path, &config).unwrap();
        crate::vault::deployment_state::record_site_id(path, "blog").unwrap();
        let state_path = dir.path().join(".moss/state.toml");
        let stamped = fs::read_to_string(&state_path).unwrap();
        let pre_existing = stamped
            .lines()
            .filter(|l| !l.starts_with("schema_version"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        fs::write(&state_path, &pre_existing).unwrap();
        let before_lines = pre_existing.lines().count();

        // Re-save the identical config: nothing about `[deployment]`
        // changes, only the `schema_version` stamp reappears.
        save_domain_config(path, &config).unwrap();

        let after = fs::read_to_string(&state_path).unwrap();
        assert_eq!(after.lines().count(), before_lines + 1, "got:\n{after}");
        assert!(
            after.contains(&format!(
                "schema_version = {}",
                crate::config::migrations::STATE_CURRENT_VERSION
            )),
            "got:\n{after}"
        );
    }

    /// A no-op save of an already-stamped file must not touch the file at
    /// all — `write_managed_toml`'s byte-identity guard, exercised through
    /// state.toml's own writer.
    #[test]
    fn a_no_op_save_of_an_already_stamped_file_writes_nothing() {
        let dir = vault_with_state("");
        let path = dir.path().to_str().unwrap();
        record_cdn_status(path, "ok").unwrap();
        let state_path = dir.path().join(".moss/state.toml");
        let before = fs::metadata(&state_path).unwrap().modified().unwrap();
        let before_bytes = fs::read_to_string(&state_path).unwrap();

        std::thread::sleep(std::time::Duration::from_millis(20));
        // Re-recording the same status re-derives the identical value tree.
        record_cdn_status(path, "ok").unwrap();

        let after_bytes = fs::read_to_string(&state_path).unwrap();
        assert_eq!(after_bytes, before_bytes, "byte-identical re-save must not rewrite");
        assert_eq!(
            fs::metadata(&state_path).unwrap().modified().unwrap(),
            before,
            "a re-save of the same value must not touch the file"
        );
    }

    /// A `state.toml` a newer moss already stamped is refused, not patched —
    /// the same shape `config.toml`'s writer already enforces. Ablated by
    /// commenting out the `version_ahead` check in `write_managed_toml`: this
    /// goes red (the write succeeds and clobbers the file) without it.
    #[test]
    fn write_refuses_a_version_ahead_state_toml() {
        let original = format!(
            "schema_version = {}\n\n[deployment]\nsite_id = \"from the future\"\n",
            crate::config::migrations::STATE_CURRENT_VERSION + 1
        );
        let dir = vault_with_state(&original);
        let path = dir.path().to_str().unwrap();

        let err = save_domain_config(path, &DomainDeploymentConfig::default())
            .expect_err("a write into a version-ahead state.toml must be refused");
        assert!(
            err.contains("schema_version") && err.contains("newer"),
            "error should name the condition: {err}"
        );

        let after = fs::read_to_string(dir.path().join(".moss/state.toml")).unwrap();
        assert_eq!(after, original, "the file must be untouched byte-for-byte");
    }

    const GITHUB: &str = "schema_version = 1\n\n[deployment]\nsite_id = \"blog\"\n\n[deployment.targets.github]\nlast_deployment_url = \"https://her.example.org\"\n";

    fn landed(url: &str) -> PublishOutcome {
        PublishOutcome { url: url.into(), deployed_at: "2026-12-04T00:00:00Z".into(), ..Default::default() }
    }

    fn method(path: &str) -> Option<String> {
        crate::build::site_config::get_domain_config(path).unwrap().deploy_method
    }

    /// The second writer arrives while the first is between its read and its write.
    #[test]
    fn a_write_that_overlaps_another_loses_neither() {
        let dir = vault_with_state("");
        let path = dir.path().to_str().unwrap().to_string();
        let (inside, entered) = std::sync::mpsc::channel();
        let (finished, publish_done) = std::sync::mpsc::channel();
        let publish = std::thread::spawn({
            let path = path.clone();
            move || {
                entered.recv().unwrap();
                record_publish(&path, "moss:blog", landed("https://blog.mosspub.page")).unwrap();
                let _ = finished.send(());
            }
        });
        update_deployment_state(&path, |state| {
            inside.send(()).unwrap();
            // Only a publish that does not wait for this write can finish here.
            let _ = publish_done.recv_timeout(std::time::Duration::from_millis(500));
            state.onion_name = Some("blog".into());
        })
        .unwrap();
        publish.join().unwrap();
        let state = crate::build::site_config::read_deployment_state(&path).unwrap();
        assert_eq!(state.onion_name.as_deref(), Some("blog"));
        assert_eq!(state.targets["moss:blog"].last_deployment_url.as_deref(), Some("https://blog.mosspub.page"));
    }

    #[test]
    fn a_check_that_ends_after_a_second_publish_leaves_its_record_alone() {
        let dir = vault_with_state("");
        let path = dir.path().to_str().unwrap();
        for (url, build) in [("https://old.mosspub.page", "g1"), ("https://blog.mosspub.page", "g2")] {
            record_publish(path, "moss:blog", PublishOutcome { generation_id: Some(build.into()), ..landed(url) }).unwrap();
        }
        record_verified(path, "moss:blog", "g1").unwrap();
        let record = crate::build::site_config::read_deployment_state(path).unwrap().targets["moss:blog"].clone();
        assert_eq!(record.last_deployed_generation_id.as_deref(), Some("g2"));
        assert_eq!(record.last_deployment_url.as_deref(), Some("https://blog.mosspub.page"));
        assert!(record.last_deployment_at.is_some());
        assert_eq!(record.last_verified_generation.as_deref(), Some("g1"));
    }

    #[test]
    fn a_check_records_no_publish_where_none_is_recorded() {
        let dir = vault_with_state("");
        let path = dir.path().to_str().unwrap();
        record_verified(path, "moss:blog", "g1").unwrap();
        assert!(crate::build::site_config::read_deployment_state(path).unwrap().targets.is_empty());
    }

    #[test]
    fn a_build_found_live_fills_in_only_what_its_record_lost() {
        let dir = vault_with_state("[deployment.targets.\"moss:blog\"]\nlast_deployed_generation_id = \"g1\"\n");
        let path = dir.path().to_str().unwrap();
        let record = || crate::build::site_config::read_deployment_state(path).unwrap().targets["moss:blog"].clone();
        record_live_build(path, "moss:blog", "g1", "https://blog.mosspub.page").unwrap();
        assert_eq!(record().last_deployment_url.as_deref(), Some("https://blog.mosspub.page"));
        assert!(record().last_deployment_at.is_some());

        record_publish(path, "moss:blog", landed("https://first.mosspub.page")).unwrap();
        record_live_build(path, "moss:blog", "g2", "https://blog.mosspub.page").unwrap();
        assert_eq!(record().last_deployed_generation_id.as_deref(), Some("g2"));
        assert_eq!(record().last_deployment_url.as_deref(), Some("https://first.mosspub.page"));
        assert_eq!(record().last_deployment_at.as_deref(), Some("2026-12-04T00:00:00Z"));
    }

    /// Sign in, publish to moss, publish again: the second one asks nothing.
    #[test]
    fn the_publish_that_lands_on_moss_chooses_moss_and_the_sign_in_does_not() {
        let dir = vault_with_state("");
        let path = dir.path().to_str().unwrap();
        record_site_id(path, "blog").unwrap();
        assert_eq!(method(path), None);
        record_publish(path, "moss:blog", landed("https://blog.mosspub.page")).unwrap();
        assert_eq!(method(path).as_deref(), Some("moss"));
    }

    /// The host serves this build already, and the state lost its record.
    #[test]
    fn a_build_found_live_on_moss_is_a_publish_to_moss() {
        let dir = vault_with_state("[deployment]\nsite_id = \"blog\"\n");
        let path = dir.path().to_str().unwrap();
        record_live_build(path, "moss:blog", "g1", "https://blog.mosspub.page").unwrap();
        assert_eq!(method(path).as_deref(), Some("moss"));
    }

    #[test]
    fn a_publish_files_under_the_host_that_ran_whatever_the_settings_name() {
        let dir = vault_with_state(GITHUB);
        let path = dir.path().to_str().unwrap();
        fs::write(dir.path().join(".moss/config.toml"), "[hooks]\ndeploy = \"github\"\n").unwrap();
        record_publish(path, "moss:blog", landed("https://blog.mosspub.page")).unwrap();
        let state = crate::build::site_config::read_deployment_state(path).unwrap();
        assert_eq!(state.targets["github"].last_deployment_url.as_deref(), Some("https://her.example.org"));
        assert_eq!(state.targets["moss:blog"].last_deployment_url.as_deref(), Some("https://blog.mosspub.page"));
    }

    const MOSS_BLOG: &str = "schema_version = 1\n\n[deployment]\nsite_id = \"blog\"\n";

    /// A folder published before the id moved: read from `state.toml`, and
    /// moved into `config.toml` by its next publish, the author's lines kept.
    #[test]
    fn an_older_folder_keeps_its_site_and_its_next_publish_carries_it_into_config() {
        let dir = vault_with_state(MOSS_BLOG);
        let path = dir.path().to_str().unwrap();
        let config = dir.path().join(".moss/config.toml");
        fs::write(&config, "# my settings\n[site]\ntitle = \"Blog\"\n").unwrap();
        assert_eq!(crate::build::site_config::get_domain_config(path).unwrap().site_id.as_deref(), Some("blog"));

        set_site_url(path, Some("https://blog.example".into())).unwrap();
        assert!(!fs::read_to_string(&config).unwrap().contains("[deploy"), "only a publish or a new site writes the id");

        record_publish(path, "moss:blog", landed("https://blog.mosspub.page")).unwrap();
        let written = fs::read_to_string(&config).unwrap();
        assert!(written.starts_with("# my settings\n[site]\ntitle = \"Blog\"\n"), "{written}");
        assert!(written.contains("[deploy.moss]\nsite = \"blog\""), "{written}");
        fs::remove_file(dir.path().join(".moss/state.toml")).unwrap();
        assert_eq!(crate::build::site_config::get_domain_config(path).unwrap().site_id.as_deref(), Some("blog"));
    }

    /// The file that travels with the folder names its site.
    #[test]
    fn config_names_the_site_when_the_two_files_disagree() {
        let dir = vault_with_state(MOSS_BLOG);
        let path = dir.path().to_str().unwrap();
        fs::write(dir.path().join(".moss/config.toml"), "[deploy.moss]\nsite = \"journal\"\n").unwrap();
        assert_eq!(crate::build::site_config::get_domain_config(path).unwrap().site_id.as_deref(), Some("journal"));
        record_site_id(path, "journal").unwrap();
        let state = fs::read_to_string(dir.path().join(".moss/state.toml")).unwrap();
        assert!(state.contains("site_id = \"journal\""), "{state}");
    }
}
