//! Vault identity: the keypair vocabulary, the on-disk identity service, and
//! the file-based keystore. The OS keyring and the Tauri commands stay app-side
//! and re-export these. Request signing is no longer among them — it is seta's
//! wire format, and it moved to `seta::signing` in this crate.
pub mod folder_sign_in;
pub mod keypair;
pub mod keystore;
pub mod machine;
pub mod secrets;
pub mod service;
pub mod verify_email;

pub use keypair::Identity;
