//! Shared prelude re-exported by all handler modules.
#![allow(unused_imports)]
pub(crate) use super::super::{ApiError, ApiResult, AppState, SharedState};
pub(crate) use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Json},
    routing::{delete, get, post, put},
};
pub(crate) use serde::Deserialize;
pub(crate) use serde_json::{Value, json};
pub(crate) use uuid::Uuid;

// Shared path/extractor structs used by multiple handler modules.
pub(crate) use super::memory::MemoryWorkspaceId;
pub(crate) use super::workspaces::WorkspaceId;
