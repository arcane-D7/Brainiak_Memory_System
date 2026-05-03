use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit}};
use anyhow::{Result, anyhow};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------------------
// Manifest — now includes id, random nonce, and created_at
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub id: String,
    pub workspace_id: String,
    pub payload_hash: String,
    /// Base64-encoded 12-byte random nonce used for this backup.
    /// Must be stored alongside the ciphertext to enable decryption.
    pub nonce_b64: String,
    pub encrypted_size_bytes: usize,
    pub provider: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Key generation helpers
// ---------------------------------------------------------------------------

/// Generates a new cryptographically random 256-bit (32-byte) backup key.
/// Callers are responsible for storing this key securely outside of SQLite
/// (e.g. in the OS keychain or a protected file).
pub fn generate_backup_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    key
}

/// Generates a new cryptographically random 96-bit (12-byte) nonce.
/// A fresh nonce MUST be generated for every backup with the same key.
pub fn generate_nonce() -> [u8; 12] {
    let mut nonce = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce);
    nonce
}

/// Serialise a key to a Base64 string for storage.
pub fn export_key_b64(key: &[u8; 32]) -> String {
    STANDARD.encode(key)
}

/// Deserialise a Base64 key back into bytes.
pub fn import_key_b64(b64: &str) -> Result<[u8; 32]> {
    let bytes = STANDARD.decode(b64.as_bytes())?;
    bytes.try_into().map_err(|_| anyhow!("key must be exactly 32 bytes"))
}

// ---------------------------------------------------------------------------
// Backup / restore
// ---------------------------------------------------------------------------

/// Compress, encrypt and hash `raw_json`.
/// The `nonce_bytes` MUST be freshly generated with [`generate_nonce`] —
/// never reuse the same nonce with the same key.
pub fn create_backup_payload(
    workspace_id: &str,
    raw_json: &[u8],
    key_bytes: &[u8; 32],
    nonce_bytes: &[u8; 12],
) -> Result<(BackupManifest, Vec<u8>)> {
    let compressed = zstd::encode_all(raw_json, 3)?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key_bytes));
    let nonce = Nonce::from_slice(nonce_bytes);
    let encrypted = cipher
        .encrypt(nonce, compressed.as_ref())
        .map_err(|_| anyhow!("encryption failed"))?;

    let hash = hex_hash(&encrypted);
    let nonce_b64 = STANDARD.encode(nonce_bytes);

    let manifest = BackupManifest {
        id: uuid_v4(),
        workspace_id: workspace_id.to_string(),
        payload_hash: hash,
        nonce_b64,
        encrypted_size_bytes: encrypted.len(),
        provider: "local".to_string(),
        created_at: chrono_now(),
    };
    Ok((manifest, encrypted))
}

/// Decrypt and decompress a backup payload.
/// The `nonce_bytes` must match the nonce stored in the manifest.
pub fn restore_backup_payload(encrypted: &[u8], key_bytes: &[u8; 32], nonce_bytes: &[u8; 12]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key_bytes));
    let nonce = Nonce::from_slice(nonce_bytes);
    let compressed = cipher
        .decrypt(nonce, encrypted)
        .map_err(|_| anyhow!("decryption failed — wrong key or corrupted payload"))?;
    let restored = zstd::decode_all(compressed.as_slice())?;
    Ok(restored)
}

/// Restore using the nonce stored inside the manifest (convenience wrapper).
pub fn restore_with_manifest(manifest: &BackupManifest, encrypted: &[u8], key_bytes: &[u8; 32]) -> Result<Vec<u8>> {
    let nonce_bytes = STANDARD.decode(manifest.nonce_b64.as_bytes())?;
    let nonce_arr: [u8; 12] = nonce_bytes
        .try_into()
        .map_err(|_| anyhow!("manifest nonce must be 12 bytes"))?;
    restore_backup_payload(encrypted, key_bytes, &nonce_arr)
}

/// Verify that the stored hash matches the ciphertext.
pub fn verify_payload_hash(manifest: &BackupManifest, encrypted: &[u8]) -> bool {
    hex_hash(encrypted) == manifest.payload_hash
}

// ---------------------------------------------------------------------------
// Base64 transport helpers (unchanged API)
// ---------------------------------------------------------------------------

pub fn export_encrypted_base64(encrypted: &[u8]) -> String {
    STANDARD.encode(encrypted)
}

pub fn import_encrypted_base64(input: &str) -> Result<Vec<u8>> {
    Ok(STANDARD.decode(input.as_bytes())?)
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn hex_hash(input: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(input);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn uuid_v4() -> String {
    // Simple UUID v4 using rand — avoids pulling in the full uuid crate.
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        u32::from_be_bytes(bytes[..4].try_into().unwrap()),
        u16::from_be_bytes(bytes[4..6].try_into().unwrap()),
        u16::from_be_bytes(bytes[6..8].try_into().unwrap()),
        u16::from_be_bytes(bytes[8..10].try_into().unwrap()),
        {
            let high = u64::from(u16::from_be_bytes(bytes[10..12].try_into().unwrap()));
            let low  = u64::from(u32::from_be_bytes(bytes[12..16].try_into().unwrap()));
            (high << 32) | low
        },
    )
}

fn chrono_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("{secs}")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let data = b"hello brainiak backup";
        let (manifest, encrypted) = create_backup_payload("ws1", data, &key, &nonce).unwrap();
        let restored = restore_backup_payload(&encrypted, &key, &nonce).unwrap();
        assert_eq!(restored, data);
        assert_eq!(manifest.workspace_id, "ws1");
    }

    #[test]
    fn test_two_backups_differ() {
        let key = generate_backup_key();
        let data = b"same payload every time";
        let (_, enc1) = create_backup_payload("ws1", data, &key, &generate_nonce()).unwrap();
        let (_, enc2) = create_backup_payload("ws1", data, &key, &generate_nonce()).unwrap();
        assert_ne!(enc1, enc2, "different nonces must produce different ciphertext");
    }

    #[test]
    fn test_wrong_key_fails() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (_, encrypted) = create_backup_payload("ws1", b"secret", &key, &nonce).unwrap();
        let wrong_key = generate_backup_key();
        assert!(restore_backup_payload(&encrypted, &wrong_key, &nonce).is_err());
    }

    #[test]
    fn test_nonce_not_constant() {
        let n1 = generate_nonce();
        let n2 = generate_nonce();
        assert_ne!(n1, n2, "nonces must not be identical");
    }

    #[test]
    fn test_hash_verify() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (manifest, encrypted) = create_backup_payload("ws1", b"data", &key, &nonce).unwrap();
        assert!(verify_payload_hash(&manifest, &encrypted));
    }

    #[test]
    fn test_restore_with_manifest() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (manifest, encrypted) = create_backup_payload("ws1", b"manifest test", &key, &nonce).unwrap();
        let restored = restore_with_manifest(&manifest, &encrypted, &key).unwrap();
        assert_eq!(restored, b"manifest test");
    }

    #[test]
    fn test_key_b64_roundtrip() {
        let key = generate_backup_key();
        let b64 = export_key_b64(&key);
        let back = import_key_b64(&b64).unwrap();
        assert_eq!(key, back);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub workspace_id: String,
    pub payload_hash: String,
    pub encrypted_size_bytes: usize,
}

pub fn create_backup_payload(raw_json: &[u8], key_bytes: &[u8; 32], nonce_bytes: &[u8; 12]) -> Result<(BackupManifest, Vec<u8>)> {
    let compressed = zstd::encode_all(raw_json, 3)?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key_bytes));
    let nonce = Nonce::from_slice(nonce_bytes);
    let encrypted = cipher
        .encrypt(nonce, compressed.as_ref())
        .map_err(|_| anyhow!("encryption failed"))?;

    let hash = hex_hash(&encrypted);
    let manifest = BackupManifest {
        workspace_id: "workspace".to_string(),
        payload_hash: hash,
        encrypted_size_bytes: encrypted.len(),
    };
    Ok((manifest, encrypted))
}

pub fn restore_backup_payload(encrypted: &[u8], key_bytes: &[u8; 32], nonce_bytes: &[u8; 12]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key_bytes));
    let nonce = Nonce::from_slice(nonce_bytes);
    let compressed = cipher
        .decrypt(nonce, encrypted)
        .map_err(|_| anyhow!("decryption failed"))?;
    let restored = zstd::decode_all(compressed.as_slice())?;
    Ok(restored)
}

pub fn export_encrypted_base64(encrypted: &[u8]) -> String {
    STANDARD.encode(encrypted)
}

pub fn import_encrypted_base64(input: &str) -> Result<Vec<u8>> {
    Ok(STANDARD.decode(input.as_bytes())?)
}

fn hex_hash(input: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(input);
    let out = h.finalize();
    out.iter().map(|b| format!("{b:02x}")).collect()
}
