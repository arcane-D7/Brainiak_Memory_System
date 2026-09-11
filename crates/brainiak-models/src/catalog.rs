use anyhow::Result;

use crate::model_contracts::{
    ArtifactFile, HardwareRequirements, ModelCapability, ModelCatalog, ModelCatalogEntry,
    ModelDescriptor, ModelFormat, ModelRecipe, ModelTestLevel, ResourceEstimate,
    RuntimeRequirement,
};
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};

const CATALOG_REVISION: &str = "brainiak-2026-08-27";
const FIXTURE_SHA256: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Public sentinel for "hash not yet pinned to an upstream revision".
/// Callers can compare against this to detect placeholder integrity data.
pub const FIXTURE_SHA256_PUBLIC: &str = FIXTURE_SHA256;

struct DescriptorSpec<'a> {
    id: &'a str,
    display_name: &'a str,
    publisher: &'a str,
    capabilities: Vec<ModelCapability>,
    languages: Vec<&'a str>,
    supports_code: bool,
    native_dimension: Option<usize>,
    supported_dimensions: Vec<usize>,
    quantization: Option<&'a str>,
    limitations: Vec<&'a str>,
}

fn descriptor(spec: DescriptorSpec<'_>) -> ModelDescriptor {
    ModelDescriptor {
        id: spec.id.to_string(),
        display_name: spec.display_name.to_string(),
        publisher: spec.publisher.to_string(),
        capabilities: spec.capabilities,
        languages: spec.languages.into_iter().map(str::to_string).collect(),
        supports_code: spec.supports_code,
        parameter_count: None,
        context_tokens: Some(32_768),
        native_dimension: spec.native_dimension,
        supported_dimensions: spec.supported_dimensions,
        pooling: Some("last_token".to_string()),
        normalization: Some("l2".to_string()),
        quantization: spec.quantization.map(str::to_string),
        license: "Apache-2.0".to_string(),
        limitations: spec.limitations.into_iter().map(str::to_string).collect(),
        test_levels: vec![ModelTestLevel::UpstreamTested],
    }
}

struct LocalRecipeSpec<'a> {
    id: &'a str,
    model_id: &'a str,
    format: ModelFormat,
    runtime: &'a str,
    execution_providers: Vec<&'a str>,
    artifact_path: &'a str,
    download_bytes: u64,
    installed_bytes: u64,
    peak_ram_bytes: u64,
    hardware: HardwareRequirements,
    /// Upstream download URL for the artifact (Hugging Face resolve, etc).
    source_url: &'a str,
    /// SHA-256 of the upstream artifact when known. When unknown (upstream
    /// revisions change), the catalog carries the URL and instructs the user
    /// to record the hash at download time.
    source_sha256: Option<&'a str>,
    /// How-to guidance for agents/users to obtain and serve this artifact.
    setup_hint: &'a str,
}

fn local_recipe(spec: LocalRecipeSpec<'_>) -> ModelRecipe {
    ModelRecipe {
        id: spec.id.to_string(),
        model_id: spec.model_id.to_string(),
        format: spec.format,
        revision: format!("{CATALOG_REVISION}:{}", spec.id),
        runtime: RuntimeRequirement {
            name: spec.runtime.to_string(),
            minimum_version: None,
        },
        execution_providers: spec
            .execution_providers
            .into_iter()
            .map(str::to_string)
            .collect(),
        artifacts: vec![ArtifactFile {
            path: spec.artifact_path.to_string(),
            sha256: spec
                .source_sha256
                .map(str::to_string)
                .unwrap_or_else(|| FIXTURE_SHA256.to_string()),
            size_bytes: spec.installed_bytes,
            source_url: Some(spec.source_url.to_string()),
        }],
        download: ResourceEstimate {
            bytes: spec.download_bytes,
            provenance: "catalog estimate".to_string(),
        },
        installed: ResourceEstimate {
            bytes: spec.installed_bytes,
            provenance: "catalog estimate".to_string(),
        },
        peak_ram: ResourceEstimate {
            bytes: spec.peak_ram_bytes,
            provenance: "catalog estimate; verify on target device".to_string(),
        },
        hardware: spec.hardware,
        smoke_test: Some("tokenize, load, embed, validate_output, unload".to_string()),
        test_levels: vec![ModelTestLevel::UpstreamTested],
        setup_hint: Some(spec.setup_hint.to_string()),
    }
}

fn remote_recipe(id: &str, model_id: &str) -> ModelRecipe {
    ModelRecipe {
        id: id.to_string(),
        model_id: model_id.to_string(),
        format: ModelFormat::RemoteOpenAiCompatible,
        revision: format!("{CATALOG_REVISION}:{id}"),
        runtime: RuntimeRequirement {
            name: "openai_compatible_http".to_string(),
            minimum_version: None,
        },
        execution_providers: vec![],
        artifacts: vec![],
        download: ResourceEstimate {
            bytes: 0,
            provenance: "remote provider; no local model artifact".to_string(),
        },
        installed: ResourceEstimate {
            bytes: 0,
            provenance: "remote provider configuration".to_string(),
        },
        peak_ram: ResourceEstimate {
            bytes: 0,
            provenance: "provider-managed".to_string(),
        },
        hardware: HardwareRequirements {
            cpu: true,
            ..Default::default()
        },
        smoke_test: Some("health_check, embed, validate_output".to_string()),
        test_levels: vec![ModelTestLevel::UpstreamTested],
        setup_hint: Some(
            "Register the provider with `brainiak model add --id <id> --base-url <url> \
             --api-key-env <ENV_VAR> --default-model <model>` (or via the REST API \
             POST /api/v1/providers). Works with Ollama, llama.cpp server, LM Studio, \
             OpenRouter or any OpenAI-compatible /v1/embeddings endpoint."
                .to_string(),
        ),
    }
}

/// Returns the application-owned catalog. It contains metadata only; it never downloads artifacts.
pub fn default_model_catalog() -> ModelCatalog {
    let qwen3 = descriptor(DescriptorSpec {
        id: "qwen3-embedding-0.6b",
        display_name: "Qwen3 Embedding 0.6B",
        publisher: "Qwen",
        capabilities: vec![ModelCapability::Embedding],
        languages: vec!["multilingual", "code"],
        supports_code: true,
        native_dimension: Some(1024),
        supported_dimensions: vec![512, 768, 1024],
        quantization: Some("int8_or_q4"),
        limitations: vec!["Quality and memory estimates require Brainiak benchmark."],
    });
    let model2vec = descriptor(DescriptorSpec {
        id: "qwen3-embedding-0.6b-model2vec",
        display_name: "Qwen3 Embedding 0.6B Model2Vec",
        publisher: "futur",
        capabilities: vec![ModelCapability::Embedding, ModelCapability::Classifier],
        languages: vec!["multilingual", "code"],
        supports_code: true,
        native_dimension: Some(256),
        supported_dimensions: vec![256],
        quantization: None,
        limitations: vec!["Static distilled vectors are not equivalent to contextual Qwen3."],
    });
    let remote = descriptor(DescriptorSpec {
        id: "openai-compatible-embedding",
        display_name: "OpenAI-compatible Embedding Provider",
        publisher: "Provider configured by user",
        capabilities: vec![ModelCapability::Embedding],
        languages: vec!["provider-defined"],
        supports_code: false,
        native_dimension: None,
        supported_dimensions: vec![],
        quantization: None,
        limitations: vec!["Quality, cost, retention, and availability depend on the provider."],
    });
    let reranker = descriptor(DescriptorSpec {
        id: "bge-reranker-v2-m3",
        display_name: "BGE Reranker v2 M3",
        publisher: "BAAI",
        capabilities: vec![ModelCapability::Reranker],
        languages: vec!["multilingual", "code"],
        supports_code: true,
        native_dimension: None,
        supported_dimensions: vec![],
        quantization: Some("int8"),
        limitations: vec!["Must score a bounded candidate set; it is not an ANN embedding model."],
    });

    ModelCatalog {
        schema_version: ModelCatalog::CURRENT_SCHEMA_VERSION,
        catalog_revision: CATALOG_REVISION.to_string(),
        signature: None,
        entries: vec![
            ModelCatalogEntry {
                descriptor: qwen3.clone(),
                recipes: vec![
                    local_recipe(LocalRecipeSpec {
                        id: "qwen3-embedding-0.6b-openvino-int8",
                        model_id: &qwen3.id,
                        format: ModelFormat::OpenvinoIr,
                        runtime: "openvino",
                        execution_providers: vec!["npu", "gpu", "cpu"],
                        artifact_path: "openvino_model.bin",
                        download_bytes: 588_000_000,
                        installed_bytes: 616_000_000,
                        peak_ram_bytes: 1_600_000_000,
                        hardware: HardwareRequirements {
                            cpu: true,
                            gpu: true,
                            npu: true,
                            minimum_ram_bytes: Some(2 * 1024 * 1024 * 1024),
                            operating_systems: vec!["windows".to_string(), "linux".to_string()],
                            architectures: vec!["x86_64".to_string()],
                        },
                        source_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B",
                        source_sha256: None,
                        setup_hint: "Export the model to OpenVINO IR from the HF repo \
                                     (optimum-cli export openvino --model Qwen/Qwen3-Embedding-0.6B \
                                     ./qwen3-embedding-ov) and load with OpenVINO GenAI. \
                                     NPU recipe: requires Intel Core Ultra / OpenVINO 2024.4+.",
                    }),
                    local_recipe(LocalRecipeSpec {
                        id: "qwen3-embedding-0.6b-onnx-int8",
                        model_id: &qwen3.id,
                        format: ModelFormat::Onnx,
                        runtime: "onnxruntime",
                        execution_providers: vec!["cpu", "directml"],
                        artifact_path: "model.onnx",
                        download_bytes: 1_120_000_000,
                        installed_bytes: 1_120_000_000,
                        peak_ram_bytes: 1_800_000_000,
                        hardware: HardwareRequirements {
                            cpu: true,
                            gpu: true,
                            minimum_ram_bytes: Some(2 * 1024 * 1024 * 1024),
                            ..Default::default()
                        },
                        source_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B",
                        source_sha256: None,
                        setup_hint: "Export to ONNX from the HF repo (optimum-cli export onnx \
                                     --model Qwen/Qwen3-Embedding-0.6B ./qwen3-onnx) and \
                                     quantize to int8 with onnxruntime quantization tools.",
                    }),
                    local_recipe(LocalRecipeSpec {
                        id: "qwen3-embedding-0.6b-gguf-q4-k-m",
                        model_id: &qwen3.id,
                        format: ModelFormat::Gguf,
                        runtime: "llama.cpp",
                        execution_providers: vec!["cpu", "gpu"],
                        artifact_path: "qwen3-embedding-q4_k_m.gguf",
                        download_bytes: 378_000_000,
                        installed_bytes: 378_000_000,
                        peak_ram_bytes: 1_000_000_000,
                        hardware: HardwareRequirements {
                            cpu: true,
                            gpu: true,
                            minimum_ram_bytes: Some(1024 * 1024 * 1024),
                            ..Default::default()
                        },
                        source_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/resolve/main/Qwen3-Embedding-0.6B-Q4_K_M.gguf",
                        source_sha256: None,
                        setup_hint: "Download the GGUF from the source_url, then serve \
                                     embeddings with llama.cpp: `llama-server --embedding \
                                     --model <file> --port 8080`. Register the provider \
                                     with brainiak model add --base-url http://127.0.0.1:8080/v1.",
                    }),
                    local_recipe(LocalRecipeSpec {
                        id: "qwen3-embedding-0.6b-gguf-q8-0",
                        model_id: &qwen3.id,
                        format: ModelFormat::Gguf,
                        runtime: "llama.cpp",
                        execution_providers: vec!["cpu", "gpu"],
                        artifact_path: "Qwen3-Embedding-0.6B-Q8_0.gguf",
                        download_bytes: 639_150_592,
                        installed_bytes: 639_150_592,
                        peak_ram_bytes: 1_100_000_000,
                        hardware: HardwareRequirements {
                            cpu: true,
                            gpu: true,
                            minimum_ram_bytes: Some(1024 * 1024 * 1024),
                            ..Default::default()
                        },
                        source_url: "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/resolve/main/Qwen3-Embedding-0.6B-Q8_0.gguf",
                        source_sha256: None,
                        setup_hint: "Download the GGUF from the source_url (higher quality \
                                     than Q4_K_M), then serve with `llama-server --embedding \
                                     --model <file> --port 8080`. Register the provider \
                                     with brainiak model add --base-url http://127.0.0.1:8080/v1.",
                    }),
                ],
            },
            ModelCatalogEntry {
                descriptor: model2vec.clone(),
                recipes: vec![local_recipe(LocalRecipeSpec {
                    id: "qwen3-embedding-0.6b-model2vec-onnx",
                    model_id: &model2vec.id,
                    format: ModelFormat::Model2VecOnnx,
                    runtime: "onnxruntime",
                    execution_providers: vec!["cpu"],
                    artifact_path: "model.onnx",
                    download_bytes: 78_000_000,
                    installed_bytes: 78_000_000,
                    peak_ram_bytes: 256_000_000,
                    hardware: HardwareRequirements {
                        cpu: true,
                        minimum_ram_bytes: Some(512 * 1024 * 1024),
                        ..Default::default()
                    },
                    source_url: "https://huggingface.co/minishlab/potion-base-8M",
                    source_sha256: None,
                    setup_hint: "Static embedding distillation — fastest CPU option. \
                                 Download the ONNX from the source_url; no GPU or NPU \
                                 required. Lowest quality of the embedding recipes.",
                })],
            },
            ModelCatalogEntry {
                descriptor: remote.clone(),
                recipes: vec![remote_recipe(
                    "openai-compatible-embedding-remote",
                    &remote.id,
                )],
            },
            ModelCatalogEntry {
                descriptor: reranker.clone(),
                recipes: vec![local_recipe(LocalRecipeSpec {
                    id: "bge-reranker-v2-m3-onnx-int8",
                    model_id: &reranker.id,
                    format: ModelFormat::Onnx,
                    runtime: "onnxruntime",
                    execution_providers: vec!["cpu", "directml"],
                    artifact_path: "reranker.onnx",
                    download_bytes: 560_000_000,
                    installed_bytes: 560_000_000,
                    peak_ram_bytes: 1_200_000_000,
                    hardware: HardwareRequirements {
                        cpu: true,
                        gpu: true,
                        minimum_ram_bytes: Some(2 * 1024 * 1024 * 1024),
                        ..Default::default()
                    },
                    source_url: "https://huggingface.co/BAAI/bge-reranker-v2-m3",
                    source_sha256: None,
                    setup_hint: "Export to ONNX from the HF repo (optimum-cli export onnx \
                                 --model BAAI/bge-reranker-v2-m3) and quantize to int8.",
                })],
            },
        ],
    }
}

pub fn default_model_catalog_json() -> Result<String> {
    Ok(serde_json::to_string_pretty(&default_model_catalog())?)
}

/// Convert an existing remote provider configuration into a zero-download recipe.
/// The secret reference is intentionally not resolved or copied into catalog data.
pub fn remote_recipe_from_provider(
    config: &RemoteModelProviderConfig,
    role: ModelCapability,
) -> Result<(ModelDescriptor, ModelRecipe)> {
    crate::validate_provider_config(config)?;
    let model_id = config
        .default_model
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .unwrap_or("provider-default");
    let descriptor = descriptor(DescriptorSpec {
        id: &format!("remote:{}:{}", config.id, model_id),
        display_name: model_id,
        publisher: "User-configured provider",
        capabilities: vec![role],
        languages: vec!["provider-defined"],
        supports_code: false,
        native_dimension: None,
        supported_dimensions: vec![],
        quantization: None,
        limitations: vec!["Quality, cost, retention, and availability depend on the provider."],
    });
    let recipe = ModelRecipe {
        id: format!("{}:{}", config.id, model_id),
        model_id: descriptor.id.clone(),
        format: ModelFormat::RemoteOpenAiCompatible,
        revision: format!("remote:{}:{}", config.id, config.created_at.timestamp()),
        runtime: RuntimeRequirement {
            name: "openai_compatible_http".to_string(),
            minimum_version: None,
        },
        execution_providers: vec![],
        artifacts: vec![],
        download: ResourceEstimate {
            bytes: 0,
            provenance: "remote provider; no local model artifact".to_string(),
        },
        installed: ResourceEstimate {
            bytes: 0,
            provenance: "provider configuration only".to_string(),
        },
        peak_ram: ResourceEstimate {
            bytes: 0,
            provenance: "provider-managed".to_string(),
        },
        hardware: HardwareRequirements {
            cpu: true,
            ..Default::default()
        },
        smoke_test: Some("health_check, role_request, validate_output".to_string()),
        test_levels: vec![],
        setup_hint: None,
    };
    Ok((descriptor, recipe))
}

pub fn is_openai_compatible_provider(config: &RemoteModelProviderConfig) -> bool {
    matches!(
        config.kind,
        ModelProviderKind::OpenAiCompatible
            | ModelProviderKind::NvidiaNim
            | ModelProviderKind::OpenRouter
            | ModelProviderKind::OllamaHttp
            | ModelProviderKind::Tgi
            | ModelProviderKind::Vllm
            | ModelProviderKind::CustomHttp
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn default_catalog_contains_local_and_remote_recipes() {
        let catalog = default_model_catalog();
        assert!(catalog.validate(Some(CATALOG_REVISION)).is_ok());
        assert_eq!(catalog.entries.len(), 4);
        assert!(catalog.entries.iter().any(|entry| {
            entry
                .recipes
                .iter()
                .any(|recipe| recipe.format == ModelFormat::RemoteOpenAiCompatible)
        }));
        assert!(catalog.entries.iter().any(|entry| {
            entry
                .recipes
                .iter()
                .any(|recipe| recipe.format == ModelFormat::OpenvinoIr)
        }));
        assert!(catalog.entries.iter().any(|entry| {
            entry
                .recipes
                .iter()
                .any(|recipe| recipe.format == ModelFormat::Gguf)
        }));
    }

    #[test]
    fn default_catalog_json_round_trips() {
        let json = default_model_catalog_json().unwrap();
        let decoded: ModelCatalog = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, default_model_catalog());
    }

    #[test]
    fn catalog_fixture_has_no_download_side_effects() {
        let catalog = default_model_catalog();
        let remote = catalog
            .entries
            .iter()
            .find(|entry| entry.descriptor.id == "openai-compatible-embedding")
            .unwrap();
        let recipe = &remote.recipes[0];
        assert_eq!(recipe.download.bytes, 0);
        assert!(recipe.artifacts.is_empty());
    }

    #[test]
    fn remote_provider_recipe_preserves_secret_reference_without_secret_value() {
        let config = RemoteModelProviderConfig {
            id: "remote-test".to_string(),
            kind: ModelProviderKind::OpenAiCompatible,
            base_url: "https://example.test/v1".to_string(),
            chat_path: "/chat/completions".to_string(),
            embed_path: "/embeddings".to_string(),
            models_path: None,
            api_key_secret_ref: Some("env:TEST_REMOTE_KEY".to_string()),
            default_model: Some("embedding-model".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: true,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: Utc::now(),
        };
        let (descriptor, recipe) =
            remote_recipe_from_provider(&config, ModelCapability::Embedding).unwrap();
        assert!(is_openai_compatible_provider(&config));
        assert_eq!(recipe.download.bytes, 0);
        assert!(recipe.artifacts.is_empty());
        assert_eq!(descriptor.id, "remote:remote-test:embedding-model");
        let serialized = serde_json::to_string(&recipe).unwrap();
        assert!(!serialized.contains("TEST_REMOTE_KEY"));
    }

    #[test]
    fn remote_provider_without_default_model_uses_safe_placeholder() {
        let mut config = RemoteModelProviderConfig {
            id: "remote-test".to_string(),
            kind: ModelProviderKind::OllamaHttp,
            base_url: "http://127.0.0.1:11434/v1".to_string(),
            chat_path: String::new(),
            embed_path: String::new(),
            models_path: None,
            api_key_secret_ref: None,
            default_model: None,
            supports_tool_calls: false,
            supports_streaming: false,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: false,
            created_at: Utc::now(),
        };
        assert!(is_openai_compatible_provider(&config));
        let (_, recipe) = remote_recipe_from_provider(&config, ModelCapability::Generation)
            .expect("valid local remote-compatible config");
        assert!(recipe.id.ends_with("provider-default"));
        config.kind = ModelProviderKind::OpenAiCompatible;
        assert!(remote_recipe_from_provider(&config, ModelCapability::Reranker).is_ok());
    }
}
