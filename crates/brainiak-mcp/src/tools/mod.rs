//! Brainiak MCP — Modular tool handlers.
//!
//! This directory contains one file per logical tool group.
//! During the ongoing modularization sprint, handlers are being moved here
//! from the monolithic `lib.rs`.

pub mod audit;
pub mod backup;
pub mod context;
pub mod conversations;
pub mod files;
pub mod git;
pub mod memory;
pub mod search;
pub mod skeletonize;
pub mod tasks;
pub mod terminal;
