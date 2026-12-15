use super::*;
use std::fs;
use crate::domain::types::DomainDeploymentConfig;
use crate::domain::types::HostingEnvironment;
use tempfile::TempDir;

/// Write the user's target selection where it actually lives — `[hooks]
/// deploy` in config.toml. `deploy_method` on the flat view derives from
/// this (plus `site_id`); nothing in state.toml stores it any more.
fn select_plugin_target(project_path: &str, plugin: &str) {
    let moss = std::path::Path::new(project_path).join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        format!("[hooks]\ndeploy = \"{plugin}\"\n"),
    )
    .unwrap();
}

#[test]
fn test_get_domain_config_no_file() {
    let temp_dir = TempDir::new().unwrap();
    let result = get_domain_config(temp_dir.path().to_str().unwrap());
    assert!(result.is_ok());
    let config = result.unwrap();
    assert!(config.domain.is_none());
    assert!(!config.dns_configured);
}

#[test]
fn test_save_and_get_domain_config() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");
    // Domain is authored (config.toml); DNS verification is observed
    // (state.toml). Each goes through its own writer; the flat view is
    // where they meet again.
    save_site_str(project_path, "domain", "example.com").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-01-15T10:30:00Z".to_string();
        Some(o)
    })
    .unwrap();

    let read_config = get_domain_config(project_path).unwrap();
    assert_eq!(read_config.domain, Some("example.com".to_string()));
    assert!(read_config.dns_configured);
    assert_eq!(
        read_config.dns_configured_at,
        Some("2025-01-15T10:30:00Z".to_string())
    );
    assert_eq!(read_config.deploy_method, Some("github-pages".to_string()));
}

#[test]
fn test_record_dns_contradicted_clears_a_good_verdict() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    save_site_str(project_path, "domain", "example.com").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-01-15T10:30:00Z".to_string();
        Some(o)
    })
    .unwrap();

    record_dns_contradicted(project_path).unwrap();

    let read_config = get_domain_config(project_path).unwrap();
    assert!(
        !read_config.dns_configured,
        "a confirmed contradiction must overturn the persisted good verdict"
    );
    assert_ne!(
        read_config.dns_configured_at.as_deref(),
        Some("2025-01-15T10:30:00Z"),
        "the overturn stamps when it happened, not when the old verdict did"
    );
}

// ============================================================================
// Deployment Tracking Tests
// ============================================================================

#[test]
fn test_save_deployment_info_to_config() {
    use crate::plugins::types::{DnsRecord, DnsTarget};

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");
    save_site_str(project_path, "domain", "example.com").unwrap();

    // Save deployment info
    let dns_target = DnsTarget {
        records: vec![DnsRecord {
            record_type: "A".to_string(),
            name: "@".to_string(),
            value: "192.0.2.1".to_string(),
            ttl: Some(3600),
        }],
    };

    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            dns_target: Some(dns_target.clone()),
            ..Default::default()
        },
    )
    .unwrap();

    // Read it back
    let config = get_domain_config(project_path).unwrap();
    assert_eq!(
        config.last_deployment_url,
        Some("https://example.com".to_string())
    );
    assert_eq!(
        config.last_deployment_at,
        Some("2025-02-12T10:30:00Z".to_string())
    );
    assert_eq!(config.deploy_method, Some("github-pages".to_string()));
    assert!(config.dns_target.is_some());

    let dns = config.dns_target.unwrap();
    assert_eq!(dns.records.len(), 1);
    assert_eq!(dns.records[0].record_type, "A");
    assert_eq!(dns.records[0].value, "192.0.2.1");
}

#[test]
fn test_save_deployment_info_updates_existing_config() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");

    // Initial state: authored domain + a verified-DNS observation.
    save_site_str(project_path, "domain", "example.com").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-01-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();

    // Save deployment info; the selection (hooks) is untouched, so the
    // derived deploy_method must still read "github-pages" afterwards.
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com/v1".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            ..Default::default()
        },
    )
    .unwrap();

    // Read it back and verify DNS config was preserved
    let config = get_domain_config(project_path).unwrap();
    assert!(config.dns_configured);
    assert_eq!(
        config.dns_configured_at,
        Some("2025-01-01T00:00:00Z".to_string())
    );
    assert_eq!(config.deploy_method, Some("github-pages".to_string()));
    assert_eq!(
        config.last_deployment_url,
        Some("https://example.com/v1".to_string())
    );
    assert_eq!(
        config.last_deployment_at,
        Some("2025-02-12T10:30:00Z".to_string())
    );
}

// ============================================================================
// record_server_domains Tests
// ============================================================================

#[test]
fn record_server_domains_adopts_the_single_unclaimed_domain() {
    // The single-domain case: server has one custom domain, nothing authored locally.
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().to_str().unwrap();

    let note = record_server_domains(path, None, vec!["tide-weekly.example".to_string()]);
    assert!(note.unwrap().contains("adopted"));

    let cfg = get_domain_config(path).unwrap();
    assert_eq!(cfg.domain.as_deref(), Some("tide-weekly.example"));
    let state = fs::read_to_string(temp_dir.path().join(".moss/state.toml")).unwrap();
    assert!(state.contains("server_domains"), "observation not stored: {state}");
}

#[test]
fn record_server_domains_surfaces_a_conflict_without_writing_config() {
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().to_str().unwrap();
    save_site_str(path, "domain", "authored.example").unwrap();

    let note = record_server_domains(path, Some("authored.example"), vec!["other.example".to_string()]);
    assert!(note.unwrap().contains("mismatch"));
    assert_eq!(get_domain_config(path).unwrap().domain.as_deref(), Some("authored.example"));
}

// ============================================================================
// set_domain_in_config Tests
// ============================================================================

#[test]
fn test_set_domain_in_config_preserves_deployment_data() {
    use crate::plugins::types::{DnsRecord, DnsTarget};

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");

    // Deploy-first scenario: a publish reported deployment data and DNS
    // instructions before any domain was authored.
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://user.github.io/repo".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            dns_target: Some(DnsTarget {
                records: vec![DnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "185.199.108.153".to_string(),
                    ttl: Some(3600),
                }],
            }),
            ..Default::default()
        },
    )
    .unwrap();

    // Now set a domain — deployment data must be preserved
    set_domain_in_config(project_path, "example.com").unwrap();

    let result = get_domain_config(project_path).unwrap();
    assert_eq!(result.domain, Some("example.com".to_string()));
    // Deployment data must still be present
    assert_eq!(result.deploy_method, Some("github-pages".to_string()));
    assert_eq!(
        result.last_deployment_url,
        Some("https://user.github.io/repo".to_string())
    );
    assert_eq!(
        result.last_deployment_at,
        Some("2025-02-12T10:30:00Z".to_string())
    );
    assert!(result.dns_target.is_some());
    assert_eq!(result.dns_target.unwrap().records.len(), 1);
}

#[test]
fn test_set_domain_in_config_resets_dns_configured_on_domain_change() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");

    // Set up old.example + a verified-DNS observation + deployment data.
    save_site_str(project_path, "domain", "old.example").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-01-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();
    record_cdn_status(project_path, "active").unwrap();
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://user.github.io/repo".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            ..Default::default()
        },
    )
    .unwrap();

    // Switch to new.example — dns_configured must be reset
    set_domain_in_config(project_path, "new.example").unwrap();

    let result = get_domain_config(project_path).unwrap();
    assert_eq!(result.domain, Some("new.example".to_string()));
    assert!(
        !result.dns_configured,
        "dns_configured must be false after domain change"
    );
    assert!(
        result.dns_configured_at.is_none(),
        "dns_configured_at must be cleared after domain change"
    );
    assert!(
        result.cdn_status.is_none(),
        "cdn_status must be cleared after domain change — a renamed domain must not seed the old domain's resting pill"
    );
    // Deployment data preserved
    assert_eq!(result.deploy_method, Some("github-pages".to_string()));
    assert_eq!(
        result.last_deployment_url,
        Some("https://user.github.io/repo".to_string())
    );
}

#[test]
fn test_set_domain_in_config_keeps_dns_configured_when_same_domain() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    // Set up example.com + a verified-DNS observation.
    save_site_str(project_path, "domain", "example.com").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-01-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();
    record_cdn_status(project_path, "active").unwrap();

    // Set same domain again — dns_configured must NOT be reset
    set_domain_in_config(project_path, "example.com").unwrap();

    let result = get_domain_config(project_path).unwrap();
    assert_eq!(result.domain, Some("example.com".to_string()));
    assert!(
        result.dns_configured,
        "dns_configured must stay true when domain unchanged"
    );
    assert_eq!(
        result.dns_configured_at,
        Some("2025-01-01T00:00:00Z".to_string())
    );
    assert_eq!(
        result.cdn_status.as_deref(),
        Some("active"),
        "cdn_status must survive when domain unchanged — it is what seeds the resting pill"
    );
}

#[test]
fn test_metadata_round_trips_through_save_and_load() {
    use std::collections::HashMap;

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    let metadata = HashMap::from([(
        "repo_url".to_string(),
        "https://github.com/user/repo".to_string(),
    )]);
    select_plugin_target(project_path, "github-pages");

    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            metadata: Some(metadata),
            ..Default::default()
        },
    )
    .unwrap();

    // Read it back via get_domain_config
    let config = get_domain_config(project_path).unwrap();
    assert!(config.metadata.is_some());
    let meta = config.metadata.unwrap();
    assert_eq!(
        meta.get("repo_url"),
        Some(&"https://github.com/user/repo".to_string())
    );
}

#[test]
fn addresses_survive_the_publish_that_reported_them() {
    use moss_build::config::deployment::{AddressKind, DeployAddress};

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    select_plugin_target(project_path, "ipfs");

    record_publish(
        project_path, "ipfs",
        PublishOutcome {
            url: "https://ipfs.io/ipfs/bafyxyz".to_string(),
            deployed_at: "2026-08-28T10:30:00Z".to_string(),
            addresses: vec![
                DeployAddress {
                    kind: AddressKind::Cid,
                    label: "IPFS CID".to_string(),
                    url: None,
                    value: Some("bafyxyz".to_string()),
                    note: None,
                },
                DeployAddress {
                    kind: AddressKind::Gateway,
                    label: "Gateway".to_string(),
                    url: Some("https://ipfs.io/ipfs/bafyxyz".to_string()),
                    value: None,
                    note: Some("Public gateway, may be slow".to_string()),
                },
            ],
            ..Default::default()
        },
    )
    .unwrap();

    let config = get_domain_config(project_path).unwrap();
    assert_eq!(config.addresses.len(), 2);
    assert_eq!(config.addresses[0].kind, AddressKind::Cid);
    assert_eq!(config.addresses[0].value, Some("bafyxyz".to_string()));
    assert_eq!(config.addresses[1].kind, AddressKind::Gateway);
    assert_eq!(
        config.addresses[1].note,
        Some("Public gateway, may be slow".to_string())
    );
}

#[test]
fn a_second_publish_replaces_the_address_list_rather_than_appending() {
    use moss_build::config::deployment::{AddressKind, DeployAddress};

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    select_plugin_target(project_path, "ipfs");

    let cid = |v: &str| DeployAddress {
        kind: AddressKind::Cid,
        label: "IPFS CID".to_string(),
        url: None,
        value: Some(v.to_string()),
        note: None,
    };

    for v in ["bafyold", "bafynew"] {
        record_publish(
            project_path, "ipfs",
            PublishOutcome {
                url: format!("https://ipfs.io/ipfs/{v}"),
                deployed_at: "2026-08-28T10:30:00Z".to_string(),
                addresses: vec![cid(v)],
                ..Default::default()
            },
        )
        .unwrap();
    }

    // A CID names one publish. Keeping the previous one alongside it would
    // read as "your site is at both of these", which is not true.
    let config = get_domain_config(project_path).unwrap();
    assert_eq!(config.addresses.len(), 1);
    assert_eq!(config.addresses[0].value, Some("bafynew".to_string()));
}

#[test]
fn test_record_publish_no_dns_target() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");

    // Save deployment without DNS target
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            ..Default::default()
        },
    )
    .unwrap();

    // Verify it was saved correctly
    let config = get_domain_config(project_path).unwrap();
    assert_eq!(
        config.last_deployment_url,
        Some("https://example.com".to_string())
    );
    assert_eq!(
        config.last_deployment_at,
        Some("2025-02-12T10:30:00Z".to_string())
    );
    assert!(config.dns_target.is_none());
}

// ============================================================================
// last_deployed_generation_id Tests
// ============================================================================

/// Saving with a real generation id persists it and is readable via
/// `get_domain_config`.
#[test]
fn test_last_deployed_generation_id_persists_through_save_and_load() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    select_plugin_target(project_path, "github-pages");

    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            generation_id: Some("abc123def456abcd".to_string()),
            ..Default::default()
        },
    )
    .unwrap();

    let config = get_domain_config(project_path).unwrap();
    assert_eq!(
        config.last_deployed_generation_id,
        Some("abc123def456abcd".to_string()),
        "last_deployed_generation_id must round-trip through save+load"
    );
}

/// Calling `record_publish` with `generation_id = None` must
/// NOT erase a previously-persisted generation id.
#[test]
fn test_last_deployed_generation_id_none_does_not_clobber() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    select_plugin_target(project_path, "github-pages");

    // First deploy: saves a real generation id.
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com".to_string(),
            deployed_at: "2025-02-12T10:30:00Z".to_string(),
            generation_id: Some("abc123def456abcd".to_string()),
            ..Default::default()
        },
    )
    .unwrap();

    // Second call (e.g. a setup/host command) passes None — must not wipe.
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://example.com/v2".to_string(),
            deployed_at: "2025-03-01T10:00:00Z".to_string(),
            ..Default::default()
        },
    )
    .unwrap();

    let config = get_domain_config(project_path).unwrap();
    assert_eq!(
        config.last_deployed_generation_id,
        Some("abc123def456abcd".to_string()),
        "None caller must not erase a previously-saved generation id"
    );
    // But other fields were updated normally.
    assert_eq!(
        config.last_deployment_url,
        Some("https://example.com/v2".to_string())
    );
}

#[test]
fn test_get_site_lang_no_file() {
    let temp_dir = TempDir::new().unwrap();
    let result = get_site_lang(temp_dir.path().to_str().unwrap());
    assert!(result.is_ok());
    assert!(result.unwrap().is_none());
}

#[test]
fn test_get_site_lang_no_site_section() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    // Deployment is in state.toml now; config.toml has other sections but no [site]
    fs::write(
        moss_dir.join("config.toml"),
        "[services.comments]\nprovider = \"artalk\"\n",
    )
    .unwrap();

    let lang = get_site_lang(temp_dir.path().to_str().unwrap()).unwrap();
    assert!(lang.is_none());
}

// ============================================================================
// Custom Domain URL Preference Tests (syndication path only)
// ============================================================================
//
// `get_deployment_status` no longer applies this preference —
// it now returns `last_deployment_url` unconditionally, via the pure
// helper `build_deployment_status` in `commands.rs`. The override below
// is retained exclusively for syndication (`plugins::syndicate`), which
// DOES want the canonical URL (custom domain when DNS is configured) as
// the syndicated link target.
//
// Do NOT reintroduce this override in `get_deployment_status` — the
// caption rendering code depends on `DeploymentStatus.url` being the
// original mosspub subdomain so "Also redirects from ${subdomain}"
// doesn't reference the custom host it's already showing in the pill.

/// Composes the REAL production rule (`live_custom_domain_url`) with the
/// fallback `plugins::syndicate::copy_site_url` applies, so these
/// tests pin shipped behavior — not a local copy that can drift from it.
///
/// This is NOT used by `get_deployment_status` anymore — see module doc.
fn effective_syndication_url_from_config(config: &DomainDeploymentConfig) -> Option<String> {
    live_custom_domain_url(config).or_else(|| config.last_deployment_url.clone())
}

#[test]
fn syndication_prefers_custom_domain_when_dns_configured() {
    let config = DomainDeploymentConfig {
        prebuilt_output: None,
        cdn_status: None,
        domain: Some("example.com".to_string()),
        dns_configured: true,
        dns_configured_at: Some("2025-01-15T10:30:00Z".to_string()),
        deploy_method: Some("github-pages".to_string()),
        last_deployment_url: Some("https://user.github.io/repo".to_string()),
        last_deployment_at: Some("2025-02-12T10:30:00Z".to_string()),
        dns_target: None,
        metadata: None,
        site_id: None,
        last_deployed_generation_id: None,
        last_verified_generation: None,
        site_url: None,
        onion_name: None,
        addresses: Vec::new(),
    };

    let url = effective_syndication_url_from_config(&config);
    assert_eq!(url, Some("https://example.com".to_string()));
}

#[test]
fn syndication_falls_back_to_deployment_url_when_no_custom_domain() {
    let config = DomainDeploymentConfig {
        prebuilt_output: None,
        cdn_status: None,
        domain: None,
        dns_configured: false,
        dns_configured_at: None,
        deploy_method: Some("github-pages".to_string()),
        last_deployment_url: Some("https://user.github.io/repo".to_string()),
        last_deployment_at: Some("2025-02-12T10:30:00Z".to_string()),
        dns_target: None,
        metadata: None,
        site_id: None,
        last_deployed_generation_id: None,
        last_verified_generation: None,
        site_url: None,
        onion_name: None,
        addresses: Vec::new(),
    };

    let url = effective_syndication_url_from_config(&config);
    assert_eq!(url, Some("https://user.github.io/repo".to_string()));
}

#[test]
fn syndication_falls_back_to_deployment_url_when_dns_not_configured() {
    // Domain is set but DNS hasn't been configured yet.
    let config = DomainDeploymentConfig {
        prebuilt_output: None,
        cdn_status: None,
        domain: Some("example.com".to_string()),
        dns_configured: false,
        dns_configured_at: None,
        deploy_method: Some("github-pages".to_string()),
        last_deployment_url: Some("https://user.github.io/repo".to_string()),
        last_deployment_at: Some("2025-02-12T10:30:00Z".to_string()),
        dns_target: None,
        metadata: None,
        site_id: None,
        last_deployed_generation_id: None,
        last_verified_generation: None,
        site_url: None,
        onion_name: None,
        addresses: Vec::new(),
    };

    let url = effective_syndication_url_from_config(&config);
    assert_eq!(url, Some("https://user.github.io/repo".to_string()));
}

#[test]
fn syndication_returns_none_when_no_domain_and_no_deployment() {
    let config = DomainDeploymentConfig::default();

    let url = effective_syndication_url_from_config(&config);
    assert!(url.is_none());
}

#[test]
fn syndication_custom_domain_round_trip_via_config_file() {
    // End-to-end test: write config with custom domain + dns_configured,
    // read it back, and verify the syndication preference picks it.
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    select_plugin_target(project_path, "github-pages");
    save_site_str(project_path, "domain", "myblog.com").unwrap();
    update_domain_observation(project_path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-03-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();
    record_publish(
        project_path, "github-pages",
        PublishOutcome {
            url: "https://user.github.io/myblog".to_string(),
            deployed_at: "2025-03-01T12:00:00Z".to_string(),
            ..Default::default()
        },
    )
    .unwrap();

    let read_config = get_domain_config(project_path).unwrap();
    let url = effective_syndication_url_from_config(&read_config);
    assert_eq!(url, Some("https://myblog.com".to_string()));
}

// ============================================================================
// Services v2 tests
// ============================================================================

use super::ServicesConfig;

#[test]
fn services_v2_parses_full_shape() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        r#"
schema_version = 2

[services.analytics]
provider = "goatcounter"
script = "https://stats.example/count"

[services.comments]
provider = "artalk"
server_url = "https://comments.example.org/api"

[services.email]
provider = "buttondown"
api_key = "btd-abc"
"#,
    )
    .unwrap();

    let cfg = get_services_config(tmp.path().to_str().unwrap()).unwrap();
    let analytics = cfg.analytics.as_ref().unwrap();
    assert_eq!(analytics.common.provider.as_deref(), Some("goatcounter"));
    assert_eq!(
        analytics.script.as_deref(),
        Some("https://stats.example/count")
    );

    // Readers see the MIGRATED meaning (ConfigFile::parse migrates in
    // memory): v3→v4 drops the comments provider (Artalk-only) but must
    // preserve a genuinely self-hosted server_url.
    let comments = cfg.comments.as_ref().unwrap();
    assert_eq!(comments.common.provider, None);
    assert_eq!(
        comments.server_url.as_deref(),
        Some("https://comments.example.org/api")
    );

    let email = cfg.email.as_ref().unwrap();
    assert_eq!(email.common.provider.as_deref(), Some("buttondown"));
    assert_eq!(email.api_key.as_deref(), Some("btd-abc"));
}

#[test]
fn services_v2_save_comments_enabled_round_trips() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().to_str().unwrap();
    save_comments_enabled(path, false).unwrap();
    let c = get_services_config(path).unwrap().comments.unwrap();
    assert_eq!(c.common.enabled, Some(false));
}

#[test]
fn get_site_rss_footer_reads_bool() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), "[site]\nrss_footer = false\n").unwrap();
    assert_eq!(
        get_site_rss_footer(tmp.path().to_str().unwrap()).unwrap(),
        Some(false)
    );
}

// ============================================================================
// Validation tests
// ============================================================================

#[test]
fn validate_rejects_unknown_comments_provider() {
    let cfg = ServicesConfig {
        comments: Some(CommentsService {
            common: ServiceCommon {
                enabled: None,
                provider: Some("disqus".into()),
            },
            server_url: Some("https://x".into()),
        }),
        ..Default::default()
    };
    let err = cfg.validate().unwrap_err();
    assert!(err.contains("unknown provider"), "err = {err}");
    assert!(err.contains("disqus"));
}

#[test]
fn validate_allows_comments_enabled_without_provider() {
    // Comments are always wired by the server address, so `enabled = true`
    // with no provider is valid wherever the site is published.
    let cfg = ServicesConfig {
        comments: Some(CommentsService {
            common: ServiceCommon {
                enabled: Some(true),
                provider: None,
            },
            server_url: None,
        }),
        ..Default::default()
    };
    cfg.validate().unwrap();
}

#[test]
fn validate_accepts_known_providers() {
    let cfg = ServicesConfig {
        analytics: Some(AnalyticsService {
            common: ServiceCommon {
                enabled: None,
                provider: Some("goatcounter".into()),
            },
            script: Some("https://x".into()),
            site_id: None,
        }),
        comments: Some(CommentsService {
            common: ServiceCommon {
                enabled: None,
                provider: Some("artalk".into()),
            },
            server_url: Some("https://x".into()),
        }),
        ..Default::default()
    };
    cfg.validate().unwrap();
}

#[test]
fn validate_rejects_waline_provider() {
    // waline is no longer a supported provider; validate() must reject it.
    let cfg = ServicesConfig {
        comments: Some(CommentsService {
            common: ServiceCommon {
                enabled: None,
                provider: Some("waline".into()),
            },
            server_url: Some("https://x".into()),
        }),
        ..Default::default()
    };
    let err = cfg.validate().unwrap_err();
    assert!(err.contains("unknown provider"), "err = {err}");
    assert!(err.contains("waline"), "err = {err}");
}

/// Regression: each file keeps what it owns. Deployment records (moss's own
/// state) never leak into config.toml; the authored domain (user intent)
/// never re-persists into state.toml, which moss rewrites wholesale.
#[test]
fn test_deployment_does_not_leak_into_config_toml() {
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().to_str().unwrap();

    let mut config = DomainDeploymentConfig::default();
    config.deploy_method = Some("moss".to_string());
    config.site_id = Some("test-site".to_string());
    save_domain_config(path, &config).unwrap();
    moss_build::vault::deployment_state::record_site_id(path, "test-site").unwrap();
    set_domain_in_config(path, "example.com").unwrap();

    // Save a services.comments setting
    save_comments_enabled(path, true).unwrap();

    let config_path = temp_dir.path().join(".moss").join("config.toml");
    let config_content = fs::read_to_string(&config_path).unwrap();
    assert!(
        !config_content.contains("[deployment]"),
        "config.toml must not contain [deployment] — it belongs in state.toml"
    );
    assert!(
        config_content.contains("example.com"),
        "config.toml must carry the authored domain — it is user intent"
    );
    assert!(
        config_content.contains("services.comments"),
        "config.toml should contain services section"
    );

    let state_path = temp_dir.path().join(".moss").join("state.toml");
    let state_content = fs::read_to_string(&state_path).unwrap();
    assert!(
        state_content.contains("[deployment]"),
        "state.toml must contain [deployment]"
    );
    assert!(
        !state_content.contains("example.com"),
        "state.toml must not re-persist the authored domain"
    );
}

/// Regression: deployment round-trip through state.toml preserves all fields.
#[test]
fn test_deployment_state_round_trip_in_state_toml() {
    let temp_dir = TempDir::new().unwrap();
    let path = temp_dir.path().to_str().unwrap();

    select_plugin_target(path, "github-pages");
    save_site_str(path, "domain", "my-blog.com").unwrap();
    update_domain_observation(path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-03-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();
    let mut config = DomainDeploymentConfig::default();
    config.deploy_method = Some("github-pages".to_string());
    config.site_id = Some("blog-123".to_string());
    config.last_deployment_url = Some("https://my-blog.com".to_string());
    save_domain_config(path, &config).unwrap();
    moss_build::vault::deployment_state::record_site_id(path, "blog-123").unwrap();

    let loaded = get_domain_config(path).unwrap();

    assert_eq!(loaded.domain, Some("my-blog.com".to_string()));
    assert_eq!(loaded.deploy_method, Some("github-pages".to_string()));
    assert!(loaded.dns_configured);
    assert_eq!(loaded.site_id, Some("blog-123".to_string()));
    assert_eq!(
        loaded.last_deployment_url,
        Some("https://my-blog.com".to_string())
    );
}

// ============================================================================
// Site Field Reader Tests
// ============================================================================

#[test]
fn test_get_site_lang_returns_value() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[site]\nlang = \"zh\"\n").unwrap();

    let result = get_site_lang(temp_dir.path().to_str().unwrap());
    assert_eq!(result.unwrap(), Some("zh".to_string()));
}

/// The build pipeline reads every `[site]` field from ONE parse via
/// `ConfigFile::site_str` / `site_bool` (typesetting, content_width,
/// comments, implicit_figure, link_preview, heading_anchors, ai_policy).
/// A present value must come back as written…
#[test]
fn site_fields_read_present_values_from_one_parse() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(
        moss_dir.join("config.toml"),
        "[site]\ntypesetting = \"vertical\"\ncomments = false\n",
    )
    .unwrap();

    let cfg = read_project_config(temp_dir.path().to_str().unwrap()).unwrap();
    assert_eq!(cfg.site_str("typesetting"), Some("vertical"));
    assert_eq!(cfg.site_bool("comments"), Some(false));
}

/// …and absence must stay distinguishable from `false`/empty: several of
/// these fields default ON via the caller's `.unwrap_or(true)`, so a
/// `Some(false)` for an absent key would silently invert the default for
/// the entire installed base.
#[test]
fn site_fields_absent_return_none_not_false() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[site]\nlang = \"en\"\n").unwrap();

    let cfg = read_project_config(temp_dir.path().to_str().unwrap()).unwrap();
    assert_eq!(cfg.site_str("typesetting"), None);
    assert_eq!(cfg.site_bool("comments"), None);
    assert_eq!(cfg.site_bool("heading_anchors"), None);
}

/// The opt-out has to be readable, or `[site].math = false` is a line
/// the author writes that the build ignores — math stays on and `$`
/// keeps eating their prose with no way to stop it.
#[test]
fn get_site_math_reads_an_explicit_opt_out() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[site]\nmath = false\n").unwrap();

    let result = get_site_math(temp_dir.path().to_str().unwrap());
    assert_eq!(result.unwrap(), Some(false));
}

/// Absence must stay distinguishable from `false`. Nothing writes
/// `[site].math`, so every existing site takes this path, and the
/// caller's `.unwrap_or(true)` is what turns math on for them — if
/// this returned `Some(false)` instead, the default would silently
/// invert for the entire installed base.
#[test]
fn get_site_math_absent_returns_none_not_false() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[site]\nlang = \"en\"\n").unwrap();

    let result = get_site_math(temp_dir.path().to_str().unwrap());
    assert_eq!(result.unwrap(), None);
}

// ============================================================================
// Email Send Mode Tests
// ============================================================================

#[test]
fn email_send_mode_defaults_to_all_when_section_missing() {
    // No config.toml at all.
    let tmp = TempDir::new().unwrap();
    let mode = get_email_send_mode(tmp.path().to_str().unwrap()).unwrap();
    assert_eq!(mode, EmailSendMode::All);

    // config.toml exists but no [channels.email].
    let tmp2 = TempDir::new().unwrap();
    let moss = tmp2.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), "[site]\nlang = \"en\"\n").unwrap();
    let mode = get_email_send_mode(tmp2.path().to_str().unwrap()).unwrap();
    assert_eq!(mode, EmailSendMode::All);

    // [channels.email] exists (channel installed) but no send_mode key.
    let tmp3 = TempDir::new().unwrap();
    let moss = tmp3.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        "[channels.email]\napi_key = \"btd-x\"\n",
    )
    .unwrap();
    let mode = get_email_send_mode(tmp3.path().to_str().unwrap()).unwrap();
    assert_eq!(mode, EmailSendMode::All);
}

#[test]
fn email_send_mode_round_trips_all_and_scope_and_test() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().to_str().unwrap();

    save_email_send_mode(path, EmailSendMode::All).unwrap();
    assert_eq!(get_email_send_mode(path).unwrap(), EmailSendMode::All);

    save_email_send_mode(
        path,
        EmailSendMode::Scope {
            value: "zh-hans".into(),
        },
    )
    .unwrap();
    assert_eq!(
        get_email_send_mode(path).unwrap(),
        EmailSendMode::Scope {
            value: "zh-hans".into()
        }
    );

    save_email_send_mode(
        path,
        EmailSendMode::Test {
            address: "me@example.com".into(),
        },
    )
    .unwrap();
    assert_eq!(
        get_email_send_mode(path).unwrap(),
        EmailSendMode::Test {
            address: "me@example.com".into()
        }
    );
}

#[test]
fn save_email_send_mode_preserves_existing_channels_email_keys() {
    // Pre-seed an [channels.email] section with an api_key (install
    // marker + provider credential), then save send_mode. The api_key
    // must survive the round-trip.
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        "[channels.email]\napi_key = \"btd-secret\"\n",
    )
    .unwrap();

    let path = tmp.path().to_str().unwrap();
    save_email_send_mode(path, EmailSendMode::Scope { value: "en".into() }).unwrap();

    // send_mode reads back correctly.
    assert_eq!(
        get_email_send_mode(path).unwrap(),
        EmailSendMode::Scope { value: "en".into() }
    );

    // And api_key is still on disk under [channels.email].
    let content = fs::read_to_string(moss.join("config.toml")).unwrap();
    let parsed: toml::Value = toml::from_str(&content).unwrap();
    let api_key = parsed
        .get("channels")
        .and_then(|c| c.get("email"))
        .and_then(|e| e.get("api_key"))
        .and_then(|v| v.as_str());
    assert_eq!(api_key, Some("btd-secret"));
}

#[test]
fn test_get_build_passthrough_empty_when_no_file() {
    let temp = TempDir::new().unwrap();
    let result = get_build_passthrough(temp.path().to_str().unwrap()).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_get_build_passthrough_reads_entries() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(
        moss_dir.join("config.toml"),
        r#"
[build]
passthrough = ["Resources/tide-table-app", "!app"]
"#,
    )
    .unwrap();
    let entries = get_build_passthrough(temp.path().to_str().unwrap()).unwrap();
    assert_eq!(entries, vec!["Resources/tide-table-app", "!app"]);
}

#[test]
fn test_get_build_passthrough_empty_when_no_build_section() {
    let temp = TempDir::new().unwrap();
    let moss_dir = temp.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join("config.toml"), "[site]\nlang = \"en\"\n").unwrap();
    let result = get_build_passthrough(temp.path().to_str().unwrap()).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_get_environment_field_reads_top_level_config_toml() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().to_str().unwrap();
    let moss = temp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        "schema_version = 3\nenvironment = \"staging\"\n",
    )
    .unwrap();

    assert_eq!(
        get_environment_field(path).unwrap(),
        Some("staging".to_string())
    );
}

#[test]
fn test_get_environment_field_absent_is_none() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().to_str().unwrap();
    fs::create_dir_all(temp.path().join(".moss")).unwrap();
    fs::write(
        temp.path().join(".moss").join("config.toml"),
        "schema_version = 3\n",
    )
    .unwrap();
    assert_eq!(get_environment_field(path).unwrap(), None);
}

#[test]
fn test_resolve_environment_precedence() {
    let _env = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("MOSS_ENV");
    std::env::remove_var("MOSS_SETA_URL");

    let temp = TempDir::new().unwrap();
    let path = temp.path().to_str().unwrap();
    let moss = temp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), "environment = \"staging\"\n").unwrap();

    // config.toml wins when no env vars
    assert_eq!(resolve_environment(path), HostingEnvironment::Staging);

    // MOSS_ENV named override beats config.toml
    std::env::set_var("MOSS_ENV", "local");
    assert_eq!(resolve_environment(path), HostingEnvironment::Local);
    std::env::remove_var("MOSS_ENV");

    // Absent everything => production
    fs::write(moss.join("config.toml"), "schema_version = 3\n").unwrap();
    assert_eq!(resolve_environment(path), HostingEnvironment::Production);

    // MOSS_SETA_URL localhost => Local (badge visible, test Stripe/Matters)
    std::env::set_var("MOSS_SETA_URL", "http://localhost:8080");
    assert_eq!(resolve_environment(path), HostingEnvironment::Local);
    // MOSS_SETA_URL non-localhost => Production label (raw URL used by the client)
    std::env::set_var("MOSS_SETA_URL", "https://api.example.com");
    assert_eq!(resolve_environment(path), HostingEnvironment::Production);
    std::env::remove_var("MOSS_SETA_URL");
}

/// MOSS_SETA_URL=staging.mosspub.com must resolve Staging, not Production.
/// Previously the non-localhost branch always returned Production, so
/// `MOSS_SETA_URL=https://staging.mosspub.com` silently deployed to prod.
#[test]
fn test_resolve_environment_moss_seta_url_staging_detection() {
    let _env = crate::ENV_TEST_MUTEX
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("MOSS_ENV");

    let temp = TempDir::new().unwrap();
    let path = temp.path().to_str().unwrap();

    // staging.mosspub.com URL → Staging
    std::env::set_var("MOSS_SETA_URL", "https://staging.mosspub.com");
    assert_eq!(resolve_environment(path), HostingEnvironment::Staging);

    // prod seta URL → Production
    std::env::set_var("MOSS_SETA_URL", "https://api.mosspub.com");
    assert_eq!(resolve_environment(path), HostingEnvironment::Production);

    // localhost → Local
    std::env::set_var("MOSS_SETA_URL", "http://localhost:8080");
    assert_eq!(resolve_environment(path), HostingEnvironment::Local);

    // 127.0.0.1 → Local
    std::env::set_var("MOSS_SETA_URL", "http://127.0.0.1:8080");
    assert_eq!(resolve_environment(path), HostingEnvironment::Local);

    std::env::remove_var("MOSS_SETA_URL");
}

// ============================================================================
// CommentsService::resolved_server_url tests
// ============================================================================

#[test]
fn resolved_server_url_custom_override_wins_without_domain() {
    // Explicit server_url in config overrides env-derived URL even when no
    // domain is set (self-hosted Artalk, pre-deploy).
    let svc = CommentsService {
        common: ServiceCommon::default(),
        server_url: Some("https://comments.self.example".into()),
    };
    let env = crate::domain::types::HostingEnvironment::Production;
    assert_eq!(
        svc.resolved_server_url(None, None, &env),
        "https://comments.self.example"
    );
}

#[test]
fn resolved_server_url_custom_override_wins_with_domain() {
    // Even when a domain is present, explicit server_url still wins.
    let svc = CommentsService {
        common: ServiceCommon::default(),
        server_url: Some("https://my-artalk.example".into()),
    };
    let env = crate::domain::types::HostingEnvironment::Production;
    assert_eq!(
        svc.resolved_server_url(Some("myblog.com"), None, &env),
        "https://my-artalk.example"
    );
}

#[test]
fn resolved_server_url_env_derived_when_deployed_and_no_override() {
    // No custom server_url; domain present → use env.comments_server_url().
    let svc = CommentsService {
        common: ServiceCommon::default(),
        server_url: None,
    };
    let env = crate::domain::types::HostingEnvironment::Production;
    assert_eq!(
        svc.resolved_server_url(Some("myblog.mosspub.com"), None, &env),
        env.comments_server_url()
    );
}

#[test]
fn resolved_server_url_env_derived_when_deployed_via_site_id_without_domain() {
    // moss-hosted site: a `site_id` (no custom domain) still means deployed →
    // comments live at the env host. Regression guard for the domain-only gate.
    let svc = CommentsService {
        common: ServiceCommon::default(),
        server_url: None,
    };
    let env = crate::domain::types::HostingEnvironment::Production;
    assert_eq!(
        svc.resolved_server_url(None, Some("site-1"), &env),
        env.comments_server_url()
    );
}

#[test]
fn resolved_server_url_empty_when_never_deployed_and_no_override() {
    // No custom server_url and no domain → empty string (skip sync).
    let svc = CommentsService {
        common: ServiceCommon::default(),
        server_url: None,
    };
    let env = crate::domain::types::HostingEnvironment::Production;
    assert_eq!(svc.resolved_server_url(None, None, &env), "");
}

// ---------------------------------------------------------------
// A config that cannot be read is never a config that is absent
// ---------------------------------------------------------------

/// macOS 12-13 represents an evicted iCloud file as a hidden `.name.icloud`
/// stub while the real path returns ENOENT. Reading that as "no config yet"
/// and writing a fresh one replaces every setting the user has with the single
/// field being saved.
#[cfg(target_os = "macos")]
#[test]
fn an_evicted_config_is_not_overwritten_with_a_fresh_one() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    fs::write(moss_dir.join(".config.toml.icloud"), b"stub").unwrap();

    let result = save_comments_enabled(project_path, true);

    assert!(
        result.is_err(),
        "an unreadable config must abort the save, not start a new file"
    );
    assert!(
        !moss_dir.join("config.toml").exists(),
        "nothing may be written over an evicted config"
    );
}

#[test]
fn a_malformed_config_is_left_untouched_rather_than_replaced() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();
    let config = moss_dir.join("config.toml");
    // A half-synced file is not valid TOML. It is also not an empty config.
    fs::write(&config, "[services.analytics\nprovider = \"plaus").unwrap();

    let result = save_comments_enabled(project_path, true);

    assert!(result.is_err(), "a malformed config must not be rewritten");
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        "[services.analytics\nprovider = \"plaus",
        "the original bytes must survive untouched"
    );
}

#[test]
fn a_genuinely_absent_config_is_still_created() {
    // The guard above must not break first-run: with no file and no stub,
    // saving a setting still writes a new config.
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    save_comments_enabled(project_path, true)
    .expect("first-run save must succeed");

    let written = fs::read_to_string(temp_dir.path().join(".moss/config.toml")).unwrap();
    assert!(written.contains("enabled = true"));
}

/// The off switch must actually read as `false`. It is the only recourse a
/// user has when the emitted-text scan misses a reference and deletes a live
/// image, so a knob that silently failed to parse would leave
/// them with no lever at all.
#[test]
fn prune_orphaned_images_can_be_turned_off() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(
        moss.join("config.toml"),
        r#"
schema_version = 2
[build]
prune_orphaned_images = false
"#,
    )
    .unwrap();
    assert_eq!(
        get_build_prune_orphaned_images(tmp.path().to_str().unwrap()),
        Some(false)
    );
}

/// Unset is `None`, NOT `Some(false)` — the caller defaults it to on, so
/// conflating the two would silently disable pruning for every existing site.
#[test]
fn prune_orphaned_images_unset_is_none_not_false() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), "schema_version = 2\n").unwrap();
    assert_eq!(
        get_build_prune_orphaned_images(tmp.path().to_str().unwrap()),
        None
    );
}

// --- save_hook_config ---

#[test]
fn test_save_hook_config_creates_file_if_missing() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    // Create .moss directory
    let moss_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&moss_dir).unwrap();

    // Save a hook config
    let hook_config = crate::plugins::discovery::HookConfig {
        process: vec!["preprocessor".to_string()],
        deploy: Some("github".to_string()),
    };

    save_hook_config(project_path, &hook_config).unwrap();

    // Verify file was created and contains correct content
    let saved_config = crate::plugins::discovery::get_hook_config(project_path).unwrap();
    assert_eq!(saved_config.process, vec!["preprocessor"]);
    assert_eq!(saved_config.deploy, Some("github".to_string()));
}

#[test]
fn test_save_hook_config_preserves_other_sections() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap();

    // Create config with other sections
    let config_dir = temp_dir.path().join(".moss");
    fs::create_dir_all(&config_dir).unwrap();

    let config_content = r#"
[plugins.matters]
api_token = "secret"
auto_syndicate = true

[other_section]
key = "value"
        "#;
    fs::write(config_dir.join("config.toml"), config_content).unwrap();

    // Save hook config (no longer carries channel state)
    let hook_config = crate::plugins::discovery::HookConfig {
        process: vec!["pre".to_string()],
        ..Default::default()
    };

    save_hook_config(project_path, &hook_config).unwrap();

    // Verify other sections are preserved
    let saved_content = fs::read_to_string(config_dir.join("config.toml")).unwrap();
    assert!(saved_content.contains("[other_section]"));
    assert!(saved_content.contains("key = \"value\""));
    assert!(saved_content.contains("[plugins.matters]"));
}

// ============================================================================
// The watcher guard: a save that changes nothing writes nothing
// ============================================================================
//
// `.moss/config.toml` is watched, so a write to it IS a rebuild. Several
// writers run on paths that save a value the file already holds — a migration
// at build entry, a modal saving the state it just loaded — and an
// unconditional write there is a rebuild the user did not ask for, once per
// build, forever.
//
// These assert on the FILE (mtime, then bytes), not on the value: a value
// assertion passes identically with and without the guard, which is why the
// guard could sit in one writer for months while eight others lacked it.

/// A config a user might plausibly have, holding a value for every writer
/// exercised below.
const ALREADY_SET: &str = "\
schema_version = 5
environment = \"staging\"

[site]
search = true
math = false

[services.comments]
enabled = true

[editor]
attachment_folder = \"media\"
";

/// Stamp a fixed past mtime so the assertion is exact and clock-free: no
/// sleep, and no dependence on the filesystem's timestamp granularity.
fn stamp_and_read(path: &std::path::Path) -> (filetime::FileTime, String) {
    let stamp = filetime::FileTime::from_unix_time(1_600_000_000, 0);
    filetime::set_file_mtime(path, stamp).unwrap();
    (stamp, fs::read_to_string(path).unwrap())
}

fn project_with(config: &str) -> TempDir {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), config).unwrap();
    tmp
}

type Writer = Box<dyn Fn(&str) -> Result<(), String>>;

/// Each writer, saving exactly what `ALREADY_SET` already says.
fn no_op_saves() -> Vec<(&'static str, Writer)> {
    vec![
        (
            "save_site_bool",
            Box::new(|p: &str| save_site_bool(p, "search", true)) as Writer,
        ),
        (
            "save_comments_enabled",
            Box::new(|p: &str| save_comments_enabled(p, true)),
        ),
        (
            "save_editor_attachment_folder",
            Box::new(|p: &str| save_editor_attachment_folder(p, "media")),
        ),
        (
            "save_hook_config",
            Box::new(|p: &str| {
                save_hook_config(p, &crate::plugins::discovery::HookConfig::default())
            }),
        ),
    ]
}

#[test]
fn a_save_of_the_value_already_on_disk_does_not_touch_the_file() {
    for (name, write) in no_op_saves() {
        let tmp = project_with(ALREADY_SET);
        let path = tmp.path().to_str().unwrap();
        let config = tmp.path().join(".moss").join("config.toml");
        let (stamp, before) = stamp_and_read(&config);

        write(path).unwrap_or_else(|e| panic!("{name} failed: {e}"));

        let after_mtime = filetime::FileTime::from_last_modification_time(
            &fs::metadata(&config).unwrap(),
        );
        assert_eq!(
            after_mtime, stamp,
            "{name} rewrote config.toml although nothing changed — the watcher sees that as an edit and rebuilds"
        );
        assert_eq!(fs::read_to_string(&config).unwrap(), before, "{name} changed the bytes");
        assert!(
            !tmp.path().join(".moss").join("config.toml.tmp").exists(),
            "{name} left its temp file behind"
        );
    }
}

#[test]
fn a_save_that_does_change_the_value_still_writes() {
    // The control: without it, a writer that never writes at all would pass
    // the test above.
    let changing: Vec<(&str, Writer)> = vec![
        ("save_site_bool", Box::new(|p: &str| save_site_bool(p, "search", false))),
        (
            "save_comments_enabled",
            Box::new(|p: &str| save_comments_enabled(p, false)),
        ),
        (
            "save_editor_attachment_folder",
            Box::new(|p: &str| save_editor_attachment_folder(p, "attachments")),
        ),
    ];
    for (name, write) in changing {
        let tmp = project_with(ALREADY_SET);
        let path = tmp.path().to_str().unwrap();
        let config = tmp.path().join(".moss").join("config.toml");
        let (stamp, before) = stamp_and_read(&config);

        write(path).unwrap_or_else(|e| panic!("{name} failed: {e}"));

        let after_mtime = filetime::FileTime::from_last_modification_time(
            &fs::metadata(&config).unwrap(),
        );
        assert_ne!(after_mtime, stamp, "{name} skipped a write it had to make");
        assert_ne!(fs::read_to_string(&config).unwrap(), before, "{name} wrote nothing new");
    }
}

#[test]
fn re_saving_the_deployment_state_does_not_touch_state_toml() {
    // state.toml is not watched, but it shares the writer, and the same
    // no-op-save shape happens here (every publish re-saves the whole view).
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().to_str().unwrap();
    let mut config = DomainDeploymentConfig::default();
    config.site_id = Some("her-blog".to_string());
    save_domain_config(path, &config).unwrap();
    moss_build::vault::deployment_state::record_site_id(path, "her-blog").unwrap();
    update_domain_observation(path, |mut o| {
        o.dns_configured = true;
        o.checked_at = "2025-03-01T00:00:00Z".to_string();
        Some(o)
    })
    .unwrap();

    let state = tmp.path().join(".moss").join("state.toml");
    let (stamp, before) = stamp_and_read(&state);

    save_domain_config(path, &get_domain_config(path).unwrap()).unwrap();

    let after = filetime::FileTime::from_last_modification_time(&fs::metadata(&state).unwrap());
    assert_eq!(after, stamp, "re-saving the same deployment state rewrote state.toml");
    assert_eq!(fs::read_to_string(&state).unwrap(), before);
}

/// A user may hand-write `services = 5`. Before the writers were typed on a
/// table, this walk hit an `if let` with no `else`: the save reported success
/// and wrote nothing. It now says which key is in the way and leaves the
/// user's bytes alone.
#[test]
fn a_field_under_a_non_table_section_errors_and_writes_nothing() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    let path = moss.join("config.toml");
    let original = "services = 5\n";
    fs::write(&path, original).unwrap();

    let err = save_comments_enabled(tmp.path().to_str().unwrap(), true).unwrap_err();

    assert!(err.contains("services"), "got: {err}");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn email_reply_to_round_trips_and_blank_removes_it() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), "[members]\njoin = \"invite\"\n").unwrap();
    let path = tmp.path().to_str().unwrap();

    assert_eq!(get_email_reply_to(path).unwrap(), None);
    save_email_reply_to(path, " desk@harbor-mail.example ").unwrap();
    assert_eq!(get_email_reply_to(path).unwrap().as_deref(), Some("desk@harbor-mail.example"));

    save_email_reply_to(path, "").unwrap();
    assert_eq!(get_email_reply_to(path).unwrap(), None);
    let content = fs::read_to_string(moss.join("config.toml")).unwrap();
    assert!(content.contains("join = \"invite\"") && !content.contains("reply_to"), "{content}");

    fs::write(moss.join("config.toml"), "[members]\nreply_to = \"desk@harbor-mail.example\"\n").unwrap();
    save_email_reply_to(path, "  ").unwrap();
    assert!(!fs::read_to_string(moss.join("config.toml")).unwrap().contains("members"));
}

#[test]
fn email_reply_to_the_build_would_refuse_is_refused_and_the_file_is_untouched() {
    let tmp = TempDir::new().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    let original = "[members]\njoin = \"invite\"\n";
    fs::write(moss.join("config.toml"), original).unwrap();

    let err = save_email_reply_to(tmp.path().to_str().unwrap(), "a@b").unwrap_err();
    assert!(err.starts_with("[members] reply_to:"), "{err}");
    assert_eq!(fs::read_to_string(moss.join("config.toml")).unwrap(), original);
}

/// Start `saves` together on one folder, twenty times over, and hand each
/// folder's file to `kept`.
fn saved_at_once(original: &str, saves: &[&(dyn Fn(&str) + Sync)], kept: impl Fn(&toml::Table)) {
    for _ in 0..20 {
        let tmp = TempDir::new().unwrap();
        fs::create_dir_all(tmp.path().join(".moss")).unwrap();
        let config = tmp.path().join(".moss/config.toml");
        fs::write(&config, original).unwrap();
        let path = tmp.path().to_str().unwrap();
        let start = std::sync::Barrier::new(saves.len());
        std::thread::scope(|scope| {
            for save in saves {
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    save(path);
                });
            }
        });
        kept(&fs::read_to_string(&config).unwrap().parse().unwrap());
    }
}

#[test]
fn settings_saved_at_once_are_all_kept() {
    let hooks = crate::plugins::discovery::HookConfig { process: vec!["feeds".into()], deploy: None };
    saved_at_once(
        "schema_version = 6\n",
        &[
            &|p| save_comments_enabled(p, true).unwrap(),
            &|p| save_email_send_mode(p, EmailSendMode::All).unwrap(),
            &|p| save_email_reply_to(p, "desk@harbor-mail.org").unwrap(),
            &|p| save_editor_attachment_folder(p, "files").unwrap(),
            &|p| save_hook_config(p, &hooks).unwrap(),
        ],
        |t| {
            assert_eq!(t["services"]["comments"]["enabled"].as_bool(), Some(true), "{t}");
            assert_eq!(t["channels"]["email"]["send_mode"]["mode"].as_str(), Some("all"), "{t}");
            assert_eq!(t["members"]["reply_to"].as_str(), Some("desk@harbor-mail.org"), "{t}");
            assert_eq!(t["editor"]["attachment_folder"].as_str(), Some("files"), "{t}");
            assert_eq!(t["hooks"]["process"][0].as_str(), Some("feeds"), "{t}");
        },
    );
}

#[test]
fn channels_changed_while_a_setting_is_saved_keep_it() {
    saved_at_once(
        "schema_version = 6\n",
        &[
            &|p| {
                for _ in 0..20 {
                    let install = crate::plugins::plugin_config::install_builtin_channel_impl(p, "email", async { Ok(()) });
                    tauri::async_runtime::block_on(install).unwrap();
                    let remove = crate::plugins::plugin_config::uninstall_builtin_channel_impl(p, "email", async { Ok(()) });
                    tauri::async_runtime::block_on(remove).unwrap();
                }
            },
            // The one writer of this key: what it saved stays until it saves again.
            &|p| {
                for n in 0..20 {
                    save_editor_attachment_folder(p, &format!("files{n}")).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    let text = fs::read_to_string(Path::new(p).join(".moss/config.toml")).unwrap();
                    assert!(text.contains(&format!("\"files{n}\"")), "{text}");
                }
            },
        ],
        |t| assert_eq!(t["editor"]["attachment_folder"].as_str(), Some("files19"), "{t}"),
    );
}

#[test]
fn a_shape_saved_while_a_setting_is_saved_keeps_both() {
    saved_at_once(
        "schema_version = 4\n",
        &[
            &|p| crate::infra::config_migrations::persist_migration(p).unwrap(),
            &|p| save_site_str(p, "domain", "harbor-mail.org").unwrap(),
        ],
        |t| {
            assert_eq!(t["schema_version"].as_integer(), Some(6), "{t}");
            assert_eq!(t.get("site").and_then(|s| s["domain"].as_str()), Some("harbor-mail.org"), "{t}");
        },
    );
}
