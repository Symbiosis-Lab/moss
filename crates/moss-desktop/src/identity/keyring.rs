//! The keyring: one key, several schemes.
//!
//! moss holds one secp256k1 identity key. Several protocols want signatures
//! from it under different signature algorithms and public-key encodings —
//! Nostr/seta use BIP-340 Schnorr over an x-only pubkey; IPNS (libp2p
//! `KeyType=2`) uses ECDSA-SHA256 over a compressed-SEC1 pubkey. Both are the
//! same scalar `d` and the same point `P = d·G`.
//!
//! # INVARIANT: even-Y canonicalization
//!
//! BIP-340 negates the scalar when `P` has odd Y, so the Schnorr view of a raw
//! scalar can be `-d` while the ECDSA view is `d`. The Nostr pubkey is x-only
//! and cannot see that difference; a compressed-SEC1 pubkey carries a parity
//! byte and can. An IPNS name embeds the compressed key verbatim, so a
//! non-canonicalized scalar would yield **two different permanent names from
//! one key file**, silently (Nostr and seta auth keep working either way).
//!
//! Therefore every scalar entering the keyring is canonicalized to its BIP-340
//! even-Y form *before* any public encoding is derived, and the compressed key
//! is taken from the real point (never by prepending `0x02` to the x-only key).
use k256::schnorr;

/// A signature scheme the keyring can produce over the identity key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    /// BIP-340 Schnorr — Nostr events, seta auth. Public key: x-only, 32 bytes.
    Secp256k1Schnorr,
    /// ECDSA over SHA-256 (DER, low-S) — libp2p/IPNS records.
    /// Public key: compressed SEC1, 33 bytes.
    Secp256k1Ecdsa,
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyringError {
    InvalidScalar,
    SigningFailed,
}

fn schnorr_key(scalar: &[u8]) -> Result<schnorr::SigningKey, KeyringError> {
    let bytes: [u8; 32] = scalar.try_into().map_err(|_| KeyringError::InvalidScalar)?;
    schnorr::SigningKey::from_bytes(&bytes.into()).map_err(|_| KeyringError::InvalidScalar)
}

/// Canonicalize a raw 32-byte scalar to its BIP-340 even-Y form.
///
/// `schnorr::SigningKey` performs the negation internally and `to_bytes`
/// returns the normalized scalar, so round-tripping through it *is* the
/// canonicalization.
fn canonical_scalar(raw: &[u8]) -> Result<[u8; 32], KeyringError> {
    Ok(schnorr_key(raw)?.to_bytes().into())
}

impl Scheme {
    /// Parse the wire name used by the plugin host fn and the SDK.
    pub fn from_wire(s: &str) -> Option<Self> {
        match s {
            "secp256k1-schnorr" => Some(Self::Secp256k1Schnorr),
            "secp256k1-ecdsa" => Some(Self::Secp256k1Ecdsa),
            _ => None,
        }
    }
}

/// The identity key, canonicalized once, viewable under several schemes.
pub struct Keyring {
    scalar: [u8; 32],
}

impl Keyring {
    /// Build a keyring from a raw scalar (as stored in `.moss/identity/secret-key`).
    pub fn from_scalar(raw: &[u8]) -> Result<Self, KeyringError> {
        Ok(Self { scalar: canonical_scalar(raw)? })
    }

    /// Load the project's identity key into a keyring.
    ///
    /// Reads through `Identity`, which owns the on-disk format and migrations —
    /// the keyring never parses the key file itself.
    pub fn for_project(project_path: &std::path::Path) -> Result<Self, KeyringError> {
        let identity = super::keypair::Identity::load_for_signing(project_path)
            .map_err(|_| KeyringError::InvalidScalar)?;
        let sk = identity.signing_key_loaded().map_err(|_| KeyringError::InvalidScalar)?;
        Self::from_scalar(&sk.to_bytes())
    }

    /// Public key in the encoding the scheme implies: x-only (32 B) for
    /// Schnorr, compressed SEC1 (33 B) for ECDSA. Both describe the same
    /// canonical even-Y point, so the compressed key's x-bytes equal the
    /// x-only key.
    pub fn public_key(&self, scheme: Scheme) -> Result<Vec<u8>, KeyringError> {
        match scheme {
            Scheme::Secp256k1Schnorr => {
                Ok(schnorr_key(&self.scalar)?.verifying_key().to_bytes().to_vec())
            }
            Scheme::Secp256k1Ecdsa => {
                use k256::elliptic_curve::sec1::ToSec1Point;
                let sk = k256::SecretKey::from_slice(&self.scalar)
                    .map_err(|_| KeyringError::InvalidScalar)?;
                // From the real point — never by prepending 0x02 to the x-only key.
                Ok(sk.public_key().to_sec1_point(true).as_bytes().to_vec())
            }
        }
    }

    /// Sign `payload` under `scheme`. Schnorr yields a 64-byte BIP-340
    /// signature; ECDSA yields a DER-encoded, low-S signature over SHA-256 of
    /// the payload (what libp2p/IPNS expects).
    pub fn sign(&self, scheme: Scheme, payload: &[u8]) -> Result<Vec<u8>, KeyringError> {
        match scheme {
            Scheme::Secp256k1Schnorr => {
                use k256::schnorr::signature::Signer;
                let sig: schnorr::Signature =
                    schnorr_key(&self.scalar)?.try_sign(payload).map_err(|_| KeyringError::SigningFailed)?;
                Ok(sig.to_bytes().to_vec())
            }
            Scheme::Secp256k1Ecdsa => {
                use k256::ecdsa::signature::Signer;
                let sk = k256::ecdsa::SigningKey::from_slice(&self.scalar)
                    .map_err(|_| KeyringError::InvalidScalar)?;
                let sig: k256::ecdsa::Signature =
                    sk.try_sign(payload).map_err(|_| KeyringError::SigningFailed)?;
                // libp2p requires canonical low-S; k256 already normalizes, but
                // never rely on that silently.
                let sig = sig.normalize_s();
                Ok(sig.to_der().as_bytes().to_vec())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scalar whose point has ODD Y — the case that exposes the parity
    /// hazard. Found deterministically by scanning small scalars.
    fn odd_y_scalar() -> [u8; 32] {
        use k256::elliptic_curve::sec1::ToSec1Point;
        for i in 1u8..64 {
            let mut raw = [0u8; 32];
            raw[31] = i;
            if let Ok(sk) = k256::SecretKey::from_slice(&raw) {
                let pt = sk.public_key().to_sec1_point(true);
                // 0x03 prefix == odd Y
                if pt.as_bytes()[0] == 0x03 {
                    return raw;
                }
            }
        }
        panic!("no odd-Y scalar found in scan range");
    }

    /// The invariant: for an odd-Y input, the ECDSA (compressed) view and the
    /// Schnorr (x-only) view must agree on the same canonical point — compressed
    /// key is even-Y (0x02) and its x-bytes equal the x-only key.
    ///
    /// A naive implementation that feeds the raw scalar to ECDSA without
    /// canonicalizing produces a 0x03-prefixed key here and fails.
    #[test]
    fn ecdsa_and_schnorr_views_agree_on_canonical_point() {
        let raw = odd_y_scalar();
        let kr = Keyring::from_scalar(&raw).expect("valid scalar");

        let xonly = kr.public_key(Scheme::Secp256k1Schnorr).expect("schnorr pubkey");
        let compressed = kr.public_key(Scheme::Secp256k1Ecdsa).expect("ecdsa pubkey");

        assert_eq!(xonly.len(), 32, "BIP-340 pubkey is x-only, 32 bytes");
        assert_eq!(compressed.len(), 33, "libp2p secp256k1 pubkey is compressed SEC1, 33 bytes");
        assert_eq!(
            compressed[0], 0x02,
            "canonicalized key must have even Y, so the compressed prefix is 0x02"
        );
        assert_eq!(
            &compressed[1..], &xonly[..],
            "the IPNS name and the Nostr npub must describe the same point"
        );
    }

/// Canonicalization is idempotent: feeding back the canonical scalar
    /// yields the same public material.
    #[test]
    fn canonicalization_is_idempotent() {
        let raw = odd_y_scalar();
        let once = canonical_scalar(&raw).expect("canonicalize");
        let twice = canonical_scalar(&once).expect("canonicalize again");
        assert_eq!(once, twice, "canonicalization must be a fixed point");
    }

    /// A key file's bytes map to the same public keys on every k256 version:
    /// the Nostr npub and the IPNS name are permanent. BIP-340 test vector 0.
    #[test]
    fn scalar_three_gives_the_bip340_public_key() {
        let mut raw = [0u8; 32];
        raw[31] = 3;
        let kr = Keyring::from_scalar(&raw).unwrap();
        let xonly = "f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9";
        assert_eq!(hex::encode(kr.public_key(Scheme::Secp256k1Schnorr).unwrap()), xonly);
        assert_eq!(hex::encode(kr.public_key(Scheme::Secp256k1Ecdsa).unwrap()), format!("02{xonly}"));
    }

    /// Schnorr signatures verify under the x-only public key (Nostr/seta path).
    #[test]
    fn schnorr_signature_verifies() {
        use k256::schnorr::signature::Verifier;
        let raw = odd_y_scalar();
        let kr = Keyring::from_scalar(&raw).unwrap();
        let msg = b"moss identity test payload";

        let sig_bytes = kr.sign(Scheme::Secp256k1Schnorr, msg).expect("schnorr sign");
        let xonly = kr.public_key(Scheme::Secp256k1Schnorr).unwrap();

        let xonly: [u8; 32] = xonly.try_into().expect("x-only key is 32 bytes");
        let vk = schnorr::VerifyingKey::from_bytes(&xonly.into()).expect("verifying key");
        let sig = schnorr::Signature::try_from(sig_bytes.as_slice()).expect("parse sig");
        assert!(vk.verify(msg, &sig).is_ok(), "Schnorr signature must verify");
    }

    /// ECDSA signatures verify under the compressed public key (IPNS path),
    /// are DER-encoded, and are low-S normalized as libp2p requires.
    #[test]
    fn ecdsa_signature_verifies_and_is_low_s_der() {
        use k256::ecdsa::signature::Verifier;
        let raw = odd_y_scalar();
        let kr = Keyring::from_scalar(&raw).unwrap();
        let msg = b"ipns-signature:test";

        let der = kr.sign(Scheme::Secp256k1Ecdsa, msg).expect("ecdsa sign");
        let compressed = kr.public_key(Scheme::Secp256k1Ecdsa).unwrap();

        let vk = k256::ecdsa::VerifyingKey::from_sec1_bytes(&compressed).expect("verifying key");
        let sig = k256::ecdsa::Signature::from_der(&der).expect("must be DER-encoded");
        assert!(vk.verify(msg, &sig).is_ok(), "ECDSA signature must verify");
        assert_eq!(sig.normalize_s(), sig, "signature must already be low-S");
    }
}
