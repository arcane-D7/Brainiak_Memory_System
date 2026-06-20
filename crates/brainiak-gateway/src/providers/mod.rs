//! Provider adapters for the Brainiak Gateway.
//!
//! Each provider adapter:
//! - Declares its capabilities (streaming, tools, reasoning effort, etc.)
//! - Adapts canonical requests to the provider-specific format
//! - Parses provider responses back to a standard format
//!
//! Sprint 29: Pass-through provider (no transformation)
//! Sprint 30: Per-provider adapters with capabilities, custom headers, and model aliases

pub mod anthropic;
pub mod local;
pub mod openai_compatible;
pub mod openrouter;
pub mod pass_through;
pub mod umans;

pub use anthropic::AnthropicAdapter;
pub use local::LocalAdapter;
pub use openai_compatible::OpenAiCompatibleAdapter;
pub use openrouter::OpenRouterAdapter;
pub use pass_through::PassThroughProvider;
pub use umans::UmansAdapter;

/// The kind of provider adapter, derived from the config `kind` string.
///
/// This enum maps the string-based provider kind from `brainiak.providers.yaml`
/// to a typed enum that the pipeline uses to select the correct adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterKind {
    Umans,
    OpenRouter,
    Anthropic,
    OpenAiCompatible,
    Local,
}

impl AdapterKind {
    /// Parses a provider kind string from the config into an `AdapterKind`.
    ///
    /// Unknown strings default to `OpenAiCompatible`.
    pub fn from_config_str(kind: &str) -> Self {
        match kind.to_lowercase().as_str() {
            "umans" => Self::Umans,
            "openrouter" => Self::OpenRouter,
            "anthropic" => Self::Anthropic,
            "local" | "ollama" => Self::Local,
            _ => Self::OpenAiCompatible,
        }
    }
}

/// Selects the appropriate provider adapter kind based on the provider's `kind` string.
///
/// This factory function is called by the pipeline (step 5) to determine which
/// adapter should handle the request. Currently the pipeline uses `PassThroughProvider`
/// for the actual HTTP call, but this function logs which adapter WOULD be selected
/// so that Sprint 39+ can replace the pass-through with real adapter dispatch.
///
/// # Arguments
///
/// * `kind` - The provider kind string from the config (e.g. "umans", "openrouter")
///
/// # Returns
///
/// The `AdapterKind` enum variant corresponding to the provider kind.
pub fn select_adapter(kind: &str) -> AdapterKind {
    let adapter_kind = AdapterKind::from_config_str(kind);
    tracing::debug!(
        adapter_kind = ?adapter_kind,
        config_kind = %kind,
        "selected provider adapter"
    );
    adapter_kind
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_adapter_umans() {
        assert_eq!(select_adapter("umans"), AdapterKind::Umans);
    }

    #[test]
    fn select_adapter_openrouter() {
        assert_eq!(select_adapter("openrouter"), AdapterKind::OpenRouter);
    }

    #[test]
    fn select_adapter_anthropic() {
        assert_eq!(select_adapter("anthropic"), AdapterKind::Anthropic);
    }

    #[test]
    fn select_adapter_local() {
        assert_eq!(select_adapter("local"), AdapterKind::Local);
        assert_eq!(select_adapter("ollama"), AdapterKind::Local);
    }

    #[test]
    fn select_adapter_unknown_defaults_to_openai_compatible() {
        assert_eq!(select_adapter("unknown"), AdapterKind::OpenAiCompatible);
        assert_eq!(
            select_adapter("openai_compatible"),
            AdapterKind::OpenAiCompatible
        );
    }
}
