//! Security module — the secret firewall.
//!
//! This module ensures that secrets, API keys, tokens, and private keys
//! never leave the local environment. Every request is scanned, secrets
//! are replaced with secure placeholders, and rehydration only happens
//! locally in the final response under strict policy control.
//!
//! Flow:
//! ```text
//! scan request -> detect secrets -> replace with placeholders
//!   -> store in vault -> forward redacted request
//!   -> receive response -> safe rehydration -> return to Copilot
//! ```
//!
//! All redaction/rehydration events are logged to the policy audit log.

pub mod audit;
pub mod audit_mode;
pub mod encryption;
pub mod redactor;
pub mod rehydrator;
pub mod scanner;
pub mod vault;

pub use audit::{AuditEvent, PolicyAuditLogger};
pub use redactor::{RedactionResult, Redactor};
pub use rehydrator::{RehydrationPolicy, Rehydrator};
pub use scanner::{SecretMatch, SecretScanner, SecretType};
pub use vault::{PlaceholderId, SecretVault, VaultEntry};
