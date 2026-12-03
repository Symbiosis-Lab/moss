//! Identity module for moss.
//!
//! Provides Nostr-style keypair management for user identity.
//! The keypair is used to sign requests to the server and
//! to identify the user across all moss services.
//!
//! # Architecture
//!
//! - **Keypair**: secp256k1 key pair (same as Nostr/Bitcoin)
//! - **Private key**: `.moss/identity-key` (hex-encoded, 0600 permissions)
//! - **Metadata**: `.moss/identity.json` (pubkey + email only)
//! - **Signing**: Signs requests with timestamp for server auth
//!
//! # Service Layer
//!
//! The `IdentityService` provides a high-level interface for identity management.
//! It is independent of any specific backend (Seta, Nostr, etc.) and can be
//! used by any service requiring user identity.

pub use moss_build::identity::keypair;
pub mod keyring;
pub use moss_build::identity::keystore;
pub mod commands;
pub use moss_build::identity::service;

// Re-export for domain module's MossSetaClient and integration tests
pub use keypair::Identity;
pub use service::IdentityService;

// Re-export for integration tests (tests/ directory)
#[allow(unused_imports)]
pub use keypair::IdentityError;
