//! `conversations` command group — S90-003: plugin dispatch to `util-conversations`.
//!
//! The CLI no longer links `brainiak_conversations`: every operation dispatches
//! through the registered WASM module via `dispatch_plugin_tool`, preserving
//! output shapes. Storage-backed reads (list/search/mark-compaction) go through
//! the same plugin path so the host stays decoupled from the conversations crate.

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: ConversationCommands,
) -> Result<()> {
    match command {
        ConversationCommands::Detect => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                "_global",
                "conversations.detect",
                serde_json::json!({}),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        ConversationCommands::Import {
            workspace,
            path,
            project,
        } => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                &workspace,
                "conversations.import",
                serde_json::json!({
                    "path": path,
                    "project": project,
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        ConversationCommands::ImportAll { workspace, project } => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                &workspace,
                "conversations.import_all",
                serde_json::json!({
                    "project": project,
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        ConversationCommands::List { workspace } => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                &workspace,
                "conversations.list",
                serde_json::json!({}),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        ConversationCommands::Search {
            workspace,
            query,
            limit,
        } => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                &workspace,
                "conversations.search",
                serde_json::json!({
                    "query": query,
                    "limit": limit,
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        ConversationCommands::MarkCompaction {
            conversation,
            message_index,
            label,
        } => {
            let out = dispatch_plugin_tool(
                storage,
                base,
                "_global",
                "conversations.mark_compaction",
                serde_json::json!({
                    "conversation_id": conversation,
                    "message_index": message_index,
                    "label": label,
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
    }

    Ok(())
}
