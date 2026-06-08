//! Brainiak MCP — Modular tool handlers.
//!
//! This directory contains one file per logical tool group.
//! During the ongoing modularization sprint, handlers are being moved here
//! from the monolithic `lib.rs`.

pub mod audit;
pub mod files;
pub mod memory;
pub mod search;
