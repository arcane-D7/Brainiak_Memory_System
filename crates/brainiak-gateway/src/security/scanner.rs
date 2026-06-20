//! Secret scanner — detects API keys, tokens, private keys, and other secrets.
//!
//! This module scans text for known secret patterns using regex and
//! entropy detection. It identifies:
//! - API keys (OpenAI, Anthropic, OpenRouter, Umans)
//! - GitHub tokens
//! - JWT
//! - Private keys (SSH, PGP)
//! - Database URLs
//! - Cloud credentials (AWS, GCP, Azure)
//! - Generic high-entropy strings

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// The type of secret detected by the scanner.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretType {
    OpenAiKey,
    AnthropicKey,
    OpenRouterKey,
    UmansKey,
    GitHubToken,
    Jwt,
    PrivateKey,
    DatabaseUrl,
    AwsAccessKey,
    AwsSecretKey,
    GoogleApiKey,
    AzureKey,
    StripeKey,
    SupabaseKey,
    GenericHighEntropy,
    PasswordInUrl,
    /// Raw .env file content (KEY=VALUE patterns).
    EnvFile,
}

impl SecretType {
    /// Returns a human-readable label for the secret type.
    pub fn label(&self) -> &'static str {
        match self {
            Self::OpenAiKey => "OpenAI API Key",
            Self::AnthropicKey => "Anthropic API Key",
            Self::OpenRouterKey => "OpenRouter API Key",
            Self::UmansKey => "Umans API Key",
            Self::GitHubToken => "GitHub Token",
            Self::Jwt => "JWT Token",
            Self::PrivateKey => "Private Key",
            Self::DatabaseUrl => "Database URL",
            Self::AwsAccessKey => "AWS Access Key",
            Self::AwsSecretKey => "AWS Secret Key",
            Self::GoogleApiKey => "Google API Key",
            Self::AzureKey => "Azure Key",
            Self::StripeKey => "Stripe Key",
            Self::SupabaseKey => "Supabase Key",
            Self::GenericHighEntropy => "High-Entropy String",
            Self::PasswordInUrl => "Password in URL",
            Self::EnvFile => "Environment File Content",
        }
    }
}

/// A detected secret match.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretMatch {
    /// The type of secret detected.
    pub secret_type: SecretType,
    /// The start byte offset in the scanned text.
    pub start: usize,
    /// The end byte offset in the scanned text.
    pub end: usize,
    /// The matched secret value.
    pub value: String,
}

// ---------------------------------------------------------------------------
// Scanner
// ---------------------------------------------------------------------------

/// A secret scanner that detects known secret patterns.
pub struct SecretScanner {
    patterns: Vec<(SecretType, Regex)>,
    allowlist: Vec<String>,
}

impl Default for SecretScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretScanner {
    /// Creates a new secret scanner with all default patterns.
    pub fn new() -> Self {
        Self {
            patterns: default_patterns(),
            allowlist: Vec::new(),
        }
    }

    /// Creates a scanner with a custom allowlist.
    ///
    /// Strings in the allowlist are never flagged as secrets.
    pub fn with_allowlist(allowlist: Vec<String>) -> Self {
        Self {
            patterns: default_patterns(),
            allowlist,
        }
    }

    /// Adds a string to the allowlist.
    pub fn allow(&mut self, value: impl Into<String>) {
        self.allowlist.push(value.into());
    }

    /// Scans text for secrets and returns all matches.
    pub fn scan(&self, text: &str) -> Vec<SecretMatch> {
        let mut matches = Vec::new();

        for (secret_type, regex) in &self.patterns {
            for m in regex.find_iter(text) {
                let value = m.as_str().to_string();

                // Skip allowlisted values
                if self.is_allowlisted(&value) {
                    continue;
                }

                matches.push(SecretMatch {
                    secret_type: secret_type.clone(),
                    start: m.start(),
                    end: m.end(),
                    value,
                });
            }
        }

        // Also scan for high-entropy strings that might be secrets
        self.scan_entropy(text, &mut matches);

        // Sort by start position
        matches.sort_by_key(|m| m.start);

        // Remove overlapping matches (keep the first/longest)
        matches = deduplicate_overlapping(matches);

        matches
    }

    /// Returns true if the text contains any secrets.
    pub fn contains_secrets(&self, text: &str) -> bool {
        !self.scan(text).is_empty()
    }

    /// Counts the number of secrets in the text.
    pub fn count_secrets(&self, text: &str) -> usize {
        self.scan(text).len()
    }

    /// Checks if a value is in the allowlist.
    fn is_allowlisted(&self, value: &str) -> bool {
        self.allowlist.iter().any(|a| a == value)
    }

    /// Scans for high-entropy strings that might be secrets.
    ///
    /// This catches unknown secret formats by looking for long strings
    /// with high character diversity.
    fn scan_entropy(&self, text: &str, matches: &mut Vec<SecretMatch>) {
        let entropy_regex =
            ENTROPY_REGEX.get_or_init(|| Regex::new(r"[A-Za-z0-9+/=_-]{32,128}").unwrap());

        for m in entropy_regex.find_iter(text) {
            let value = m.as_str().to_string();

            // Skip allowlisted values
            if self.is_allowlisted(&value) {
                continue;
            }

            // Skip if this match overlaps with an existing match
            if matches
                .iter()
                .any(|existing| m.start() < existing.end && m.end() > existing.start)
            {
                continue;
            }

            // Only flag if entropy is high enough
            if shannon_entropy(&value) > 4.0 {
                matches.push(SecretMatch {
                    secret_type: SecretType::GenericHighEntropy,
                    start: m.start(),
                    end: m.end(),
                    value,
                });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Entropy calculation
// ---------------------------------------------------------------------------

/// Calculates the Shannon entropy of a string.
///
/// Higher entropy = more random = more likely to be a secret.
/// Normal text has entropy around 3.0-4.0; secrets are typically > 4.5.
pub fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }

    let mut freq = std::collections::HashMap::new();
    for c in s.chars() {
        *freq.entry(c).or_insert(0u32) += 1;
    }

    let len = s.len() as f64;
    let mut entropy = 0.0;
    for &count in freq.values() {
        let p = count as f64 / len;
        if p > 0.0 {
            entropy -= p * p.log2();
        }
    }

    entropy
}

// ---------------------------------------------------------------------------
// Pattern definitions
// ---------------------------------------------------------------------------

static ENTROPY_REGEX: OnceLock<Regex> = OnceLock::new();

/// Returns the default secret detection patterns.
fn default_patterns() -> Vec<(SecretType, Regex)> {
    vec![
        // OpenAI API keys: sk-...
        (
            SecretType::OpenAiKey,
            Regex::new(r"sk-[A-Za-z0-9]{20,}").unwrap(),
        ),
        // Anthropic API keys: sk-ant-...
        (
            SecretType::AnthropicKey,
            Regex::new(r"sk-ant-[A-Za-z0-9-_]{20,}").unwrap(),
        ),
        // OpenRouter API keys: sk-or-...
        (
            SecretType::OpenRouterKey,
            Regex::new(r"sk-or-[A-Za-z0-9-_]{20,}").unwrap(),
        ),
        // Umans API keys: sk-umans-... or umans-...
        (
            SecretType::UmansKey,
            Regex::new(r"(sk-umans-[A-Za-z0-9-_]{20,}|umans-[A-Za-z0-9]{20,})").unwrap(),
        ),
        // GitHub tokens: ghp_..., gho_..., ghs_..., ghu_..., ghr_...
        (
            SecretType::GitHubToken,
            Regex::new(r"gh[pousr]_[A-Za-z0-9]{36,}").unwrap(),
        ),
        // JWT tokens: header.payload.signature
        (
            SecretType::Jwt,
            Regex::new(r"eyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").unwrap(),
        ),
        // Private keys (SSH, PGP, PEM)
        (
            SecretType::PrivateKey,
            Regex::new(
                r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP |)PRIVATE KEY-----[\s\S]*?-----END (?:RSA |EC |DSA |OPENSSH |PGP |)PRIVATE KEY-----",
            )
            .unwrap(),
        ),
        // Database URLs with credentials: postgres://user:pass@host
        (
            SecretType::DatabaseUrl,
            Regex::new(r"(?:postgres|mysql|mongodb|redis|amqp)://[^:\s]+:[^@\s]+@[\w.-]+").unwrap(),
        ),
        // AWS Access Key ID: AKIA...
        (
            SecretType::AwsAccessKey,
            Regex::new(r"AKIA[0-9A-Z]{16}").unwrap(),
        ),
        // AWS Secret Key (40-char base64 after known prefix)
        (
            SecretType::AwsSecretKey,
            Regex::new(r"aws_secret_access_key\s*=\s*([A-Za-z0-9/+=]{40})").unwrap(),
        ),
        // Google API keys: AIza...
        (
            SecretType::GoogleApiKey,
            Regex::new(r"AIza[0-9A-Za-z_-]{35}").unwrap(),
        ),
        // Azure keys
        (
            SecretType::AzureKey,
            Regex::new(r"(?:AccountKey|azure_storage_key)\s*[=:]\s*([A-Za-z0-9+/=]{50,})").unwrap(),
        ),
        // Stripe keys: sk_live_..., sk_test_...
        (
            SecretType::StripeKey,
            Regex::new(r"sk_(?:live|test)_[A-Za-z0-9]{24,}").unwrap(),
        ),
        // Supabase keys
        (
            SecretType::SupabaseKey,
            Regex::new(r"sbp_[a-z]+_[A-Za-z0-9]{30,}").unwrap(),
        ),
        // Password in URL: https://user:pass@host
        (
            SecretType::PasswordInUrl,
            Regex::new(r"https?://[^:\s]+:[^@\s]+@[\w.-]+").unwrap(),
        ),
        // .env file content: KEY=VALUE patterns with long values.
        // Matches common env variable names ending in _KEY, _URL, _TOKEN, _SECRET,
        // _PASS, _PASSWORD, _SID, _URI, _DSN, plus common standalone names.
        // The value must be at least 20 chars to avoid flagging short settings.
        // NOTE: _ID is intentionally excluded to avoid overlapping with AWS access key IDs.
        (
            SecretType::EnvFile,
            Regex::new(r"(?m)^[A-Z][A-Z0-9_]*(?:_KEY|_URL|_TOKEN|_SECRET|_PASS(?:WORD)?|_SID|_URI|_DSN|_HOST|_PORT|_NAME|_USER|_REGION)\s*=\s*.{20,}$").unwrap(),
        ),
    ]
}

/// Removes overlapping matches, keeping the first (longest) one.
fn deduplicate_overlapping(matches: Vec<SecretMatch>) -> Vec<SecretMatch> {
    let mut result = Vec::new();
    for m in matches {
        let overlaps = result
            .iter()
            .any(|existing: &SecretMatch| m.start < existing.end && m.end > existing.start);
        if !overlaps {
            result.push(m);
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

    #[test]
    fn detects_openai_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("My key is sk-abc123def456ghi789jkl012mno345pqr678");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::OpenAiKey)
        );
    }

    #[test]
    fn detects_anthropic_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("Key: sk-ant-api03-1234567890abcdefghijklmnopqrstuvwxyz");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::AnthropicKey)
        );
    }

    #[test]
    fn detects_openrouter_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("Key: sk-or-v1-1234567890abcdefghijklmnopqrstuvwxyz");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::OpenRouterKey)
        );
    }

    #[test]
    fn detects_github_token() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("Token: ghp_1234567890abcdefghijklmnopqrstuvwxyz");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::GitHubToken)
        );
    }

    #[test]
    fn detects_jwt() {
        let scanner = SecretScanner::new();
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryA4voXRcqL0U5j1vF8hXm8Y8cQ8m6mJQ8m6m";
        let matches = scanner.scan(jwt);
        assert!(matches.iter().any(|m| m.secret_type == SecretType::Jwt));
    }

    #[test]
    fn detects_private_key() {
        let scanner = SecretScanner::new();
        let key = r"-----BEGIN PRIVATE KEY-----
MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQDdQ...
-----END PRIVATE KEY-----";
        let matches = scanner.scan(key);
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::PrivateKey)
        );
    }

    #[test]
    fn detects_database_url() {
        let scanner = SecretScanner::new();
        let url = "postgres://user:secretpass@localhost:5432/db";
        let matches = scanner.scan(url);
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::DatabaseUrl)
        );
    }

    #[test]
    fn detects_aws_access_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::AwsAccessKey)
        );
    }

    #[test]
    fn detects_google_api_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("Key: AIzaSyD-9tSrke7mPmXmXl9rXV8m6mJQ8m6mJQ8m6m");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::GoogleApiKey)
        );
    }

    #[test]
    fn detects_stripe_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("Key: sk_live_1234567890abcdefghijklmn");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::StripeKey)
        );
    }

    #[test]
    fn detects_password_in_url() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("https://admin:secretpass@example.com");
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::PasswordInUrl)
        );
    }

    #[test]
    fn detects_high_entropy_string() {
        let scanner = SecretScanner::new();
        let high_entropy = "x9fK3mP7qR2sT5vW8yZ1aB4cD6eF0gH3iJ5kL7mN9oP";
        let matches = scanner.scan(high_entropy);
        assert!(
            matches
                .iter()
                .any(|m| m.secret_type == SecretType::GenericHighEntropy)
        );
    }

    #[test]
    fn does_not_flag_normal_text() {
        let scanner = SecretScanner::new();
        let text = "This is a normal sentence with no secrets in it.";
        let matches = scanner.scan(text);
        assert!(matches.is_empty());
    }

    #[test]
    fn does_not_flag_low_entropy_string() {
        let scanner = SecretScanner::new();
        let low_entropy = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let matches = scanner.scan(low_entropy);
        assert!(matches.is_empty());
    }

    #[test]
    fn allowlist_suppresses_matches() {
        let scanner = SecretScanner::with_allowlist(vec![
            "sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
        ]);
        let matches = scanner.scan("My key is sk-abc123def456ghi789jkl012mno345pqr678");
        assert!(matches.is_empty());
    }

    #[test]
    fn counts_secrets() {
        let scanner = SecretScanner::new();
        let text = "Key1: sk-abc123def456ghi789jkl012mno345pqr678 and ghp_1234567890abcdefghijklmnopqrstuvwxyz";
        assert_eq!(scanner.count_secrets(text), 2);
    }

    #[test]
    fn contains_secrets_returns_bool() {
        let scanner = SecretScanner::new();
        assert!(scanner.contains_secrets("sk-abc123def456ghi789jkl012mno345pqr678"));
        assert!(!scanner.contains_secrets("normal text"));
    }

    #[test]
    fn shannon_entropy_of_empty_string() {
        assert_eq!(shannon_entropy(""), 0.0);
    }

    #[test]
    fn shannon_entropy_of_repeated_char() {
        assert!(shannon_entropy("aaaa") < 1.0);
    }

    #[test]
    fn shannon_entropy_of_random_string() {
        assert!(shannon_entropy("x9fK3mP7qR2sT5vW8yZ1aB4cD6eF0gH3") > 4.0);
    }

    #[test]
    fn detects_multiple_secrets_in_text() {
        let scanner = SecretScanner::new();
        let text = "OpenAI: sk-abc123def456ghi789jkl012mno345pqr678, GitHub: ghp_1234567890abcdefghijklmnopqrstuvwxyz";
        let matches = scanner.scan(text);
        assert_eq!(matches.len(), 2);
    }

    #[test]
    fn secret_type_labels_are_human_readable() {
        assert_eq!(SecretType::OpenAiKey.label(), "OpenAI API Key");
        assert_eq!(SecretType::GitHubToken.label(), "GitHub Token");
        assert_eq!(SecretType::PrivateKey.label(), "Private Key");
        assert_eq!(SecretType::EnvFile.label(), "Environment File Content");
    }

    #[test]
    fn detects_env_file_database_url() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("DATABASE_URL=postgresql://user:password@host:5432/db");
        assert!(
            matches.iter().any(|m| m.secret_type == SecretType::EnvFile),
            "should detect DATABASE_URL as EnvFile"
        );
    }

    #[test]
    fn detects_env_file_api_key() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("API_KEY=sk-abc123def456ghi789jkl012");
        assert!(
            matches.iter().any(|m| m.secret_type == SecretType::EnvFile),
            "should detect API_KEY as EnvFile"
        );
    }

    #[test]
    fn does_not_flag_short_env_value() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("NORMAL_TEXT=short");
        assert!(
            !matches.iter().any(|m| m.secret_type == SecretType::EnvFile),
            "should NOT detect short values as EnvFile"
        );
    }

    #[test]
    fn does_not_flag_non_env_pattern() {
        let scanner = SecretScanner::new();
        let matches = scanner.scan("not_a_env_pattern");
        assert!(
            !matches.iter().any(|m| m.secret_type == SecretType::EnvFile),
            "should NOT detect patterns without = sign as EnvFile"
        );
    }
}
