//! OpenAI-compatible request and response types.
//!
//! These types model the subset of the OpenAI Chat Completions API that
//! GitHub Copilot BYOK sends. Unknown fields are gracefully ignored to
//! avoid breaking the chat when Copilot sends extra parameters.

pub mod request;
pub mod response;
pub mod streaming;
pub mod validation;
