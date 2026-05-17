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
    // Restrict to owner-only read/write on Unix to prevent key leakage.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600))?;
    }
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
}
