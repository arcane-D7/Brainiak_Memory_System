//! Request redactor — replaces secrets with secure placeholders.
//!
//! The redactor scans all request surfaces for secrets and replaces them
//! with secure placeholders. The original secrets are stored in the vault
//! (memory-only) so they can be rehydrated later in the response.
//!
//! Surfaces scanned:
//! - User messages
//! - System messages
//! - Injected context
//! - File snippets
//! - Terminal output
//! - Tool arguments
//! - Tool results
//! - Conversation history

use crate::canonical::BrainiakCanonicalRequest;
use crate::security::scanner::{SecretScanner, SecretType};
use crate::security::vault::{PlaceholderId, SecretVault, StoragePolicy};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// The result of redacting a request.
#[derive(Debug, Clone)]
pub struct RedactionResult {
    /// The redacted request (secrets replaced with placeholders).
    pub redacted_request: BrainiakCanonicalRequest,
    /// The placeholders created during redaction.
    pub placeholders: Vec<PlaceholderId>,
    /// The number of secrets detected.
    pub secrets_detected: usize,
    /// The number of secrets redacted.
    pub secrets_redacted: usize,
    /// The types of secrets detected.
    pub secret_types: Vec<SecretType>,
}

// ---------------------------------------------------------------------------
// Redactor
// ---------------------------------------------------------------------------

/// Redacts secrets from requests, replacing them with secure placeholders.
pub struct Redactor {
    scanner: SecretScanner,
    vault: SecretVault,
}

/// Context for redacting JSON values.
struct RedactionContext<'a> {
    request_id: &'a str,
    item_counter: &'a mut u32,
    placeholders: &'a mut Vec<crate::security::vault::PlaceholderId>,
    secrets_detected: &'a mut usize,
    secrets_redacted: &'a mut usize,
    secret_types: &'a mut Vec<crate::security::scanner::SecretType>,
}

impl Default for Redactor {
    fn default() -> Self {
        Self::new()
    }
}

impl Redactor {
    /// Creates a new redactor with a fresh scanner and vault.
    pub fn new() -> Self {
        Self {
            scanner: SecretScanner::new(),
            vault: SecretVault::new(),
        }
    }

    /// Creates a redactor with a custom scanner and vault.
    pub fn with_scanner_and_vault(scanner: SecretScanner, vault: SecretVault) -> Self {
        Self { scanner, vault }
    }

    /// Returns a reference to the vault.
    pub fn vault(&self) -> &SecretVault {
        &self.vault
    }

    /// Returns a reference to the scanner.
    pub fn scanner(&self) -> &SecretScanner {
        &self.scanner
    }

    /// Redacts secrets from a canonical request.
    ///
    /// This scans all messages in the request, replaces secrets with
    /// placeholders, and stores the originals in the vault.
    pub fn redact(&self, request: &BrainiakCanonicalRequest, request_id: &str) -> RedactionResult {
        let mut redacted = request.clone();
        let mut placeholders = Vec::new();
        let mut secrets_detected = 0;
        let mut secrets_redacted = 0;
        let mut secret_types = Vec::new();
        let mut item_counter: u32 = 0;

        // Redact each message
        for message in &mut redacted.messages {
            let (redacted_content, msg_placeholders, msg_count) =
                self.redact_text(&message.content, request_id, &mut item_counter);

            message.content = redacted_content;
            placeholders.extend(msg_placeholders);
            secrets_detected += msg_count.detected;
            secrets_redacted += msg_count.redacted;
            secret_types.extend(msg_count.types);

            // Redact tool calls if present
            if let Some(tool_calls) = &message.tool_calls {
                let mut ctx = RedactionContext {
                    request_id,
                    item_counter: &mut item_counter,
                    placeholders: &mut placeholders,
                    secrets_detected: &mut secrets_detected,
                    secrets_redacted: &mut secrets_redacted,
                    secret_types: &mut secret_types,
                };
                let redacted_json = self.redact_json_value(tool_calls, &mut ctx);
                message.tool_calls = Some(redacted_json);
            }
        }

        // Redact tool definitions (parameters might contain example secrets)
        if let Some(tools) = &mut redacted.tools {
            for tool in tools {
                let mut ctx = RedactionContext {
                    request_id,
                    item_counter: &mut item_counter,
                    placeholders: &mut placeholders,
                    secrets_detected: &mut secrets_detected,
                    secrets_redacted: &mut secrets_redacted,
                    secret_types: &mut secret_types,
                };
                tool.parameters = self.redact_json_value(&tool.parameters, &mut ctx);
            }
        }

        // Deduplicate secret types
        secret_types.sort();
        secret_types.dedup();

        RedactionResult {
            redacted_request: redacted,
            placeholders,
            secrets_detected,
            secrets_redacted,
            secret_types,
        }
    }

    /// Redacts secrets from a text string.
    ///
    /// Returns the redacted text, the placeholders created, and counts.
    fn redact_text(
        &self,
        text: &str,
        request_id: &str,
        item_counter: &mut u32,
    ) -> (String, Vec<PlaceholderId>, RedactionCounts) {
        let matches = self.scanner.scan(text);

        if matches.is_empty() {
            return (text.to_string(), Vec::new(), RedactionCounts::default());
        }

        let mut result = String::with_capacity(text.len());
        let mut last_end = 0;
        let mut placeholders = Vec::new();
        let mut counts = RedactionCounts::default();

        for m in &matches {
            // Append text before the match
            result.push_str(&text[last_end..m.start]);

            // Determine storage policy based on secret type
            let (policy, rehydrate_allowed) = storage_policy_for(&m.secret_type);

            // Store the secret and get the placeholder
            let placeholder = self.vault.store(
                request_id,
                *item_counter,
                &m.value,
                m.secret_type.clone(),
                policy.clone(),
                rehydrate_allowed,
            );

            // Append the placeholder string
            result.push_str(&placeholder.to_placeholder_string());

            placeholders.push(placeholder);
            counts.detected += 1;
            if policy != StoragePolicy::NeverStore || rehydrate_allowed {
                counts.redacted += 1;
            } else {
                counts.redacted += 1; // Still redacted (replaced with placeholder)
            }
            counts.types.push(m.secret_type.clone());

            *item_counter += 1;
            last_end = m.end;
        }

        // Append remaining text
        result.push_str(&text[last_end..]);

        (result, placeholders, counts)
    }

    /// Redacts secrets from an arbitrary text string.
    ///
    /// Returns the redacted text with known secrets replaced by `[REDACTED]`.
    /// This is useful for sanitizing tool output before returning it to callers.
    pub fn redact_output(&self, text: &str) -> String {
        let matches = self.scanner.scan(text);
        if matches.is_empty() {
            return text.to_string();
        }

        let mut result = String::with_capacity(text.len());
        let mut last_end = 0;

        for m in &matches {
            result.push_str(&text[last_end..m.start]);
            result.push_str("[REDACTED]");
            last_end = m.end;
        }

        result.push_str(&text[last_end..]);
        result
    }

    /// Redacts secrets from a JSON value (used for tool calls, parameters, etc.).
    fn redact_json_value(
        &self,
        value: &serde_json::Value,
        ctx: &mut RedactionContext,
    ) -> serde_json::Value {
        match value {
            serde_json::Value::String(s) => {
                let (redacted, mut msg_placeholders, counts) =
                    self.redact_text(s, ctx.request_id, ctx.item_counter);
                ctx.placeholders.append(&mut msg_placeholders);
                *ctx.secrets_detected += counts.detected;
                *ctx.secrets_redacted += counts.redacted;
                ctx.secret_types.extend(counts.types);
                serde_json::Value::String(redacted)
            }
            serde_json::Value::Array(arr) => {
                let redacted: Vec<serde_json::Value> =
                    arr.iter().map(|v| self.redact_json_value(v, ctx)).collect();
                serde_json::Value::Array(redacted)
            }
            serde_json::Value::Object(obj) => {
                let mut redacted = serde_json::Map::new();
                for (k, v) in obj {
                    let redacted_v = self.redact_json_value(v, ctx);
                    redacted.insert(k.clone(), redacted_v);
                }
                serde_json::Value::Object(redacted)
            }
            _ => value.clone(),
        }
    }
}

/// Internal counts for redaction.
#[derive(Default)]
struct RedactionCounts {
    detected: usize,
    redacted: usize,
    types: Vec<SecretType>,
}

/// Determines the storage policy for a secret type.
///
/// Private keys are never stored (NeverStore).
/// All other secrets are stored in memory (MemoryOnly).
fn storage_policy_for(secret_type: &SecretType) -> (StoragePolicy, bool) {
    match secret_type {
        SecretType::PrivateKey => (StoragePolicy::NeverStore, false),
        SecretType::PasswordInUrl => (StoragePolicy::MemoryOnly, true),
        SecretType::DatabaseUrl => (StoragePolicy::MemoryOnly, true),
        _ => (StoragePolicy::MemoryOnly, true),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::BrainiakCanonicalMessage;

    fn make_request_with_content(content: &str) -> BrainiakCanonicalRequest {
        BrainiakCanonicalRequest {
            model: "test-model".to_string(),
            messages: vec![BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: content.to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        }
    }

    #[test]
    fn redacts_openai_key_from_message() {
        let redactor = Redactor::new();
        let request =
            make_request_with_content("My key is sk-abc123def456ghi789jkl012mno345pqr678");
        let result = redactor.redact(&request, "req_1");

        assert_eq!(result.secrets_detected, 1);
        assert_eq!(result.secrets_redacted, 1);
        assert_eq!(result.placeholders.len(), 1);
        assert!(
            !result.redacted_request.messages[0]
                .content
                .contains("sk-abc123")
        );
        assert!(
            result.redacted_request.messages[0]
                .content
                .contains("<SECRET_REF:req_1:0>")
        );
    }

    #[test]
    fn redacts_multiple_secrets() {
        let redactor = Redactor::new();
        let request = make_request_with_content(
            "Key1: sk-abc123def456ghi789jkl012mno345pqr678, Key2: ghp_1234567890abcdefghijklmnopqrstuvwxyz",
        );
        let result = redactor.redact(&request, "req_1");

        assert_eq!(result.secrets_detected, 2);
        assert_eq!(result.placeholders.len(), 2);
    }

    #[test]
    fn does_not_redact_normal_text() {
        let redactor = Redactor::new();
        let request = make_request_with_content("This is a normal message with no secrets.");
        let result = redactor.redact(&request, "req_1");

        assert_eq!(result.secrets_detected, 0);
        assert!(result.placeholders.is_empty());
        assert_eq!(
            result.redacted_request.messages[0].content,
            "This is a normal message with no secrets."
        );
    }

    #[test]
    fn redacts_private_key_with_never_store() {
        let redactor = Redactor::new();
        let key = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQDdQ\n-----END PRIVATE KEY-----";
        let request = make_request_with_content(key);
        let result = redactor.redact(&request, "req_1");

        assert_eq!(result.secrets_detected, 1);
        let placeholder = &result.placeholders[0];
        // Private keys are never stored — retrieval returns None
        assert!(redactor.vault().retrieve(placeholder).is_none());
    }

    #[test]
    fn redacts_database_url() {
        let redactor = Redactor::new();
        let request = make_request_with_content("DB: postgres://user:secretpass@localhost:5432/db");
        let result = redactor.redact(&request, "req_1");

        assert!(result.secrets_detected >= 1);
        assert!(
            !result.redacted_request.messages[0]
                .content
                .contains("secretpass")
        );
    }

    #[test]
    fn redacts_jwt_token() {
        let redactor = Redactor::new();
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryA4voXRcqL0U5j1vF8hXm8Y8cQ8m6mJQ8m6m";
        let request = make_request_with_content(jwt);
        let result = redactor.redact(&request, "req_1");

        assert!(result.secrets_detected >= 1);
        assert!(
            result.redacted_request.messages[0]
                .content
                .contains("<SECRET_REF:")
        );
    }

    #[test]
    fn redacts_multiple_messages() {
        let redactor = Redactor::new();
        let request = BrainiakCanonicalRequest {
            model: "test".to_string(),
            messages: vec![
                BrainiakCanonicalMessage {
                    role: "user".to_string(),
                    content: "sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                    ..Default::default()
                },
                BrainiakCanonicalMessage {
                    role: "assistant".to_string(),
                    content: "ghp_1234567890abcdefghijklmnopqrstuvwxyz".to_string(),
                    ..Default::default()
                },
            ],
            stream: false,
            ..Default::default()
        };
        let result = redactor.redact(&request, "req_1");

        assert_eq!(result.secrets_detected, 2);
        assert_eq!(result.placeholders.len(), 2);
    }

    #[test]
    fn preserves_non_secret_content() {
        let redactor = Redactor::new();
        let request =
            make_request_with_content("Before sk-abc123def456ghi789jkl012mno345pqr678 After");
        let result = redactor.redact(&request, "req_1");

        let content = &result.redacted_request.messages[0].content;
        assert!(content.starts_with("Before "));
        assert!(content.ends_with(" After"));
    }

    #[test]
    fn secret_types_are_collected() {
        let redactor = Redactor::new();
        let request = make_request_with_content(
            "sk-abc123def456ghi789jkl012mno345pqr678 ghp_1234567890abcdefghijklmnopqrstuvwxyz",
        );
        let result = redactor.redact(&request, "req_1");

        assert!(result.secret_types.contains(&SecretType::OpenAiKey));
        assert!(result.secret_types.contains(&SecretType::GitHubToken));
    }
}
