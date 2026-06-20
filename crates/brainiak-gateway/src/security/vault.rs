//! Placeholder vault — stores secret mappings in memory.
//!
//! The vault stores the mapping between secure placeholders and the original
//! secrets. Secrets are stored in memory by default and never persisted to disk.
//!
//! Placeholder format: `<SECRET_REF:req_id:item_id>`
//!
//! Storage policies:
//! - `memory_only` — preferred for sensitive secrets (default)
//! - `encrypted_sqlite` — optional, for session-scoped secrets
//! - `never_store` — for complete private keys (not stored at all)
//!
//! If fingerprinting is needed: `HMAC-SHA256(secret, local_machine_key)`
//! — never SHA-256 pure.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::security::scanner::SecretType;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A placeholder ID that references a stored secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlaceholderId {
    /// The request ID this placeholder belongs to.
    pub request_id: String,
    /// The item index within the request.
    pub item_id: u32,
}

impl PlaceholderId {
    /// Creates a new placeholder ID.
    pub fn new(request_id: impl Into<String>, item_id: u32) -> Self {
        Self {
            request_id: request_id.into(),
            item_id,
        }
    }

    /// Formats the placeholder as a string: `<SECRET_REF:req_id:item_id>`
    pub fn to_placeholder_string(&self) -> String {
        format!("<SECRET_REF:{}:{}>", self.request_id, self.item_id)
    }

    /// Parses a placeholder string back to a PlaceholderId.
    ///
    /// Returns `None` if the string is not a valid placeholder.
    pub fn parse(s: &str) -> Option<Self> {
        let inner = s.strip_prefix("<SECRET_REF:")?.strip_suffix('>')?;
        let mut parts = inner.splitn(2, ':');
        let request_id = parts.next()?.to_string();
        let item_id: u32 = parts.next()?.parse().ok()?;
        Some(Self {
            request_id,
            item_id,
        })
    }
}

/// The storage policy for a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StoragePolicy {
    /// Store in memory only (default, preferred for sensitive secrets).
    #[default]
    MemoryOnly,
    /// Store in encrypted SQLite (optional, for session-scoped secrets).
    EncryptedSqlite,
    /// Never store — for complete private keys.
    NeverStore,
}

/// A vault entry — stores a secret with its metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultEntry {
    /// The placeholder ID for this secret.
    pub placeholder: PlaceholderId,
    /// The original secret value (None if never_store).
    pub secret: Option<String>,
    /// The type of secret.
    pub secret_type: SecretType,
    /// The storage policy for this secret.
    pub storage_policy: StoragePolicy,
    /// Whether rehydration is allowed for this secret.
    pub rehydrate_allowed: bool,
    /// The HMAC fingerprint of the secret (for deduplication).
    pub fingerprint: Option<String>,
}

// ---------------------------------------------------------------------------
// Vault
// ---------------------------------------------------------------------------

/// A memory-only vault that stores secret mappings.
///
/// The vault is thread-safe and stores secrets in memory. Secrets are never
/// persisted to disk unless explicitly using the `EncryptedSqlite` policy
/// (which is not implemented in Sprint 31 — all secrets are `MemoryOnly`).
pub struct SecretVault {
    entries: Arc<Mutex<HashMap<PlaceholderId, VaultEntry>>>,
    /// The local machine key used for HMAC fingerprinting.
    machine_key: Vec<u8>,
}

impl Default for SecretVault {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretVault {
    /// Creates a new empty vault with a random machine key.
    pub fn new() -> Self {
        let machine_key = generate_machine_key();
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            machine_key,
        }
    }

    /// Creates a new vault with a specific machine key (for testing).
    pub fn with_machine_key(machine_key: Vec<u8>) -> Self {
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            machine_key,
        }
    }

    /// Stores a secret in the vault and returns its placeholder.
    ///
    /// If the storage policy is `NeverStore`, the secret value is not stored
    /// (only the fingerprint is kept for deduplication).
    pub fn store(
        &self,
        request_id: &str,
        item_id: u32,
        secret: &str,
        secret_type: SecretType,
        storage_policy: StoragePolicy,
        rehydrate_allowed: bool,
    ) -> PlaceholderId {
        let placeholder = PlaceholderId::new(request_id, item_id);
        let fingerprint = self.compute_fingerprint(secret);

        let stored_secret = match storage_policy {
            StoragePolicy::NeverStore => None,
            _ => Some(secret.to_string()),
        };

        let entry = VaultEntry {
            placeholder: placeholder.clone(),
            secret: stored_secret,
            secret_type,
            storage_policy,
            rehydrate_allowed,
            fingerprint: Some(fingerprint),
        };

        self.entries
            .lock()
            .unwrap()
            .insert(placeholder.clone(), entry);

        placeholder
    }

    /// Retrieves a secret by its placeholder ID.
    ///
    /// Returns `None` if the placeholder is not in the vault or if the
    /// storage policy is `NeverStore`.
    pub fn retrieve(&self, placeholder: &PlaceholderId) -> Option<String> {
        let entries = self.entries.lock().unwrap();
        let entry = entries.get(placeholder)?;
        match entry.storage_policy {
            StoragePolicy::NeverStore => None,
            _ => entry.secret.clone(),
        }
    }

    /// Retrieves a vault entry by its placeholder ID.
    pub fn get_entry(&self, placeholder: &PlaceholderId) -> Option<VaultEntry> {
        self.entries.lock().unwrap().get(placeholder).cloned()
    }

    /// Checks if a placeholder exists in the vault.
    pub fn contains(&self, placeholder: &PlaceholderId) -> bool {
        self.entries.lock().unwrap().contains_key(placeholder)
    }

    /// Checks if rehydration is allowed for a placeholder.
    pub fn is_rehydrate_allowed(&self, placeholder: &PlaceholderId) -> bool {
        self.entries
            .lock()
            .unwrap()
            .get(placeholder)
            .map(|e| e.rehydrate_allowed)
            .unwrap_or(false)
    }

    /// Creates a shared reference to this vault — the new vault points to the
    /// same internal entries. This allows the redactor and rehydrator to
    /// share the same secret mappings.
    pub fn share(&self) -> SecretVault {
        SecretVault {
            entries: Arc::clone(&self.entries),
            machine_key: self.machine_key.clone(),
        }
    }

    /// Removes all entries for a specific request ID.
    pub fn clear_request(&self, request_id: &str) {
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|k, _| k.request_id != request_id);
    }

    /// Clears all entries from the vault.
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    /// Returns the number of entries in the vault.
    pub fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// Returns true if the vault is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.lock().unwrap().is_empty()
    }

    /// Computes the HMAC-SHA256 fingerprint of a secret.
    ///
    /// This is used for deduplication — if the same secret appears multiple
    /// times, it gets the same fingerprint. The fingerprint is NOT reversible.
    fn compute_fingerprint(&self, secret: &str) -> String {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.machine_key).expect("HMAC key length is valid");
        mac.update(secret.as_bytes());
        let result = mac.finalize();
        let bytes = result.into_bytes();
        // Encode as hex
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Generates a random machine key for HMAC fingerprinting.
fn generate_machine_key() -> Vec<u8> {
    use std::time::SystemTime;
    let seed = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut key = Vec::with_capacity(32);
    let mut state = seed;
    for _ in 0..32 {
        // Simple xorshift PRNG
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        key.push((state & 0xFF) as u8);
    }
    key
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_formats_correctly() {
        let p = PlaceholderId::new("req_42", 3);
        assert_eq!(p.to_placeholder_string(), "<SECRET_REF:req_42:3>");
    }

    #[test]
    fn placeholder_parses_correctly() {
        let p = PlaceholderId::parse("<SECRET_REF:req_42:3>").unwrap();
        assert_eq!(p.request_id, "req_42");
        assert_eq!(p.item_id, 3);
    }

    #[test]
    fn placeholder_parse_returns_none_for_invalid() {
        assert!(PlaceholderId::parse("not a placeholder").is_none());
        assert!(PlaceholderId::parse("<SECRET_REF:req_42>").is_none());
        assert!(PlaceholderId::parse("<SECRET_REF:req_42:abc>").is_none());
    }

    #[test]
    fn store_and_retrieve_secret() {
        let vault = SecretVault::new();
        let placeholder = vault.store(
            "req_1",
            0,
            "sk-abc123def456",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );

        assert!(vault.contains(&placeholder));
        let retrieved = vault.retrieve(&placeholder).unwrap();
        assert_eq!(retrieved, "sk-abc123def456");
    }

    #[test]
    fn never_store_policy_does_not_store_secret() {
        let vault = SecretVault::new();
        let placeholder = vault.store(
            "req_1",
            0,
            "-----BEGIN PRIVATE KEY-----\nMIIE...\n-----END PRIVATE KEY-----",
            SecretType::PrivateKey,
            StoragePolicy::NeverStore,
            false,
        );

        assert!(vault.contains(&placeholder));
        assert!(vault.retrieve(&placeholder).is_none());
    }

    #[test]
    fn rehydrate_allowed_check() {
        let vault = SecretVault::new();
        let p1 = vault.store(
            "req_1",
            0,
            "secret1",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        let p2 = vault.store(
            "req_1",
            1,
            "secret2",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            false,
        );

        assert!(vault.is_rehydrate_allowed(&p1));
        assert!(!vault.is_rehydrate_allowed(&p2));
    }

    #[test]
    fn clear_request_removes_entries() {
        let vault = SecretVault::new();
        vault.store(
            "req_1",
            0,
            "s1",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        vault.store(
            "req_2",
            0,
            "s2",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );

        assert_eq!(vault.len(), 2);
        vault.clear_request("req_1");
        assert_eq!(vault.len(), 1);
    }

    #[test]
    fn clear_all_removes_everything() {
        let vault = SecretVault::new();
        vault.store(
            "req_1",
            0,
            "s1",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        vault.store(
            "req_2",
            0,
            "s2",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );

        vault.clear();
        assert!(vault.is_empty());
    }

    #[test]
    fn fingerprint_is_deterministic() {
        let vault = SecretVault::with_machine_key(vec![1, 2, 3, 4]);
        let p1 = vault.store(
            "req_1",
            0,
            "same_secret",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        let p2 = vault.store(
            "req_1",
            1,
            "same_secret",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );

        let e1 = vault.get_entry(&p1).unwrap();
        let e2 = vault.get_entry(&p2).unwrap();
        assert_eq!(e1.fingerprint, e2.fingerprint);
    }

    #[test]
    fn fingerprint_differs_for_different_secrets() {
        let vault = SecretVault::new();
        let p1 = vault.store(
            "req_1",
            0,
            "secret_a",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        let p2 = vault.store(
            "req_1",
            1,
            "secret_b",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );

        let e1 = vault.get_entry(&p1).unwrap();
        let e2 = vault.get_entry(&p2).unwrap();
        assert_ne!(e1.fingerprint, e2.fingerprint);
    }

    #[test]
    fn retrieve_nonexistent_returns_none() {
        let vault = SecretVault::new();
        let placeholder = PlaceholderId::new("nonexistent", 0);
        assert!(vault.retrieve(&placeholder).is_none());
    }

    #[test]
    fn is_rehydrate_allowed_returns_false_for_nonexistent() {
        let vault = SecretVault::new();
        let placeholder = PlaceholderId::new("nonexistent", 0);
        assert!(!vault.is_rehydrate_allowed(&placeholder));
    }
}
