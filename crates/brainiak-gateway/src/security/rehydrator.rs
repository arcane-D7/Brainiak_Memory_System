//! Safe rehydrator — replaces placeholders with original secrets in responses.
//!
//! The rehydrator only replaces placeholders that:
//! 1. Existed in the original sanitized prompt (not model-invented)
//! 2. Are authorized for rehydration (policy check)
//! 3. Are in the final local response (never sent to the provider)
//!
//! Risk mitigation: If the model invents a placeholder like
//! `<SECRET_REF:github_token>`, it will NOT be rehydrated because it
//! doesn't match any real placeholder ID in the request's secret map.

use crate::security::vault::{PlaceholderId, SecretVault};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// The policy that controls whether rehydration is allowed.
#[derive(Debug, Clone)]
pub struct RehydrationPolicy {
    /// Whether rehydration is globally enabled.
    pub enabled: bool,
    /// Whether to rehydrate in tool call arguments.
    pub rehydrate_in_tool_calls: bool,
    /// Whether to rehydrate in message content.
    pub rehydrate_in_content: bool,
}

impl Default for RehydrationPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            rehydrate_in_tool_calls: true,
            rehydrate_in_content: true,
        }
    }
}

/// The result of a rehydration operation.
#[derive(Debug, Clone, Default)]
pub struct RehydrationResult {
    /// The rehydrated text (with placeholders replaced by secrets).
    pub rehydrated_text: String,
    /// The number of placeholders that were rehydrated.
    pub rehydrated_count: usize,
    /// The number of placeholders that were skipped (not authorized or not found).
    pub skipped_count: usize,
    /// The number of model-invented placeholders that were detected and rejected.
    pub rejected_invented_count: usize,
}

// ---------------------------------------------------------------------------
// Rehydrator
// ---------------------------------------------------------------------------

/// Safely rehydrates placeholders in responses.
///
/// The rehydrator only replaces placeholders that existed in the original
/// request's secret map. Model-invented placeholders are rejected.
pub struct Rehydrator {
    vault: SecretVault,
    policy: RehydrationPolicy,
}

impl Rehydrator {
    /// Creates a new rehydrator with the given vault and default policy.
    pub fn new(vault: SecretVault) -> Self {
        Self {
            vault,
            policy: RehydrationPolicy::default(),
        }
    }

    /// Creates a new rehydrator with a custom policy.
    pub fn with_policy(vault: SecretVault, policy: RehydrationPolicy) -> Self {
        Self { vault, policy }
    }

    /// Rehydrates placeholders in a response text.
    ///
    /// Only placeholders that:
    /// 1. Exist in the `authorized_placeholders` set (from the original request)
    /// 2. Are authorized for rehydration in the vault
    /// 3. Match the exact generated ID format
    ///
    /// ...will be rehydrated. Model-invented placeholders are rejected.
    ///
    /// # Arguments
    ///
    /// * `text` - The response text containing placeholders
    /// * `authorized_placeholders` - The placeholders from the original request
    pub fn rehydrate(
        &self,
        text: &str,
        authorized_placeholders: &[PlaceholderId],
    ) -> RehydrationResult {
        if !self.policy.enabled {
            return RehydrationResult {
                rehydrated_text: text.to_string(),
                ..Default::default()
            };
        }

        let mut result = text.to_string();
        let mut rehydrated_count = 0;
        let mut skipped_count = 0;
        let mut rejected_invented_count = 0;

        // Find all placeholder-like strings in the text
        let placeholders_found = find_all_placeholders(text);

        for found in placeholders_found {
            // Check if this placeholder is in the authorized set
            let is_authorized = authorized_placeholders.iter().any(|p| p == &found);

            if !is_authorized {
                // This is a model-invented placeholder — reject it
                rejected_invented_count += 1;
                continue;
            }

            // Check if rehydration is allowed for this placeholder
            if !self.vault.is_rehydrate_allowed(&found) {
                skipped_count += 1;
                continue;
            }

            // Retrieve the original secret
            if let Some(secret) = self.vault.retrieve(&found) {
                result = result.replace(&found.to_placeholder_string(), &secret);
                rehydrated_count += 1;
            } else {
                skipped_count += 1;
            }
        }

        RehydrationResult {
            rehydrated_text: result,
            rehydrated_count,
            skipped_count,
            rejected_invented_count,
        }
    }

    /// Rehydrates placeholders in a JSON value.
    pub fn rehydrate_json(
        &self,
        value: &serde_json::Value,
        authorized_placeholders: &[PlaceholderId],
    ) -> (serde_json::Value, RehydrationResult) {
        let mut total_result = RehydrationResult::default();

        let rehydrated =
            self.rehydrate_json_inner(value, authorized_placeholders, &mut total_result);

        (rehydrated, total_result)
    }

    fn rehydrate_json_inner(
        &self,
        value: &serde_json::Value,
        authorized: &[PlaceholderId],
        total: &mut RehydrationResult,
    ) -> serde_json::Value {
        match value {
            serde_json::Value::String(s) => {
                let result = self.rehydrate(s, authorized);
                total.rehydrated_count += result.rehydrated_count;
                total.skipped_count += result.skipped_count;
                total.rejected_invented_count += result.rejected_invented_count;
                serde_json::Value::String(result.rehydrated_text)
            }
            serde_json::Value::Array(arr) => {
                let rehydrated: Vec<serde_json::Value> = arr
                    .iter()
                    .map(|v| self.rehydrate_json_inner(v, authorized, total))
                    .collect();
                serde_json::Value::Array(rehydrated)
            }
            serde_json::Value::Object(obj) => {
                let mut rehydrated = serde_json::Map::new();
                for (k, v) in obj {
                    let r = self.rehydrate_json_inner(v, authorized, total);
                    rehydrated.insert(k.clone(), r);
                }
                serde_json::Value::Object(rehydrated)
            }
            _ => value.clone(),
        }
    }
}

/// Finds all placeholder-like strings in a text.
///
/// Returns a list of parsed PlaceholderIds. Strings that look like placeholders
/// but don't parse correctly are ignored.
fn find_all_placeholders(text: &str) -> Vec<PlaceholderId> {
    let mut result = Vec::new();
    let mut search_start = 0;

    while let Some(start) = text[search_start..].find("<SECRET_REF:") {
        let abs_start = search_start + start;
        if let Some(end_rel) = text[abs_start..].find('>') {
            let abs_end = abs_start + end_rel + 1;
            let placeholder_str = &text[abs_start..abs_end];
            if let Some(p) = PlaceholderId::parse(placeholder_str) {
                result.push(p);
            }
            search_start = abs_end;
        } else {
            break;
        }
    }

    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::scanner::SecretType;
    use crate::security::vault::StoragePolicy;

    fn setup_vault_with_secret(
        request_id: &str,
        item_id: u32,
        secret: &str,
        rehydrate_allowed: bool,
    ) -> (SecretVault, PlaceholderId) {
        let vault = SecretVault::new();
        let placeholder = vault.store(
            request_id,
            item_id,
            secret,
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            rehydrate_allowed,
        );
        (vault, placeholder)
    }

    #[test]
    fn rehydrates_authorized_placeholder() {
        let (vault, placeholder) = setup_vault_with_secret("req_1", 0, "sk-secret123", true);
        let rehydrator = Rehydrator::new(vault);

        let text = format!("The key is {}", placeholder.to_placeholder_string());
        let result = rehydrator.rehydrate(&text, std::slice::from_ref(&placeholder));

        assert_eq!(result.rehydrated_text, "The key is sk-secret123");
        assert_eq!(result.rehydrated_count, 1);
        assert_eq!(result.rejected_invented_count, 0);
    }

    #[test]
    fn rejects_model_invented_placeholder() {
        let (vault, real_placeholder) = setup_vault_with_secret("req_1", 0, "sk-real123", true);
        let rehydrator = Rehydrator::new(vault);

        // Model invents a different placeholder
        let invented = PlaceholderId::new("github_token", 0);
        let text = format!("Use {}", invented.to_placeholder_string());
        let result = rehydrator.rehydrate(&text, std::slice::from_ref(&real_placeholder));

        assert_eq!(result.rehydrated_count, 0);
        assert_eq!(result.rejected_invented_count, 1);
        // The invented placeholder should NOT be replaced
        assert!(
            result
                .rehydrated_text
                .contains("<SECRET_REF:github_token:0>")
        );
    }

    #[test]
    fn skips_placeholder_not_authorized_for_rehydration() {
        let (vault, placeholder) = setup_vault_with_secret("req_1", 0, "sk-secret123", false);
        let rehydrator = Rehydrator::new(vault);

        let text = format!("Key: {}", placeholder.to_placeholder_string());
        let result = rehydrator.rehydrate(&text, &[placeholder]);

        assert_eq!(result.rehydrated_count, 0);
        assert_eq!(result.skipped_count, 1);
        // Placeholder remains in the text
        assert!(result.rehydrated_text.contains("<SECRET_REF:"));
    }

    #[test]
    fn does_not_rehydrate_when_disabled() {
        let (vault, placeholder) = setup_vault_with_secret("req_1", 0, "sk-secret123", true);
        let policy = RehydrationPolicy {
            enabled: false,
            ..Default::default()
        };
        let rehydrator = Rehydrator::with_policy(vault, policy);

        let text = format!("Key: {}", placeholder.to_placeholder_string());
        let result = rehydrator.rehydrate(&text, &[placeholder]);

        assert_eq!(result.rehydrated_count, 0);
        assert!(result.rehydrated_text.contains("<SECRET_REF:"));
    }

    #[test]
    fn rehydrates_multiple_placeholders() {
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
            SecretType::GitHubToken,
            StoragePolicy::MemoryOnly,
            true,
        );

        let rehydrator = Rehydrator::new(vault);
        let text = format!(
            "Keys: {} and {}",
            p1.to_placeholder_string(),
            p2.to_placeholder_string()
        );
        let result = rehydrator.rehydrate(&text, &[p1, p2]);

        assert_eq!(result.rehydrated_count, 2);
        assert_eq!(result.rehydrated_text, "Keys: secret1 and secret2");
    }

    #[test]
    fn handles_text_without_placeholders() {
        let vault = SecretVault::new();
        let rehydrator = Rehydrator::new(vault);

        let result = rehydrator.rehydrate("No placeholders here", &[]);

        assert_eq!(result.rehydrated_count, 0);
        assert_eq!(result.rehydrated_text, "No placeholders here");
    }

    #[test]
    fn rehydrates_json_value() {
        let (vault, placeholder) = setup_vault_with_secret("req_1", 0, "sk-secret123", true);
        let rehydrator = Rehydrator::new(vault);

        let json = serde_json::json!({
            "content": format!("Key: {}", placeholder.to_placeholder_string())
        });
        let (rehydrated, result) = rehydrator.rehydrate_json(&json, &[placeholder]);

        assert_eq!(result.rehydrated_count, 1);
        assert_eq!(rehydrated["content"], "Key: sk-secret123");
    }

    #[test]
    fn rehydrates_nested_json() {
        let vault = SecretVault::new();
        let p1 = vault.store(
            "req_1",
            0,
            "secret1",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        let rehydrator = Rehydrator::new(vault);

        let json = serde_json::json!({
            "choices": [{
                "message": {
                    "content": format!("Use {}", p1.to_placeholder_string())
                }
            }]
        });
        let (rehydrated, result) = rehydrator.rehydrate_json(&json, &[p1]);

        assert_eq!(result.rehydrated_count, 1);
        assert_eq!(
            rehydrated["choices"][0]["message"]["content"],
            "Use secret1"
        );
    }

    #[test]
    fn find_all_placeholders_extracts_correctly() {
        let text = "before <SECRET_REF:req_1:0> middle <SECRET_REF:req_1:1> after";
        let found = find_all_placeholders(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].item_id, 0);
        assert_eq!(found[1].item_id, 1);
    }

    #[test]
    fn mixed_authorized_and_invented() {
        let vault = SecretVault::new();
        let real = vault.store(
            "req_1",
            0,
            "real_secret",
            SecretType::OpenAiKey,
            StoragePolicy::MemoryOnly,
            true,
        );
        let rehydrator = Rehydrator::new(vault);

        let invented = PlaceholderId::new("fake", 99);
        let text = format!(
            "Real: {} Fake: {}",
            real.to_placeholder_string(),
            invented.to_placeholder_string()
        );
        let result = rehydrator.rehydrate(&text, &[real]);

        assert_eq!(result.rehydrated_count, 1);
        assert_eq!(result.rejected_invented_count, 1);
        assert!(result.rehydrated_text.contains("real_secret"));
        assert!(result.rehydrated_text.contains("<SECRET_REF:fake:99>"));
    }
}
