use crate::RuntimeError;
use async_trait::async_trait;
use brainiak_models::{BrainiakRole, ChatRequest, ChatResponse, GenerationProvider};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state", content = "detail")]
pub enum WindowsAiReadiness {
    Unavailable,
    NotReady,
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsAiStatus {
    pub readiness: WindowsAiReadiness,
    pub smoke_test_passed: bool,
    pub package_identity_required: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsAiConfig {
    pub package_identity_required: bool,
    pub smoke_test_passed: bool,
}

impl Default for WindowsAiConfig {
    fn default() -> Self {
        Self {
            package_identity_required: true,
            smoke_test_passed: false,
        }
    }
}

pub struct WindowsAiAdapter {
    status: WindowsAiStatus,
    model_id: Option<String>,
}

impl WindowsAiAdapter {
    pub fn new(config: WindowsAiConfig) -> Self {
        let readiness = if cfg!(windows) {
            WindowsAiReadiness::NotReady
        } else {
            WindowsAiReadiness::Unavailable
        };
        Self {
            status: WindowsAiStatus {
                readiness,
                smoke_test_passed: config.smoke_test_passed,
                package_identity_required: config.package_identity_required,
                detail: if cfg!(windows) {
                    "Windows AI runtime adapter is not provisioned".to_string()
                } else {
                    "Windows AI is unavailable on this platform".to_string()
                },
            },
            model_id: None,
        }
    }

    pub fn status(&self) -> &WindowsAiStatus {
        &self.status
    }

    pub fn ensure_ready(&mut self) -> Result<(), RuntimeError> {
        if !cfg!(windows) {
            self.status.readiness = WindowsAiReadiness::Unavailable;
            return Err(RuntimeError::UnsupportedFeature(
                "Windows AI is only available on Windows".to_string(),
            ));
        }
        if !self.status.smoke_test_passed {
            self.status.readiness = WindowsAiReadiness::NotReady;
            return Err(RuntimeError::LoadFailed(
                "Windows AI smoke test must pass before advertisement".to_string(),
            ));
        }
        self.status.readiness = WindowsAiReadiness::Ready;
        self.status.detail = "Windows AI readiness and smoke test passed".to_string();
        Ok(())
    }

    pub fn create(&mut self, model_id: impl Into<String>) -> Result<(), RuntimeError> {
        self.ensure_ready()?;
        let model_id = model_id.into();
        if model_id.trim().is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "Windows AI model ID must not be empty".to_string(),
            ));
        }
        self.model_id = Some(model_id);
        Ok(())
    }

    pub fn dispose(&mut self) {
        self.model_id = None;
    }

    pub fn model_id(&self) -> Option<&str> {
        self.model_id.as_deref()
    }
}

#[async_trait]
impl GenerationProvider for WindowsAiAdapter {
    async fn generate(&self, _request: ChatRequest) -> anyhow::Result<ChatResponse> {
        if self.status.readiness != WindowsAiReadiness::Ready || self.model_id.is_none() {
            return Err(anyhow::anyhow!(
                "Windows AI adapter is not ready; call ensure_ready and create explicitly"
            ));
        }
        Err(anyhow::anyhow!(
            "Windows AI invocation is unavailable until the target Windows AI SDK is provisioned"
        ))
    }
}

pub fn supports_role(role: BrainiakRole) -> bool {
    matches!(role, BrainiakRole::Generation | BrainiakRole::Summarizer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_is_fail_closed_without_smoke_test() {
        let mut adapter = WindowsAiAdapter::new(WindowsAiConfig::default());
        assert!(!adapter.status().smoke_test_passed);
        assert!(adapter.ensure_ready().is_err());
        assert!(adapter.model_id().is_none());
    }

    #[test]
    fn adapter_only_accepts_generation_roles() {
        assert!(supports_role(BrainiakRole::Generation));
        assert!(supports_role(BrainiakRole::Summarizer));
        assert!(!supports_role(BrainiakRole::Embedding));
        assert!(!supports_role(BrainiakRole::Reranker));
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_runtime_is_explicitly_unavailable() {
        let mut adapter = WindowsAiAdapter::new(WindowsAiConfig {
            package_identity_required: false,
            smoke_test_passed: true,
        });
        assert_eq!(adapter.status().readiness, WindowsAiReadiness::Unavailable);
        assert!(adapter.ensure_ready().is_err());
    }
}
