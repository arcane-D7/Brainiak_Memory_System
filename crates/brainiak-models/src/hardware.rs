use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A conservative snapshot of the resources relevant to model admission.
/// Optional accelerator fields remain `None` when the platform cannot confirm them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub operating_system: String,
    pub architecture: String,
    pub logical_cpu_count: Option<usize>,
    pub physical_memory_bytes: Option<u64>,
    pub gpu: AcceleratorState,
    pub npu: AcceleratorState,
    #[serde(default)]
    pub execution_providers: Vec<String>,
    #[serde(default)]
    pub runtime_versions: BTreeMap<String, String>,
}

impl Default for HardwareProfile {
    fn default() -> Self {
        Self {
            operating_system: std::env::consts::OS.to_string(),
            architecture: std::env::consts::ARCH.to_string(),
            logical_cpu_count: None,
            physical_memory_bytes: None,
            gpu: AcceleratorState::Unknown,
            npu: AcceleratorState::Unknown,
            execution_providers: Vec::new(),
            runtime_versions: BTreeMap::new(),
        }
    }
}

/// Presence is tri-state because failed detection must not be treated as absence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorState {
    Available { name: Option<String> },
    Unavailable,
    Unknown,
}

impl AcceleratorState {
    pub fn is_available(&self) -> Option<bool> {
        match self {
            Self::Available { .. } => Some(true),
            Self::Unavailable => Some(false),
            Self::Unknown => None,
        }
    }
}

/// Platform adapter used by recommendation and installation code.
pub trait HardwareProfiler: Send + Sync {
    fn profile(&self) -> HardwareProfile;
}

/// Uses only platform APIs and standard runtime information; failures remain explicit.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemHardwareProfiler;

impl HardwareProfiler for SystemHardwareProfiler {
    fn profile(&self) -> HardwareProfile {
        let mut profile = HardwareProfile {
            logical_cpu_count: std::thread::available_parallelism()
                .ok()
                .map(|count| count.get()),
            ..HardwareProfile::default()
        };

        #[cfg(windows)]
        populate_windows_profile(&mut profile);

        #[cfg(not(windows))]
        {
            profile.physical_memory_bytes = detect_memory_from_environment();
        }

        profile
    }
}

#[cfg(windows)]
fn populate_windows_profile(profile: &mut HardwareProfile) {
    profile.physical_memory_bytes = windows_physical_memory_bytes();
    profile.gpu = accelerator_from_environment("BRAINIAK_GPU");
    profile.npu = accelerator_from_environment("BRAINIAK_NPU");
}

#[cfg(windows)]
fn windows_physical_memory_bytes() -> Option<u64> {
    use std::mem::size_of;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let success = unsafe { GlobalMemoryStatusEx(&mut status) };
    (success != 0).then_some(status.ullTotalPhys)
}

#[cfg(not(windows))]
fn detect_memory_from_environment() -> Option<u64> {
    std::env::var("BRAINIAK_PHYSICAL_MEMORY_BYTES")
        .ok()
        .and_then(|value| value.parse().ok())
}

#[cfg(windows)]
fn accelerator_from_environment(name: &str) -> AcceleratorState {
    match std::env::var(name).ok().as_deref() {
        Some("available") => AcceleratorState::Available { name: None },
        Some("unavailable") => AcceleratorState::Unavailable,
        _ => AcceleratorState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_does_not_claim_unknown_accelerators() {
        let profile = HardwareProfile::default();
        assert_eq!(profile.gpu.is_available(), None);
        assert_eq!(profile.npu.is_available(), None);
    }

    #[test]
    fn accelerator_state_is_tri_state() {
        assert_eq!(
            AcceleratorState::Available {
                name: Some("Intel Arc".to_string())
            }
            .is_available(),
            Some(true)
        );
        assert_eq!(AcceleratorState::Unavailable.is_available(), Some(false));
        assert_eq!(AcceleratorState::Unknown.is_available(), None);
    }

    #[test]
    fn profile_serialization_preserves_unknown_values() {
        let profile = HardwareProfile {
            operating_system: "windows".to_string(),
            architecture: "x86_64".to_string(),
            logical_cpu_count: Some(22),
            physical_memory_bytes: Some(32 * 1024 * 1024 * 1024),
            gpu: AcceleratorState::Available {
                name: Some("Intel Arc".to_string()),
            },
            npu: AcceleratorState::Unknown,
            execution_providers: vec!["cpu".to_string()],
            runtime_versions: BTreeMap::new(),
        };
        let encoded = serde_json::to_string(&profile).unwrap();
        let decoded: HardwareProfile = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, profile);
    }

    #[test]
    fn system_profiler_reports_cpu_without_external_downloads() {
        let profile = SystemHardwareProfiler.profile();
        assert!(profile.logical_cpu_count.is_some());
        assert!(!profile.operating_system.is_empty());
        assert!(!profile.architecture.is_empty());
    }
}
