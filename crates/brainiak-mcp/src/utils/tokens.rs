//! HMAC-signed health tokens for secure patch validation.
//!
//! Tokens are signed with HMAC-SHA256 using a workspace-derived secret.
//! Format: `health-{timestamp}-{hex_signature}`

use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Token expiry: 1 hour in seconds
const TOKEN_TTL_SECS: i64 = 3600;

/// Derive the signing secret from the workspace encryption key or environment.
fn derive_secret() -> Vec<u8> {
    // Try environment variable first
    if let Ok(key) = std::env::var("BRAINIAK_HEALTH_TOKEN_SECRET") {
        return key.into_bytes();
    }
    // Fallback: derive from workspace path + machine ID
    let workspace = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "brainiak-default".to_string());
    let mut secret = b"brainiak-health-token-secret-v1:".to_vec();
    secret.extend_from_slice(workspace.as_bytes());
    secret
}

/// Generate a new HMAC-signed health token.
///
/// Format: `health-{timestamp}-{hex_signature}`
pub fn generate_health_token() -> String {
    let timestamp = chrono::Utc::now().timestamp();
    let payload = timestamp.to_string();
    let signature = sign(&payload);
    format!("health-{timestamp}-{signature}")
}

/// Validate an HMAC-signed health token.
///
/// Returns `Ok(())` if the token is valid and not expired.
/// Returns `Err(message)` if the token is invalid, tampered, or expired.
pub fn validate_health_token(token: &str) -> Result<(), String> {
    // Parse: health-{timestamp}-{signature}
    let parts: Vec<&str> = token.splitn(3, '-').collect();
    if parts.len() != 3 || parts[0] != "health" {
        return Err("invalid token format".to_string());
    }

    let timestamp: i64 = parts[1]
        .parse()
        .map_err(|_| "invalid timestamp in token".to_string())?;
    let provided_signature = parts[2];

    // Check expiry
    let now = chrono::Utc::now().timestamp();
    if (now - timestamp).abs() > TOKEN_TTL_SECS {
        return Err(format!(
            "token expired (age: {}s, max: {}s)",
            now - timestamp,
            TOKEN_TTL_SECS
        ));
    }

    // Verify signature
    let payload = timestamp.to_string();
    let expected_signature = sign(&payload);

    // Constant-time comparison to prevent timing attacks
    if !constant_time_eq(provided_signature.as_bytes(), expected_signature.as_bytes()) {
        return Err("invalid token signature".to_string());
    }

    Ok(())
}

/// Sign a payload with HMAC-SHA256 and return hex-encoded signature.
fn sign(payload: &str) -> String {
    let secret = derive_secret();
    let mut mac = HmacSha256::new_from_slice(&secret).expect("HMAC key length is always valid");
    mac.update(payload.as_bytes());
    let result = mac.finalize();
    let bytes = result.into_bytes();
    // Encode as hex
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time byte comparison to prevent timing attacks.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }
    result == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_token_passes() {
        let token = generate_health_token();
        assert!(validate_health_token(&token).is_ok());
    }

    #[test]
    fn test_tampered_token_rejected() {
        let token = generate_health_token();
        // Tamper with the signature
        let mut tampered = token.clone();
        // Flip the last character
        let last_char = tampered.chars().last().unwrap();
        let replacement = if last_char == 'a' { 'b' } else { 'a' };
        tampered.pop();
        tampered.push(replacement);
        assert!(validate_health_token(&tampered).is_err());
    }

    #[test]
    fn test_expired_token_rejected() {
        // Create a token with an old timestamp
        let old_timestamp = chrono::Utc::now().timestamp() - 7200; // 2 hours ago
        let payload = old_timestamp.to_string();
        let signature = sign(&payload);
        let token = format!("health-{old_timestamp}-{signature}");
        assert!(validate_health_token(&token).is_err());
    }

    #[test]
    fn test_malformed_token_rejected() {
        assert!(validate_health_token("invalid").is_err());
        assert!(validate_health_token("health-only").is_err());
        assert!(validate_health_token("health-abc-nosig").is_err());
    }
}
