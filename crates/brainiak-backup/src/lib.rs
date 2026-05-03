use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit}};
use anyhow::{Result, anyhow};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
