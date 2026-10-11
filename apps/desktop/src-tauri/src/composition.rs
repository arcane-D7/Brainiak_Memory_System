//! Desktop backend composition contract (S101-006).
//!
//! The Tauri shell consumes independently versioned backend products through
//! declared protocol contracts, not implicit monorepo links. This module owns
//! that declaration and the visible/recoverable backend state machine.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Backend products the desktop shell can consume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopBackendKind {
    Api,
    Gateway,
    Harness,
    Memory,
}

impl DesktopBackendKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Gateway => "gateway",
            Self::Harness => "harness",
            Self::Memory => "memory",
        }
    }

    /// The desktop shell cannot render product surfaces without these.
    pub fn is_required(&self) -> bool {
        matches!(self, Self::Api)
    }
}

/// Declared backend expectation for one product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredBackend {
    pub kind: DesktopBackendKind,
    pub protocol_version: String,
    /// Minimum backend version the shell was built against.
    pub minimum_version: String,
}

impl DeclaredBackend {
    pub fn new(
        kind: DesktopBackendKind,
        protocol_version: impl Into<String>,
        minimum_version: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            protocol_version: protocol_version.into(),
            minimum_version: minimum_version.into(),
        }
    }
}

/// Runtime state of one declared backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendState {
    /// Backend not detected on startup.
    Unavailable,
    /// Running with a compatible protocol and version.
    Ready { version: String },
    /// Running but protocol or version is outside the compatibility window.
    Incompatible { version: String, reason: String },
    /// Rollback available after a failed update.
    Recoverable { previous_version: String },
}

/// The declared backend composition for one desktop shell.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesktopComposition {
    backends: BTreeMap<DesktopBackendKind, DeclaredBackend>,
}

impl DesktopComposition {
    /// Default desktop composition: embedded API plus optional products.
    pub fn default_composition() -> Self {
        let mut composition = Self::default();
        composition.declare(DeclaredBackend::new(DesktopBackendKind::Api, "1", "0.3.1"));
        composition.declare(DeclaredBackend::new(
            DesktopBackendKind::Gateway,
            "1",
            "0.3.1",
        ));
        composition.declare(DeclaredBackend::new(
            DesktopBackendKind::Harness,
            "1",
            "0.3.1",
        ));
        composition.declare(DeclaredBackend::new(
            DesktopBackendKind::Memory,
            "1",
            "0.3.1",
        ));
        composition
    }

    pub fn declare(&mut self, backend: DeclaredBackend) {
        self.backends.insert(backend.kind, backend);
    }

    pub fn get(&self, kind: DesktopBackendKind) -> Option<&DeclaredBackend> {
        self.backends.get(&kind)
    }

    pub fn kinds(&self) -> Vec<DesktopBackendKind> {
        self.backends.keys().copied().collect()
    }

    /// Classify a detected backend against the declared compatibility window.
    pub fn classify(
        &self,
        kind: DesktopBackendKind,
        protocol_version: &str,
        version: &str,
    ) -> Result<BackendState, String> {
        let Some(declared) = self.get(kind) else {
            return Err(format!(
                "backend '{}' is not part of the declared desktop composition",
                kind.as_str()
            ));
        };
        if protocol_version != declared.protocol_version {
            return Ok(BackendState::Incompatible {
                version: version.to_string(),
                reason: format!(
                    "protocol {protocol_version} does not match declared {}",
                    declared.protocol_version
                ),
            });
        }
        if compare_versions(version, &declared.minimum_version) == std::cmp::Ordering::Less {
            return Ok(BackendState::Incompatible {
                version: version.to_string(),
                reason: format!(
                    "version {version} is older than the declared minimum {}",
                    declared.minimum_version
                ),
            });
        }
        Ok(BackendState::Ready {
            version: version.to_string(),
        })
    }

    /// Required backends must be Ready before product surfaces render.
    pub fn validate_states(
        &self,
        states: &BTreeMap<DesktopBackendKind, BackendState>,
    ) -> Result<(), String> {
        for kind in self.kinds() {
            if !kind.is_required() {
                continue;
            }
            match states.get(&kind) {
                Some(BackendState::Ready { .. }) => {}
                Some(BackendState::Incompatible { version, reason }) => {
                    return Err(format!(
                        "required backend '{}' is incompatible (version {version}): {reason}",
                        kind.as_str()
                    ));
                }
                Some(BackendState::Recoverable { previous_version }) => {
                    return Err(format!(
                        "required backend '{}' needs recovery from version {previous_version}",
                        kind.as_str()
                    ));
                }
                Some(BackendState::Unavailable) | None => {
                    return Err(format!(
                        "required backend '{}' is unavailable; start it before rendering product surfaces",
                        kind.as_str()
                    ));
                }
            }
        }
        Ok(())
    }

    /// After a failed update, mark the previous version as recoverable.
    pub fn recover(
        &self,
        kind: DesktopBackendKind,
        previous_version: impl Into<String>,
    ) -> Result<BackendState, String> {
        self.get(kind)
            .ok_or_else(|| format!("backend '{}' is not declared", kind.as_str()))?;
        Ok(BackendState::Recoverable {
            previous_version: previous_version.into(),
        })
    }
}

/// Compare dotted versions without a semver dependency.
fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parse = |value: &str| -> Vec<u64> {
        value
            .split('.')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let left = parse(left);
    let right = parse(right);
    for index in 0..left.len().max(right.len()) {
        let l = left.get(index).copied().unwrap_or(0);
        let r = right.get(index).copied().unwrap_or(0);
        if l != r {
            return l.cmp(&r);
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_composition_declares_every_backend() {
        let composition = DesktopComposition::default_composition();
        assert_eq!(composition.kinds().len(), 4);
        assert!(composition.get(DesktopBackendKind::Api).is_some());
    }

    #[test]
    fn compatible_backend_is_ready() {
        let composition = DesktopComposition::default_composition();
        let state = composition
            .classify(DesktopBackendKind::Gateway, "1", "0.3.1")
            .unwrap();
        assert_eq!(
            state,
            BackendState::Ready {
                version: "0.3.1".into()
            }
        );
    }

    #[test]
    fn protocol_mismatch_is_incompatible_not_ready() {
        let composition = DesktopComposition::default_composition();
        let state = composition
            .classify(DesktopBackendKind::Gateway, "2", "0.3.1")
            .unwrap();
        assert!(matches!(state, BackendState::Incompatible { .. }));
    }

    #[test]
    fn older_version_is_incompatible() {
        let composition = DesktopComposition::default_composition();
        let state = composition
            .classify(DesktopBackendKind::Memory, "1", "0.2.9")
            .unwrap();
        assert!(matches!(state, BackendState::Incompatible { .. }));
    }

    #[test]
    fn newer_version_is_ready() {
        let composition = DesktopComposition::default_composition();
        let state = composition
            .classify(DesktopBackendKind::Memory, "1", "0.4.0")
            .unwrap();
        assert_eq!(
            state,
            BackendState::Ready {
                version: "0.4.0".into()
            }
        );
    }

    #[test]
    fn undeclared_backend_is_rejected() {
        let composition = DesktopComposition::default_composition();
        assert!(
            composition
                .classify(DesktopBackendKind::Memory, "1", "0.3.1")
                .is_ok()
        );
        let empty = DesktopComposition::default();
        assert!(
            empty
                .classify(DesktopBackendKind::Memory, "1", "0.3.1")
                .is_err()
        );
    }

    #[test]
    fn missing_required_api_blocks_product_surfaces() {
        let composition = DesktopComposition::default_composition();
        let mut states = BTreeMap::new();
        states.insert(
            DesktopBackendKind::Gateway,
            BackendState::Ready {
                version: "0.3.1".into(),
            },
        );
        assert!(composition.validate_states(&states).is_err());

        states.insert(
            DesktopBackendKind::Api,
            BackendState::Ready {
                version: "0.3.1".into(),
            },
        );
        assert!(composition.validate_states(&states).is_ok());
    }

    #[test]
    fn failed_update_becomes_recoverable() {
        let composition = DesktopComposition::default_composition();
        let state = composition
            .recover(DesktopBackendKind::Harness, "0.3.1")
            .unwrap();
        assert_eq!(
            state,
            BackendState::Recoverable {
                previous_version: "0.3.1".into()
            }
        );
        // Harness is optional: recoverable state is visible but does not block
        // product surfaces. The required API backend still gates rendering.
        let mut states = BTreeMap::new();
        states.insert(
            DesktopBackendKind::Api,
            BackendState::Ready {
                version: "0.3.1".into(),
            },
        );
        states.insert(DesktopBackendKind::Harness, state);
        assert!(composition.validate_states(&states).is_ok());

        let mut required_recoverable = BTreeMap::new();
        required_recoverable.insert(
            DesktopBackendKind::Api,
            BackendState::Recoverable {
                previous_version: "0.3.1".into(),
            },
        );
        assert!(composition.validate_states(&required_recoverable).is_err());
    }
}
