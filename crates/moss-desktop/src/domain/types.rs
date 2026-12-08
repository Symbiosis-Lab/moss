//! Domain Types
//!
//! Data structures for domain management operations.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;

// Lives in `moss_build::config::environment`;
// re-exported so `domain::types::HostingEnvironment` paths stay valid.
pub use moss_build::config::environment::HostingEnvironment;

// The seta wire shapes live with the client itself; they are
// re-exported here so `domain::types::…` paths and the specta bindings that
// name them keep resolving.
pub use moss_build::seta::domains::{
    BillingAddress, ChargeSavedResult, DomainAvailabilityResult, DomainSuggestResponse,
    DomainSuggestion, RegistrantContact, SearchPhase, SubscriptionStatus,
};

/// Domain search result from availability lookup
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct DomainSearchResult {
    /// The full domain name (e.g., "example.com")
    pub domain: String,
    /// Whether the domain is available for registration
    pub available: bool,
    /// Price in USD (if available)
    pub price: Option<f64>,
    /// Pricing period (e.g., "yr" for yearly)
    pub currency: Option<String>,
    /// Whether this is a premium domain
    pub premium: bool,
}



/// Domain search response with phase metadata
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct DomainSearchResponse {
    /// Search results
    pub results: Vec<DomainSearchResult>,
    /// Current search phase
    #[serde(default)]
    pub phase: SearchPhase,
    /// Whether more results are available (can search extended TLDs)
    #[serde(default)]
    pub has_more: bool,
    /// Count of available domains in results
    #[serde(default)]
    pub available_count: u32,
}



/// User's owned domain
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct OwnedDomain {
    /// The full domain name
    pub domain: String,
    /// When the domain was purchased (ISO 8601)
    pub purchased_at: String,
    /// When the domain expires (ISO 8601)
    pub expires_at: String,
    /// Whether DNS is configured and active
    pub dns_configured: bool,
    /// Whether auto-renewal is enabled
    pub auto_renew: bool,
    /// Domain status: active, expiring, expired, redemption
    #[serde(default = "default_status")]
    pub status: String,
}

fn default_status() -> String {
    "active".to_string()
}


/// Payment method type
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
#[serde(rename_all = "lowercase")]
pub enum PaymentMethod {
    Card,
    Erc20,
    Bitcoin,
}

/// Domain purchase request
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct DomainPurchaseRequest {
    /// Domain to purchase
    pub domain: String,
    /// Number of years to register
    pub years: u8,
    /// Payment method to use
    pub payment_method: PaymentMethod,
    /// Registrant contact information
    pub contact: Option<RegistrantContact>,
    /// Enable WHOIS privacy
    pub whois_privacy: bool,
}


/// Payment intent returned after initiating purchase
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct PaymentIntent {
    /// Unique payment ID
    pub id: String,
    /// Domain being purchased
    pub domain: String,
    /// Total amount
    pub amount: f64,
    /// Currency code (USD)
    pub currency: String,
    /// Stripe client secret (for card payments)
    pub stripe_client_secret: Option<String>,
    /// Crypto payment addresses (for ERC20/BTC)
    pub crypto_addresses: Option<CryptoAddresses>,
    /// Registrar wholesale cost in cents (for transparent price breakdown)
    pub registrar_cost_cents: Option<i32>,
    /// Card processing fee in cents (for transparent price breakdown)
    pub card_processing_cents: Option<i32>,
    /// ISO 3166-1 alpha-2 country hint from CF-IPCountry, used by the
    /// widget to default the country dropdown. None when the header is
    /// missing, XX, or the Tor pseudo-country.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country_hint: Option<String>,
}

/// Cryptocurrency payment addresses
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct CryptoAddresses {
    /// USDC address (ERC20)
    pub usdc: Option<String>,
    /// USDT address (ERC20)
    pub usdt: Option<String>,
    /// DAI address (ERC20)
    pub dai: Option<String>,
    /// Bitcoin address
    pub btc: Option<String>,
    /// BTC amount required
    pub btc_amount: Option<f64>,
}

/// Domain purchase result
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DomainPurchaseResult {
    /// Purchase completed successfully
    Success {
        domain: String,
        expires_at: String,
        verification_email_sent: bool,
    },
    /// Payment received, processing
    PaymentPending {
        payment_id: String,
        message: String,
    },
    /// Purchase failed
    Error {
        error: String,
        error_type: DomainErrorType,
        /// Whether the payment was automatically refunded.
        ///
        /// Only set for post-capture failures (rare, belt-and-suspenders).
        /// Under manual capture, most OpenSRS failures happen
        /// pre-capture and produce `canceled=true` instead — no charge ever
        /// appears on the customer's statement.
        #[serde(default)]
        refunded: bool,
        /// Whether the PaymentIntent authorization was canceled before any
        /// charge was made. Produced by pre-capture failures (the backend's
        /// manual-capture flow). Mutually exclusive with `refunded` in
        /// practice — the money-state suffix logic on the server guarantees
        /// at most one is true.
        #[serde(default)]
        canceled: bool,
    },
}

/// Domain operation error types
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
#[serde(rename_all = "snake_case")]
pub enum DomainErrorType {
    /// Domain is not available
    DomainUnavailable,
    /// Payment processing failed
    PaymentFailed,
    /// Registration with registrar failed
    RegistrationFailed,
    /// DNS configuration failed
    DnsConfigFailed,
    /// Input validation error
    ValidationError,
    /// Network/API error
    NetworkError,
}



/// Stored payment method
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct StoredPaymentMethod {
    /// Stripe payment_method ID (required to charge the card off-session).
    pub id: String,
    /// Last 4 digits of card
    pub last4: String,
    /// Card brand (visa, mastercard, etc.)
    pub brand: String,
    /// Expiry month
    pub exp_month: u8,
    /// Expiry year
    pub exp_year: u16,
}



// Lives in `moss_build::config::deployment`;
// re-exported so `domain::types::DomainDeploymentConfig` paths stay valid.
pub use moss_build::config::deployment::DomainDeploymentConfig;

/// Deployment status response
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct DeploymentStatus {
    /// Whether a deployment has been recorded
    pub has_deployment: bool,
    /// URL of the deployment (if exists)
    pub url: Option<String>,
    /// Timestamp of deployment (ISO 8601, if exists)
    pub deployed_at: Option<String>,
    /// DNS target information (if exists)
    pub dns_target: Option<crate::plugins::types::DnsTarget>,
    /// Plugin-provided deployment metadata (e.g., repo_url, platform-specific info)
    #[serde(default)]
    pub metadata: Option<HashMap<String, String>>,
    /// Every way to reach the site, from the active target's last publish.
    /// Standing facts, not news: the deploy tab lists them whenever it is
    /// open, long after the toast that first announced them.
    #[serde(default)]
    pub addresses: Vec<crate::plugins::types::DeployAddress>,
}

/// Result of the `ensure_domain_ready` idempotent orchestrator.
///
/// Describes the current state of domain + DNS readiness for a project.
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DomainReadyResult {
    /// No domain is configured for this project.
    NoDomain,
    /// Domain is set but no deployment (and thus no DNS target) exists yet.
    NeedsDeployment { domain: String },
    /// The user's identity has no verified email — required for DNS operations.
    NeedsEmailVerification { domain: String },
    /// DNS records were just configured (they were missing/stale).
    DnsConfigured { domain: String },
    /// DNS records already match the expected configuration.
    Ready { domain: String },
    /// DNS configuration was attempted but failed.
    DnsConfigFailed { domain: String, error: String },
    /// DNS is configured and platform is set up, but site has not responded to HTTP polling yet.
    /// The domain should become available within a few minutes.
    DnsPropagating { domain: String },
}

/// Result of DNS configuration operation
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct ConfigureResult {
    /// Whether the configuration succeeded
    pub success: bool,
    /// Error message if configuration failed
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// moss hosting identifies a site by `site_id`; `site_url` is cleared on a
    /// moss deploy precisely so it cannot answer here.
    #[test]
    fn a_moss_hosted_project_is_targeted_by_its_site_id() {
        let config = DomainDeploymentConfig {
            deploy_method: Some("moss".into()),
            site_id: Some("her-blog".into()),
            ..Default::default()
        };

        assert_eq!(config.publish_target().as_deref(), Some("moss:her-blog"));
    }

    /// A plugin deploy is targeted by its method alone — the slot is stable
    /// across the URL the plugin mints per publish (an onion re-key must not
    /// orphan the record). A stale site_id from an earlier moss publish must
    /// not win while hooks select the plugin.
    #[test]
    fn a_plugin_deployed_project_is_targeted_by_its_method() {
        let config = DomainDeploymentConfig {
            deploy_method: Some("onionpress".into()),
            site_url: Some("http://abc.onion/".into()),
            site_id: Some("her-blog".into()),
            ..Default::default()
        };

        assert_eq!(config.publish_target().as_deref(), Some("onionpress"));
    }

    /// Half a target is not a target: guessing the missing half would select
    /// another site's record, so the caller degrades to an unclassified change
    /// set instead. A site_id alone, though, IS a whole target — registration
    /// implies moss hosting, so the method derives.
    #[test]
    fn a_config_naming_no_method_or_no_id_has_no_target() {
        assert_eq!(DomainDeploymentConfig::default().publish_target(), None);
        assert_eq!(
            DomainDeploymentConfig { deploy_method: Some("moss".into()), ..Default::default() }
                .publish_target(),
            None,
            "a method with no site_id names no site"
        );
        assert_eq!(
            DomainDeploymentConfig {
                site_id: Some("her-blog".into()),
                ..Default::default()
            }
            .publish_target()
            .as_deref(),
            Some("moss:her-blog"),
            "a registered site with no hooks selection is moss-hosted"
        );
    }

    /// Test that PaymentMethod deserializes from lowercase strings.
    /// This test catches the common bug where frontend sends PascalCase
    /// (e.g., "Card") but Rust expects lowercase (e.g., "card").
    #[test]
    fn test_payment_method_deserializes_from_lowercase() {
        // These are the values the frontend should send
        let card: PaymentMethod = serde_json::from_str(r#""card""#).unwrap();
        let erc20: PaymentMethod = serde_json::from_str(r#""erc20""#).unwrap();
        let bitcoin: PaymentMethod = serde_json::from_str(r#""bitcoin""#).unwrap();

        assert!(matches!(card, PaymentMethod::Card));
        assert!(matches!(erc20, PaymentMethod::Erc20));
        assert!(matches!(bitcoin, PaymentMethod::Bitcoin));
    }

    /// Test that PaymentMethod serializes to lowercase strings.
    /// This ensures the TypeScript bindings generated by tauri-specta are correct.
    #[test]
    fn test_payment_method_serializes_to_lowercase() {
        assert_eq!(serde_json::to_string(&PaymentMethod::Card).unwrap(), r#""card""#);
        assert_eq!(serde_json::to_string(&PaymentMethod::Erc20).unwrap(), r#""erc20""#);
        assert_eq!(serde_json::to_string(&PaymentMethod::Bitcoin).unwrap(), r#""bitcoin""#);
    }

    /// Test that PascalCase values are rejected (would indicate a frontend bug).
    /// This documents the expected behavior and catches accidental changes.
    #[test]
    fn test_payment_method_rejects_pascal_case() {
        // These are the WRONG values - frontend bug would send these
        assert!(serde_json::from_str::<PaymentMethod>(r#""Card""#).is_err());
        assert!(serde_json::from_str::<PaymentMethod>(r#""Erc20""#).is_err());
        assert!(serde_json::from_str::<PaymentMethod>(r#""Bitcoin""#).is_err());
    }

    /// Test DomainPurchaseRequest deserialization with payment_method.
    /// This is the actual request structure sent from the frontend.
    #[test]
    fn test_domain_purchase_request_deserializes() {
        let json = r#"{
            "domain": "example.com",
            "years": 1,
            "payment_method": "card",
            "contact": null,
            "whois_privacy": true
        }"#;

        let request: DomainPurchaseRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.domain, "example.com");
        assert!(matches!(request.payment_method, PaymentMethod::Card));
    }

    /// Existing TOML configs (before site_id was added) should still
    /// deserialize successfully with site_id defaulting to None.
    #[test]
    fn test_config_without_site_id_deserializes() {
        let toml_str = r#"
            dns_configured = false
        "#;
        let config: DomainDeploymentConfig = toml::from_str(toml_str).unwrap();
        assert!(config.site_id.is_none());
        assert!(!config.dns_configured);
    }

    /// Round-trip: TOML with site_id serializes and deserializes correctly.
    #[test]
    fn test_config_with_site_id_roundtrip() {
        let mut config = DomainDeploymentConfig::default();
        config.site_id = Some("her-blog".to_string());

        let toml_str = toml::to_string(&config).unwrap();
        let parsed: DomainDeploymentConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.site_id, Some("her-blog".to_string()));
    }

    /// `last_verified_generation` is additive: configs written before it
    /// existed deserialize to None (their deployments simply resume
    /// verification), and a recorded verdict round-trips through TOML.
    #[test]
    fn last_verified_generation_defaults_and_roundtrips() {
        let old: DomainDeploymentConfig = toml::from_str("dns_configured = false").unwrap();
        assert!(old.last_verified_generation.is_none());

        let mut config = DomainDeploymentConfig::default();
        config.last_verified_generation = Some("moss-1755300000".to_string());
        let parsed: DomainDeploymentConfig =
            toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(parsed.last_verified_generation.as_deref(), Some("moss-1755300000"));
    }

    #[test]
    fn comments_server_url_is_per_env() {
        // Each env has its own Artalk instance so comment testing never
        // touches production data. Local/dev uses staging, never production.
        assert_eq!(
            HostingEnvironment::Production.comments_server_url(),
            "https://api.mosspub.com/comments"
        );
        assert_eq!(
            HostingEnvironment::Staging.comments_server_url(),
            "https://staging.mosspub.com/comments"
        );
        assert_eq!(
            HostingEnvironment::Local.comments_server_url(),
            "https://staging.mosspub.com/comments"
        );
    }
}
