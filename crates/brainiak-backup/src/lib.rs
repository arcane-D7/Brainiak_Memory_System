use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use anyhow::{Result, anyhow};
use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::Utc;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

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
    bytes
        .try_into()
        .map_err(|_| anyhow!("key must be exactly 32 bytes"))
}

/// Secure the key file permissions. On Unix, sets 0o600.
/// On Windows, runs `icacls` to restrict access to the current user only.
pub fn secure_key_file(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    {
        let username = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .map_err(|_| anyhow!("cannot determine current username for ACL"))?;
        let path_str = path.to_string_lossy();
        let output = std::process::Command::new("icacls")
            .arg(&*path_str)
            .arg("/inheritance:r")
            .arg("/grant:r")
            .arg(format!("{}:R", username))
            .output()
            .map_err(|e| anyhow!("failed to run icacls: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("icacls failed: {stderr}"));
        }
    }
    Ok(())
}

/// Load the device backup key from `key_path`, or create and persist a new one.
/// The key file holds a Base64-encoded 32-byte random key.
/// Pass `~/.brainiak/secrets/backup.key` (never store inside SQLite).
pub fn load_or_create_backup_key(key_path: &std::path::Path) -> Result<[u8; 32]> {
    if key_path.exists() {
        let b64 = std::fs::read_to_string(key_path)?.trim().to_string();
        return import_key_b64(&b64);
    }
    let key = generate_backup_key();
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(key_path, export_key_b64(&key))?;
    // Restrict to owner-only on all platforms.
    secure_key_file(key_path)?;
    Ok(key)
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
pub fn restore_backup_payload(
    encrypted: &[u8],
    key_bytes: &[u8; 32],
    nonce_bytes: &[u8; 12],
) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key_bytes));
    let nonce = Nonce::from_slice(nonce_bytes);
    let compressed = cipher
        .decrypt(nonce, encrypted)
        .map_err(|_| anyhow!("decryption failed — wrong key or corrupted payload"))?;
    let restored = zstd::decode_all(compressed.as_slice())?;
    Ok(restored)
}

/// Restore using the nonce stored inside the manifest (convenience wrapper).
pub fn restore_with_manifest(
    manifest: &BackupManifest,
    encrypted: &[u8],
    key_bytes: &[u8; 32],
) -> Result<Vec<u8>> {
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
    Uuid::new_v4().to_string()
}

fn chrono_now() -> String {
    Utc::now().to_rfc3339()
}

// ---------------------------------------------------------------------------
// BackupProvider trait + implementations
// ---------------------------------------------------------------------------

/// Abstraction over backup storage destinations.
/// Implementations must be `Send + Sync` for use in async contexts.
#[async_trait]
pub trait BackupProvider: Send + Sync {
    /// Upload an encrypted backup payload. The manifest is stored alongside.
    async fn upload(
        &self,
        workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()>;

    /// Download a backup by `backup_id`. Returns `(manifest, encrypted_bytes)`.
    async fn download(
        &self,
        workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)>;

    /// List available backup manifests for a workspace.
    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>>;

    /// Delete a backup by id.
    async fn delete(&self, workspace_id: &str, backup_id: &str) -> Result<()>;
}

// ---------------------------------------------------------------------------
// LocalProvider — stores backups on the local filesystem
// ---------------------------------------------------------------------------

/// Stores backups as `{backup_dir}/{backup_id}.json` with a JSON envelope
/// containing the manifest and the base64-encoded ciphertext.
pub struct LocalProvider {
    pub backup_dir: std::path::PathBuf,
}

#[derive(Serialize, Deserialize)]
struct LocalBackupFile {
    manifest: BackupManifest,
    payload_b64: String,
}

#[async_trait]
impl BackupProvider for LocalProvider {
    async fn upload(
        &self,
        _workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()> {
        std::fs::create_dir_all(&self.backup_dir)?;
        let file = LocalBackupFile {
            manifest: manifest.clone(),
            payload_b64: export_encrypted_base64(encrypted),
        };
        let path = self.backup_dir.join(format!("{}.json", manifest.id));
        std::fs::write(path, serde_json::to_vec_pretty(&file)?)?;
        Ok(())
    }

    async fn download(
        &self,
        _workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)> {
        let path = self.backup_dir.join(format!("{backup_id}.json"));
        let raw = std::fs::read(path)?;
        let file: LocalBackupFile = serde_json::from_slice(&raw)?;
        let encrypted = import_encrypted_base64(&file.payload_b64)?;
        Ok((file.manifest, encrypted))
    }

    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>> {
        if !self.backup_dir.exists() {
            return Ok(vec![]);
        }
        let mut manifests = Vec::new();
        for entry in std::fs::read_dir(&self.backup_dir)? {
            let entry = entry?;
            if entry.path().extension().is_some_and(|e| e == "json")
                && let Ok(raw) = std::fs::read(entry.path())
                && let Ok(file) = serde_json::from_slice::<LocalBackupFile>(&raw)
                && file.manifest.workspace_id == workspace_id
            {
                manifests.push(file.manifest);
            }
        }
        manifests.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(manifests)
    }

    async fn delete(&self, _workspace_id: &str, backup_id: &str) -> Result<()> {
        let path = self.backup_dir.join(format!("{backup_id}.json"));
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// SupabaseStorageProvider — uploads via Supabase Storage REST API
// ---------------------------------------------------------------------------

/// Uploads backups to a Supabase Storage bucket.
///
/// Configure via environment variables or pass explicitly:
/// - `SUPABASE_URL`  → the project URL (e.g. `https://abc.supabase.co`)
/// - `SUPABASE_ANON_KEY` or `SUPABASE_SERVICE_ROLE_KEY` → the bearer token
/// - `SUPABASE_BACKUP_BUCKET` → the bucket name (default: `brainiak-backups`)
pub struct SupabaseStorageProvider {
    pub url: String,
    pub bearer_token: String,
    pub bucket: String,
    client: reqwest::Client,
}

impl SupabaseStorageProvider {
    pub fn new(
        url: impl Into<String>,
        bearer_token: impl Into<String>,
        bucket: impl Into<String>,
    ) -> Self {
        Self {
            url: url.into(),
            bearer_token: bearer_token.into(),
            bucket: bucket.into(),
            client: reqwest::Client::new(),
        }
    }

    /// Create from environment variables. Errors if the required vars are absent.
    pub fn from_env() -> Result<Self> {
        let url = std::env::var("SUPABASE_URL").map_err(|_| anyhow!("SUPABASE_URL not set"))?;
        let token = std::env::var("SUPABASE_SERVICE_ROLE_KEY")
            .or_else(|_| std::env::var("SUPABASE_ANON_KEY"))
            .map_err(|_| anyhow!("SUPABASE_SERVICE_ROLE_KEY or SUPABASE_ANON_KEY not set"))?;
        let bucket = std::env::var("SUPABASE_BACKUP_BUCKET")
            .unwrap_or_else(|_| "brainiak-backups".to_string());
        Ok(Self::new(url, token, bucket))
    }

    fn object_path(&self, workspace_id: &str, backup_id: &str) -> String {
        format!("{workspace_id}/{backup_id}.bin")
    }

    fn manifest_path(&self, workspace_id: &str, backup_id: &str) -> String {
        format!("{workspace_id}/{backup_id}.manifest.json")
    }

    fn base_url(&self) -> String {
        format!("{}/storage/v1/object/{}", self.url, self.bucket)
    }

    fn auth_header(&self) -> String {
        format!("Bearer {}", self.bearer_token)
    }
}

#[async_trait]
impl BackupProvider for SupabaseStorageProvider {
    async fn upload(
        &self,
        workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()> {
        let auth = self.auth_header();

        // Upload ciphertext
        let payload_resp = self
            .client
            .post(format!(
                "{}/{}",
                self.base_url(),
                self.object_path(workspace_id, &manifest.id)
            ))
            .header("authorization", &auth)
            .header("content-type", "application/octet-stream")
            .header("x-upsert", "true")
            .body(encrypted.to_vec())
            .send()
            .await?;

        if !payload_resp.status().is_success() {
            let status = payload_resp.status();
            let body = payload_resp.text().await.unwrap_or_default();
            return Err(anyhow!("Supabase upload failed ({status}): {body}"));
        }

        // Upload manifest JSON
        let manifest_bytes = serde_json::to_vec(manifest)?;
        let manifest_resp = self
            .client
            .post(format!(
                "{}/{}",
                self.base_url(),
                self.manifest_path(workspace_id, &manifest.id)
            ))
            .header("authorization", &auth)
            .header("content-type", "application/json")
            .header("x-upsert", "true")
            .body(manifest_bytes)
            .send()
            .await?;

        if !manifest_resp.status().is_success() {
            let status = manifest_resp.status();
            let body = manifest_resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Supabase manifest upload failed ({status}): {body}"
            ));
        }

        Ok(())
    }

    async fn download(
        &self,
        workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)> {
        let auth = self.auth_header();

        // Download manifest
        let manifest_resp = self
            .client
            .get(format!(
                "{}/{}",
                self.base_url(),
                self.manifest_path(workspace_id, backup_id)
            ))
            .header("authorization", &auth)
            .send()
            .await?;

        if !manifest_resp.status().is_success() {
            return Err(anyhow!("backup manifest not found: {backup_id}"));
        }
        let manifest: BackupManifest = manifest_resp.json().await?;

        // Download ciphertext
        let payload_resp = self
            .client
            .get(format!(
                "{}/{}",
                self.base_url(),
                self.object_path(workspace_id, backup_id)
            ))
            .header("authorization", &auth)
            .send()
            .await?;

        if !payload_resp.status().is_success() {
            return Err(anyhow!("backup payload not found: {backup_id}"));
        }
        let encrypted = payload_resp.bytes().await?.to_vec();

        Ok((manifest, encrypted))
    }

    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>> {
        let auth = self.auth_header();
        let list_url = format!(
            "{}/storage/v1/object/list/{}/{}",
            self.url, self.bucket, workspace_id
        );

        let resp = self
            .client
            .post(&list_url)
            .header("authorization", &auth)
            .header("content-type", "application/json")
            .body(r#"{"limit":100,"offset":0,"sortBy":{"column":"created_at","order":"desc"}}"#)
            .send()
            .await?;

        if !resp.status().is_success() {
            return Ok(vec![]);
        }

        let items: Vec<serde_json::Value> = resp.json().await.unwrap_or_default();
        let mut manifests = Vec::new();

        for item in &items {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            // Only process manifest files
            if !name.ends_with(".manifest.json") {
                continue;
            }
            let backup_id = name.trim_end_matches(".manifest.json");
            if let Ok((manifest, _)) = self.download(workspace_id, backup_id).await {
                manifests.push(manifest);
            }
        }

        Ok(manifests)
    }

    async fn delete(&self, workspace_id: &str, backup_id: &str) -> Result<()> {
        let auth = self.auth_header();
        let paths = [
            self.object_path(workspace_id, backup_id),
            self.manifest_path(workspace_id, backup_id),
        ];
        for path in &paths {
            self.client
                .delete(format!("{}/{}", self.base_url(), path))
                .header("authorization", &auth)
                .send()
                .await?;
        }
        Ok(())
    }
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
        assert_ne!(
            enc1, enc2,
            "different nonces must produce different ciphertext"
        );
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
        let (manifest, encrypted) =
            create_backup_payload("ws1", b"manifest test", &key, &nonce).unwrap();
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

    /// Re-encrypting the same plaintext with a *different* key produces
    /// different ciphertext (key rotation sanity check).
    #[test]
    fn test_backup_key_rotation_changes_ciphertext() {
        let data = b"same plaintext, different key";
        let key1 = generate_backup_key();
        let key2 = generate_backup_key();
        // Keys must be different (virtually guaranteed by 256 random bits).
        assert_ne!(key1, key2, "randomly generated keys should differ");

        let nonce1 = generate_nonce();
        let nonce2 = generate_nonce();

        let (manifest1, encrypted1) = create_backup_payload("ws1", data, &key1, &nonce1).unwrap();
        let (manifest2, encrypted2) = create_backup_payload("ws1", data, &key2, &nonce2).unwrap();

        // Same manifest shape but different actual nonces
        assert_ne!(manifest1.nonce_b64, manifest2.nonce_b64);
        // Ciphertexts differ because keys differ (and nonces differ)
        assert_ne!(encrypted1, encrypted2);

        // Verify each key can decrypt its own backup
        let restored1 = restore_with_manifest(&manifest1, &encrypted1, &key1).unwrap();
        let restored2 = restore_with_manifest(&manifest2, &encrypted2, &key2).unwrap();
        assert_eq!(restored1, data);
        assert_eq!(restored2, data);
    }

    // Sprint 17: Key file security tests

    #[test]
    fn key_file_created_and_loadable() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-backup-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("backup.key");
        let key = load_or_create_backup_key(&path).unwrap();
        assert_eq!(key.len(), 32, "key should be 32 bytes");
        assert!(path.exists(), "key file should exist");
        let key2 = load_or_create_backup_key(&path).unwrap();
        assert_eq!(key, key2, "reloading should return same key");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secure_key_file_succeeds() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-backup-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("backup.key");
        std::fs::write(&path, b"testkey").unwrap();
        assert!(secure_key_file(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_import_key_b64_roundtrip() {
        let key = generate_backup_key();
        let b64 = export_key_b64(&key);
        let back = import_key_b64(&b64).unwrap();
        assert_eq!(key, back);
    }

    #[test]
    fn generate_nonce_unique() {
        let n1 = generate_nonce();
        let n2 = generate_nonce();
        assert_ne!(n1, n2, "nonces should be unique");
    }

    #[test]
    fn verify_payload_hash_matches() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (manifest, encrypted) = create_backup_payload("ws1", b"verify", &key, &nonce).unwrap();
        assert!(verify_payload_hash(&manifest, &encrypted));
    }

    #[test]
    fn verify_payload_hash_tampered_fails() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (manifest, mut encrypted) =
            create_backup_payload("ws1", b"verify", &key, &nonce).unwrap();
        encrypted[0] ^= 0xFF;
        assert!(!verify_payload_hash(&manifest, &encrypted));
    }

    #[test]
    fn encrypt_decrypt_random_payload_roundtrip() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let data: Vec<u8> = (0..256).map(|b| b as u8).collect();
        let (manifest, encrypted) = create_backup_payload("ws-round", &data, &key, &nonce).unwrap();
        let restored = restore_backup_payload(&encrypted, &key, &nonce).unwrap();
        assert_eq!(restored, data);
        assert_eq!(manifest.workspace_id, "ws-round");
    }

    #[test]
    fn create_backup_payload_increases_encrypted_size() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let raw = b"small";
        let (manifest, _encrypted) = create_backup_payload("ws1", raw, &key, &nonce).unwrap();
        assert!(manifest.encrypted_size_bytes > raw.len());
    }

    #[test]
    fn secure_key_file_no_panic_on_missing() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-backup-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("keyfile.txt");
        std::fs::write(&path, b"secret").unwrap();
        // Should not panic even if icacls is unavailable
        let _ = secure_key_file(&path);
    }

    #[test]
    fn wrong_nonce_decrypt_fails() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (_, encrypted) = create_backup_payload("ws1", b"data", &key, &nonce).unwrap();
        let wrong_nonce = generate_nonce();
        assert!(restore_backup_payload(&encrypted, &key, &wrong_nonce).is_err());
    }

    #[test]
    fn manifest_built_correctly() {
        let key = generate_backup_key();
        let nonce = generate_nonce();
        let (manifest, encrypted) = create_backup_payload("ws1", b"test", &key, &nonce).unwrap();
        assert_eq!(manifest.workspace_id, "ws1");
        assert!(!manifest.id.is_empty());
        assert_eq!(manifest.encrypted_size_bytes, encrypted.len());
    }
}

// ---------------------------------------------------------------------------
// Shared SigV4 / HMAC-SHA256 implementation (no extra crate needed)
// ---------------------------------------------------------------------------
//
// AWS Signature Version 4 requires HMAC-SHA256.  We implement it here using
// only sha2 (already a dependency) so we don't need the `hmac` crate.

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    // HMAC = SHA256((K XOR opad) || SHA256((K XOR ipad) || data))
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = Sha256::digest(key);
        k[..32].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = k;
    let mut opad = k;
    for i in 0..64 {
        ipad[i] ^= 0x36;
        opad[i] ^= 0x5c;
    }
    let inner = Sha256::new()
        .chain_update(ipad)
        .chain_update(data)
        .finalize();
    Sha256::new()
        .chain_update(opad)
        .chain_update(inner)
        .finalize()
        .into()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&Sha256::digest(data))
}

// ---------------------------------------------------------------------------
// S3Provider — AWS S3 and any S3-compatible API (MinIO, Backblaze B2, etc.)
// ---------------------------------------------------------------------------

/// Uploads to an AWS S3 bucket (or S3-compatible endpoint) using SigV4.
///
/// Set `endpoint` to override the default `https://s3.{region}.amazonaws.com`.
/// For Cloudflare R2, set endpoint to `https://{account_id}.r2.cloudflarestorage.com`.
pub struct S3Provider {
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// Custom endpoint (None → AWS default).
    pub endpoint: Option<String>,
    client: reqwest::Client,
}

impl S3Provider {
    pub fn new(
        region: impl Into<String>,
        bucket: impl Into<String>,
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
        endpoint: Option<String>,
    ) -> Self {
        Self {
            region: region.into(),
            bucket: bucket.into(),
            access_key: access_key.into(),
            secret_key: secret_key.into(),
            endpoint,
            client: reqwest::Client::new(),
        }
    }

    fn host(&self) -> String {
        if let Some(ep) = &self.endpoint {
            // Strip scheme for the Host header
            ep.trim_start_matches("https://")
                .trim_start_matches("http://")
                .to_string()
        } else {
            format!("{}.s3.{}.amazonaws.com", self.bucket, self.region)
        }
    }

    fn base_url(&self) -> String {
        if let Some(ep) = &self.endpoint {
            format!("{}/{}", ep.trim_end_matches('/'), self.bucket)
        } else {
            format!("https://{}.s3.{}.amazonaws.com", self.bucket, self.region)
        }
    }

    fn object_key(&self, workspace_id: &str, name: &str) -> String {
        format!("{workspace_id}/{name}")
    }

    /// Build an AWS SigV4 Authorization header.
    fn sigv4_auth(
        &self,
        method: &str,
        path: &str,               // URL path (no host, no query)
        query: &str,              // URL query string (already sorted)
        headers: &[(&str, &str)], // (lowercase-name, value) — must include "host" and "x-amz-date"
        payload: &[u8],
    ) -> String {
        let now = chrono::Utc::now();
        let date = now.format("%Y%m%d").to_string();
        let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();

        // 1. Canonical headers & signed headers list
        let mut sorted = headers.to_vec();
        sorted.sort_by_key(|(k, _)| *k);
        let canonical_headers: String = sorted
            .iter()
            .map(|(k, v)| format!("{k}:{}\n", v.trim()))
            .collect();
        let signed_headers: String = sorted.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(";");

        let payload_hash = sha256_hex(payload);

        // 2. Canonical request
        let canonical_request = format!(
            "{method}\n{path}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
        );

        // 3. String to sign
        let scope = format!("{date}/{}/{}/aws4_request", self.region, "s3");
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{datetime}\n{scope}\n{}",
            sha256_hex(canonical_request.as_bytes())
        );

        // 4. Signing key
        let k_secret = format!("AWS4{}", self.secret_key);
        let k_date = hmac_sha256(k_secret.as_bytes(), date.as_bytes());
        let k_region = hmac_sha256(&k_date, self.region.as_bytes());
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");

        // 5. Signature
        let signature = hex_encode(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));

        format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope},SignedHeaders={signed_headers},Signature={signature}",
            self.access_key
        )
    }
}

#[async_trait]
impl BackupProvider for S3Provider {
    async fn upload(
        &self,
        workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()> {
        let now = chrono::Utc::now();
        let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();

        // Upload ciphertext
        let obj_key = self.object_key(workspace_id, &format!("{}.bin", manifest.id));
        let path = format!("/{obj_key}");
        let host = self.host();
        let headers = [
            ("content-type", "application/octet-stream"),
            ("host", host.as_str()),
            ("x-amz-content-sha256", &sha256_hex(encrypted)),
            ("x-amz-date", datetime.as_str()),
        ];
        let auth = self.sigv4_auth("PUT", &path, "", &headers, encrypted);
        let resp = self
            .client
            .put(format!("{}/{}", self.base_url(), obj_key))
            .header("authorization", &auth)
            .header("x-amz-date", &datetime)
            .header("x-amz-content-sha256", sha256_hex(encrypted))
            .header("content-type", "application/octet-stream")
            .body(encrypted.to_vec())
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("S3 upload failed ({st}): {body}"));
        }

        // Upload manifest
        let mf_bytes = serde_json::to_vec(manifest)?;
        let mf_key = self.object_key(workspace_id, &format!("{}.manifest.json", manifest.id));
        let mf_path = format!("/{mf_key}");
        let mf_sha = sha256_hex(&mf_bytes);
        let mf_headers = [
            ("content-type", "application/json"),
            ("host", host.as_str()),
            ("x-amz-content-sha256", mf_sha.as_str()),
            ("x-amz-date", datetime.as_str()),
        ];
        let mf_auth = self.sigv4_auth("PUT", &mf_path, "", &mf_headers, &mf_bytes);
        let mf_resp = self
            .client
            .put(format!("{}/{}", self.base_url(), mf_key))
            .header("authorization", &mf_auth)
            .header("x-amz-date", &datetime)
            .header("x-amz-content-sha256", sha256_hex(&mf_bytes))
            .header("content-type", "application/json")
            .body(mf_bytes)
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            let st = mf_resp.status();
            let body = mf_resp.text().await.unwrap_or_default();
            return Err(anyhow!("S3 manifest upload failed ({st}): {body}"));
        }
        Ok(())
    }

    async fn download(
        &self,
        workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)> {
        let now = chrono::Utc::now();
        let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();
        let host = self.host();
        let empty_sha = sha256_hex(b"");

        // Download manifest
        let mf_key = self.object_key(workspace_id, &format!("{backup_id}.manifest.json"));
        let mf_path = format!("/{mf_key}");
        let mf_headers = [
            ("host", host.as_str()),
            ("x-amz-content-sha256", empty_sha.as_str()),
            ("x-amz-date", datetime.as_str()),
        ];
        let mf_auth = self.sigv4_auth("GET", &mf_path, "", &mf_headers, b"");
        let mf_resp = self
            .client
            .get(format!("{}/{}", self.base_url(), mf_key))
            .header("authorization", &mf_auth)
            .header("x-amz-date", &datetime)
            .header("x-amz-content-sha256", &empty_sha)
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            return Err(anyhow!("S3: manifest not found for {backup_id}"));
        }
        let manifest: BackupManifest = mf_resp.json().await?;

        // Download ciphertext
        let obj_key = self.object_key(workspace_id, &format!("{backup_id}.bin"));
        let obj_path = format!("/{obj_key}");
        let obj_headers = [
            ("host", host.as_str()),
            ("x-amz-content-sha256", empty_sha.as_str()),
            ("x-amz-date", datetime.as_str()),
        ];
        let obj_auth = self.sigv4_auth("GET", &obj_path, "", &obj_headers, b"");
        let obj_resp = self
            .client
            .get(format!("{}/{}", self.base_url(), obj_key))
            .header("authorization", &obj_auth)
            .header("x-amz-date", &datetime)
            .header("x-amz-content-sha256", &empty_sha)
            .send()
            .await?;
        if !obj_resp.status().is_success() {
            return Err(anyhow!("S3: payload not found for {backup_id}"));
        }
        Ok((manifest, obj_resp.bytes().await?.to_vec()))
    }

    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>> {
        let now = chrono::Utc::now();
        let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();
        let host = self.host();
        let prefix = format!("{workspace_id}/");
        let query = format!("list-type=2&prefix={}&delimiter=/", urlenc(&prefix));
        let empty_sha = sha256_hex(b"");
        let headers = [
            ("host", host.as_str()),
            ("x-amz-content-sha256", empty_sha.as_str()),
            ("x-amz-date", datetime.as_str()),
        ];
        let auth = self.sigv4_auth("GET", "/", &query, &headers, b"");
        let resp = self
            .client
            .get(format!("{}/?{}", self.base_url(), query))
            .header("authorization", &auth)
            .header("x-amz-date", &datetime)
            .header("x-amz-content-sha256", &empty_sha)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Ok(vec![]);
        }
        // Parse XML to extract manifest keys
        let body = resp.text().await?;
        let mut manifests = Vec::new();
        for cap in body
            .split("<Key>")
            .skip(1)
            .filter_map(|s| s.split("</Key>").next())
        {
            if !cap.ends_with(".manifest.json") {
                continue;
            }
            let backup_id = cap
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .trim_end_matches(".manifest.json");
            if let Ok((m, _)) = self.download(workspace_id, backup_id).await {
                manifests.push(m);
            }
        }
        Ok(manifests)
    }

    async fn delete(&self, workspace_id: &str, backup_id: &str) -> Result<()> {
        for suffix in [".bin", ".manifest.json"] {
            let now = chrono::Utc::now();
            let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();
            let host = self.host();
            let key = self.object_key(workspace_id, &format!("{backup_id}{suffix}"));
            let path = format!("/{key}");
            let empty_sha = sha256_hex(b"");
            let headers = [
                ("host", host.as_str()),
                ("x-amz-content-sha256", empty_sha.as_str()),
                ("x-amz-date", datetime.as_str()),
            ];
            let auth = self.sigv4_auth("DELETE", &path, "", &headers, b"");
            let _ = self
                .client
                .delete(format!("{}/{}", self.base_url(), key))
                .header("authorization", &auth)
                .header("x-amz-date", &datetime)
                .header("x-amz-content-sha256", &empty_sha)
                .send()
                .await;
        }
        Ok(())
    }
}

fn urlenc(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '/') {
                vec![c]
            } else {
                format!("%{:02X}", c as u32).chars().collect()
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// R2Provider — Cloudflare R2 (S3-compatible, different endpoint format)
// ---------------------------------------------------------------------------

/// Uploads to Cloudflare R2 using the S3-compatible API.
///
/// `account_id` is the Cloudflare account ID visible in the R2 dashboard.
/// Use your R2 API token as `access_key` and the secret as `secret_key`.
pub struct R2Provider(S3Provider);

impl R2Provider {
    pub fn new(
        account_id: impl Into<String>,
        bucket: impl Into<String>,
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
    ) -> Self {
        let account_id = account_id.into();
        let endpoint = format!("https://{account_id}.r2.cloudflarestorage.com");
        R2Provider(S3Provider::new(
            "auto", // R2 uses "auto" as the region
            bucket,
            access_key,
            secret_key,
            Some(endpoint),
        ))
    }
}

#[async_trait]
impl BackupProvider for R2Provider {
    async fn upload(&self, w: &str, m: &BackupManifest, e: &[u8]) -> Result<()> {
        self.0.upload(w, m, e).await
    }
    async fn download(&self, w: &str, id: &str) -> Result<(BackupManifest, Vec<u8>)> {
        self.0.download(w, id).await
    }
    async fn list(&self, w: &str) -> Result<Vec<BackupManifest>> {
        self.0.list(w).await
    }
    async fn delete(&self, w: &str, id: &str) -> Result<()> {
        self.0.delete(w, id).await
    }
}

// ---------------------------------------------------------------------------
// AzureBlobProvider — Azure Blob Storage with SAS token
// ---------------------------------------------------------------------------

/// Uploads to Azure Blob Storage using a Shared Access Signature (SAS) token.
///
/// Generate a SAS token in the Azure portal under Storage Account →
/// Shared Access Signature, with Read/Write/List/Delete on Blob service.
/// The `sas_token` should be the query string portion (starting with `sv=...`).
///
/// Example:
/// ```text
/// brainiak backup setup --provider azure \
///   --account myaccount --container brainiak-backups \
///   --sas-token "sv=2022-11-02&ss=b&srt=co&sp=rwdlacupiytfx&se=..."
/// ```
pub struct AzureBlobProvider {
    pub storage_account: String,
    pub container: String,
    pub sas_token: String, // query string without leading '?'
    client: reqwest::Client,
}

impl AzureBlobProvider {
    pub fn new(
        storage_account: impl Into<String>,
        container: impl Into<String>,
        sas_token: impl Into<String>,
    ) -> Self {
        Self {
            storage_account: storage_account.into(),
            container: container.into(),
            sas_token: sas_token.into(),
            client: reqwest::Client::new(),
        }
    }

    fn blob_url(&self, workspace_id: &str, name: &str) -> String {
        format!(
            "https://{}.blob.core.windows.net/{}/{}/{}?{}",
            self.storage_account, self.container, workspace_id, name, self.sas_token
        )
    }

    fn list_url(&self, workspace_id: &str) -> String {
        format!(
            "https://{}.blob.core.windows.net/{}?restype=container&comp=list&prefix={}/&{}",
            self.storage_account, self.container, workspace_id, self.sas_token
        )
    }
}

#[async_trait]
impl BackupProvider for AzureBlobProvider {
    async fn upload(
        &self,
        workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()> {
        // Upload ciphertext
        let resp = self
            .client
            .put(self.blob_url(workspace_id, &format!("{}.bin", manifest.id)))
            .header("x-ms-blob-type", "BlockBlob")
            .header("content-type", "application/octet-stream")
            .body(encrypted.to_vec())
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Azure upload failed ({st}): {body}"));
        }
        // Upload manifest
        let mf_bytes = serde_json::to_vec(manifest)?;
        let mf_resp = self
            .client
            .put(self.blob_url(workspace_id, &format!("{}.manifest.json", manifest.id)))
            .header("x-ms-blob-type", "BlockBlob")
            .header("content-type", "application/json")
            .body(mf_bytes)
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            let st = mf_resp.status();
            let body = mf_resp.text().await.unwrap_or_default();
            return Err(anyhow!("Azure manifest upload failed ({st}): {body}"));
        }
        Ok(())
    }

    async fn download(
        &self,
        workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)> {
        let mf_resp = self
            .client
            .get(self.blob_url(workspace_id, &format!("{backup_id}.manifest.json")))
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            return Err(anyhow!("Azure: manifest not found for {backup_id}"));
        }
        let manifest: BackupManifest = mf_resp.json().await?;

        let obj_resp = self
            .client
            .get(self.blob_url(workspace_id, &format!("{backup_id}.bin")))
            .send()
            .await?;
        if !obj_resp.status().is_success() {
            return Err(anyhow!("Azure: payload not found for {backup_id}"));
        }
        Ok((manifest, obj_resp.bytes().await?.to_vec()))
    }

    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>> {
        let resp = self.client.get(self.list_url(workspace_id)).send().await?;
        if !resp.status().is_success() {
            return Ok(vec![]);
        }
        let body = resp.text().await?;
        let mut manifests = Vec::new();
        for cap in body
            .split("<Name>")
            .skip(1)
            .filter_map(|s| s.split("</Name>").next())
        {
            if !cap.ends_with(".manifest.json") {
                continue;
            }
            let fname = cap.rsplit('/').next().unwrap_or_default();
            let backup_id = fname.trim_end_matches(".manifest.json");
            if let Ok((m, _)) = self.download(workspace_id, backup_id).await {
                manifests.push(m);
            }
        }
        Ok(manifests)
    }

    async fn delete(&self, workspace_id: &str, backup_id: &str) -> Result<()> {
        for suffix in [".bin", ".manifest.json"] {
            let _ = self
                .client
                .delete(self.blob_url(workspace_id, &format!("{backup_id}{suffix}")))
                .send()
                .await;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// GcsProvider — Google Cloud Storage (XML API with Bearer token)
// ---------------------------------------------------------------------------

/// Uploads to Google Cloud Storage using a Bearer token.
///
/// Obtain a token with:  `gcloud auth print-access-token`
/// For production, use a service account key and generate the token via the
/// Google OAuth2 token endpoint, or use workload identity.
pub struct GcsProvider {
    pub bucket: String,
    pub access_token: String, // Bearer token
    client: reqwest::Client,
}

impl GcsProvider {
    pub fn new(bucket: impl Into<String>, access_token: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            access_token: access_token.into(),
            client: reqwest::Client::new(),
        }
    }

    fn upload_url(&self, object: &str) -> String {
        format!(
            "https://storage.googleapis.com/upload/storage/v1/b/{}/o?uploadType=media&name={}",
            self.bucket,
            urlenc(object)
        )
    }

    fn download_url(&self, object: &str) -> String {
        format!(
            "https://storage.googleapis.com/storage/v1/b/{}/o/{}?alt=media",
            self.bucket,
            urlenc(object)
        )
    }

    fn list_url(&self, prefix: &str) -> String {
        format!(
            "https://storage.googleapis.com/storage/v1/b/{}/o?prefix={}",
            self.bucket,
            urlenc(prefix)
        )
    }

    fn delete_url(&self, object: &str) -> String {
        format!(
            "https://storage.googleapis.com/storage/v1/b/{}/o/{}",
            self.bucket,
            urlenc(object)
        )
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.access_token)
    }

    fn obj_name(&self, workspace_id: &str, name: &str) -> String {
        format!("{workspace_id}/{name}")
    }
}

#[async_trait]
impl BackupProvider for GcsProvider {
    async fn upload(
        &self,
        workspace_id: &str,
        manifest: &BackupManifest,
        encrypted: &[u8],
    ) -> Result<()> {
        let obj = self.obj_name(workspace_id, &format!("{}.bin", manifest.id));
        let resp = self
            .client
            .post(self.upload_url(&obj))
            .header("authorization", self.auth())
            .header("content-type", "application/octet-stream")
            .body(encrypted.to_vec())
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("GCS upload failed ({st}): {body}"));
        }
        let mf_bytes = serde_json::to_vec(manifest)?;
        let mf_obj = self.obj_name(workspace_id, &format!("{}.manifest.json", manifest.id));
        let mf_resp = self
            .client
            .post(self.upload_url(&mf_obj))
            .header("authorization", self.auth())
            .header("content-type", "application/json")
            .body(mf_bytes)
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            let st = mf_resp.status();
            let body = mf_resp.text().await.unwrap_or_default();
            return Err(anyhow!("GCS manifest upload failed ({st}): {body}"));
        }
        Ok(())
    }

    async fn download(
        &self,
        workspace_id: &str,
        backup_id: &str,
    ) -> Result<(BackupManifest, Vec<u8>)> {
        let mf_obj = self.obj_name(workspace_id, &format!("{backup_id}.manifest.json"));
        let mf_resp = self
            .client
            .get(self.download_url(&mf_obj))
            .header("authorization", self.auth())
            .send()
            .await?;
        if !mf_resp.status().is_success() {
            return Err(anyhow!("GCS: manifest not found for {backup_id}"));
        }
        let manifest: BackupManifest = mf_resp.json().await?;

        let obj = self.obj_name(workspace_id, &format!("{backup_id}.bin"));
        let obj_resp = self
            .client
            .get(self.download_url(&obj))
            .header("authorization", self.auth())
            .send()
            .await?;
        if !obj_resp.status().is_success() {
            return Err(anyhow!("GCS: payload not found for {backup_id}"));
        }
        Ok((manifest, obj_resp.bytes().await?.to_vec()))
    }

    async fn list(&self, workspace_id: &str) -> Result<Vec<BackupManifest>> {
        let prefix = format!("{workspace_id}/");
        let resp = self
            .client
            .get(self.list_url(&prefix))
            .header("authorization", self.auth())
            .send()
            .await?;
        if !resp.status().is_success() {
            return Ok(vec![]);
        }
        let body: serde_json::Value = resp.json().await.unwrap_or_default();
        let items = body
            .get("items")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut manifests = Vec::new();
        for item in &items {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if !name.ends_with(".manifest.json") {
                continue;
            }
            let fname = name.rsplit('/').next().unwrap_or_default();
            let backup_id = fname.trim_end_matches(".manifest.json");
            if let Ok((m, _)) = self.download(workspace_id, backup_id).await {
                manifests.push(m);
            }
        }
        Ok(manifests)
    }

    async fn delete(&self, workspace_id: &str, backup_id: &str) -> Result<()> {
        for suffix in [".bin", ".manifest.json"] {
            let obj = self.obj_name(workspace_id, &format!("{backup_id}{suffix}"));
            let _ = self
                .client
                .delete(self.delete_url(&obj))
                .header("authorization", self.auth())
                .send()
                .await;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Factory function — create a provider from string config
// ---------------------------------------------------------------------------

/// Config map passed to [`create_backup_provider`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackupProviderConfig {
    /// "local" | "supabase" | "s3" | "r2" | "azure" | "gcs"
    pub provider: String,
    // --- local ---
    pub backup_dir: Option<String>,
    // --- supabase ---
    pub supabase_url: Option<String>,
    pub supabase_token: Option<String>,
    pub supabase_bucket: Option<String>,
    // --- s3 ---
    pub s3_region: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_access_key: Option<String>,
    pub s3_secret_key: Option<String>,
    pub s3_endpoint: Option<String>,
    // --- r2 ---
    pub r2_account_id: Option<String>,
    pub r2_bucket: Option<String>,
    pub r2_access_key: Option<String>,
    pub r2_secret_key: Option<String>,
    // --- azure ---
    pub azure_account: Option<String>,
    pub azure_container: Option<String>,
    pub azure_sas_token: Option<String>,
    // --- gcs ---
    pub gcs_bucket: Option<String>,
    pub gcs_access_token: Option<String>,
}

/// Create a `Box<dyn BackupProvider>` from a config map.
pub fn create_backup_provider(cfg: &BackupProviderConfig) -> Result<Box<dyn BackupProvider>> {
    match cfg.provider.as_str() {
        "local" => {
            let dir = cfg
                .backup_dir
                .clone()
                .ok_or_else(|| anyhow!("backup_dir required for local provider"))?;
            Ok(Box::new(LocalProvider {
                backup_dir: std::path::PathBuf::from(dir),
            }))
        }
        "supabase" => {
            let url = cfg
                .supabase_url
                .clone()
                .ok_or_else(|| anyhow!("supabase_url required"))?;
            let token = cfg
                .supabase_token
                .clone()
                .ok_or_else(|| anyhow!("supabase_token required"))?;
            let bucket = cfg
                .supabase_bucket
                .clone()
                .unwrap_or_else(|| "brainiak-backups".to_string());
            Ok(Box::new(SupabaseStorageProvider::new(url, token, bucket)))
        }
        "s3" => {
            let region = cfg
                .s3_region
                .clone()
                .unwrap_or_else(|| "us-east-1".to_string());
            let bucket = cfg
                .s3_bucket
                .clone()
                .ok_or_else(|| anyhow!("s3_bucket required"))?;
            let ak = cfg
                .s3_access_key
                .clone()
                .ok_or_else(|| anyhow!("s3_access_key required"))?;
            let sk = cfg
                .s3_secret_key
                .clone()
                .ok_or_else(|| anyhow!("s3_secret_key required"))?;
            Ok(Box::new(S3Provider::new(
                region,
                bucket,
                ak,
                sk,
                cfg.s3_endpoint.clone(),
            )))
        }
        "r2" => {
            let account = cfg
                .r2_account_id
                .clone()
                .ok_or_else(|| anyhow!("r2_account_id required"))?;
            let bucket = cfg
                .r2_bucket
                .clone()
                .ok_or_else(|| anyhow!("r2_bucket required"))?;
            let ak = cfg
                .r2_access_key
                .clone()
                .ok_or_else(|| anyhow!("r2_access_key required"))?;
            let sk = cfg
                .r2_secret_key
                .clone()
                .ok_or_else(|| anyhow!("r2_secret_key required"))?;
            Ok(Box::new(R2Provider::new(account, bucket, ak, sk)))
        }
        "azure" => {
            let account = cfg
                .azure_account
                .clone()
                .ok_or_else(|| anyhow!("azure_account required"))?;
            let container = cfg
                .azure_container
                .clone()
                .ok_or_else(|| anyhow!("azure_container required"))?;
            let sas = cfg
                .azure_sas_token
                .clone()
                .ok_or_else(|| anyhow!("azure_sas_token required"))?;
            Ok(Box::new(AzureBlobProvider::new(account, container, sas)))
        }
        "gcs" => {
            let bucket = cfg
                .gcs_bucket
                .clone()
                .ok_or_else(|| anyhow!("gcs_bucket required"))?;
            let token = cfg
                .gcs_access_token
                .clone()
                .ok_or_else(|| anyhow!("gcs_access_token required"))?;
            Ok(Box::new(GcsProvider::new(bucket, token)))
        }
        other => Err(anyhow!(
            "unknown backup provider: '{}'\nValid: local, supabase, s3, r2, azure, gcs",
            other
        )),
    }
}
