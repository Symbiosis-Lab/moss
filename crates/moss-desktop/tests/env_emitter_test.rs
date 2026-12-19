//! Environment-aware emitter tests.
//!
//! Verifies that the subscribe form action URL and Artalk server URL
//! honor the project's configured `environment` field in `.moss/config.toml`
//! rather than hardcoding `https://api.mosspub.com`.
//!
//! ## Running
//! ```bash
//! cargo test -p moss-desktop --test env_emitter_test
//! ```

use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
};

static ENV_MUTEX: Mutex<()> = Mutex::new(());
const OVERRIDES: [&str; 2] = ["MOSS_ENV", "MOSS_SETA_URL"];

/// The two tests share a binary, so serialize config/default policy checks and
/// restore inherited overrides even when an assertion panics.
struct ConfigEnvironment {
    previous: [Option<OsString>; 2],
    _lock: MutexGuard<'static, ()>,
}

impl ConfigEnvironment {
    fn isolate() -> Self {
        let lock = ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let previous = OVERRIDES.map(std::env::var_os);
        for key in OVERRIDES {
            std::env::remove_var(key);
        }
        Self {
            previous,
            _lock: lock,
        }
    }
}

impl Drop for ConfigEnvironment {
    fn drop(&mut self) {
        for (key, previous) in OVERRIDES.into_iter().zip(&self.previous) {
            match previous {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

/// Exercise environment-resolved rendering without spawning the full build's
/// comment synchronization against the literal production endpoint under test.
fn render_native_slots(dir: &Path) -> String {
    use moss_build::build::{
        features::{generate_native_slots, ArticleInfo},
        site_config,
        types::ParsedDocument,
    };
    let project_path = dir.to_str().expect("test path is UTF-8");
    let services = site_config::get_services_config(project_path).expect("read services");
    let deploy = site_config::get_domain_config(project_path).expect("read deployment");
    let domain = deploy.domain.clone();
    let url_path = "blog/post/index.html";
    let articles = HashMap::from([(
        "test-uid".into(),
        ArticleInfo {
            url_path: url_path.into(),
            title: "Test Post".into(),
            uid: "test-uid".into(),
            review_of: None,
            rating: None,
            cover: None,
            comments: None,
            lang: None,
        },
    )]);
    let mut page = ParsedDocument::default();
    page.url_path = url_path.into();
    page.uid = Some("test-uid".into());
    let pages = [page];
    let email_installed = moss_build::plugins::discovery::get_channels_config(project_path)
        .expect("read channels")
        .is_installed("email");
    let slots = generate_native_slots(
        &services,
        project_path,
        email_installed,
        moss_build::build::features::comment::MATTERS_DOMAIN_FALLBACK,
        &articles,
        &pages,
        "en",
        domain.as_deref(),
        &deploy,
        false,
        None,
        None,
        None,
    );
    ["head-end", "after-article", "footer-end"]
        .into_iter()
        .map(|slot| slots.get_html(slot, url_path).unwrap_or_default())
        .collect()
}

/// Set up a minimal staging project: state.toml (deploy_method=moss, site_id),
/// config.toml (environment=staging, email installed, comments enabled).
fn setup_staging_project(dir: &std::path::Path) {
    fs::create_dir_all(dir.join(".moss")).unwrap();

    // Deployment config: moss-hosted with a site_id and domain so the comments
    // server URL is derived from the environment (not the inactive-form path).
    fs::write(
        dir.join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "staging-site"
"#,
    )
    .unwrap();

    // Environment: staging. Enable comments (via [services.comments]) so
    // Artalk URLs are emitted. Enable email channel so the subscribe form
    // is emitted.
    fs::write(
        dir.join(".moss/config.toml"),
        r#"environment = "staging"

[site]
domain = "staging-site.staging.mosspub.com"

[channels.email]
provider = "moss"

[services.comments]
provider = "artalk"
"#,
    )
    .unwrap();
}

// =========================================================================
// Test: generate_native_slots emits staging URLs for subscribe + Artalk
// =========================================================================

#[test]
fn staging_env_emits_staging_urls_in_native_slots() {
    let _environment = ConfigEnvironment::isolate();
    let test_dir = tempfile::Builder::new()
        .prefix("moss_env_emitter_")
        .tempdir()
        .expect("create test dir");

    setup_staging_project(test_dir.path());

    let all_html = render_native_slots(test_dir.path());

    // --- Subscribe form: action must point at staging, not production. ---
    assert!(
        all_html.contains("action=\"https://staging.mosspub.com/sites/staging-site/subscribe\""),
        "subscribe form action must reference the configured staging endpoint. \
         HTML snippet: {}",
        &all_html[..all_html.len().min(2000)]
    );

    assert!(
        !all_html.contains("action=\"https://api.mosspub.com/sites"),
        "subscribe form action must NOT hardcode api.mosspub.com in a staging build. \
         HTML snippet: {}",
        &all_html[..all_html.len().min(2000)]
    );

    // --- Artalk server: comments form must point at the env-isolated staging backend. ---
    // A staging build wires comments to staging.mosspub.com/comments (its own Artalk
    // container + Caddy route, provisioned separately) — NOT the production backend.
    // This is what stops staging test traffic from polluting the production comment DB.
    assert!(
        all_html.contains("data-server-url=\"https://staging.mosspub.com/comments\""),
        "Artalk comment form must carry data-server-url pointing at staging.mosspub.com/comments \
         (env-isolated staging Artalk). HTML snippet: {}",
        &all_html[..all_html.len().min(2000)]
    );

    assert!(
        !all_html.contains("data-server-url=\"https://api.mosspub.com/comments\""),
        "staging build must NOT point comments at the production api.mosspub.com/comments backend. \
         HTML snippet: {}",
        &all_html[..all_html.len().min(2000)]
    );
}

// =========================================================================
// Test: production build still uses api.mosspub.com
// =========================================================================

#[test]
fn production_env_emits_production_urls_in_native_slots() {
    let _environment = ConfigEnvironment::isolate();
    let test_dir = tempfile::Builder::new()
        .prefix("moss_env_emitter_prod_")
        .tempdir()
        .expect("create test dir");

    fs::create_dir_all(test_dir.path().join(".moss")).unwrap();
    fs::write(
        test_dir.path().join(".moss/state.toml"),
        r#"[deployment]
deploy_method = "moss"
site_id = "prod-site"
"#,
    )
    .unwrap();
    // No environment field → defaults to production.
    fs::write(
        test_dir.path().join(".moss/config.toml"),
        r#"[site]
domain = "prod-site.mosspub.com"

[channels.email]
provider = "moss"

[services.comments]
provider = "artalk"
"#,
    )
    .unwrap();

    let all_html = render_native_slots(test_dir.path());

    // Subscribe form → production URL.
    assert!(
        all_html.contains("action=\"https://api.mosspub.com/sites/prod-site/subscribe\""),
        "subscribe form must point at api.mosspub.com in a production build. \
         HTML: {}",
        &all_html[..all_html.len().min(2000)]
    );

    // Artalk → production URL via data-server-url attribute.
    assert!(
        all_html.contains("data-server-url=\"https://api.mosspub.com/comments\""),
        "Artalk comment form must carry data-server-url pointing at api.mosspub.com/comments \
         in a production build. HTML: {}",
        &all_html[..all_html.len().min(2000)]
    );
}
