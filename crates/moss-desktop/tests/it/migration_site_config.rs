//! End-to-end test: a legacy config (v0 shape) migrates
//! correctly via the real file-loading path, and services v2 readers
//! see the migrated values.

use std::fs;
use tempfile::tempdir;

const LEGACY_CONFIG: &str = r#"
[analytics]
script = "https://stats.example/count"

[comments]
server_url = "https://api.moss.host/comments"

[email]
api_key = "00000000-0000-4000-8000-000000000000"

[features]
comments = true
rss = true
subscribe = true

[hooks]
syndicate = ["email", "matters"]

[site]
lang = "zh-hans"
"#;

#[test]
fn legacy_config_migrates_and_reads_through_services_v2() {
    let tmp = tempdir().unwrap();
    let moss = tmp.path().join(".moss");
    fs::create_dir_all(&moss).unwrap();
    fs::write(moss.join("config.toml"), LEGACY_CONFIG).unwrap();

    // Through the real file path — the explicit save: read, migrate, back up, save — not a
    // hand-rolled re-serialization, so this covers the writer too.
    moss::infra::config_migrations::persist_migration(tmp.path().to_str().unwrap())
        .unwrap();

    // Now read through the services v2 API.
    let cfg = moss::domain::config::get_services_config(
        tmp.path().to_str().unwrap(),
    )
    .unwrap();
    let analytics = cfg.analytics.as_ref().unwrap();
    assert_eq!(
        analytics.script.as_deref(),
        Some("https://stats.example/count")
    );
    assert_eq!(analytics.common.provider.as_deref(), Some("goatcounter"));

    let comments = cfg.comments.as_ref().unwrap();
    // v3_to_v4: provider is dropped (always Artalk; no longer stored);
    // moss-operated server_url (api.moss.host, retired) is stripped.
    assert!(comments.common.provider.is_none(), "provider dropped by v3_to_v4");
    assert!(
        comments.server_url.is_none(),
        "moss-operated server_url stripped by v3_to_v4"
    );

    let email = cfg.email.as_ref().unwrap();
    // A provider there would choose nothing: the newsletter's is [channels.email] provider.
    assert_eq!(email.common.provider, None);
    assert_eq!(
        email.api_key.as_deref(),
        Some("00000000-0000-4000-8000-000000000000")
    );

    // rss_footer defaults to true per legacy features.rss = true.
    let rss = moss::domain::config::get_site_rss_footer(
        tmp.path().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(rss, Some(true));
}
