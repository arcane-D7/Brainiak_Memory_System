//! Security redaction integration tests (UX-4301).
//!
//! These tests verify that secrets are detected and redacted before
//! reaching the provider, and that no raw secret appears in telemetry.

use brainiak_gateway::canonical::{BrainiakCanonicalMessage, BrainiakCanonicalRequest};
use brainiak_gateway::security::{Redactor, SecretScanner, SecretType};

/// Helper: create a canonical request with a single user message.
fn make_request(content: &str) -> BrainiakCanonicalRequest {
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
fn env_file_content_redacted() {
    // .env file content pasted into a prompt is detected and redacted
    let env_content = "Here is my .env file:\n\
                       DATABASE_URL=postgres://user:supersecretpassword123@localhost:5432/db\n\
                       OPENAI_API_KEY=sk-abcdefghijklmnopqrstuvwxyz1234567890\n";
    let request = make_request(env_content);
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-env-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect secrets in .env content, got {}",
        result.secrets_detected
    );
    assert!(
        result.secrets_redacted >= 1,
        "should redact secrets in .env content, got {}",
        result.secrets_redacted
    );

    // The raw secret must NOT appear in the redacted content
    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains("supersecretpassword123"),
        "database password must be redacted"
    );
    assert!(
        !redacted.contains("sk-abcdefghijklmnopqrstuvwxyz1234567890"),
        "OpenAI key must be redacted"
    );
}

#[test]
fn tool_result_secret_redacted() {
    // Tool results containing secrets are redacted before being sent back to provider
    let scanner = SecretScanner::new();
    let tool_output = "Command output:\n\
                       AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE\n\
                       aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY\n";
    let matches = scanner.scan(tool_output);

    assert!(!matches.is_empty(), "should detect secrets in tool output");
    assert!(
        matches
            .iter()
            .any(|m| m.secret_type == SecretType::AwsAccessKey),
        "should detect AWS access key"
    );

    // Verify the raw secret is not present after redaction
    let request = BrainiakCanonicalRequest {
        model: "test-model".to_string(),
        messages: vec![BrainiakCanonicalMessage {
            role: "tool".to_string(),
            content: tool_output.to_string(),
            ..Default::default()
        }],
        stream: false,
        ..Default::default()
    };
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-tool-001");

    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains("AKIAIOSFODNN7EXAMPLE"),
        "AWS access key must be redacted from tool results"
    );
}

#[test]
fn telemetry_no_raw_secret() {
    // Telemetry records never contain raw secrets
    // After redaction, the redacted request (which feeds telemetry) must not contain secrets
    let secret = "sk-abcdefghijklmnopqrstuvwxyz1234567890";
    let request = make_request(&format!("My key is {}", secret));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-telemetry-001");

    // The redacted content (which would be logged in telemetry) must not contain the secret
    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains(secret),
        "raw secret must not appear in redacted content (telemetry safety)"
    );
    // But a placeholder should be present
    assert!(
        redacted.contains("<SECRET_REF:"),
        "placeholder should replace the secret"
    );
}

#[test]
fn umans_key_redacted() {
    // sk-umans-... keys are detected and redacted
    let key = "sk-umans-abcdefghijklmnopqrstuvwxyz1234567890";
    let request = make_request(&format!("Use this key: {}", key));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-umans-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect Umans key, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    assert!(!redacted.contains(key), "Umans key must be redacted");
}

#[test]
fn azure_key_redacted() {
    // Azure storage keys are detected and redacted
    let azure_key =
        "AccountKey=abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890abc==";
    let request = make_request(&format!("Storage config: {}", azure_key));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-azure-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect Azure key, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    // The key value should be redacted
    assert!(
        !redacted.contains(
            "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890abc"
        ),
        "Azure key value must be redacted"
    );
}

#[test]
fn supabase_key_redacted() {
    // Supabase keys are detected and redacted
    let key = "sbp_secret_abcdefghijklmnopqrstuvwxyz1234567890abcd";
    let request = make_request(&format!("Supabase: {}", key));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-supabase-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect Supabase key, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    assert!(!redacted.contains(key), "Supabase key must be redacted");
}

#[test]
fn aws_secret_key_redacted() {
    // AWS secret keys are detected and redacted
    let aws_secret = "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
    let request = make_request(&format!("Config: {}", aws_secret));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-aws-secret-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect AWS secret key, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"),
        "AWS secret key value must be redacted"
    );
}

#[test]
fn multiple_secret_types_redacted_in_single_message() {
    // Multiple different secret types in one message are all redacted
    let content = "Here are my credentials:\n\
                   OpenAI: sk-abcdefghijklmnopqrstuvwxyz1234567890\n\
                   GitHub: ghp_1234567890abcdefghijklmnopqrstuvwxyz1234567890\n\
                   AWS: AKIAIOSFODNN7EXAMPLE\n";
    let request = make_request(content);
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-multi-001");

    assert!(
        result.secrets_detected >= 2,
        "should detect multiple secrets, got {}",
        result.secrets_detected
    );

    let redacted = &result.redacted_request.messages[0].content;
    assert!(!redacted.contains("sk-abcdefghijklmnopqrstuvwxyz1234567890"));
    assert!(!redacted.contains("ghp_1234567890abcdefghijklmnopqrstuvwxyz1234567890"));
    assert!(!redacted.contains("AKIAIOSFODNN7EXAMPLE"));
}

#[test]
fn private_key_redacted() {
    // PEM private keys are detected and redacted
    let pem = "-----BEGIN RSA PRIVATE KEY-----\n\
               MIIEpAIBAAKCAQEA1234567890abcdefghijklmnopqrstuvwxyz1234567890abcd\n\
               -----END RSA PRIVATE KEY-----";
    let request = make_request(&format!("My key:\n{}", pem));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-pem-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect private key, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains("MIIEpAIBAAKCAQEA1234567890abcdefghijklmnopqrstuvwxyz1234567890abcd"),
        "private key content must be redacted"
    );
}

#[test]
fn database_url_with_credentials_redacted() {
    // Database URLs with embedded credentials are redacted
    let url = "postgres://admin:supersecretpass123@db.example.com:5432/mydb";
    let request = make_request(&format!("Connect to: {}", url));
    let redactor = Redactor::new();
    let result = redactor.redact(&request, "test-dburl-001");

    assert!(
        result.secrets_detected >= 1,
        "should detect database URL with credentials, got {}",
        result.secrets_detected
    );
    let redacted = &result.redacted_request.messages[0].content;
    assert!(
        !redacted.contains("supersecretpass123"),
        "database password must be redacted"
    );
}
