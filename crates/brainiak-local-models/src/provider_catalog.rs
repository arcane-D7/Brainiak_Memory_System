use crate::RuntimeError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accelerator {
    Cpu,
    Gpu,
    Npu,
}

impl Accelerator {
    pub fn provider_name(self) -> &'static str {
        match self {
            Self::Cpu => "onnxruntime_cpu",
            Self::Gpu => "openvino_gpu",
            Self::Npu => "openvino_npu",
        }
    }

    pub fn device_name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Npu => "NPU",
        }
    }
}

impl Display for Accelerator {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Npu => "NPU",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderSelection {
    Explicit(Accelerator),
    Auto(Vec<Accelerator>),
}

impl ProviderSelection {
    pub fn parse(value: &str) -> Result<Self, RuntimeError> {
        value.parse()
    }

    fn validate_order(order: Vec<Accelerator>) -> Result<Self, RuntimeError> {
        if order.is_empty() {
            return Err(RuntimeError::InvalidRequest(
                "AUTO provider selection must contain at least one accelerator".to_string(),
            ));
        }
        let mut unique = Vec::with_capacity(order.len());
        for accelerator in order {
            if unique.contains(&accelerator) {
                return Err(RuntimeError::InvalidRequest(
                    "AUTO provider selection must not repeat accelerators".to_string(),
                ));
            }
            unique.push(accelerator);
        }
        Ok(Self::Auto(unique))
    }
}

impl FromStr for ProviderSelection {
    type Err = RuntimeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("CPU") {
            return Ok(Self::Explicit(Accelerator::Cpu));
        }
        if value.eq_ignore_ascii_case("GPU") {
            return Ok(Self::Explicit(Accelerator::Gpu));
        }
        if value.eq_ignore_ascii_case("NPU") {
            return Ok(Self::Explicit(Accelerator::Npu));
        }
        let Some((prefix, order)) = value.split_once(':') else {
            return Err(RuntimeError::InvalidRequest(format!(
                "unknown provider selection '{value}'; expected CPU, GPU, NPU, or AUTO:<order>"
            )));
        };
        if !prefix.eq_ignore_ascii_case("AUTO") {
            return Err(RuntimeError::InvalidRequest(format!(
                "unknown provider selection '{value}'; expected CPU, GPU, NPU, or AUTO:<order>"
            )));
        }
        let accelerators = order
            .split(',')
            .map(|item| match item.trim().to_ascii_uppercase().as_str() {
                "CPU" => Ok(Accelerator::Cpu),
                "GPU" => Ok(Accelerator::Gpu),
                "NPU" => Ok(Accelerator::Npu),
                other => Err(RuntimeError::InvalidRequest(format!(
                    "unknown AUTO accelerator '{other}'"
                ))),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::validate_order(accelerators)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state", content = "reason")]
pub enum ProviderReadiness {
    NotPresent,
    NotReady,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub accelerator: Accelerator,
    pub readiness: ProviderReadiness,
    pub provider_version: Option<String>,
    pub driver_version: Option<String>,
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderResolution {
    pub requested: ProviderSelection,
    pub actual_accelerator: Accelerator,
    pub actual_provider: String,
    pub actual_device: String,
    pub fell_back: bool,
    pub fallback_reason: Option<String>,
}

pub trait ProviderCatalog {
    fn status(&self, accelerator: Accelerator) -> ProviderStatus;
    fn install_selected(&mut self, accelerator: Accelerator) -> Result<(), RuntimeError>;
}

#[derive(Debug, Clone)]
pub struct InMemoryProviderCatalog {
    statuses: HashMap<Accelerator, ProviderStatus>,
    install_requests: Vec<Accelerator>,
}

#[derive(Debug, Clone)]
pub struct EnvironmentProviderCatalog {
    statuses: HashMap<Accelerator, ProviderStatus>,
}

impl Default for EnvironmentProviderCatalog {
    fn default() -> Self {
        let statuses = [Accelerator::Cpu, Accelerator::Gpu, Accelerator::Npu]
            .into_iter()
            .map(|accelerator| {
                let prefix = accelerator.to_string();
                let readiness = match std::env::var(format!("BRAINIAK_{prefix}_PROVIDER_STATUS"))
                    .ok()
                    .as_deref()
                {
                    Some("ready") => ProviderReadiness::Ready,
                    Some("not_ready") => ProviderReadiness::NotReady,
                    Some("failed") => ProviderReadiness::Failed(
                        std::env::var(format!("BRAINIAK_{prefix}_PROVIDER_ERROR"))
                            .unwrap_or_else(|_| "provider reported failure".to_string()),
                    ),
                    _ if accelerator == Accelerator::Cpu => ProviderReadiness::Ready,
                    _ => ProviderReadiness::NotPresent,
                };
                (
                    accelerator,
                    ProviderStatus {
                        accelerator,
                        readiness,
                        provider_version: std::env::var(format!(
                            "BRAINIAK_{prefix}_PROVIDER_VERSION"
                        ))
                        .ok(),
                        driver_version: std::env::var(format!("BRAINIAK_{prefix}_DRIVER_VERSION"))
                            .ok(),
                        device: std::env::var(format!("BRAINIAK_{prefix}_DEVICE"))
                            .ok()
                            .or_else(|| Some(accelerator.device_name().to_string())),
                    },
                )
            })
            .collect();
        Self { statuses }
    }
}

impl ProviderCatalog for EnvironmentProviderCatalog {
    fn status(&self, accelerator: Accelerator) -> ProviderStatus {
        self.statuses
            .get(&accelerator)
            .cloned()
            .unwrap_or(ProviderStatus {
                accelerator,
                readiness: ProviderReadiness::NotPresent,
                provider_version: None,
                driver_version: None,
                device: None,
            })
    }

    fn install_selected(&mut self, accelerator: Accelerator) -> Result<(), RuntimeError> {
        match self.status(accelerator).readiness {
            ProviderReadiness::Ready => Ok(()),
            ProviderReadiness::NotPresent => Err(RuntimeError::UnsupportedFeature(format!(
                "provider {accelerator} is not present; provision it explicitly before activation"
            ))),
            ProviderReadiness::NotReady => Err(RuntimeError::LoadFailed(format!(
                "provider {accelerator} is present but not ready"
            ))),
            ProviderReadiness::Failed(reason) => Err(RuntimeError::LoadFailed(reason)),
        }
    }
}

impl Default for InMemoryProviderCatalog {
    fn default() -> Self {
        let statuses = [
            (Accelerator::Cpu, ProviderReadiness::Ready),
            (Accelerator::Gpu, ProviderReadiness::NotPresent),
            (Accelerator::Npu, ProviderReadiness::NotPresent),
        ]
        .into_iter()
        .map(|(accelerator, readiness)| {
            (
                accelerator,
                ProviderStatus {
                    accelerator,
                    readiness,
                    provider_version: None,
                    driver_version: None,
                    device: Some(accelerator.device_name().to_string()),
                },
            )
        })
        .collect();
        Self {
            statuses,
            install_requests: Vec::new(),
        }
    }
}

impl InMemoryProviderCatalog {
    pub fn with_status(mut self, status: ProviderStatus) -> Self {
        self.statuses.insert(status.accelerator, status);
        self
    }

    pub fn install_requests(&self) -> &[Accelerator] {
        &self.install_requests
    }
}

impl ProviderCatalog for InMemoryProviderCatalog {
    fn status(&self, accelerator: Accelerator) -> ProviderStatus {
        self.statuses
            .get(&accelerator)
            .cloned()
            .unwrap_or(ProviderStatus {
                accelerator,
                readiness: ProviderReadiness::NotPresent,
                provider_version: None,
                driver_version: None,
                device: None,
            })
    }

    fn install_selected(&mut self, accelerator: Accelerator) -> Result<(), RuntimeError> {
        self.install_requests.push(accelerator);
        let status = self.status(accelerator);
        if matches!(status.readiness, ProviderReadiness::NotPresent) {
            return Err(RuntimeError::UnsupportedFeature(format!(
                "provider {} is not present; installation must be provisioned explicitly",
                accelerator
            )));
        }
        Ok(())
    }
}

pub fn resolve_provider<C: ProviderCatalog>(
    selection: ProviderSelection,
    catalog: &C,
    allow_fallback: bool,
) -> Result<ProviderResolution, RuntimeError> {
    let requested = selection.clone();
    let candidates = match selection {
        ProviderSelection::Explicit(accelerator) => vec![accelerator],
        ProviderSelection::Auto(order) => order,
    };
    for (index, accelerator) in candidates.iter().copied().enumerate() {
        let status = catalog.status(accelerator);
        if matches!(status.readiness, ProviderReadiness::Ready) {
            let fell_back = index > 0;
            return Ok(ProviderResolution {
                requested,
                actual_accelerator: accelerator,
                actual_provider: status
                    .provider_version
                    .map(|_| accelerator.provider_name().to_string())
                    .unwrap_or_else(|| accelerator.provider_name().to_string()),
                actual_device: status
                    .device
                    .unwrap_or_else(|| accelerator.device_name().to_string()),
                fell_back,
                fallback_reason: fell_back
                    .then(|| "higher-priority provider was not ready".to_string()),
            });
        }
    }
    if allow_fallback && !candidates.contains(&Accelerator::Cpu) {
        let cpu = catalog.status(Accelerator::Cpu);
        if matches!(cpu.readiness, ProviderReadiness::Ready) {
            return Ok(ProviderResolution {
                requested,
                actual_accelerator: Accelerator::Cpu,
                actual_provider: Accelerator::Cpu.provider_name().to_string(),
                actual_device: Accelerator::Cpu.device_name().to_string(),
                fell_back: true,
                fallback_reason: Some(
                    "requested provider was not ready; CPU fallback allowed".to_string(),
                ),
            });
        }
    }
    Err(RuntimeError::UnsupportedFeature(
        "no ready execution provider for requested selection".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_explicit_and_ordered_auto_selection() {
        assert_eq!(
            ProviderSelection::parse("NPU").unwrap(),
            ProviderSelection::Explicit(Accelerator::Npu)
        );
        assert_eq!(
            ProviderSelection::parse("AUTO:NPU,GPU,CPU").unwrap(),
            ProviderSelection::Auto(vec![Accelerator::Npu, Accelerator::Gpu, Accelerator::Cpu])
        );
    }

    #[test]
    fn rejects_invalid_auto_selection() {
        assert!(ProviderSelection::parse("AUTO:NPU,NPU").is_err());
        assert!(ProviderSelection::parse("AUTO:").is_err());
        assert!(ProviderSelection::parse("TPU").is_err());
    }

    #[test]
    fn installs_only_the_selected_provider() {
        let mut catalog = InMemoryProviderCatalog::default().with_status(ProviderStatus {
            accelerator: Accelerator::Npu,
            readiness: ProviderReadiness::Ready,
            provider_version: Some("1".to_string()),
            driver_version: Some("1".to_string()),
            device: Some("NPU0".to_string()),
        });
        catalog.install_selected(Accelerator::Npu).unwrap();
        assert_eq!(catalog.install_requests(), &[Accelerator::Npu]);
    }

    #[test]
    fn explicit_npu_fallback_is_visible_and_policy_bound() {
        let catalog = InMemoryProviderCatalog::default();
        assert!(
            resolve_provider(
                ProviderSelection::Explicit(Accelerator::Npu),
                &catalog,
                false
            )
            .is_err()
        );
        let resolution = resolve_provider(
            ProviderSelection::Explicit(Accelerator::Npu),
            &catalog,
            true,
        )
        .unwrap();
        assert!(resolution.fell_back);
        assert_eq!(resolution.actual_accelerator, Accelerator::Cpu);
        assert!(resolution.fallback_reason.is_some());
    }
}
