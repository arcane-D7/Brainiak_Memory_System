//! Local encryption helpers for the Brainiak Gateway.
//!
//! This module provides AES-256-GCM encryption for local secrets.
//! Uses the `aes-gcm` crate for authenticated encryption with random nonces.

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;
const EXPECTED_KEY_LEN: usize = 32;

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
    "aes-256-gcm".to_string()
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

/// A local encryption primitive using AES-256-GCM.
///
/// Provides authenticated encryption with random nonces. The GCM
/// authentication tag is appended to the ciphertext by the `aes-gcm` crate.
pub struct LocalEncryption {
    cipher: Aes256Gcm,
}

impl LocalEncryption {
    /// Creates a new encryption primitive with a 32-byte key.
    ///
    /// Returns `EncryptionError::InvalidKeyLength` if the key is not 32 bytes.
    pub fn new(key: &[u8]) -> Result<Self, EncryptionError> {
        if key.len() != EXPECTED_KEY_LEN {
            return Err(EncryptionError::InvalidKeyLength(key.len()));
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
        Ok(Self { cipher })
    }

    /// Encrypts plaintext bytes using AES-256-GCM.
    ///
    /// Returns `EncryptedData` with a fresh random 12-byte nonce.
    /// The GCM authentication tag is appended to the ciphertext.
    pub fn encrypt(&self, data: &[u8]) -> Result<EncryptedData, EncryptionError> {
        let mut nonce_bytes = [0u8; 12];
        rand::rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(nonce, data)
            .map_err(|e| EncryptionError::HmacError(e.to_string()))?;
        Ok(EncryptedData {
            ciphertext,
            nonce: nonce_bytes.to_vec(),
            tag: Vec::new(), // GCM tag is appended to ciphertext by aes-gcm
        })
    }

    /// Decrypts an `EncryptedData` bundle.
    ///
    /// Returns `EncryptionError::TagMismatch` if the authentication tag
    /// is invalid (wrong key or tampered ciphertext).
    pub fn decrypt(&self, encrypted: &EncryptedData) -> Result<Vec<u8>, EncryptionError> {
        let nonce = Nonce::from_slice(&encrypted.nonce);
        self.cipher
            .decrypt(nonce, encrypted.ciphertext.as_ref())
            .map_err(|_| EncryptionError::TagMismatch)
    }

    /// Derives a 32-byte key from a password and a salt using HMAC-SHA256.
    ///
    /// This is a simple key derivation function suitable for local use.
    /// For production, prefer PBKDF2 or Argon2.
    pub fn derive_key(password: &str, salt: &[u8]) -> Vec<u8> {
        let mut mac = <HmacSha256 as Mac>::new_from_slice(password.as_bytes())
            .expect("HMAC accepts any key length");
        mac.update(salt);
        mac.finalize().into_bytes().to_vec()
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
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let plaintext = b"Brainiak gateway secret payload";
        let encrypted = enc.encrypt(plaintext).unwrap();

        assert_eq!(encrypted.nonce.len(), 12);
        assert!(!encrypted.ciphertext.is_empty());
        // With AES-GCM, tag is appended to ciphertext, so tag field is empty
        assert!(encrypted.tag.is_empty());

        let decrypted = enc.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn aes256_gcm_roundtrip() {
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let plaintext = b"AES-256-GCM roundtrip test";
        let encrypted = enc.encrypt(plaintext).unwrap();
        let decrypted = enc.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn aes256_gcm_different_nonce_each_time() {
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let first = enc.encrypt(b"same data").unwrap();
        let second = enc.encrypt(b"same data").unwrap();
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
    }

    #[test]
    fn aes256_gcm_wrong_key_fails() {
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let encrypted = enc.encrypt(b"secret").unwrap();

        let other_key: Vec<u8> = (32..64).collect();
        let other = LocalEncryption::new(&other_key).unwrap();
        let result = other.decrypt(&encrypted);
        assert!(matches!(result, Err(EncryptionError::TagMismatch)));
    }

    #[test]
    fn aes256_gcm_invalid_key_length() {
        let result = LocalEncryption::new(&[0u8; 16]);
        assert!(matches!(result, Err(EncryptionError::InvalidKeyLength(16))));

        let result = LocalEncryption::new(&[0u8; 8]);
        assert!(matches!(result, Err(EncryptionError::InvalidKeyLength(8))));
    }

    #[test]
    fn tampered_ciphertext_fails_decryption() {
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let mut encrypted = enc.encrypt(b"secret").unwrap();
        encrypted.ciphertext[0] ^= 0xFF;

        let result = enc.decrypt(&encrypted);
        assert!(matches!(result, Err(EncryptionError::TagMismatch)));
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
        let enc = LocalEncryption::new(&dummy_key()).unwrap();
        let encrypted = enc.encrypt(b"").unwrap();
        let decrypted = enc.decrypt(&encrypted).unwrap();
        assert!(decrypted.is_empty());
    }
}
