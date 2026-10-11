//! Trust tiers for external modules (S89-003).
//!
//! - `Official`: signed by the project key (private official registry).
//! - `Verified`: third-party signed, publisher identity attested.
//! - `Unverified`: unsigned. Requires the full permission review screen
//!   and typed confirmation; first-run banner in the UI.
//!
//! The S85 sandbox is the hard enforcement layer; this module is the human
//! layer on top.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustTier {
    Official,
    Verified,
    Unverified,
}

impl TrustTier {
    /// Classify an installed module from its install metadata.
    /// Official = signature matches the project key; Verified = signature
    /// matches a known publisher key; Unverified = unsigned/unknown.
    pub fn classify(signed_by: Option<&str>) -> Self {
        match signed_by {
            Some("brainiak-official") => TrustTier::Official,
            Some(_) => TrustTier::Verified,
            None => TrustTier::Unverified,
        }
    }

    /// Unverified modules require the typed confirmation gate.
    pub fn requires_typed_confirmation(&self) -> bool {
        matches!(self, TrustTier::Unverified)
    }

    /// Expected confirmation phrase for the install gate.
    pub fn confirmation_phrase(module_name: &str) -> String {
        format!("install {module_name}")
    }
}

/// Verify a typed confirmation matches the expected phrase exactly
/// (whitespace must match — trailing spaces are a bypass attempt).
pub fn check_typed_confirmation(module_name: &str, typed: &str) -> bool {
    typed == TrustTier::confirmation_phrase(module_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_classify_correctly() {
        assert_eq!(
            TrustTier::classify(Some("brainiak-official")),
            TrustTier::Official
        );
        assert_eq!(TrustTier::classify(Some("alice")), TrustTier::Verified);
        assert_eq!(TrustTier::classify(None), TrustTier::Unverified);
    }

    #[test]
    fn only_unverified_requires_typed_confirmation() {
        assert!(!TrustTier::Official.requires_typed_confirmation());
        assert!(!TrustTier::Verified.requires_typed_confirmation());
        assert!(TrustTier::Unverified.requires_typed_confirmation());
    }

    #[test]
    fn typed_confirmation_gate() {
        assert!(check_typed_confirmation("evil-mod", "install evil-mod"));
        assert!(!check_typed_confirmation("evil-mod", "install evil-mod "));
        assert!(!check_typed_confirmation("evil-mod", "yes"));
    }
}
