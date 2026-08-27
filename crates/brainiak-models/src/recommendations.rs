use serde::{Deserialize, Serialize};

use crate::{
    BrainiakRole, HardwareProfile, ModelCapability, ModelCatalog, ModelFormat, ModelRecipe,
    ModelTestLevel,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelPreset {
    RemoteOnly,
    MinimalLocal,
    BalancedLocal,
    NpuBalanced,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorPreference {
    Npu,
    Gpu,
    Cpu,
    #[default]
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendationRequest {
    pub role: BrainiakRole,
    pub preset: ModelPreset,
    #[serde(default)]
    pub max_ram_bytes: Option<u64>,
    #[serde(default)]
    pub max_disk_bytes: Option<u64>,
    #[serde(default)]
    pub prefer_accelerator: AcceleratorPreference,
    #[serde(default)]
    pub local_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendedModel {
    pub model_id: String,
    pub recipe_id: String,
    pub role: BrainiakRole,
    pub score: i32,
    pub reasons: Vec<String>,
    pub download_bytes: u64,
    pub installed_bytes: u64,
    pub peak_ram_bytes: u64,
    pub selected_accelerator: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcludedModel {
    pub model_id: String,
    pub recipe_id: Option<String>,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendationResult {
    pub preset: ModelPreset,
    pub role: BrainiakRole,
    pub selected: Vec<RecommendedModel>,
    pub excluded: Vec<ExcludedModel>,
    pub aggregate_download_bytes: u64,
    pub aggregate_installed_bytes: u64,
    pub aggregate_peak_ram_bytes: u64,
}

pub fn recommend_models(
    catalog: &ModelCatalog,
    profile: &HardwareProfile,
    request: &RecommendationRequest,
) -> RecommendationResult {
    let mut selected = Vec::new();
    let mut excluded = Vec::new();

    for entry in &catalog.entries {
        if !entry.descriptor.supports_role(request.role) {
            continue;
        }
        for recipe in &entry.recipes {
            let reasons = exclusion_reasons(entry, recipe, profile, request);
            if reasons.is_empty() {
                selected.push(score_recipe(entry, recipe, profile, request));
            } else {
                excluded.push(ExcludedModel {
                    model_id: entry.descriptor.id.clone(),
                    recipe_id: Some(recipe.id.clone()),
                    reasons,
                });
            }
        }
    }

    selected.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.peak_ram_bytes.cmp(&right.peak_ram_bytes))
            .then_with(|| left.recipe_id.cmp(&right.recipe_id))
    });
    let (aggregate_download_bytes, aggregate_installed_bytes, aggregate_peak_ram_bytes) =
        selected.iter().fold((0u64, 0u64, 0u64), |totals, model| {
            (
                totals.0.saturating_add(model.download_bytes),
                totals.1.saturating_add(model.installed_bytes),
                totals.2.saturating_add(model.peak_ram_bytes),
            )
        });

    RecommendationResult {
        preset: request.preset,
        role: request.role,
        selected,
        excluded,
        aggregate_download_bytes,
        aggregate_installed_bytes,
        aggregate_peak_ram_bytes,
    }
}

fn exclusion_reasons(
    entry: &crate::ModelCatalogEntry,
    recipe: &ModelRecipe,
    profile: &HardwareProfile,
    request: &RecommendationRequest,
) -> Vec<String> {
    let mut reasons = Vec::new();
    let is_remote = recipe.format == ModelFormat::RemoteOpenAiCompatible;
    let is_local = !is_remote;

    if request.local_only && is_remote {
        reasons.push("local-only policy excludes remote providers".to_string());
    }
    match request.preset {
        ModelPreset::RemoteOnly if !is_remote => {
            reasons.push("Remote only preset selects no local artifacts".to_string());
        }
        ModelPreset::MinimalLocal if is_remote => {
            reasons.push("Minimal local preset requires a local artifact".to_string());
        }
        ModelPreset::BalancedLocal if is_remote => {
            reasons.push("Balanced local preset requires a local artifact".to_string());
        }
        ModelPreset::NpuBalanced if !recipe.hardware.npu => {
            reasons.push("recipe does not declare NPU support".to_string());
        }
        _ => {}
    }

    if request.preset == ModelPreset::NpuBalanced && profile.npu.is_available() != Some(true) {
        reasons.push("NPU is not confirmed available".to_string());
    }
    if let Some(max_ram) = request.max_ram_bytes
        && recipe.peak_ram.bytes > max_ram
    {
        reasons.push(format!(
            "peak RAM estimate {} exceeds limit {}",
            recipe.peak_ram.bytes, max_ram
        ));
    }
    if let Some(max_disk) = request.max_disk_bytes
        && recipe.installed.bytes > max_disk
    {
        reasons.push(format!(
            "installed size estimate {} exceeds limit {}",
            recipe.installed.bytes, max_disk
        ));
    }
    if is_local && !recipe.hardware.cpu && !recipe.hardware.gpu && !recipe.hardware.npu {
        reasons.push("recipe declares no supported hardware".to_string());
    }
    if is_local && recipe.hardware.cpu && profile.logical_cpu_count.is_none() {
        reasons.push("CPU availability is unknown".to_string());
    }
    if let Some(minimum_ram) = recipe.hardware.minimum_ram_bytes
        && profile
            .physical_memory_bytes
            .is_some_and(|available| available < minimum_ram)
    {
        reasons.push("physical memory is below the recipe minimum".to_string());
    }
    if !recipe.hardware.operating_systems.is_empty()
        && !recipe
            .hardware
            .operating_systems
            .iter()
            .any(|os| os.eq_ignore_ascii_case(&profile.operating_system))
    {
        reasons.push("operating system is not supported by the recipe".to_string());
    }
    if !recipe.hardware.architectures.is_empty()
        && !recipe
            .hardware
            .architectures
            .iter()
            .any(|architecture| architecture.eq_ignore_ascii_case(&profile.architecture))
    {
        reasons.push("CPU architecture is not supported by the recipe".to_string());
    }
    if !recipe
        .execution_providers
        .iter()
        .any(|provider| provider.eq_ignore_ascii_case("cpu"))
        && profile.execution_providers.is_empty()
    {
        reasons.push("no confirmed execution provider is available".to_string());
    }
    if !entry.descriptor.license.is_empty() && entry.descriptor.license.trim().is_empty() {
        reasons.push("license metadata is invalid".to_string());
    }
    reasons
}

fn score_recipe(
    entry: &crate::ModelCatalogEntry,
    recipe: &ModelRecipe,
    profile: &HardwareProfile,
    request: &RecommendationRequest,
) -> RecommendedModel {
    let mut score = 0;
    let mut reasons = Vec::new();
    let selected_accelerator = select_accelerator(recipe, profile, request.prefer_accelerator);

    if recipe.format == ModelFormat::RemoteOpenAiCompatible {
        score += 20;
        reasons.push("avoids local disk and RAM consumption".to_string());
    } else {
        score += 30;
        reasons.push("keeps model execution local".to_string());
    }
    if entry.descriptor.supports_code {
        score += 10;
        reasons.push("declares code support".to_string());
    }
    if entry
        .descriptor
        .capabilities
        .contains(&ModelCapability::Embedding)
        && request.role == BrainiakRole::Embedding
    {
        score += 10;
        reasons.push("declares embedding capability for the requested role".to_string());
    }
    if recipe.hardware.npu && profile.npu.is_available() == Some(true) {
        score += 30;
        reasons.push("can use the confirmed NPU path".to_string());
    }
    if recipe
        .test_levels
        .contains(&ModelTestLevel::BrainiakBenchmarked)
    {
        score += 20;
        reasons.push("has a Brainiak benchmark result".to_string());
    } else {
        reasons.push("resource and quality values remain estimates until benchmarked".to_string());
    }
    score -= (recipe.peak_ram.bytes / (1024 * 1024 * 1024)).min(20) as i32;
    score -= (recipe.installed.bytes / (1024 * 1024 * 1024)).min(20) as i32;
    if selected_accelerator.is_some() {
        reasons.push("selected accelerator is compatible with the current policy".to_string());
    }

    RecommendedModel {
        model_id: entry.descriptor.id.clone(),
        recipe_id: recipe.id.clone(),
        role: request.role,
        score,
        reasons,
        download_bytes: recipe.download.bytes,
        installed_bytes: recipe.installed.bytes,
        peak_ram_bytes: recipe.peak_ram.bytes,
        selected_accelerator,
    }
}

fn select_accelerator(
    recipe: &ModelRecipe,
    profile: &HardwareProfile,
    preference: AcceleratorPreference,
) -> Option<String> {
    let supports = |name: &str| {
        recipe
            .execution_providers
            .iter()
            .any(|provider| provider.eq_ignore_ascii_case(name))
    };
    match preference {
        AcceleratorPreference::Npu
            if supports("npu") && profile.npu.is_available() == Some(true) =>
        {
            Some("npu".to_string())
        }
        AcceleratorPreference::Gpu
            if supports("gpu") && profile.gpu.is_available() == Some(true) =>
        {
            Some("gpu".to_string())
        }
        AcceleratorPreference::Cpu if supports("cpu") => Some("cpu".to_string()),
        AcceleratorPreference::Any
            if supports("npu") && profile.npu.is_available() == Some(true) =>
        {
            Some("npu".to_string())
        }
        AcceleratorPreference::Any
            if supports("gpu") && profile.gpu.is_available() == Some(true) =>
        {
            Some("gpu".to_string())
        }
        _ if supports("cpu") => Some("cpu".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AcceleratorState, HardwareProfile, default_model_catalog};

    fn profile() -> HardwareProfile {
        HardwareProfile {
            operating_system: "windows".to_string(),
            architecture: "x86_64".to_string(),
            logical_cpu_count: Some(22),
            physical_memory_bytes: Some(32 * 1024 * 1024 * 1024),
            gpu: AcceleratorState::Available {
                name: Some("Intel Arc".to_string()),
            },
            npu: AcceleratorState::Available {
                name: Some("Intel NPU".to_string()),
            },
            execution_providers: vec!["cpu".to_string(), "gpu".to_string(), "npu".to_string()],
            runtime_versions: Default::default(),
        }
    }

    #[test]
    fn npu_preset_selects_local_npu_recipe_and_explains_cost() {
        let result = recommend_models(
            &default_model_catalog(),
            &profile(),
            &RecommendationRequest {
                role: BrainiakRole::Embedding,
                preset: ModelPreset::NpuBalanced,
                max_ram_bytes: Some(2 * 1024 * 1024 * 1024),
                max_disk_bytes: Some(2 * 1024 * 1024 * 1024),
                prefer_accelerator: AcceleratorPreference::Npu,
                local_only: true,
            },
        );
        assert!(result.selected.iter().any(|model| {
            model.recipe_id == "qwen3-embedding-0.6b-openvino-int8"
                && model.selected_accelerator.as_deref() == Some("npu")
        }));
        assert!(result.aggregate_peak_ram_bytes > 0);
    }

    #[test]
    fn remote_only_preset_excludes_local_artifacts_without_downloading() {
        let result = recommend_models(
            &default_model_catalog(),
            &profile(),
            &RecommendationRequest {
                role: BrainiakRole::Embedding,
                preset: ModelPreset::RemoteOnly,
                max_ram_bytes: None,
                max_disk_bytes: None,
                prefer_accelerator: AcceleratorPreference::Any,
                local_only: false,
            },
        );
        assert!(
            result
                .selected
                .iter()
                .all(|model| model.recipe_id.contains("remote"))
        );
        assert!(
            result
                .excluded
                .iter()
                .any(|model| model.recipe_id.is_some())
        );
        assert_eq!(result.aggregate_download_bytes, 0);
    }

    #[test]
    fn unknown_npu_is_excluded_from_npu_preset() {
        let mut no_npu = profile();
        no_npu.npu = AcceleratorState::Unknown;
        let result = recommend_models(
            &default_model_catalog(),
            &no_npu,
            &RecommendationRequest {
                role: BrainiakRole::Embedding,
                preset: ModelPreset::NpuBalanced,
                max_ram_bytes: None,
                max_disk_bytes: None,
                prefer_accelerator: AcceleratorPreference::Npu,
                local_only: true,
            },
        );
        assert!(result.selected.is_empty());
        assert!(
            result
                .excluded
                .iter()
                .flat_map(|model| &model.reasons)
                .any(|reason| reason.contains("NPU is not confirmed"))
        );
    }

    #[test]
    fn resource_limits_explain_rejection() {
        let result = recommend_models(
            &default_model_catalog(),
            &profile(),
            &RecommendationRequest {
                role: BrainiakRole::Embedding,
                preset: ModelPreset::BalancedLocal,
                max_ram_bytes: Some(1),
                max_disk_bytes: Some(1),
                prefer_accelerator: AcceleratorPreference::Cpu,
                local_only: true,
            },
        );
        assert!(result.selected.is_empty());
        assert!(
            result
                .excluded
                .iter()
                .flat_map(|model| &model.reasons)
                .any(|reason| reason.contains("peak RAM"))
        );
    }
}
