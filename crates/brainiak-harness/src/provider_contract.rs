//! Harness provider composition contract (S101-005).
//!
//! The harness may run standalone, so its dependencies on memory, sandbox,
//! gateway, and tool providers must be **declared** rather than assumed from
//! monorepo imports. This module owns that declaration, negotiates protocol
//! capability windows through `brainiak-contracts`, and fails closed for
//! operations that require an undeclared provider.

use brainiak_contracts::{ContractError, ProtocolEnvelope, negotiate_protocol};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

/// Capability domains the harness can consume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarnessProviderKind {
    Memory,
    Sandbox,
    Gateway,
    Tools,
}

impl HarnessProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Sandbox => "sandbox",
            Self::Gateway => "gateway",
            Self::Tools => "tools",
        }
    }

    /// Whether the harness can run without this provider.
    ///
    /// Tools and a model gateway are required; memory and the OS sandbox are
    /// optional degradation, not silent assumptions.
    pub fn is_required(&self) -> bool {
        matches!(self, Self::Tools | Self::Gateway)
    }

    /// Whether omitting this provider must fail closed instead of degrading.
    pub fn fails_closed_when_missing(&self) -> bool {
        matches!(self, Self::Sandbox)
    }
}

/// A provider the harness was configured to use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredProvider {
    pub kind: HarnessProviderKind,
    pub protocol_version: String,
    pub capabilities: BTreeSet<String>,
}

impl DeclaredProvider {
    pub fn new(kind: HarnessProviderKind, protocol_version: impl Into<String>) -> Self {
        Self {
            kind,
            protocol_version: protocol_version.into(),
            capabilities: BTreeSet::new(),
        }
    }

    pub fn with_capabilities<I, S>(mut self, capabilities: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.capabilities = capabilities.into_iter().map(Into::into).collect();
        self
    }
}

#[derive(Debug, Error)]
pub enum HarnessCompositionError {
    #[error("required harness provider '{0}' is not declared")]
    MissingRequiredProvider(&'static str),
    #[error("harness operation denied: sandbox provider is not declared (fail-closed)")]
    SandboxRequired,
    #[error("provider '{0}' protocol negotiation failed: {1}")]
    Protocol(&'static str, ContractError),
    #[error("unsupported harness lifecycle event: {0}")]
    UnsupportedEvent(String),
}

/// The declared provider set for one harness instance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HarnessProviderSet {
    providers: Vec<DeclaredProvider>,
}

impl HarnessProviderSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Full standalone harness: declares every domain it may consume.
    pub fn standalone(protocol_version: &str) -> Self {
        let mut set = Self::new();
        set.declare(
            DeclaredProvider::new(HarnessProviderKind::Tools, protocol_version)
                .with_capabilities(["cancel", "resume", "streaming"]),
        );
        set.declare(
            DeclaredProvider::new(HarnessProviderKind::Gateway, protocol_version)
                .with_capabilities(["cancel", "resume", "streaming", "thinking"]),
        );
        set.declare(
            DeclaredProvider::new(HarnessProviderKind::Memory, protocol_version)
                .with_capabilities(["cancel", "resume", "search"]),
        );
        set.declare(
            DeclaredProvider::new(HarnessProviderKind::Sandbox, protocol_version)
                .with_capabilities(["cancel", "resume", "isolation", "limits"]),
        );
        set
    }

    pub fn declare(&mut self, provider: DeclaredProvider) {
        self.providers
            .retain(|existing| existing.kind != provider.kind);
        self.providers.push(provider);
    }

    pub fn get(&self, kind: HarnessProviderKind) -> Option<&DeclaredProvider> {
        self.providers.iter().find(|p| p.kind == kind)
    }

    pub fn kinds(&self) -> Vec<HarnessProviderKind> {
        let mut kinds: Vec<_> = self.providers.iter().map(|p| p.kind).collect();
        kinds.sort();
        kinds
    }

    /// Validate that required providers are present and negotiable.
    pub fn validate(&self, expected_protocol_version: &str) -> Result<(), HarnessCompositionError> {
        for kind in [
            HarnessProviderKind::Tools,
            HarnessProviderKind::Gateway,
            HarnessProviderKind::Memory,
            HarnessProviderKind::Sandbox,
        ] {
            if kind.is_required() && self.get(kind).is_none() {
                return Err(HarnessCompositionError::MissingRequiredProvider(
                    kind.as_str(),
                ));
            }
        }

        let required = BTreeSet::from(["cancel".to_string(), "resume".to_string()]);
        for provider in &self.providers {
            let offered = if provider.capabilities.is_empty() {
                required.clone()
            } else {
                provider.capabilities.clone()
            };
            negotiate_protocol(
                expected_protocol_version,
                &provider.protocol_version,
                &required,
                &offered,
            )
            .map_err(|error| HarnessCompositionError::Protocol(provider.kind.as_str(), error))?;
        }
        Ok(())
    }

    /// Resolve the capabilities the harness may rely on, or fail closed.
    pub fn negotiate(
        &self,
        expected_protocol_version: &str,
    ) -> Result<BTreeSet<String>, HarnessCompositionError> {
        self.validate(expected_protocol_version)?;
        let mut negotiated = BTreeSet::new();
        for provider in &self.providers {
            negotiated.extend(provider.capabilities.iter().cloned());
        }
        Ok(negotiated)
    }

    /// Gate an operation that mutates the host: requires a declared sandbox.
    pub fn authorize_mutation(&self) -> Result<(), HarnessCompositionError> {
        if self.get(HarnessProviderKind::Sandbox).is_none() {
            return Err(HarnessCompositionError::SandboxRequired);
        }
        Ok(())
    }

    /// Wrap a lifecycle event in the versioned S98 protocol envelope.
    pub fn lifecycle_envelope(
        &self,
        protocol_version: &str,
        sequence: u64,
        event_kind: &str,
        payload: serde_json::Value,
    ) -> Result<ProtocolEnvelope<serde_json::Value>, HarnessCompositionError> {
        if !matches!(
            event_kind,
            "session_started"
                | "tool_call_started"
                | "tool_call_finished"
                | "checkpoint_created"
                | "budget_exhausted"
                | "cancelled"
                | "session_resumed"
                | "task_finished"
        ) {
            return Err(HarnessCompositionError::UnsupportedEvent(
                event_kind.to_string(),
            ));
        }
        Ok(ProtocolEnvelope {
            schema_version: brainiak_contracts::PROTOCOL_SCHEMA_VERSION,
            protocol: "brainiak-harness".to_string(),
            protocol_version: protocol_version.to_string(),
            message_id: format!("harness-{sequence}"),
            correlation_id: format!("harness-run-{sequence}"),
            sequence,
            idempotency_key: format!("idem-{event_kind}-{sequence}"),
            event_kind: event_kind.to_string(),
            capabilities: self.negotiate(protocol_version)?,
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_declares_every_domain() {
        let set = HarnessProviderSet::standalone("1");
        assert_eq!(set.kinds().len(), 4);
        assert!(set.get(HarnessProviderKind::Memory).is_some());
        assert!(set.validate("1").is_ok());
    }

    #[test]
    fn missing_required_provider_is_rejected() {
        let mut set = HarnessProviderSet::new();
        set.declare(DeclaredProvider::new(HarnessProviderKind::Memory, "1"));
        assert!(matches!(
            set.validate("1"),
            Err(HarnessCompositionError::MissingRequiredProvider("tools"))
        ));
    }

    #[test]
    fn unsupported_protocol_version_fails_negotiation() {
        let mut set = HarnessProviderSet::new();
        set.declare(DeclaredProvider::new(HarnessProviderKind::Tools, "2"));
        set.declare(DeclaredProvider::new(HarnessProviderKind::Gateway, "1"));
        assert!(matches!(
            set.validate("1"),
            Err(HarnessCompositionError::Protocol("tools", _))
        ));
    }

    #[test]
    fn missing_sandbox_denies_mutation() {
        let mut set = HarnessProviderSet::new();
        set.declare(DeclaredProvider::new(HarnessProviderKind::Tools, "1"));
        set.declare(DeclaredProvider::new(HarnessProviderKind::Gateway, "1"));
        assert!(matches!(
            set.authorize_mutation(),
            Err(HarnessCompositionError::SandboxRequired)
        ));
        assert!(
            HarnessProviderSet::standalone("1")
                .authorize_mutation()
                .is_ok()
        );
    }

    #[test]
    fn lifecycle_envelope_is_versioned_and_replay_safe() {
        let set = HarnessProviderSet::standalone("1");
        let envelope = set
            .lifecycle_envelope(
                "1",
                7,
                "tool_call_finished",
                serde_json::json!({"tool": "read_file"}),
            )
            .unwrap();
        assert_eq!(envelope.protocol, "brainiak-harness");
        assert_eq!(envelope.sequence, 7);
        assert_eq!(envelope.idempotency_key, "idem-tool_call_finished-7");
        assert!(envelope.capabilities.contains("search"));
        assert!(envelope.capabilities.contains("cancel"));
    }

    #[test]
    fn unknown_lifecycle_event_is_rejected() {
        let set = HarnessProviderSet::standalone("1");
        assert!(matches!(
            set.lifecycle_envelope("1", 1, "delete_everything", serde_json::json!({})),
            Err(HarnessCompositionError::UnsupportedEvent(_))
        ));
    }

    #[test]
    fn declare_replaces_duplicate_provider() {
        let mut set = HarnessProviderSet::new();
        set.declare(DeclaredProvider::new(HarnessProviderKind::Memory, "1"));
        set.declare(DeclaredProvider::new(HarnessProviderKind::Memory, "2"));
        assert_eq!(
            set.get(HarnessProviderKind::Memory)
                .unwrap()
                .protocol_version,
            "2"
        );
        assert_eq!(set.kinds().len(), 1);
    }
}
