use anyhow::{Result, anyhow};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use brainiak_core::Session;
use chrono::{Duration, Utc};
use rand::RngCore;
use std::collections::HashMap;
use uuid::Uuid;

pub fn hash_password(password: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    rand::rng().fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).map_err(|e| anyhow!(e.to_string()))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|v| v.to_string())
        .map_err(|e| anyhow!(e.to_string()))
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool> {
    let parsed = PasswordHash::new(hash).map_err(|e| anyhow!(e.to_string()))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

#[derive(Default)]
pub struct SessionStore {
    sessions: HashMap<String, Session>,
}

impl SessionStore {
    pub fn create(&mut self) -> Session {
        let session = Session {
            id: format!("sess_{}", Uuid::new_v4()),
            sensitive_unlocked_until: None,
            created_at: Utc::now(),
        };
        self.sessions.insert(session.id.clone(), session.clone());
        session
    }

    pub fn unlock_sensitive(&mut self, session_id: &str, ttl_minutes: i64) -> Result<Session> {
        let Some(session) = self.sessions.get_mut(session_id) else {
            return Err(anyhow!("session not found"));
        };
        session.sensitive_unlocked_until = Some(Utc::now() + Duration::minutes(ttl_minutes));
        Ok(session.clone())
    }

    pub fn is_sensitive_unlocked(&self, session_id: &str) -> bool {
        self.sessions
            .get(session_id)
            .and_then(|s| s.sensitive_unlocked_until)
            .map(|until| until > Utc::now())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_verify_roundtrip() {
        let hash = hash_password("hunter2").unwrap();
        assert!(verify_password("hunter2", &hash).unwrap());
        assert!(!verify_password("wrong", &hash).unwrap());
    }

    #[test]
    fn session_store_unlock_flow() {
        let mut store = SessionStore::default();
        let sess = store.create();
        assert!(!store.is_sensitive_unlocked(&sess.id));
        store.unlock_sensitive(&sess.id, 5).unwrap();
        assert!(store.is_sensitive_unlocked(&sess.id));
    }

    #[test]
    fn verify_password_rejects_malformed_hash() {
        let result = verify_password("pwd", "not-a-valid-hash");
        assert!(result.is_err(), "malformed hash should return Err");
    }
}
