//! Integration tests for the identity module.
//!
//! Tests keypair generation, signing, storage, and recovery.
//! Uses file-based key storage (v3 format).

use moss::identity::{Identity, IdentityError};
use tempfile::tempdir;

mod identity_generation {
    use super::*;

    #[test]
    fn test_generate_creates_valid_keypair() {
        let mut identity = Identity::generate().unwrap();

        // Check version (v3 = file-based)
        assert_eq!(identity.version, 3);

        // Check pubkey format (BIP-340 x-only: 32 bytes = 64 hex chars)
        assert_eq!(identity.pubkey.len(), 64);
        assert!(identity.pubkey.chars().all(|c| c.is_ascii_hexdigit()));

        // Signing key should be loaded (in memory from generate)
        assert!(identity.signing_key().is_ok());

        // Email should be None initially
        assert!(identity.email.is_none());
    }

    #[test]
    fn test_generate_produces_unique_keys() {
        let identity1 = Identity::generate().unwrap();
        let identity2 = Identity::generate().unwrap();

        // Each generation should produce different keys
        assert_ne!(identity1.pubkey, identity2.pubkey);
    }

    #[test]
    fn test_signing_key_extraction() {
        let mut identity = Identity::generate().unwrap();

        // Should be able to extract signing key for BIP-340 Schnorr signatures
        let signing_key = identity.signing_key();
        assert!(signing_key.is_ok());
    }
}

mod identity_persistence {
    use super::*;

    #[test]
    fn test_save_and_load_identity() {
        let temp = tempdir().unwrap();
        let mut identity = Identity::generate().unwrap();
        let original_pubkey = identity.pubkey.clone();
        let original_key_bytes = identity.signing_key().unwrap().to_bytes();

        // Save identity
        identity.save(temp.path()).unwrap();

        // Verify file was created
        let identity_path = temp.path().join(".moss").join("identity").join("public.json");
        assert!(identity_path.exists());

        // Verify key file was created
        let key_path = temp.path().join(".moss").join("identity").join("secret-key");
        assert!(key_path.exists());

        // Load identity
        let mut loaded = Identity::load(temp.path()).unwrap();

        // Verify fields match
        assert_eq!(loaded.version, 3);
        assert_eq!(loaded.pubkey, original_pubkey);
        assert_eq!(loaded.email, identity.email);
        assert_eq!(loaded.signing_key().unwrap().to_bytes(), original_key_bytes);
    }

    #[test]
    fn test_save_creates_moss_directory() {
        let temp = tempdir().unwrap();
        let identity = Identity::generate().unwrap();

        // .moss directory shouldn't exist yet
        assert!(!temp.path().join(".moss").exists());

        // Save identity
        identity.save(temp.path()).unwrap();

        // .moss directory should now exist
        assert!(temp.path().join(".moss").exists());
    }

    #[test]
    fn test_load_nonexistent_returns_error() {
        let temp = tempdir().unwrap();

        let result = Identity::load(temp.path());
        assert!(matches!(result, Err(IdentityError::NotFound(_))));
    }

    #[test]
    fn test_exists_returns_correct_status() {
        let temp = tempdir().unwrap();

        // Should not exist initially
        assert!(!Identity::exists(temp.path()));

        // Save identity
        let identity = Identity::generate().unwrap();
        identity.save(temp.path()).unwrap();

        // Should exist now
        assert!(Identity::exists(temp.path()));
    }

    #[test]
    fn test_save_with_email() {
        let temp = tempdir().unwrap();
        let mut identity = Identity::generate().unwrap();

        // Link email
        identity.link_email("test@example.com".to_string());

        // Save and reload
        identity.save(temp.path()).unwrap();
        let loaded = Identity::load(temp.path()).unwrap();

        // Email should be preserved
        assert_eq!(loaded.email, Some("test@example.com".to_string()));
    }

    #[test]
    fn test_no_privkey_in_saved_json() {
        let temp = tempdir().unwrap();
        let identity = Identity::generate().unwrap();
        identity.save(temp.path()).unwrap();

        // Read raw JSON and verify private key is not present
        let contents = std::fs::read_to_string(
            temp.path().join(".moss").join("identity").join("public.json"),
        )
        .unwrap();
        assert!(!contents.contains("privkey"));
        assert!(!contents.contains("private_key"));
        assert!(!contents.contains("signing_key"));
    }
}

mod identity_import_export {
    use super::*;

    #[test]
    fn test_export_private_key_format() {
        let identity = Identity::generate().unwrap();
        let exported = identity.export_private_key().unwrap();

        // Should have nsec: prefix
        assert!(exported.starts_with("nsec:"));

        // Rest should be hex
        let hex_part = exported.strip_prefix("nsec:").unwrap();
        assert_eq!(hex_part.len(), 64);
        assert!(hex_part.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_import_from_export() {
        let mut original = Identity::generate().unwrap();
        let original_key_bytes = original.signing_key().unwrap().to_bytes();
        let exported = original.export_private_key().unwrap();

        let mut imported = Identity::import(&exported).unwrap();

        // Keys should match
        assert_eq!(original.pubkey, imported.pubkey);
        assert_eq!(imported.signing_key().unwrap().to_bytes(), original_key_bytes);

        // Version should be current (v3)
        assert_eq!(imported.version, 3);

        // Email should be None for imported identity
        assert!(imported.email.is_none());
    }

    #[test]
    fn test_import_raw_hex() {
        let original = Identity::generate().unwrap();
        let exported = original.export_private_key().unwrap();
        let hex_key = exported.strip_prefix("nsec:").unwrap();

        // Import using raw hex (no nsec: prefix)
        let imported = Identity::import(hex_key).unwrap();

        // Keys should match
        assert_eq!(original.pubkey, imported.pubkey);
    }

    #[test]
    fn test_import_invalid_hex_fails() {
        let result = Identity::import("not-valid-hex");
        assert!(matches!(result, Err(IdentityError::InvalidPrivateKey)));
    }

    #[test]
    fn test_import_wrong_length_fails() {
        let result = Identity::import("abcd1234"); // Too short
        assert!(matches!(result, Err(IdentityError::InvalidPrivateKey)));
    }
}

mod email_linking {
    use super::*;

    #[test]
    fn test_link_email() {
        let mut identity = Identity::generate().unwrap();

        // Initially no email
        assert!(identity.email.is_none());

        // Link email
        identity.link_email("user@example.com".to_string());

        // Email should be set
        assert_eq!(identity.email, Some("user@example.com".to_string()));
    }

    #[test]
    fn test_link_email_can_be_updated() {
        let mut identity = Identity::generate().unwrap();

        identity.link_email("first@example.com".to_string());
        assert_eq!(identity.email, Some("first@example.com".to_string()));

        identity.link_email("second@example.com".to_string());
        assert_eq!(identity.email, Some("second@example.com".to_string()));
    }
}
