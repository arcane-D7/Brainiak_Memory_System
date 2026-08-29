use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProgressKind {
    InstallStarted,
    InstallProgress,
    InstallVerified,
    InstallFailed,
    StackPreviewed,
    StackActivationStarted,
    StackActivationProgress,
    StackActivated,
    StackActivationFailed,
    RuntimeLoaded,
    RuntimeUnloaded,
    RuntimeFallback,
    BenchmarkCompleted,
    BenchmarkFailed,
}

impl ModelProgressKind {
    pub fn event_name(self) -> &'static str {
        match self {
            Self::InstallStarted => "model.install.started",
            Self::InstallProgress => "model.install.progress",
            Self::InstallVerified => "model.install.verified",
            Self::InstallFailed => "model.install.failed",
            Self::StackPreviewed => "model.stack.previewed",
            Self::StackActivationStarted => "model.stack.activation.started",
            Self::StackActivationProgress => "model.stack.activation.progress",
            Self::StackActivated => "model.stack.activated",
            Self::StackActivationFailed => "model.stack.activation.failed",
            Self::RuntimeLoaded => "model.runtime.loaded",
            Self::RuntimeUnloaded => "model.runtime.unloaded",
            Self::RuntimeFallback => "model.runtime.fallback",
            Self::BenchmarkCompleted => "model.benchmark.completed",
            Self::BenchmarkFailed => "model.benchmark.failed",
        }
    }

    fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::InstallVerified
                | Self::InstallFailed
                | Self::StackActivated
                | Self::StackActivationFailed
                | Self::RuntimeLoaded
                | Self::RuntimeUnloaded
                | Self::BenchmarkCompleted
                | Self::BenchmarkFailed
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelProgressEvent {
    pub event_name: String,
    pub request_id: String,
    pub model_id: Option<String>,
    pub recipe_id: Option<String>,
    pub role: Option<String>,
    pub stack_id: Option<String>,
    pub status: String,
    pub error_code: Option<String>,
    pub bytes_completed: Option<u64>,
    pub bytes_total: Option<u64>,
    pub percentage: Option<u8>,
    pub provider: Option<String>,
    pub device: Option<String>,
    pub sequence: u64,
}

#[derive(Clone, Default)]
pub struct ModelProgressBus {
    state: Arc<Mutex<ProgressState>>,
}

#[derive(Default)]
struct ProgressState {
    requests: HashMap<String, RequestState>,
    latest: HashMap<String, ModelProgressEvent>,
}

#[derive(Debug, Clone, Copy)]
struct RequestState {
    sequence: u64,
    terminal: bool,
}

impl ModelProgressBus {
    pub fn publish(
        &self,
        kind: ModelProgressKind,
        request_id: &str,
        details: ProgressDetails,
    ) -> Option<ModelProgressEvent> {
        let request_id = request_id.trim();
        if request_id.is_empty() || request_id.chars().any(|character| character.is_control()) {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        let entry = state
            .requests
            .entry(request_id.to_string())
            .or_insert(RequestState {
                sequence: 0,
                terminal: false,
            });
        if entry.terminal {
            return None;
        }
        entry.sequence = entry.sequence.saturating_add(1);
        if kind.is_terminal() {
            entry.terminal = true;
        }
        let event = ModelProgressEvent {
            event_name: kind.event_name().to_string(),
            request_id: request_id.to_string(),
            model_id: sanitize_optional(details.model_id),
            recipe_id: sanitize_optional(details.recipe_id),
            role: sanitize_optional(details.role),
            stack_id: sanitize_optional(details.stack_id),
            status: sanitize_text(details.status),
            error_code: sanitize_optional(details.error_code),
            bytes_completed: details.bytes_completed,
            bytes_total: details.bytes_total,
            percentage: details.percentage.filter(|percentage| *percentage <= 100),
            provider: sanitize_optional(details.provider),
            device: sanitize_optional(details.device),
            sequence: entry.sequence,
        };
        state.latest.insert(request_id.to_string(), event.clone());
        Some(event)
    }

    pub fn reset(&self, request_id: &str) {
        if let Ok(mut state) = self.state.lock() {
            let request_id = request_id.trim();
            state.requests.remove(request_id);
            state.latest.remove(request_id);
        }
    }

    pub fn latest(&self, request_id: &str) -> Option<ModelProgressEvent> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.latest.get(request_id.trim()).cloned())
    }

    pub fn list(&self) -> Vec<ModelProgressEvent> {
        self.state
            .lock()
            .map(|state| state.latest.values().cloned().collect())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProgressDetails {
    pub model_id: Option<String>,
    pub recipe_id: Option<String>,
    pub role: Option<String>,
    pub stack_id: Option<String>,
    pub status: String,
    pub error_code: Option<String>,
    pub bytes_completed: Option<u64>,
    pub bytes_total: Option<u64>,
    pub percentage: Option<u8>,
    pub provider: Option<String>,
    pub device: Option<String>,
}

fn sanitize_optional(value: Option<String>) -> Option<String> {
    value.map(sanitize_text)
}

fn sanitize_text(value: String) -> String {
    let mut sanitized = value
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    if sanitized.len() > 256 {
        sanitized.truncate(256);
    }
    if sanitized.contains("sk-")
        || sanitized.contains("api_key")
        || sanitized.contains("password")
        || sanitized.contains("Bearer ")
        || sanitized.contains("://")
    {
        return "[redacted]".to_string();
    }
    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details() -> ProgressDetails {
        ProgressDetails {
            model_id: Some("qwen3".to_string()),
            recipe_id: Some("qwen3-onnx".to_string()),
            status: "downloading".to_string(),
            bytes_completed: Some(50),
            bytes_total: Some(100),
            percentage: Some(50),
            ..Default::default()
        }
    }

    #[test]
    fn progress_events_are_monotonic_and_terminal_events_are_idempotent() {
        let bus = ModelProgressBus::default();
        let first = bus
            .publish(ModelProgressKind::InstallStarted, "request-1", details())
            .unwrap();
        let second = bus
            .publish(ModelProgressKind::InstallProgress, "request-1", details())
            .unwrap();
        assert_eq!(first.sequence, 1);
        assert_eq!(second.sequence, 2);
        assert!(
            bus.publish(ModelProgressKind::InstallVerified, "request-1", details())
                .is_some()
        );
        assert!(
            bus.publish(ModelProgressKind::InstallProgress, "request-1", details())
                .is_none()
        );
    }

    #[test]
    fn invalid_request_ids_are_rejected() {
        let bus = ModelProgressBus::default();
        assert!(
            bus.publish(ModelProgressKind::InstallStarted, "", details())
                .is_none()
        );
        assert!(
            bus.publish(ModelProgressKind::InstallStarted, "bad\nrequest", details())
                .is_none()
        );
    }

    #[test]
    fn latest_event_supports_reconnect_and_reset() {
        let bus = ModelProgressBus::default();
        bus.publish(ModelProgressKind::InstallStarted, "request-2", details())
            .unwrap();
        let latest = bus.latest("request-2").unwrap();
        assert_eq!(latest.sequence, 1);
        assert_eq!(bus.list().len(), 1);
        bus.reset("request-2");
        assert!(bus.latest("request-2").is_none());
        assert!(bus.list().is_empty());
    }

    #[test]
    fn sensitive_details_are_redacted_and_percentages_are_bounded() {
        let bus = ModelProgressBus::default();
        let event = bus
            .publish(
                ModelProgressKind::InstallFailed,
                "request-2",
                ProgressDetails {
                    status: "Bearer secret".to_string(),
                    error_code: Some("https://user:password@example.test".to_string()),
                    percentage: Some(255),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(event.status, "[redacted]");
        assert_eq!(event.error_code.as_deref(), Some("[redacted]"));
        assert_eq!(event.percentage, None);
    }

    #[test]
    fn event_names_are_stable() {
        assert_eq!(
            ModelProgressKind::InstallStarted.event_name(),
            "model.install.started"
        );
        assert_eq!(
            ModelProgressKind::RuntimeFallback.event_name(),
            "model.runtime.fallback"
        );
    }
}
