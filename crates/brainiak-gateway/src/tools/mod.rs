//! Tool Runtime — tool registry, profiles, validation, and execution.
//!
//! This module provides a complete tool runtime for the Brainiak Local AI Gateway:
//! - **Registry**: Tool definitions with categories and profile-based access control
//! - **Profiles**: YAML-loadable profile configurations
//! - **Validation**: Safety checks (workspace boundary, path traversal, secret policy, etc.)
//! - **Execution**: Tool execution with approval checks and secret redaction

pub mod diff_parser;
pub mod executor;
pub mod production_registry;
pub mod profiles;
pub mod registry;
pub mod validation;

pub use executor::*;
pub use production_registry::build_production_registry;
pub use profiles::*;
pub use registry::*;
pub use validation::*;
