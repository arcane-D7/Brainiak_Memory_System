//! Local encryption helpers for the Brainiak Gateway.
//!
//! This module provides a placeholder, AES-GCM-compatible encryption API.
//! Because the `aes-gcm` crate is not currently in the workspace, the actual
//! confidentiality layer is implemented as a strongly documented **XOR
//! placeholder** with HMAC-SHA256 authentication. It must be replaced
//! with a real AES-256-GCM implementation before handling production secrets.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;
const EXPECTED_KEY_LEN: usize = 32;
const PLACEHOLDER_ALGORITHM: &str = "aes-256-gcm";

/// An encrypted payload with its nonce and authentication tag.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EncryptedData {
    pub ciphertext: Vec<u8>,
    pub nonce: Vec<u8>,
    pub tag: Vec<u8>,
}

/// Configuration controlling the encryption algorithm and key material.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptionConfig {
    pub key: Vec<u8>,
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
}

fn default_algorithm() -> String {
    PLACEHOLDER_ALGORITHM.to_string()
}

impl Default for EncryptionConfig {
    fn default() -> Self {
        Self {
            key: Vec::new(),
            algorithm: default_algorithm(),
        }
    }
}

/// Errors returned by the local encryption layer.
#[derive(Debug, thiserror::Error)]
pub enum EncryptionError {
    #[error("invalid key length: expected {EXPECTED_KEY_LEN} bytes, got {0}")]
    InvalidKeyLength(usize),
    #[error("unsupported algorithm: {0}")]
    UnsupportedAlgorithm(String),
    #[error("authentication tag mismatch")]
    TagMismatch,
    #[error("HMAC operation failed: {0}")]
    HmacError(String),
}

/// A local, in-memory encryption primitive.
///
/// **Security note:** this is currently a placeholder that provides
/// confidentiality through XOR with a repeated key stream. It does not
/// offer the security guarantees of AES-256-GCM. The HMAC-SHA256 tag
/// provides integrity for the placeholder ciphertext.
#[derive(Debug, Clone)]
pub struct LocalEncryption {
    config: EncryptionConfig,
}

impl LocalEncryption {
    /// Creates a new encryption primitive with the supplied key bytes.
    ///
    /// The key is stored as-is; validation happens at encryption/decryption
    /// time so the constructor matches the requested signature.
    pub fn new(key: &[u8]) -> Self {
        Self {
            config: EncryptionConfig {
                key: key.to_vec(),
                algorithm: default_algorithm(),
            },
        }
    }

    /// Encrypts plaintext bytes.
    ///
    /// Returns `EncryptedData` with a fresh nonce and an HMAC-SHA256 tag
    /// computed over `nonce || ciphertext`.
    pub fn encrypt(&self, data: &[u8]) -> Result<EncryptedData, EncryptionError> {
        self.check_config()?;

        // Placeholder: use a random 12-byte nonce (AES-GCM IV size).
        let nonce = Uuid::new_v4().as_bytes()[..12].to_vec();

        // Placeholder confidentiality layer: XOR with the key stream.
        let ciphertext: Vec<u8> = data
            .iter()
            .zip(self.config.key.iter().cycle())
            .map(|(d, k)| d ^ k)
            .collect();

        let tag = self.compute_tag(&nonce, &ciphertext)?;

        Ok(EncryptedData {
            ciphertext,
            nonce,
            tag,
        })
    }

    /// Decrypts an `EncryptedData` bundle after verifying its HMAC tag.
    pub fn decrypt(&self, encrypted: &EncryptedData) -> Result<Vec<u8>, EncryptionError> {
        self.check_config()?;

        let mut mac = self.new_mac()?;
        mac.update(&encrypted.nonce);
        mac.update(&encrypted.ciphertext);
        mac.verify_slice(&encrypted.tag)
            .map_err(|_| EncryptionError::TagMismatch)?;

        let plaintext: Vec<u8> = encrypted
            .ciphertext
            .iter()
            .zip(self.config.key.iter().cycle())
            .map(|(c, k)| c ^ k)
            .collect();

        Ok(plaintext)
    }

    /// Derives a 32-byte key from a password and a salt using HMAC-SHA256.
    ///
    /// If the password is unsuitable for HMAC, the fallback is a raw
    /// SHA-256(password || salt) derivation.
    pub fn derive_key(password: &str, salt: &[u8]) -> Vec<u8> {
        if let Ok(mut mac) = HmacSha256::new_from_slice(password.as_bytes()) {
            mac.update(salt);
            return mac.finalize().into_bytes().to_vec();
        }

        let mut hasher = Sha256::new();
        hasher.update(password.as_bytes());
        hasher.update(salt);
        hasher.finalize().to_vec()
    }

    fn check_config(&self) -> Result<(), EncryptionError> {
        if self.config.algorithm != PLACEHOLDER_ALGORITHM {
            return Err(EncryptionError::UnsupportedAlgorithm(
                self.config.algorithm.clone(),
            ));
        }
        if self.config.key.len() != EXPECTED_KEY_LEN {
            return Err(EncryptionError::InvalidKeyLength(self.config.key.len()));
        }
        Ok(())
    }

    fn new_mac(&self) -> Result<HmacSha256, EncryptionError> {
        HmacSha256::new_from_slice(&self.config.key)
            .map_err(|_| EncryptionError::HmacError("invalid key for HMAC".to_string()))
    }

    fn compute_tag(&self, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, EncryptionError> {
        let mut mac = self.new_mac()?;
        mac.update(nonce);
        mac.update(ciphertext);
        Ok(mac.finalize().into_bytes().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_key() -> Vec<u8> {
        vec![
            0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31,
        ]
    }

    fn bad_key() -> Vec<u8> {
        vec![0u8; 16]
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let enc = LocalEncryption::new(&dummy_key());
        let plaintext = b"Brainiak gateway secret payload";
        let encrypted = enc.encrypt(plaintext).unwrap();

        assert_eq!(encrypted.nonce.len(), 12);
        assert!(!encrypted.ciphertext.is_empty());
        assert!(!encrypted.tag.is_empty());

        let decrypted = enc.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn encryption_nonce_changes() {
        let enc = LocalEncryption::new(&dummy_key());
        let first = enc.encrypt(b"x").unwrap();
        let second = enc.encrypt(b"x").unwrap();
        assert_ne!(first.nonce, second.nonce);
    }

    #[test]
    fn wrong_key_fails_decryption() {
        let enc = LocalEncryption::new(&dummy_key());
        let encrypted = enc.encrypt(b"secret").unwrap();

        let other = LocalEncryption::new(&[
            32u8, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52,
            53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
        ]);
        let result = other.decrypt(&encrypted);
        assert!(matches!(result, Err(EncryptionError::TagMismatch)));
    }

    #[test]
    fn tampered_ciphertext_fails_decryption() {
        let enc = LocalEncryption::new(&dummy_key());
        let mut encrypted = enc.encrypt(b"secret").unwrap();
        encrypted.ciphertext[0] ^= 0xFF;

        let result = enc.decrypt(&encrypted);
        assert!(matches!(result, Err(EncryptionError::TagMismatch)));
    }

    #[test]
    fn wrong_key_length_fails() {
        let enc = LocalEncryption::new(&bad_key());
        let result = enc.encrypt(b"secret");
        assert!(matches!(result, Err(EncryptionError::InvalidKeyLength(16))));
    }

    #[test]
    fn unsupported_algorithm_fails() {
        let mut config = EncryptionConfig::default();
        config.key = dummy_key();
        config.algorithm = "aes-128-cbc".to_string();
        let enc = LocalEncryption { config };
        let result = enc.encrypt(b"secret");
        assert!(matches!(
            result,
            Err(EncryptionError::UnsupportedAlgorithm(_))
        ));
    }

    #[test]
    fn derive_key_is_deterministic() {
        let salt = b"brainiak-salt";
        let a = LocalEncryption::derive_key("correct-horse-battery-staple", salt);
        let b = LocalEncryption::derive_key("correct-horse-battery-staple", salt);
        let c = LocalEncryption::derive_key("wrong-password", salt);

        assert_eq!(a.len(), 32);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn empty_plaintext_roundtrip() {
        let enc = LocalEncryption::new(&dummy_key());
        let encrypted = enc.encrypt(b"").unwrap();
        let decrypted = enc.decrypt(&encrypted).unwrap();
        assert!(decrypted.is_empty());
    }
}
