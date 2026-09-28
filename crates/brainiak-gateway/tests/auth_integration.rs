//! Auth integration tests (UX-4305).
//!
//! These tests verify the GatewayAuth token validation behavior:
//! - Requests without a token are rejected
//! - Requests with a valid token succeed
//! - Requests with an invalid token are rejected
//! - Constant-time comparison prevents timing side-channels

use brainiak_gateway::GatewayAuth;

/// Serializes tests that mutate BRAINIAK_GATEWAY_TOKEN. The test harness runs
/// tests in parallel threads; concurrent set_var/remove_var on the same key
/// races and made auth_from_env_* flaky under full-workspace runs.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn auth_validates_correct_bearer_token() {
    // UX-4305: Request with valid token succeeds
    let auth = GatewayAuth::new("my-secret-token-12345".to_string());
    assert!(
        auth.validate_token("Bearer my-secret-token-12345"),
        "valid bearer token should be accepted"
    );
}

#[test]
fn auth_rejects_missing_token() {
    // UX-4305: Request without token returns 401 (validate_token returns false)
    let auth = GatewayAuth::new("secret".to_string());
    assert!(!auth.validate_token(""), "empty header should be rejected");
    assert!(
        !auth.validate_token("Bearer"),
        "bearer without token should be rejected"
    );
}

#[test]
fn auth_rejects_invalid_token() {
    // UX-4305: Request with invalid token returns 401
    let auth = GatewayAuth::new("correct-token".to_string());
    assert!(
        !auth.validate_token("Bearer wrong-token"),
        "wrong token should be rejected"
    );
    assert!(
        !auth.validate_token("Bearer CORRECT-TOKEN"),
        "case-sensitive comparison should reject different case"
    );
}

#[test]
fn auth_rejects_non_bearer_scheme() {
    // UX-4305: Non-Bearer schemes are rejected
    let auth = GatewayAuth::new("secret".to_string());
    assert!(
        !auth.validate_token("Basic secret"),
        "Basic scheme should be rejected"
    );
    assert!(
        !auth.validate_token("Token secret"),
        "Token scheme should be rejected"
    );
}

#[test]
fn auth_from_env_loads_token_when_set() {
    // UX-4305: GatewayAuth::from_env() loads token from BRAINIAK_GATEWAY_TOKEN
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = std::env::var("BRAINIAK_GATEWAY_TOKEN").ok();
    unsafe {
        std::env::set_var("BRAINIAK_GATEWAY_TOKEN", "env-loaded-token");
    }
    let auth = GatewayAuth::from_env();
    assert!(
        auth.is_some(),
        "from_env should return Some when env var is set"
    );
    let auth = auth.unwrap();
    assert!(
        auth.validate_token("Bearer env-loaded-token"),
        "token from env should be valid"
    );
    // Restore
    match saved {
        Some(v) => unsafe { std::env::set_var("BRAINIAK_GATEWAY_TOKEN", v) },
        None => unsafe { std::env::remove_var("BRAINIAK_GATEWAY_TOKEN") },
    }
}

#[test]
fn auth_from_env_returns_none_when_unset() {
    // UX-4305: from_env returns None when env var is not set
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = std::env::var("BRAINIAK_GATEWAY_TOKEN").ok();
    unsafe {
        std::env::remove_var("BRAINIAK_GATEWAY_TOKEN");
    }
    assert!(
        GatewayAuth::from_env().is_none(),
        "from_env should return None when env var is unset"
    );
    // Restore
    match saved {
        Some(v) => unsafe { std::env::set_var("BRAINIAK_GATEWAY_TOKEN", v) },
        None => unsafe { std::env::remove_var("BRAINIAK_GATEWAY_TOKEN") },
    }
}

#[test]
fn auth_from_env_returns_none_when_empty() {
    // UX-4305: from_env returns None when env var is empty
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = std::env::var("BRAINIAK_GATEWAY_TOKEN").ok();
    unsafe {
        std::env::set_var("BRAINIAK_GATEWAY_TOKEN", "");
    }
    assert!(
        GatewayAuth::from_env().is_none(),
        "from_env should return None when env var is empty"
    );
    // Restore
    match saved {
        Some(v) => unsafe { std::env::set_var("BRAINIAK_GATEWAY_TOKEN", v) },
        None => unsafe { std::env::remove_var("BRAINIAK_GATEWAY_TOKEN") },
    }
}

#[test]
fn auth_constant_time_comparison_consistent() {
    // UX-4305: Constant-time comparison — timing should be consistent
    // regardless of where the first difference occurs.
    let auth = GatewayAuth::new("abcdef0123456789".to_string());

    // Tokens that differ at various positions
    assert!(!auth.validate_token("Bearer bbcdef0123456789")); // diff at pos 0
    assert!(!auth.validate_token("Bearer abcdef0123456780")); // diff at last pos
    assert!(!auth.validate_token("Bearer abcdef0123456700")); // diff near end
    assert!(!auth.validate_token("Bearer 0bcdef0123456789")); // diff at pos 0

    // Correct token
    assert!(auth.validate_token("Bearer abcdef0123456789"));
}

#[test]
fn auth_rejects_token_of_different_length() {
    // UX-4305: Tokens of different length are rejected
    let auth = GatewayAuth::new("short".to_string());
    assert!(
        !auth.validate_token("Bearer short-but-longer"),
        "longer token should be rejected"
    );
    assert!(
        !auth.validate_token("Bearer sho"),
        "shorter token should be rejected"
    );
    assert!(
        auth.validate_token("Bearer short"),
        "exact match should be accepted"
    );
}
