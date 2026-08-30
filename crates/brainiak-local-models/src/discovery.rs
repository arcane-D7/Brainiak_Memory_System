//! Real environment discovery for execution providers.
//!
//! Brainiak never installs runtimes itself. This module answers two user
//! questions:
//!
//! 1. "What can I use right now?" — [`discover_environment`] probes the
//!    actual machine (OpenVINO, llama.cpp server, Vulkan runtime) and reports
//!    what is ready.
//! 2. "How do I enable what's missing?" — [`provisioning_guide`] returns the
//!    exact manual steps for a runtime the user opted into, so the user stays
//!    in control of what gets installed on their machine.
//!
//! Discovery is read-only: it never downloads, never writes files, and never
//! requires admin rights. Full paths are never reported — only versions —
//! so user names and install layouts never leak into logs or the UI.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One manual step the user performs outside Brainiak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisioningStep {
    pub title: String,
    /// Optional copy-paste command. Brainiak never executes it.
    pub command: Option<String>,
    /// How the user verifies the step worked.
    pub verify: String,
    pub note: String,
}

/// A complete manual installation guide for one runtime the user opted into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisioningGuide {
    pub accelerator: String,
    pub runtime: String,
    pub official_source: String,
    pub license: String,
    pub requires_admin: bool,
    pub steps: Vec<ProvisioningStep>,
}

/// Result of scanning the local machine for runtime availability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentDiscovery {
    pub cpu_threads: usize,
    pub openvino_found: bool,
    pub openvino_version: Option<String>,
    pub openvino_devices: Vec<String>,
    pub llama_server_found: bool,
    pub llama_server_version: Option<String>,
    pub vulkan_dlls: Vec<String>,
    pub guides: Vec<ProvisioningGuide>,
}

impl EnvironmentDiscovery {
    /// Human-readable readiness summary for the UI.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        parts.push(format!("cpu: {} threads ready", self.cpu_threads));
        if self.openvino_devices.iter().any(|device| device == "NPU") {
            parts.push("npu: OpenVINO NPU plugin detected".to_string());
        } else if self.openvino_found {
            parts.push("npu: OpenVINO present but NPU plugin missing".to_string());
        } else {
            parts.push("npu: OpenVINO not detected — see the NPU guide".to_string());
        }
        if self.vulkan_runtime_present() && self.llama_server_found {
            parts.push("gpu: Vulkan runtime + llama.cpp server detected".to_string());
        } else if self.vulkan_runtime_present() {
            parts.push("gpu: Vulkan present; llama.cpp server not found".to_string());
        } else {
            parts.push("gpu: no Vulkan runtime detected".to_string());
        }
        parts.join("; ")
    }

    fn vulkan_runtime_present(&self) -> bool {
        !self.vulkan_dlls.is_empty()
    }
}

/// Probes the machine. Read-only; never installs anything.
pub fn discover_environment() -> EnvironmentDiscovery {
    let cpu_threads = std::thread::available_parallelism()
        .map(|parallelism| parallelism.get())
        .unwrap_or(1);
    let (openvino_found, openvino_version, openvino_devices) = probe_openvino();
    let (llama_server_found, llama_server_version) = probe_llama_server();
    let vulkan_dlls = probe_vulkan();

    let mut guides = Vec::new();
    if !openvino_devices.iter().any(|device| device == "NPU") {
        guides.push(npu_guide());
    }
    if !llama_server_found {
        guides.push(llama_cpp_guide());
    }
    if vulkan_dlls.is_empty() {
        guides.push(vulkan_guide());
    }

    EnvironmentDiscovery {
        cpu_threads,
        openvino_found,
        openvino_version,
        openvino_devices,
        llama_server_found,
        llama_server_version,
        vulkan_dlls,
        guides,
    }
}

/// Manual installation guide for one accelerator, on user request.
///
/// The user triggers this when they decide to enable NPU or GPU. Brainiak
/// shows the steps; the user executes them with their own tools and rights.
/// Brainiak itself never runs these commands.
pub fn provisioning_guide(accelerator: &str) -> ProvisioningGuide {
    match accelerator {
        "npu" => npu_guide(),
        "gpu" => gpu_guide(),
        _ => cpu_guide(),
    }
}

fn npu_guide() -> ProvisioningGuide {
    ProvisioningGuide {
        accelerator: "npu".to_string(),
        runtime: "Intel OpenVINO Runtime (ships the NPU plugin)".to_string(),
        official_source: "https://docs.openvino.ai".to_string(),
        license: "Apache-2.0 (runtime); check the Intel NPU driver EULA".to_string(),
        requires_admin: true,
        steps: vec![
            ProvisioningStep {
                title: "Install the Intel NPU driver".to_string(),
                command: Some("winget install Intel.NPU.Driver".to_string()),
                verify: "Device Manager shows 'Intel(R) AI Boost' with Status OK".to_string(),
                note: "Admin rights required; also available via Windows Update.".to_string(),
            },
            ProvisioningStep {
                title: "Install the OpenVINO runtime".to_string(),
                command: Some("pip install openvino".to_string()),
                verify: "python -c \"import openvino as ov; print(ov.Core().available_devices)\" lists NPU".to_string(),
                note: "The NPU plugin ships inside the runtime package.".to_string(),
            },
        ],
    }
}

fn llama_cpp_guide() -> ProvisioningGuide {
    ProvisioningGuide {
        accelerator: "gpu".to_string(),
        runtime: "llama.cpp (llama-server, Vulkan build)".to_string(),
        official_source: "https://github.com/ggml-org/llama.cpp/releases".to_string(),
        license: "MIT".to_string(),
        requires_admin: false,
        steps: vec![
            ProvisioningStep {
                title: "Install llama.cpp".to_string(),
                command: Some("winget install ggml.llamacpp".to_string()),
                verify: "llama-server --version prints a build number".to_string(),
                note: "Per-user install via winget; no admin rights needed.".to_string(),
            },
            ProvisioningStep {
                title: "Verify GPU offload works".to_string(),
                command: Some("llama-bench -m <model.gguf> -p 512 -n 0 -ngl 99".to_string()),
                verify: "The backend column prints 'Vulkan'".to_string(),
                note: "The Intel Arc driver already ships the Vulkan ICD.".to_string(),
            },
        ],
    }
}

fn vulkan_guide() -> ProvisioningGuide {
    ProvisioningGuide {
        accelerator: "gpu".to_string(),
        runtime: "Vulkan runtime (ships with the GPU driver)".to_string(),
        official_source: "https://www.intel.com/content/www/us/en/download/785597/".to_string(),
        license: "Intel graphics driver license".to_string(),
        requires_admin: true,
        steps: vec![ProvisioningStep {
            title: "Update the Intel graphics driver".to_string(),
            command: None,
            verify: "vulkan-1.dll exists in System32".to_string(),
            note: "The Arc driver installer bundles the Vulkan runtime.".to_string(),
        }],
    }
}

fn cpu_guide() -> ProvisioningGuide {
    ProvisioningGuide {
        accelerator: "cpu".to_string(),
        runtime: "none — CPU inference is always available".to_string(),
        official_source: "built in".to_string(),
        license: "n/a".to_string(),
        requires_admin: false,
        steps: vec![],
    }
}

fn gpu_guide() -> ProvisioningGuide {
    let mut guide = llama_cpp_guide();
    if probe_vulkan().is_empty() {
        guide.steps.splice(0..0, vulkan_guide().steps);
    }
    guide
}

/// Asks OpenVINO for its version and device list via the Python binding.
///
/// This is the same check the NPU guide tells the user to run manually; the
/// probe is read-only and fails silently when OpenVINO is absent.
fn probe_openvino() -> (bool, Option<String>, Vec<String>) {
    let Ok(output) = std::process::Command::new("python")
        .args([
            "-c",
            "import openvino as ov; print(ov.__version__); print(','.join(ov.Core().available_devices))",
        ])
        .output()
    else {
        return (false, None, Vec::new());
    };
    if !output.status.success() {
        return (false, None, Vec::new());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let Some(version) = lines.next().map(str::trim).filter(|line| !line.is_empty()) else {
        return (false, None, Vec::new());
    };
    let devices = lines
        .next()
        .map(|line| {
            line.split(',')
                .map(str::trim)
                .filter(|device| !device.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (true, Some(version.to_string()), devices)
}

fn llama_server_version(path: &std::path::Path) -> Option<String> {
    let output = std::process::Command::new(path)
        .arg("--version")
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.lines().next().map(|line| line.trim().to_string())
}

/// Finds llama-server on PATH or in the well-known winget package directory.
fn llama_server_search_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let packages = PathBuf::from(local)
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(&packages) {
            for entry in entries.filter_map(|entry| entry.ok()) {
                let candidate = entry.path().join("llama-server.exe");
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }
    if let Ok(output) = std::process::Command::new("where.exe")
        .arg("llama-server.exe")
        .output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let path = PathBuf::from(line.trim());
            if path.is_file() {
                candidates.push(path);
            }
        }
    }
    candidates
}

fn probe_llama_server() -> (bool, Option<String>) {
    let Some(first) = llama_server_search_paths().into_iter().next() else {
        return (false, None);
    };
    (true, llama_server_version(&first))
}

fn probe_vulkan() -> Vec<String> {
    // The Vulkan loader lives in System32 on every supported setup; probing
    // for the well-known DLL name is a cheap, accurate presence check.
    let system32 = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
        .join("System32");
    ["vulkan-1.dll"]
        .into_iter()
        .filter(|name| system32.join(name).is_file())
        .map(|name| name.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_reports_cpu_always_ready() {
        let discovery = discover_environment();
        assert!(discovery.cpu_threads >= 1);
        assert!(discovery.summary().contains("cpu:"));
    }

    #[test]
    fn npu_guide_appears_only_when_npu_is_missing() {
        let discovery = discover_environment();
        let npu_present = discovery
            .openvino_devices
            .iter()
            .any(|device| device == "NPU");
        let has_npu_guide = discovery
            .guides
            .iter()
            .any(|guide| guide.accelerator == "npu");
        assert_eq!(npu_present, !has_npu_guide);
    }

    #[test]
    fn on_demand_guides_are_complete() {
        let npu = provisioning_guide("npu");
        assert_eq!(npu.accelerator, "npu");
        assert!(npu.steps.iter().all(|step| !step.title.is_empty()));
        assert!(npu.requires_admin);

        let cpu = provisioning_guide("cpu");
        assert!(cpu.steps.is_empty());
        assert_eq!(cpu.accelerator, "cpu");

        let gpu = provisioning_guide("gpu");
        assert!(gpu.steps.iter().all(|step| !step.title.is_empty()));
    }
}
