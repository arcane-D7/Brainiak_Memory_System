//! PII (Personally Identifiable Information) scanner.
//!
//! Detects emails, SSNs, credit cards, API keys, tokens, and other secrets
//! in text content. Used before sending data to LLMs to prevent data leakage.

use regex::Regex;
use std::sync::LazyLock;

/// A single PII match found in scanned content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PiiMatch {
    /// The type of PII detected (e.g., "email", "ssn", "credit_card").
    pub kind: &'static str,
    /// The matched text.
    pub matched: String,
    /// Starting byte offset in the original content.
    pub offset: usize,
    /// Length of the match in bytes.
    pub length: usize,
}

static EMAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[A-Z0-9._%+-]+@[\p{L}0-9.-]+\.[\p{L}]{2,}\b").expect("valid email regex")
});
static SSN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{3}-\d{2}-\d{4}\b").expect("valid SSN regex"));
static CREDIT_CARD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:\d{4}[-\s]?){3}\d{4}\b").expect("valid credit card regex"));
static OPENAI_KEY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bsk-(?:proj-)?[A-Za-z0-9]{20,}\b").expect("valid OpenAI key regex")
});
static GITHUB_PAT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bgh[pousr]_[A-Za-z0-9_]{36,}\b").expect("valid GitHub PAT regex")
});
static GITLAB_PAT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bglpat-[A-Za-z0-9_-]{20,}\b").expect("valid GitLab PAT regex"));
static SLACK_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bxox[bspar]-[A-Za-z0-9-]{10,}\b").expect("valid Slack token regex")
});
static AWS_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bAKIA[0-9A-Z]{16}\b").expect("valid AWS access key regex"));
static PHONE_US_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{3}[-.]?\d{3}[-.]?\d{4}\b").expect("valid US phone regex"));

/// Scan content for PII and return all matches sorted by offset.
pub fn scan(content: &str) -> Vec<PiiMatch> {
    let mut results = Vec::new();

    // Manual scanning per regex for clarity:
    scan_with_re(content, &EMAIL_RE, "email", &mut results);
    scan_with_re(content, &SSN_RE, "ssn", &mut results);
    scan_with_re(content, &CREDIT_CARD_RE, "credit_card", &mut results);
    scan_with_re(content, &OPENAI_KEY_RE, "openai_api_key", &mut results);
    scan_with_re(content, &GITHUB_PAT_RE, "github_pat", &mut results);
    scan_with_re(content, &GITLAB_PAT_RE, "gitlab_pat", &mut results);
    scan_with_re(content, &SLACK_TOKEN_RE, "slack_token", &mut results);
    scan_with_re(content, &AWS_KEY_RE, "aws_access_key", &mut results);
    scan_with_re(content, &PHONE_US_RE, "phone_us", &mut results);

    results.sort_by_key(|m| m.offset);
    results
}

fn scan_with_re(content: &str, re: &Regex, kind: &'static str, results: &mut Vec<PiiMatch>) {
    for m in re.find_iter(content) {
        results.push(PiiMatch {
            kind,
            matched: m.as_str().to_string(),
            offset: m.start(),
            length: m.len(),
        });
    }
}

/// Redact all PII matches, replacing matched text with `[REDACTED:TYPE]`.
pub fn redact(content: &str) -> String {
    let matches = scan(content);
    if matches.is_empty() {
        return content.to_string();
    }
    let mut result = content.to_string();
    for m in matches.iter().rev() {
        let replacement = format!("[REDACTED:{}]", m.kind);
        result.replace_range(m.offset..(m.offset + m.length), &replacement);
    }
    result
}

/// Returns `true` if PII was detected in the content.
pub fn has_pii(content: &str) -> bool {
    !scan(content).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_email() {
        let results = scan("Contact me at user@example.com for info");
        assert!(results.iter().any(|m| m.kind == "email"));
    }

    #[test]
    fn detects_ssn() {
        let results = scan("SSN: 123-45-6789");
        assert!(results.iter().any(|m| m.kind == "ssn"));
    }

    #[test]
    fn detects_credit_card() {
        let results = scan("Card: 4111-1111-1111-1111");
        assert!(results.iter().any(|m| m.kind == "credit_card"));
    }

    #[test]
    fn detects_openai_key() {
        let results = scan("Key: sk-proj-AbcDefGhiJklMnoPqrStuVwxYz1234567890");
        assert!(results.iter().any(|m| m.kind == "openai_api_key"));
    }

    #[test]
    fn clean_text_returns_empty() {
        let results = scan("This is just regular text without any secrets.");
        assert!(results.is_empty());
    }

    #[test]
    fn redact_replaces_all_matches() {
        let redacted = redact("Email: user@example.com, Key: sk-test1234567890abcdef");
        assert!(redacted.contains("[REDACTED:email]"));
        assert!(redacted.contains("[REDACTED:openai_api_key]"));
    }

    #[test]
    fn has_pii_returns_true_when_detected() {
        assert!(has_pii("my email is test@example.com"));
        assert!(!has_pii("no sensitive data here"));
    }
}
