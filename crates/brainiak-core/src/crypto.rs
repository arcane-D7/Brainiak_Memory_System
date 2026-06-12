//! Cryptographic utilities for Brainiak.
//!
//! Provides key derivation via Argon2id and AES-256-GCM encryption
//! for encrypting sensitive data at rest (e.g., API keys in SQLite).

use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, KeyInit},
};
use argon2::Argon2;
use rand::RngCore;
use sha2::{Digest, Sha256};

/// Length of the AES-256 key in bytes.
pub const KEY_LEN: usize = 32;
/// Length of the AES-GCM nonce in bytes.
pub const NONCE_LEN: usize = 12;
/// Recommended salt length for Argon2id.
pub const SALT_LEN: usize = 16;

/// Derive a 256-bit encryption key from a master password using Argon2id.
pub fn derive_encryption_key(master_password: &str, salt: &[u8]) -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    Argon2::default()
        .hash_password_into(master_password.as_bytes(), salt, &mut key)
        .expect("Argon2id key derivation failed");
    key
}

/// Generate a cryptographically random salt for key derivation.
pub fn generate_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    rand::rng().fill_bytes(&mut salt);
    salt
}

/// Generate a random nonce for AES-GCM encryption.
pub fn generate_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    nonce
}

/// Encrypt plaintext using AES-256-GCM.
/// Returns (nonce, ciphertext) on success.
pub fn encrypt(key: &[u8; KEY_LEN], plaintext: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("invalid key: {e}"))?;
    let nonce = generate_nonce();
    let ciphertext = cipher
        .encrypt(&nonce.into(), plaintext.as_bytes())
        .map_err(|e| format!("encryption failed: {e}"))?;
    Ok((nonce.to_vec(), ciphertext))
}

/// Decrypt ciphertext using AES-256-GCM.
pub fn decrypt(key: &[u8; KEY_LEN], nonce: &[u8], ciphertext: &[u8]) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("invalid key: {e}"))?;
    let plaintext = cipher
        .decrypt(nonce.into(), ciphertext)
        .map_err(|e| format!("decryption failed: {e}"))?;
    String::from_utf8(plaintext).map_err(|e| format!("invalid UTF-8: {e}"))
}

/// Compute SHA-256 hex digest of a byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_derivation_produces_expected_length() {
        let salt = generate_salt();
        let key = derive_encryption_key("test-password", &salt);
        assert_eq!(key.len(), KEY_LEN);
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let salt = generate_salt();
        let key = derive_encryption_key("my-master-password", &salt);
        let plaintext = "sk-my-openai-key-12345";
        let (nonce, ciphertext) = encrypt(&key, plaintext).unwrap();
        let decrypted = decrypt(&key, &nonce, &ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn wrong_key_fails_to_decrypt() {
        let salt = generate_salt();
        let key1 = derive_encryption_key("correct-password", &salt);
        let key2 = derive_encryption_key("wrong-password", &salt);
        let plaintext = "sk-test-key";
        let (nonce, ciphertext) = encrypt(&key1, plaintext).unwrap();
        let result = decrypt(&key2, &nonce, &ciphertext);
        assert!(result.is_err());
    }

    #[test]
    fn sha256_hex_produces_64_chars() {
        let hash = sha256_hex(b"hello world");
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn salt_and_nonce_are_random() {
        let s1 = generate_salt();
        let s2 = generate_salt();
        assert_ne!(s1, s2);
        let n1 = generate_nonce();
        let n2 = generate_nonce();
        assert_ne!(n1, n2);
    }
}
