//! Domain & project configuration persistence — the WRITE side.
//!
//! Writes user-authored project config in `.moss/config.toml`. Two families
//! of config now live in moss-build and are re-exported
//! below, so existing `domain::config::` paths keep resolving: the readers, in
//! [`crate::build::site_config`], and the machine-managed
//! write side — everything under `.moss/state.toml`'s `[deployment]` — in
//! [`moss_build::vault::deployment_state`].

use serde::{Deserialize, Serialize};
use std::path::Path;
use toml::Value;

// ============================================================================
// Services schema v2
// ============================================================================
//
// One concept: `[services.<kind>]` is the single place a site says HOW an
// integration is wired. Presence of a section implies the service is enabled
// unless `enabled = false`. Absence means "off for self-hosted; platform
// default for moss-hosted."

// The `[services]` vocabulary moved to `moss_build::config::services`
// The build tree needs these types after the crate move: vocabulary
// crosses, file access does not.
// Re-exported here so the ~40 existing `domain::config::` paths stay valid.
pub use moss_build::config::services::{
    AnalyticsService, CommentsService, EmailService, ServiceCommon, ServicesConfig,
};

// The reader family moved to `build::site_config`: readers travel with the pipeline into
// `crates/moss-build`; the
// writers below stay. Re-exported so the existing `domain::config::` call
// sites keep pointing somewhere true.
pub(crate) use crate::build::site_config::read_managed_toml;
pub use crate::build::site_config::{
    get_build_keep_generations, get_build_passthrough, get_build_prune_orphaned_images,
    get_domain_config, get_editor_attachment_folder, get_environment_field, get_services_config,
    get_site_hard_line_breaks, get_site_lang, get_site_math, get_site_rss_footer, get_site_search,
    read_project_config, resolve_environment,
};

// The managed-TOML writer primitive and `edit_config`, the one door for a change
// to `config.toml`, and `save_environment` are in `moss_build::vault::config`, so
// `moss env` writes in both binaries. Only the app calls the writers below.
pub use moss_build::vault::config::{
    edit_config, save_environment, subtable, write_managed_toml,
};

/// Write `[services.comments].enabled`, creating the section if needed.
pub fn save_comments_enabled(project_path: &str, enabled: bool) -> Result<(), String> {
    edit_config(Path::new(project_path), |root| {
        subtable(subtable(root, "services")?, "comments")?
            .insert("enabled".to_string(), Value::Boolean(enabled));
        Ok(())
    })
}

// ============================================================================
// Email channel: send mode
// ============================================================================
//
// `[channels.email].send_mode` controls who receives the next article send.
// This is channel-level behavior (audience selection), distinct from
// `[services.email]` which holds provider credentials (`api_key`).
//
// The discriminated TOML shape is:
//
//   [channels.email.send_mode]
//   mode = "all"
//
//   [channels.email.send_mode]
//   mode = "scope"
//   value = "zh-hans"
//
//   [channels.email.send_mode]
//   mode = "test"
//   address = "me@example.com"

/// How to choose the audience for the next email send.
///
/// Stored at `[channels.email.send_mode]` in `.moss/config.toml`. Default
/// (section missing) is `All` — every confirmed subscriber.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum EmailSendMode {
    All,
    Scope { value: String },
    Test { address: String },
}

impl Default for EmailSendMode {
    fn default() -> Self {
        EmailSendMode::All
    }
}

/// Read `[channels.email.send_mode]`. Returns `EmailSendMode::All` when:
/// - `.moss/config.toml` does not exist
/// - the file exists but has no `[channels.email]` section (channel not
///   installed)
/// - the channel is installed but `send_mode` key is absent
pub fn get_email_send_mode(project_path: &str) -> Result<EmailSendMode, String> {
    let config = read_project_config(project_path)?;
    match config.section(&["channels", "email", "send_mode"]) {
        Some(v) => v
            .clone()
            .try_into()
            .map_err(|e| format!("Failed to parse [channels.email.send_mode]: {}", e)),
        None => Ok(EmailSendMode::default()),
    }
}

/// Write `[channels.email.send_mode]`, creating `[channels.email]` if
/// absent. Preserves any other keys under `[channels.email]` (notably the
/// install marker / future per-channel settings). Writes through
/// `toml_rewrite::apply_changes`, which edits the user's bytes in place: this
/// file IS a user-authored doc — hand-editing it is a supported path
/// — so a comment, a key order or a quoting style the user chose survives a
/// modal write.
pub fn save_email_send_mode(project_path: &str, mode: EmailSendMode) -> Result<(), String> {
    let mode_value = Value::try_from(&mode)
        .map_err(|e| format!("Failed to serialize send_mode: {}", e))?;
    edit_config(Path::new(project_path), |root| {
        subtable(subtable(root, "channels")?, "email")?
            .insert("send_mode".to_string(), mode_value);
        Ok(())
    })
}

/// `[members] reply_to`: where readers' replies to the site's mail go. `None`
/// means the owner's login email.
pub fn get_email_reply_to(project_path: &str) -> Result<Option<String>, String> {
    let config = read_project_config(project_path)?;
    Ok(config
        .section(&["members", "reply_to"])
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string))
}

/// Write `[members] reply_to`; a blank value removes the key, and the table
/// once it holds nothing else.
pub fn save_email_reply_to(project_path: &str, reply_to: &str) -> Result<(), String> {
    let reply_to = reply_to.trim();
    edit_config(Path::new(project_path), |root| {
        if reply_to.is_empty() {
            if let Some(members) = root.get_mut("members").and_then(Value::as_table_mut) {
                members.remove("reply_to");
                if members.is_empty() {
                    root.remove("members");
                }
            }
        } else {
            subtable(root, "members")?.insert("reply_to".to_string(), Value::String(reply_to.to_string()));
            // The build refuses what it cannot send from; so does this, before the file changes.
            let text = toml::to_string(root).map_err(|e| e.to_string())?;
            moss_build::config::services::MembersConfig::read(&moss_build::config::ConfigFile::parse(&text)?)?;
        }
        Ok(())
    })
}

// The `[site]` writer family — `save_site_str`, `save_site_bool` and the frame
// behind them — live in `moss_build::vault::config`: they are four lines over the write
// primitive that already lives there, and `moss domain` writes `[site].domain`
// from the terminal through the same door.
pub use moss_build::vault::config::{save_site_bool, save_site_str, set_domain_in_config};

// The `.moss/state.toml [deployment]` writers live in
// `moss_build::vault::deployment_state` so a terminal publish records what the
// app records. Nothing about writing that file is app-shaped: it is machine-owned, and the app never hand-edits it.
// Re-exported so the existing `domain::config::` paths stay valid.
pub use moss_build::vault::deployment_state::{
    record_cdn_status, record_publish,
    set_onion_name, set_site_url, update_domain_observation, PublishOutcome,
};

#[cfg(test)]
pub use moss_build::vault::deployment_state::save_domain_config;

pub use moss_build::config::environment::parse_env_name;

/// Mark a moss-hosted domain as connected. Only the orchestrator calls this,
/// and only once the server has linked the domain to the site.
pub(crate) fn record_attached(project_path: &str) -> Result<(), String> {
    moss_build::vault::deployment_state::record_dns_verified(project_path)
}

/// Record a probe's good verdict. Not for a moss-hosted domain: DNS pointing at
/// moss and the holding page answering look the same before the name is
/// attached, so a probe proves nothing there and only [`record_attached`] may
/// mark it.
pub fn record_dns_verified(project_path: &str) -> Result<(), String> {
    if get_domain_config(project_path)?.deploy_method.as_deref() == Some("moss") {
        return Ok(());
    }
    moss_build::vault::deployment_state::record_dns_verified(project_path)
}

// The one domain-preference rule the publish surfaces and the CLI's success
// line share.
pub use moss_build::config::deployment::live_custom_domain_url;

/// Record what the server just reported about this site's domains, and
/// reconcile it against the authored domain (the pure decision is
/// [`moss_build::config::deployment::reconcile_domain`]): adopt writes
/// config.toml and logs; a conflict logs a warning and returns a note for
/// the hook summary so the disagreement is visible, never auto-resolved.
/// Returns `None` when there is nothing to report.
pub fn record_server_domains(
    project_path: &str,
    authored: Option<&str>,
    server_domains: Vec<String>,
) -> Option<String> {
    use moss_build::config::deployment::{reconcile_domain, DomainReconciliation};
    let note = match reconcile_domain(authored, &server_domains) {
        DomainReconciliation::Settled => None,
        DomainReconciliation::Adopt(domain) => match save_site_str(project_path, "domain", &domain)
        {
            Ok(()) => {
                log::info!(
                    "adopted server domain {} into config.toml (no local domain was authored)",
                    domain
                );
                Some(format!("adopted domain {}", domain))
            }
            Err(e) => {
                log::warn!("failed to adopt server domain {}: {}", domain, e);
                None
            }
        },
        DomainReconciliation::Conflict { authored, server } => {
            log::warn!(
                "domain mismatch: config.toml says {} but the server has [{}]; keeping the authored value",
                authored,
                server.join(", ")
            );
            Some(format!("domain mismatch: local {} vs server {}", authored, server.join(", ")))
        }
    };
    let checked_at = chrono::Utc::now().to_rfc3339();
    if let Err(e) = update_domain_observation(project_path, |mut o| {
        o.server_domains = server_domains;
        o.checked_at = checked_at;
        Some(o)
    }) {
        log::warn!("failed to record domain observation: {}", e);
    }
    note
}

/// Overturn a good verdict: a `connect` probe's contradiction has repeated,
/// far enough apart from the first sighting to rule out a single blip (see
/// `crate::domain::verdict::contradiction_confirmed`), so the record moss
/// seeded the resting pill from is wrong and must stop claiming otherwise.
///
/// Deliberately NOT re-exported from `moss_build::vault::deployment_state`:
/// setting `dns_configured` back to `false` needs no new field on
/// [`moss_build::config::deployment::DomainObservation`] and no change to
/// moss-build — `update_domain_observation`'s existing mutate-closure API is
/// already general enough. Once this writes, the next probe (and the next
/// deploy's `orchestrator::run_orchestrator`) sees `dns_configured = false`
/// like any domain that never settled, and the existing unsettled UI takes
/// over unchanged.
pub fn record_dns_contradicted(project_path: &str) -> Result<(), String> {
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = false;
        o.checked_at = chrono::Utc::now().to_rfc3339();
        Some(o)
    })
}

/// Write `[editor].attachment_folder`. An empty string is written explicitly
/// (it is the documented "next to the page" value, and keeping the key makes
/// the choice visible in config.toml).
pub fn save_editor_attachment_folder(project_path: &str, value: &str) -> Result<(), String> {
    edit_config(Path::new(project_path), |root| {
        subtable(root, "editor")?
            .insert("attachment_folder".to_string(), Value::String(value.to_string()));
        Ok(())
    })
}

/// Save hook configuration to `.moss/config.toml`, updating the `[hooks]`
/// section and leaving every other byte of the file alone.
///
/// Lives here rather than beside the `[hooks]` *reader*
/// (`plugins::discovery::get_hook_config`) because this file is the config
/// WRITE side (readers travel with the pipeline into
/// `crates/moss-build`; writers stay app-side).
pub fn save_hook_config(
    project_path: &str,
    hook_config: &crate::plugins::discovery::HookConfig,
) -> Result<(), String> {
    edit_config(Path::new(project_path), |config| {
        let hooks_table = subtable(config, "hooks")?;
        if hook_config.process.is_empty() {
            hooks_table.remove("process");
        } else {
            let arr: Vec<Value> = hook_config
                .process
                .iter()
                .map(|s| Value::String(s.clone()))
                .collect();
            hooks_table.insert("process".to_string(), Value::Array(arr));
        }

        // `deploy` is a single value, not an array.
        if let Some(ref dep) = hook_config.deploy {
            hooks_table.insert("deploy".to_string(), Value::String(dep.clone()));
        } else {
            hooks_table.remove("deploy");
        }

        // Channels no longer live in [hooks] — they are stored as
        // [channels.<id>] tables, managed by install/uninstall commands.

        if hooks_table.is_empty() {
            config.remove("hooks");
        }
        Ok(())
    })
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
