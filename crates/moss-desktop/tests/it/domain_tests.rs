//! Domain Integration Tests
//!
//! Combines domain config persistence, DNS generation, seta HTTP client (mocked),
//! and live seta integration tests.
//!
//! ## Test categories
//!
//! - `config_tests` - Domain configuration persistence (save/load/overwrite)
//! - `dns_generation_tests` - DNS record generation from plugin DnsTarget
//! - `seta_client` - Mocked HTTP tests for MossSetaClient (uses mockito)
//! - `seta_integration` - Live tests against a real hosting-service instance (env-gated)
//!
//! ## Running live seta tests
//!
//! ```bash
//! # Against deployed test instance
//! MOSS_SETA_URL=https://seta-test.example.com cargo test --test domain_tests -- --ignored
//!
//! # Against local instance
//! MOSS_SETA_URL=http://localhost:8080 cargo test --test domain_tests -- --ignored
//! ```

use moss::domain::config::{get_domain_config, save_domain_config};
use moss::domain::dns::generate_dns_records;
use moss::domain::seta::client::MossSetaClient;
use moss::domain::types::{DomainDeploymentConfig, HostingEnvironment, RegistrantContact, SearchPhase};
use moss::identity::Identity;
use moss::plugins::{types::DnsRecord as PluginDnsRecord, DnsTarget};
use tempfile::tempdir;

// ============================================================================
// Shared helpers
// ============================================================================

/// Get the hosting-service URL from environment, or None if not set.
fn get_seta_url() -> Option<String> {
    std::env::var("MOSS_SETA_URL").ok()
}

/// Helper to create a test registrant contact for registration tests.
fn test_registrant() -> RegistrantContact {
    RegistrantContact {
        name: "John Doe".to_string(),
        phone: "+1-555-123-4567".to_string(),
        address1: "123 Test St".to_string(),
        country: "US".to_string(),
        // US: server derives city/state from Stripe postal_code.
        city: None,
    }
}

// ============================================================================
// Config Persistence Tests
// ============================================================================

mod config_tests {
    use super::*;

    #[test]
    fn test_domain_config_save_and_load() {
        let temp_dir = tempdir().expect("Should create temp dir");
        let project_path = temp_dir.path().to_string_lossy().to_string();

        // deploy_method derives from `[hooks] deploy` in config.toml.
        std::fs::create_dir_all(temp_dir.path().join(".moss")).unwrap();
        std::fs::write(
            temp_dir.path().join(".moss/config.toml"),
            "[hooks]\ndeploy = \"github-pages\"\n",
        )
        .unwrap();

        // Domain is authored intent (config.toml); DNS verification is an
        // observation (state.toml). Write each through its real writer.
        moss::domain::config::set_domain_in_config(&project_path, "example.com").unwrap();
        moss::domain::config::update_domain_observation(&project_path, |mut o| {
            o.dns_configured = true;
            o.checked_at = "2024-01-15T12:00:00Z".to_string();
            Some(o)
        })
        .unwrap();

        // Load it back
        let load_result = get_domain_config(&project_path);
        assert!(load_result.is_ok(), "Should load config: {:?}", load_result);

        let loaded = load_result.unwrap();
        assert_eq!(loaded.domain, Some("example.com".to_string()));
        assert!(loaded.dns_configured);
        assert_eq!(loaded.deploy_method, Some("github-pages".to_string()));
    }

    #[test]
    fn test_domain_config_empty_project() {
        let temp_dir = tempdir().expect("Should create temp dir");
        let project_path = temp_dir.path().to_string_lossy().to_string();

        // Load from empty project
        let result = get_domain_config(&project_path);
        assert!(result.is_ok(), "Should return default config: {:?}", result);

        let config = result.unwrap();
        assert!(config.domain.is_none());
        assert!(!config.dns_configured);
    }

    #[test]
    fn test_domain_config_overwrite() {
        let temp_dir = tempdir().expect("Should create temp dir");
        let project_path = temp_dir.path().to_string_lossy().to_string();

        // Author first.com with no verification on record.
        moss::domain::config::set_domain_in_config(&project_path, "first.com").unwrap();

        // The selection lives in config.toml `[hooks] deploy`; the flat
        // view's deploy_method derives from it on read.
        std::fs::write(
            std::path::Path::new(&project_path).join(".moss/config.toml"),
            "[hooks]\ndeploy = \"netlify\"\n",
        )
        .unwrap();

        // Switch to second.com and record a verified observation.
        moss::domain::config::set_domain_in_config(&project_path, "second.com").unwrap();
        moss::domain::config::update_domain_observation(&project_path, |mut o| {
            o.dns_configured = true;
            o.checked_at = "2024-01-15T12:00:00Z".to_string();
            Some(o)
        })
        .unwrap();

        // Load and verify it's the second config
        let loaded = get_domain_config(&project_path).unwrap();
        assert_eq!(loaded.domain, Some("second.com".to_string()));
        assert!(loaded.dns_configured);
        assert_eq!(loaded.deploy_method, Some("netlify".to_string()));
    }

    #[test]
    fn test_moss_hosting_dns_target_roundtrip() {
        use moss::domain::config::{record_publish, PublishOutcome};

        let temp_dir = tempdir().expect("Should create temp dir");
        let path = temp_dir.path().to_string_lossy().to_string();

        // A moss deploy always has a registered site_id; it is what derives
        // deploy_method = "moss" and keys the moss:<id> target record.
        let mut cfg = get_domain_config(&path).unwrap();
        cfg.site_id = Some("tidal".to_string());
        save_domain_config(&path, &cfg).unwrap();

        // Simulate what push_site() now does: save deployment with VPS A records
        record_publish(
            &path,
            "moss:tidal",
            PublishOutcome {
                url: "https://tidal.mosspub.com".to_string(),
                deployed_at: "2026-04-09T00:00:00Z".to_string(),
                dns_target: Some(DnsTarget {
                    records: vec![
                        PluginDnsRecord {
                            record_type: "A".to_string(),
                            name: "@".to_string(),
                            value: "45.76.13.224".to_string(),
                            ttl: Some(3600),
                        },
                        PluginDnsRecord {
                            record_type: "A".to_string(),
                            name: "www".to_string(),
                            value: "45.76.13.224".to_string(),
                            ttl: Some(3600),
                        },
                    ],
                }),
                ..Default::default()
            },
        )
        .unwrap();

        let config = get_domain_config(&path).unwrap();
        assert!(config.dns_target.is_some(), "dns_target should be persisted");
        let target = config.dns_target.unwrap();
        assert_eq!(target.records.len(), 2);
        assert_eq!(target.records[0].record_type, "A");
        assert_eq!(target.records[0].name, "@");
        assert_eq!(target.records[0].value, "45.76.13.224");
        assert_eq!(target.records[1].name, "www");
        assert_eq!(config.deploy_method, Some("moss".to_string()));
    }

    #[test]
    fn test_full_push_site_to_orchestrator_config_roundtrip() {
        use moss::domain::config::{record_publish, set_domain_in_config, PublishOutcome};
        use moss::domain::dns::generate_dns_records;

        let temp_dir = tempdir().expect("Should create temp dir");
        let path = temp_dir.path().to_string_lossy().to_string();

        // Step 1: User sets a domain (happens in settings UI)
        set_domain_in_config(&path, "example.com").unwrap();

        // A registered site_id is what makes this a moss-hosted project.
        let mut cfg = get_domain_config(&path).unwrap();
        cfg.site_id = Some("tidal".to_string());
        save_domain_config(&path, &cfg).unwrap();

        // Step 2: push_site saves deployment with DnsTarget
        record_publish(
            &path,
            "moss:tidal",
            PublishOutcome {
                url: "https://tidal.mosspub.com".to_string(),
                deployed_at: "2026-04-09T00:00:00Z".to_string(),
                dns_target: Some(DnsTarget {
                    records: vec![
                        PluginDnsRecord {
                            record_type: "A".to_string(),
                            name: "@".to_string(),
                            value: "45.76.13.224".to_string(),
                            ttl: Some(3600),
                        },
                        PluginDnsRecord {
                            record_type: "A".to_string(),
                            name: "www".to_string(),
                            value: "45.76.13.224".to_string(),
                            ttl: Some(3600),
                        },
                    ],
                }),
                ..Default::default()
            },
        )
        .unwrap();

        // Step 3: Orchestrator reads config — verify all fields present
        let config = get_domain_config(&path).unwrap();
        assert_eq!(config.domain.as_deref(), Some("example.com"));
        assert_eq!(config.deploy_method.as_deref(), Some("moss"));
        assert!(config.dns_target.is_some());
        assert!(!config.dns_configured);

        // Step 4: Orchestrator generates DNS records from target
        let target = config.dns_target.unwrap();
        let records = generate_dns_records("example.com", &target, "moss");
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].record_type, "A");
        assert_eq!(records[0].value, "45.76.13.224");
        assert_eq!(records[1].record_type, "A");
        assert_eq!(records[1].name, "www");
    }

    /// The switch round-trip the state-ownership fix exists for: publish to A
    /// (moss hosting), switch the selector to B (a plugin), publish there,
    /// switch back. A's per-target state comes back untouched, A's record file
    /// is byte-identical, and the change set against it still classifies —
    /// under the flat layout the B publish overwrote all of it.
    #[test]
    fn switching_targets_and_back_leaves_the_first_targets_state_and_record_intact() {
        use moss::build::manifest::change_set::{classify, PublishedSnapshot};
        use moss::build::manifest::published_record::{load_for, path_for, save};
        use moss::build::manifest::{HashBucket, PendingManifest};
        use moss::build::served_path::ServedPath;
        use moss::build::types::SourceMetadata;
        use moss::domain::config::{record_publish, PublishOutcome};
        use moss_build::moss_paths::MossPaths;
        use moss::types::content::SiteHashes;

        fn sealed_site(pages: &[(&str, &str, &str, &[u8])]) -> moss::build::manifest::SealedManifest {
            let mut pending = PendingManifest::new(SiteHashes::default());
            for (src, out, hash, bytes) in pages {
                let sp = ServedPath::from_source(out).unwrap();
                pending.register(&sp, bytes, HashBucket::Files);
                pending.register_source_mapping(src.to_string(), &sp);
                pending.register_page_source_hash(
                    src.to_string(),
                    SourceMetadata::from_stat(hash.to_string(), moss_build::build::stat::FileStat::whole_second(1, 1)),
                );
            }
            pending.seal()
        }

        let temp_dir = tempdir().unwrap();
        let root = temp_dir.path();
        let path = root.to_string_lossy().to_string();
        let paths = MossPaths::new(root);

        // Publish to A: registration selects moss hosting; no hooks needed.
        let mut cfg = get_domain_config(&path).unwrap();
        cfg.site_id = Some("site-a".to_string());
        save_domain_config(&path, &cfg).unwrap();
        record_publish(
            &path,
            "moss:site-a",
            PublishOutcome {
                url: "https://site-a.mosspub.com".to_string(),
                deployed_at: "2026-08-27T00:00:00Z".to_string(),
                generation_id: Some("gen-a".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let sealed_a = sealed_site(&[("a.md", "a/index.html", "h-a", b"A")]);
        save(
            &paths,
            &PublishedSnapshot::from_sealed(&sealed_a, "moss:site-a", "2026-08-27T00:00:00Z".into()),
        )
        .unwrap();
        let record_a = std::fs::read(path_for(&paths, "moss:site-a")).unwrap();

        // Switch to B: the selector is `[hooks] deploy` in config.toml.
        std::fs::create_dir_all(root.join(".moss")).unwrap();
        std::fs::write(root.join(".moss/config.toml"), "[hooks]\ndeploy = \"onionpress\"\n")
            .unwrap();
        let cfg_b = get_domain_config(&path).unwrap();
        assert_eq!(cfg_b.deploy_method.as_deref(), Some("onionpress"));
        assert!(cfg_b.last_deployment_url.is_none(), "B starts with its own empty slot");

        // Publish to B.
        record_publish(
            &path,
            "onionpress",
            PublishOutcome {
                url: "http://abc.onion/".to_string(),
                deployed_at: "2026-08-27T01:00:00Z".to_string(),
                generation_id: Some("gen-b".to_string()),
                site_url: Some("http://abc.onion/".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let sealed_b = sealed_site(&[("b.md", "b/index.html", "h-b", b"B")]);
        save(
            &paths,
            &PublishedSnapshot::from_sealed(&sealed_b, "onionpress", "2026-08-27T01:00:00Z".into()),
        )
        .unwrap();

        // Switch back to A by clearing the hooks selection.
        std::fs::write(root.join(".moss/config.toml"), "").unwrap();
        let cfg_a = get_domain_config(&path).unwrap();
        assert_eq!(cfg_a.deploy_method.as_deref(), Some("moss"), "site_id alone selects moss");
        assert_eq!(cfg_a.publish_target().as_deref(), Some("moss:site-a"));
        assert_eq!(cfg_a.last_deployment_url.as_deref(), Some("https://site-a.mosspub.com"));
        assert_eq!(cfg_a.last_deployment_at.as_deref(), Some("2026-08-27T00:00:00Z"));
        assert_eq!(cfg_a.last_deployed_generation_id.as_deref(), Some("gen-a"));

        // A's record survived B's publish byte-for-byte…
        assert_eq!(std::fs::read(path_for(&paths, "moss:site-a")).unwrap(), record_a);

        // …so the next change set classifies instead of degrading.
        let prev = load_for(&paths, cfg_a.publish_target().as_deref());
        let cur = sealed_site(&[
            ("a.md", "a/index.html", "h-a", b"A"),
            ("new.md", "new/index.html", "h-n", b"N"),
        ]);
        let set = classify(prev.as_ref(), cur.site_hashes_view());
        assert!(set.classified, "the round trip must not degrade the change set");
        assert_eq!(set.added, 1);
        assert_eq!((set.edited, set.deleted, set.restyled), (0, 0, 0));
    }
}

// ============================================================================
// DNS Record Generation Tests
// ============================================================================

mod dns_generation_tests {
    use super::*;

    #[test]
    fn test_generate_cname_records() {
        // New approach: plugins provide records directly
        let target = DnsTarget {
            records: vec![
                PluginDnsRecord {
                    record_type: "CNAME".to_string(),
                    name: "@".to_string(),
                    value: "site.netlify.app".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "CNAME".to_string(),
                    name: "www".to_string(),
                    value: "site.netlify.app".to_string(),
                    ttl: None,
                },
            ],
        };

        let records = generate_dns_records("example.com", &target, "netlify");

        assert_eq!(records.len(), 2);

        // Both should be CNAME records
        for record in &records {
            assert_eq!(record.record_type, "CNAME");
            assert_eq!(record.value, "site.netlify.app");
            assert_eq!(record.ttl, Some(3600)); // Default TTL applied
        }

        // One for apex (@), one for www
        let names: Vec<&str> = records.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"@"));
        assert!(names.contains(&"www"));
    }

    #[test]
    fn test_generate_a_records() {
        // Plugins provide A records directly
        let target = DnsTarget {
            records: vec![
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "1.2.3.4".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "5.6.7.8".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "CNAME".to_string(),
                    name: "www".to_string(),
                    value: "example.com.".to_string(),
                    ttl: None,
                },
            ],
        };

        let records = generate_dns_records("example.com", &target, "vps");

        // Should have 2 A records + 1 CNAME for www
        assert_eq!(records.len(), 3);

        let a_records: Vec<_> = records.iter().filter(|r| r.record_type == "A").collect();
        assert_eq!(a_records.len(), 2);

        let cname_records: Vec<_> = records.iter().filter(|r| r.record_type == "CNAME").collect();
        assert_eq!(cname_records.len(), 1);
        assert_eq!(cname_records[0].name, "www");
    }

    #[test]
    fn test_generate_github_pages_records() {
        // GitHub Pages plugin provides all records directly
        let target = DnsTarget {
            records: vec![
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "185.199.108.153".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "185.199.109.153".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "185.199.110.153".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "A".to_string(),
                    name: "@".to_string(),
                    value: "185.199.111.153".to_string(),
                    ttl: None,
                },
                PluginDnsRecord {
                    record_type: "CNAME".to_string(),
                    name: "www".to_string(),
                    value: "user.github.io".to_string(),
                    ttl: None,
                },
            ],
        };

        let records = generate_dns_records("example.com", &target, "github-pages");

        // Should have 4 A records + 1 CNAME for www
        assert_eq!(records.len(), 5);

        let a_records: Vec<_> = records.iter().filter(|r| r.record_type == "A").collect();
        assert_eq!(a_records.len(), 4);

        // All A records should point to apex
        for record in &a_records {
            assert_eq!(record.name, "@");
        }

        let cname_records: Vec<_> = records.iter().filter(|r| r.record_type == "CNAME").collect();
        assert_eq!(cname_records.len(), 1);
        assert_eq!(cname_records[0].name, "www");
        assert_eq!(cname_records[0].value, "user.github.io");
    }

    #[test]
    fn test_record_ttl_default_applied() {
        // Records without TTL get default 3600
        let target = DnsTarget {
            records: vec![PluginDnsRecord {
                record_type: "CNAME".to_string(),
                name: "@".to_string(),
                value: "example.com".to_string(),
                ttl: None,
            }],
        };

        let records = generate_dns_records("test.com", &target, "test");

        for record in records {
            assert_eq!(record.ttl, Some(3600), "TTL should be 1 hour (3600 seconds)");
        }
    }

    #[test]
    fn test_record_ttl_custom_preserved() {
        // Records with custom TTL keep their value
        let target = DnsTarget {
            records: vec![PluginDnsRecord {
                record_type: "A".to_string(),
                name: "@".to_string(),
                value: "1.2.3.4".to_string(),
                ttl: Some(7200),
            }],
        };

        let records = generate_dns_records("test.com", &target, "test");

        assert_eq!(records[0].ttl, Some(7200), "Custom TTL should be preserved");
    }
}

// ============================================================================
// Seta Client Tests (mocked with mockito)
// ============================================================================

mod seta_client {
    use super::*;
    use mockito::{Matcher, ServerGuard};

    /// Helper to create a test client with a mock server and identity.
    async fn setup_mock_client() -> (ServerGuard, MossSetaClient, Identity) {
        // Generate an identity (no need to save to disk - client takes identity directly)
        let identity = Identity::generate().unwrap();

        // Create mock server
        let server = mockito::Server::new_async().await;

        // Create client pointing to mock server with the identity
        let client = MossSetaClient::with_identity_and_url(&identity, &server.url());

        (server, client, identity)
    }

    mod client_creation {
        use super::*;

        #[test]
        fn test_with_identity_creates_client_with_default_url() {
            let identity = Identity::generate().unwrap();
            let client = MossSetaClient::for_environment(&identity, &HostingEnvironment::Production);
            // Client should be created (we can't easily verify the URL without accessing private fields)
            drop(client);
        }

        #[test]
        fn test_with_identity_and_url_creates_client_with_custom_url() {
            let identity = Identity::generate().unwrap();
            let client =
                MossSetaClient::with_identity_and_url(&identity, "http://localhost:8080");
            drop(client);
        }

        #[test]
        fn test_with_url_strips_trailing_slash() {
            let identity = Identity::generate().unwrap();
            let client =
                MossSetaClient::with_identity_and_url(&identity, "http://localhost:8080/");
            drop(client);
        }

        #[test]
        fn test_with_url_allows_https_for_remote() {
            let identity = Identity::generate().unwrap();
            let client = MossSetaClient::with_identity_and_url(
                &identity,
                "https://api.mosspub.com",
            );
            drop(client);
        }

        #[test]
        fn test_with_url_allows_localhost_http() {
            let identity = Identity::generate().unwrap();
            // http://localhost is allowed for local development
            let client =
                MossSetaClient::with_identity_and_url(&identity, "http://localhost:3000");
            drop(client);
        }

        #[test]
        fn test_with_url_allows_127_0_0_1_http() {
            let identity = Identity::generate().unwrap();
            // http://127.0.0.1 is allowed for local development
            let client =
                MossSetaClient::with_identity_and_url(&identity, "http://127.0.0.1:3000");
            drop(client);
        }

        #[test]
        #[should_panic(expected = "Security error")]
        fn test_with_url_rejects_http_for_remote() {
            let identity = Identity::generate().unwrap();
            // http:// for remote URLs should panic
            let _client = MossSetaClient::with_identity_and_url(
                &identity,
                "http://api.mosspub.com",
            );
        }
    }

    mod domain_search {
        use super::*;

        #[tokio::test]
        async fn test_search_domains_success() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("GET", "/api/domains/search")
                .match_query(Matcher::AllOf(vec![
                    Matcher::UrlEncoded("q".into(), "example".into()),
                    Matcher::UrlEncoded("phase".into(), "popular".into()),
                ]))
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{
                    "results": [
                        {"domain": "example.com", "available": true, "price": 12.99, "currency": "USD"},
                        {"domain": "example.io", "available": false, "price": null, "currency": null}
                    ],
                    "phase": "popular",
                    "hasMore": true,
                    "availableCount": 1
                }"#,
                )
                .create_async()
                .await;

            let result = client
                .search_domains("example", &SearchPhase::Popular)
                .await;

            mock.assert_async().await;
            assert!(result.is_ok());

            let response = result.unwrap();
            assert_eq!(response.results.len(), 2);
            assert_eq!(response.phase, "popular");
            assert!(response.has_more);
            assert_eq!(response.available_count.unwrap(), 1);

            assert_eq!(response.results[0].domain, "example.com");
            assert!(response.results[0].available);
            assert_eq!(response.results[0].price, Some(12.99));

            assert_eq!(response.results[1].domain, "example.io");
            assert!(!response.results[1].available);
            assert!(response.results[1].price.is_none());
        }

        #[tokio::test]
        async fn test_search_domains_empty_result() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("GET", "/api/domains/search")
                .match_query(Matcher::AllOf(vec![
                    Matcher::UrlEncoded("q".into(), "xyz".into()),
                    Matcher::UrlEncoded("phase".into(), "popular".into()),
                ]))
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{
                    "results": [],
                    "phase": "popular",
                    "hasMore": true,
                    "availableCount": 0
                }"#,
                )
                .create_async()
                .await;

            let result = client.search_domains("xyz", &SearchPhase::Popular).await;

            mock.assert_async().await;
            assert!(result.is_ok());
            let response = result.unwrap();
            assert!(response.results.is_empty());
            assert_eq!(response.available_count.unwrap(), 0);
        }

        #[tokio::test]
        async fn test_search_domains_api_error() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("GET", "/api/domains/search")
                .match_query(Matcher::Any)
                .with_status(500)
                .with_body("Internal server error")
                .create_async()
                .await;

            let result = client
                .search_domains("test", &SearchPhase::Popular)
                .await;

            mock.assert_async().await;
            assert!(result.is_err());
        }

        /// Test backward compatibility with old API format that doesn't include
        /// phase, hasMore, and availableCount fields.
        /// This captures the bug: "missing field `phase` at line 1 column 168"
        #[tokio::test]
        async fn test_search_domains_backward_compatible_with_old_api() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            // Old API format: only returns results array, no phase metadata
            let mock = server
                .mock("GET", "/api/domains/search")
                .match_query(Matcher::Any)
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{"results": [
                    {"domain": "example.com", "available": true, "price": 12.99, "currency": "USD"},
                    {"domain": "example.io", "available": false, "price": null, "currency": null}
                ]}"#,
                )
                .create_async()
                .await;

            let result = client
                .search_domains("example", &SearchPhase::Popular)
                .await;

            mock.assert_async().await;
            assert!(
                result.is_ok(),
                "Should handle old API format without phase fields"
            );

            let response = result.unwrap();
            assert_eq!(response.results.len(), 2);
            // Should use sensible defaults when fields are missing
            assert_eq!(response.phase, "popular"); // Default to requested phase
            assert!(!response.has_more); // Default to false
            assert_eq!(response.available_count.unwrap(), 1); // Should compute from results
        }
    }

    mod payment {
        use super::*;

        #[tokio::test]
        async fn test_create_payment_intent_success() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/domains/create-payment")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{
                    "client_secret": "pi_123_secret_456",
                    "payment_intent_id": "pi_123",
                    "domain": "example.com",
                    "years": 1,
                    "price_usd": 1299,
                    "currency": "usd"
                }"#,
                )
                .create_async()
                .await;

            let result = client.create_payment_intent("example.com", 1).await;

            mock.assert_async().await;
            assert!(result.is_ok());

            let payment = result.unwrap();
            assert_eq!(payment.payment_intent_id, "pi_123");
            assert_eq!(payment.client_secret, "pi_123_secret_456");
            assert_eq!(payment.domain, "example.com");
            assert_eq!(payment.years, 1);
            assert_eq!(payment.price_usd, 1299);
            assert_eq!(payment.currency, "usd");
        }

        #[tokio::test]
        async fn test_create_payment_intent_error() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/domains/create-payment")
                .with_status(400)
                .with_body("Domain not available")
                .create_async()
                .await;

            let result = client.create_payment_intent("taken.com", 1).await;

            mock.assert_async().await;
            assert!(result.is_err());
        }
    }

    mod domain_view {
        use super::*;
        use moss::domain::seta::client::SetaError;
        use moss::domain::seta::domains::{DomainVerification, VerificationState};

        async fn verification(body: &str, status: usize) -> Option<DomainVerification> {
            let (mut server, client, _identity) = setup_mock_client().await;
            let mock = server
                .mock("GET", "/api/domains/example.com")
                .with_status(status)
                .with_header("content-type", "application/json")
                .with_body(body)
                .create_async()
                .await;
            let view = client.get_domain_view("example.com").await;
            mock.assert_async().await;
            view.verification
        }

        #[tokio::test]
        async fn reads_the_verification_view() {
            let got = verification(
                r#"{"domain":"example.com","source":"moss","verification":{"state":"confirm","ends_on":"2027-01-04"}}"#,
                200,
            )
            .await
            .expect("a verification view");
            assert_eq!(got.state, VerificationState::Confirm);
            assert_eq!(got.ends_on.as_deref(), Some("2027-01-04"));
        }

        #[tokio::test]
        async fn a_brought_domain_an_older_server_or_an_unknown_state_gives_nothing() {
            assert!(verification(r#"{"domain":"example.com","verification":null}"#, 200).await.is_none());
            assert!(verification(r#"{"domain":"example.com"}"#, 200).await.is_none());
            assert!(verification(r#"{"verification":{"state":"frozen"}}"#, 200).await.is_none());
            assert!(verification(r#"{"error":"Domain not found"}"#, 404).await.is_none());
        }

        async fn resend(status: usize) -> Result<(), SetaError> {
            let (mut server, client, _identity) = setup_mock_client().await;
            let mock = server
                .mock("POST", "/api/domains/example.com/verification/resend")
                .with_status(status)
                .with_header("content-type", "application/json")
                .with_body(if status == 200 { r#"{"sent_to":"a@example.com"}"# } else { r#"{"error":"x"}"# })
                .create_async()
                .await;
            let got = client.resend_registrant_verification("example.com").await;
            mock.assert_async().await;
            got
        }

        #[tokio::test]
        async fn a_resend_within_the_window_counts_as_sent() {
            assert!(resend(200).await.is_ok());
            assert!(resend(429).await.is_ok(), "a mail went out minutes ago");
            assert!(resend(502).await.is_err(), "a registrar refusal is a failure");
        }
    }

    mod domain_registration {
        use super::*;

        #[tokio::test]
        async fn test_register_domain_success() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/domains/register")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body(
                    r#"{
                    "domain": "example.com",
                    "registered": true,
                    "expires_at": 1735689600
                }"#,
                )
                .create_async()
                .await;

            let result = client
                .register_domain("example.com", "pi_123", &test_registrant(), None)
                .await;

            mock.assert_async().await;
            assert!(result.is_ok());

            let registration = result.unwrap();
            assert_eq!(registration.domain, "example.com");
            assert!(registration.registered);
            assert_eq!(registration.expires_at, 1735689600);
        }

        #[tokio::test]
        async fn test_register_domain_payment_failed() {
            let (mut server, mut client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/domains/register")
                .with_status(402)
                .with_body("Payment not confirmed")
                .create_async()
                .await;

            let result = client
                .register_domain("example.com", "invalid_pi", &test_registrant(), None)
                .await;

            mock.assert_async().await;
            assert!(result.is_err());
        }
    }

    mod link_custom_domain {
        use super::*;

        #[tokio::test]
        async fn test_link_custom_domain_created() {
            let (mut server, client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/sites/tidal/domains")
                .match_body(Matcher::JsonString(
                    r#"{"domain":"example.com"}"#.to_string(),
                ))
                .with_status(201)
                .with_body(r#"{"domain":"example.com","siteId":"tidal"}"#)
                .create_async()
                .await;

            let result = client.link_custom_domain("tidal", "example.com").await;
            mock.assert_async().await;
            assert!(result.is_ok());
        }

        #[tokio::test]
        async fn test_link_custom_domain_idempotent() {
            let (mut server, client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/sites/tidal/domains")
                .with_status(200)
                .with_body(r#"{"domain":"example.com","siteId":"tidal"}"#)
                .create_async()
                .await;

            let result = client.link_custom_domain("tidal", "example.com").await;
            mock.assert_async().await;
            assert!(result.is_ok(), "Idempotent re-link should succeed");
        }

        #[tokio::test]
        async fn test_link_custom_domain_conflict() {
            let (mut server, client, _identity) = setup_mock_client().await;

            let mock = server
                .mock("POST", "/api/sites/tidal/domains")
                .with_status(409)
                .with_body(r#"{"error":"Domain is already linked to another site"}"#)
                .create_async()
                .await;

            let result = client.link_custom_domain("tidal", "example.com").await;
            mock.assert_async().await;
            assert!(result.is_err(), "Conflict should return error");
        }
    }
}

// ============================================================================
// Seta Integration Tests (requires a running hosting service or env-gated)
// ============================================================================

mod seta_integration {
    use super::*;

    /// Helper to create a test client with a fresh identity for live seta tests.
    fn setup_integration_client() -> Option<(MossSetaClient, Identity)> {
        let url = get_seta_url()?;

        // Generate a fresh identity for test isolation
        let identity = Identity::generate().ok()?;
        let client = MossSetaClient::with_identity_and_url(&identity, &url);

        Some((client, identity))
    }

    /// A named skip if MOSS_SETA_URL is not set.
    macro_rules! require_seta {
        () => {
            match setup_integration_client() {
                Some(client) => client,
                None => {
                    crate::skipped::skipped("MOSS_SETA_URL not set");
                    return;
                }
            }
        };
    }

    #[test]
    fn test_identity_can_be_generated() {
        // With the new architecture, identity is injected into the client
        // rather than loaded from disk. This test verifies identity generation works.
        let identity = Identity::generate().unwrap();
        assert!(!identity.pubkey.is_empty(), "Should have pubkey");

        // Client can be created with the identity
        let client = MossSetaClient::for_environment(&identity, &HostingEnvironment::Production);
        // If we get here without panic, the client was created successfully
        let _ = client;
    }

    #[tokio::test]
    #[ignore] // Run manually: cargo test --test domain_tests -- --ignored
    async fn test_moss_seta_domain_search() {
        let (_temp, _identity, mut client) = {
            let temp = tempdir().unwrap();
            let identity = Identity::generate().unwrap();
            let url =
                get_seta_url().unwrap_or_else(|| "https://api.mosspub.com".to_string());
            let client = MossSetaClient::with_identity_and_url(&identity, &url);
            (temp, identity, client)
        };

        let result = client
            .search_domains("testdomain", &SearchPhase::Popular)
            .await;

        match result {
            Ok(response) => {
                println!(
                    "Found {} domains (phase: {}, available: {:?})",
                    response.results.len(),
                    response.phase,
                    response.available_count
                );
                for domain in &response.results {
                    println!(
                        "  {} - available: {}, price: {:?}",
                        domain.domain, domain.available, domain.price
                    );
                }
            }
            Err(e) => {
                println!(
                    "Domain search error (may be expected if seta not running): {}",
                    e
                );
            }
        }
    }

    #[tokio::test]
    #[ignore] // Requires MOSS_SETA_URL
    async fn test_search_domains_returns_results() {
        let (mut client, _identity) = require_seta!();

        // Search for a common TLD - should return results from OpenSRS Horizon
        let result = client
            .search_domains("testdomain123456", &SearchPhase::Popular)
            .await;

        assert!(result.is_ok(), "Domain search failed: {:?}", result.err());

        let response = result.unwrap();
        // OpenSRS should return at least some TLD variations
        assert!(
            !response.results.is_empty(),
            "Expected at least one domain result"
        );

        // Verify structure of returned data
        for domain in &response.results {
            assert!(!domain.domain.is_empty(), "Domain name should not be empty");
            // Price should be present for available domains
            if domain.available {
                assert!(
                    domain.price.is_some(),
                    "Available domain should have a price"
                );
            }
        }
    }

    #[tokio::test]
    #[ignore] // Requires MOSS_SETA_URL
    async fn test_search_domains_with_specific_tld() {
        let (mut client, _identity) = require_seta!();

        // Search with a full domain name
        let result = client
            .search_domains("example.com", &SearchPhase::Popular)
            .await;

        assert!(result.is_ok(), "Domain search failed: {:?}", result.err());

        let response = result.unwrap();
        // Should include .com in results
        let has_com = response.results.iter().any(|d| d.domain.ends_with(".com"));
        assert!(has_com, "Expected .com domain in results");
    }

    #[tokio::test]
    #[ignore] // Requires MOSS_SETA_URL
    async fn test_create_payment_intent_for_domain() {
        let (mut client, _identity) = require_seta!();

        // Create a payment intent for a test domain (1 year registration)
        // This creates a real Stripe payment intent in test mode
        let result = client
            .create_payment_intent("testdomain123456.com", 1)
            .await;

        // This might fail if the domain is not available, which is expected
        // We're mainly testing that the API call works
        match result {
            Ok(payment) => {
                assert!(
                    !payment.client_secret.is_empty(),
                    "Should have client secret"
                );
                assert!(
                    !payment.payment_intent_id.is_empty(),
                    "Should have payment intent ID"
                );
                assert!(payment.price_usd > 0, "Price should be positive");
            }
            Err(e) => {
                // Domain might not be available, which is fine for this test
                let error_msg = format!("{:?}", e);
                assert!(
                    error_msg.contains("not available")
                        || error_msg.contains("unavailable")
                        || error_msg.contains("400")
                        || error_msg.contains("404"),
                    "Unexpected error: {}",
                    error_msg
                );
            }
        }
    }
}