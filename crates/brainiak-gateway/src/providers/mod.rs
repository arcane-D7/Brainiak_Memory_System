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
