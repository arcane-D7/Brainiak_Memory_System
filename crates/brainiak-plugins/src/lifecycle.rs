use crate::trust_tiers::TrustTier;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginLifecycle {
    Discovered,
    Installed,
    Enabled,
    Disabled,
    Updating,
    Crashed,
    RolledBack,
    Uninstalled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginLifecycleRecord {
    pub name: String,
    pub version: String,
    pub state: PluginLifecycle,
    pub trust: TrustTier,
    pub consented: bool,
    pub previous_version: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LifecycleError {
    #[error("invalid plugin lifecycle transition from {from:?} to {to:?}")]
    InvalidTransition {
        from: PluginLifecycle,
        to: PluginLifecycle,
    },
    #[error("plugin consent is required before enabling an unverified plugin")]
    ConsentRequired,
}

impl PluginLifecycleRecord {
    pub fn transition(&mut self, next: PluginLifecycle) -> Result<(), LifecycleError> {
        let valid = matches!(
            (self.state, next),
            (PluginLifecycle::Discovered, PluginLifecycle::Installed)
                | (PluginLifecycle::Installed, PluginLifecycle::Enabled)
                | (PluginLifecycle::Installed, PluginLifecycle::Disabled)
                | (PluginLifecycle::Disabled, PluginLifecycle::Enabled)
                | (PluginLifecycle::Enabled, PluginLifecycle::Disabled)
                | (PluginLifecycle::Enabled, PluginLifecycle::Updating)
                | (PluginLifecycle::Updating, PluginLifecycle::Enabled)
                | (PluginLifecycle::Updating, PluginLifecycle::Crashed)
                | (PluginLifecycle::Updating, PluginLifecycle::RolledBack)
                | (PluginLifecycle::Enabled, PluginLifecycle::Crashed)
                | (PluginLifecycle::Crashed, PluginLifecycle::RolledBack)
                | (PluginLifecycle::Crashed, PluginLifecycle::Disabled)
                | (PluginLifecycle::Installed, PluginLifecycle::Uninstalled)
                | (PluginLifecycle::Disabled, PluginLifecycle::Uninstalled)
                | (PluginLifecycle::RolledBack, PluginLifecycle::Enabled)
        );
        if !valid {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: next,
            });
        }
        if next == PluginLifecycle::Enabled
            && self.trust.requires_typed_confirmation()
            && !self.consented
        {
            return Err(LifecycleError::ConsentRequired);
        }
        self.state = next;
        Ok(())
    }

    pub fn begin_update(&mut self, next_version: &str) -> Result<(), LifecycleError> {
        self.previous_version = Some(self.version.clone());
        self.version = next_version.to_string();
        self.transition(PluginLifecycle::Updating)
    }

    pub fn rollback(&mut self) -> Result<(), LifecycleError> {
        if let Some(previous) = self.previous_version.take() {
            self.version = previous;
        }
        self.transition(PluginLifecycle::RolledBack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(trust: TrustTier) -> PluginLifecycleRecord {
        PluginLifecycleRecord {
            name: "fixture".into(),
            version: "1.0.0".into(),
            state: PluginLifecycle::Discovered,
            trust,
            consented: false,
            previous_version: None,
        }
    }

    #[test]
    fn unverified_plugins_require_consent() {
        let mut plugin = record(TrustTier::Unverified);
        plugin.transition(PluginLifecycle::Installed).unwrap();
        assert_eq!(
            plugin.transition(PluginLifecycle::Enabled),
            Err(LifecycleError::ConsentRequired)
        );
        plugin.consented = true;
        plugin.transition(PluginLifecycle::Enabled).unwrap();
    }

    #[test]
    fn update_crash_and_rollback_restore_previous_version() {
        let mut plugin = record(TrustTier::Verified);
        plugin.transition(PluginLifecycle::Installed).unwrap();
        plugin.transition(PluginLifecycle::Enabled).unwrap();
        plugin.begin_update("2.0.0").unwrap();
        plugin.transition(PluginLifecycle::Crashed).unwrap();
        plugin.rollback().unwrap();
        assert_eq!(plugin.version, "1.0.0");
        assert_eq!(plugin.state, PluginLifecycle::RolledBack);
        plugin.transition(PluginLifecycle::Enabled).unwrap();
    }

    #[test]
    fn invalid_transition_is_rejected() {
        let mut plugin = record(TrustTier::Official);
        assert!(matches!(
            plugin.transition(PluginLifecycle::Enabled),
            Err(LifecycleError::InvalidTransition { .. })
        ));
    }
}
