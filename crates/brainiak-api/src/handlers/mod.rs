//! Handler modules for the Brainiak REST API — one file per resource domain.
//!
//! Extracted from `lib.rs` during the modularity audit (2026-09-11).
//! Each submodule accesses shared state/types via `super::handlers_prelude`
//! and re-exports its `pub(crate)` handlers up to `crate::handlers::*`.

pub mod approvals;
pub mod audit;
pub mod backup;
pub mod backup_list;
pub mod context;
pub mod conversations;
pub mod deletions;
pub mod embedding;
pub mod graph;
pub mod harness;
pub mod ide_files;
pub mod index_search;
pub mod knowledge;
pub mod knowledge_dedup;
pub mod knowledge_import;
pub mod knowledge_sessions;
pub mod localkey;
pub mod marketplace;
pub mod memory;
pub mod model_control;
pub mod modules;
pub mod ops;
pub mod ops_knowledge;
pub mod orientation;
pub mod policies;
pub mod prelude;
pub mod projects;
pub mod providers;
pub mod settings;
pub mod skills;
pub mod subagents;
pub mod techstack;
pub mod telemetry;
pub mod view_resolution;
pub mod workspace_keys;
pub mod workspaces;

// Re-export all handlers so crate::handlers::* resolves in the router.
pub(crate) use approvals::*;
pub(crate) use audit::*;
pub(crate) use backup::*;
pub(crate) use backup_list::*;
pub(crate) use context::*;
pub(crate) use conversations::*;
pub(crate) use deletions::*;
pub(crate) use embedding::*;
pub(crate) use graph::*;
pub(crate) use ide_files::*;
pub(crate) use index_search::*;
pub(crate) use knowledge::*;
pub(crate) use knowledge_dedup::*;
pub(crate) use knowledge_import::*;
pub(crate) use knowledge_sessions::*;
pub(crate) use localkey::*;
pub(crate) use memory::*;
pub(crate) use model_control::*;
pub(crate) use ops::*;
pub(crate) use ops_knowledge::*;
pub(crate) use orientation::*;
pub(crate) use policies::*;
pub(crate) use projects::*;
pub(crate) use providers::*;
pub(crate) use settings::*;
pub(crate) use skills::*;
pub(crate) use subagents::*;
pub(crate) use techstack::*;
pub(crate) use telemetry::*;
pub(crate) use workspace_keys::*;
pub(crate) use workspaces::*;
