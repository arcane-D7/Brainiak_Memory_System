//! $name` command group — extracted from main.rs (modularity audit 2026-09-11).

#![allow(unused_imports, unused_variables, unused_mut)]

use crate::*;

pub(crate) fn run(
    storage: &Storage,
    base: &std::path::Path,
    command: ConversationCommands,
) -> Result<()> {
    let db_path = base.join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;

    match command {
        ConversationCommands::Detect => {
            let sources = brainiak_conversations::detect_sources();
            if sources.is_empty() {
                println!("No chat sources detected on this machine.");
            } else {
                for s in &sources {
                    println!("source={:?}  path={}  {}", s.source, s.path, s.description);
                }
                println!("total: {} sources", sources.len());
            }
        }
        ConversationCommands::Import {
            workspace,
            path,
            project,
        } => {
            let source_path = std::path::Path::new(&path);
            let result = brainiak_conversations::import_jsonl_transcript(
                &storage,
                &workspace,
                project.as_deref(),
                source_path,
            )?;
            println!(
                "import_complete: run_id={} conv_id={:?} imported={} skipped={} markers={}",
                result.run_id,
                result.conversation_id,
                result.messages_imported,
                result.messages_skipped,
                result.markers_detected
            );
        }
        ConversationCommands::ImportAll { workspace, project } => {
            let results = brainiak_conversations::import_all_sources(
                &storage,
                &workspace,
                project.as_deref(),
            )?;
            for r in &results {
                println!(
                    "conv_id={:?} imported={} skipped={} markers={}",
                    r.conversation_id, r.messages_imported, r.messages_skipped, r.markers_detected
                );
            }
            println!("total_sources_processed: {}", results.len());
        }
        ConversationCommands::List { workspace } => {
            let convs = storage.list_conversations(&workspace)?;
            if convs.is_empty() {
                println!("No conversations imported for workspace '{workspace}'.");
            } else {
                for c in &convs {
                    println!(
                        "{:<36} title={:?} msgs={} source={:?} imported={}",
                        c.id,
                        c.title,
                        c.message_count,
                        c.source,
                        c.imported_at.format("%Y-%m-%d %H:%M")
                    );
                }
            }
        }
        ConversationCommands::Search {
            workspace,
            query,
            limit,
        } => {
            let msgs = storage.search_conversation_messages(&workspace, &query, limit)?;
            if msgs.is_empty() {
                println!(
                    "No conversation messages match '{}' in workspace '{workspace}'.",
                    query
                );
            } else {
                for m in &msgs {
                    let preview: String = m.content.chars().take(200).collect();
                    println!(
                        "[{}/{}] {}: {}",
                        m.conversation_id.chars().take(8).collect::<String>(),
                        m.message_index,
                        m.role,
                        preview
                    );
                }
                println!("total_matches: {}", msgs.len());
            }
        }
        ConversationCommands::MarkCompaction {
            conversation,
            message_index,
            label,
        } => {
            let marker = brainiak_core::CompactionMarker {
                id: uuid::Uuid::new_v4().to_string(),
                conversation_id: conversation.clone(),
                message_index,
                marker_type: "manual_checkpoint".to_string(),
                label: Some(label),
                summary: Some("Manually marked compaction point".to_string()),
                detected_automatically: false,
                created_at: Utc::now(),
            };
            storage.save_compaction_marker(&marker)?;
            println!("compaction_marker_created: conv={conversation} index={message_index}");
        }
    }

    Ok(())
}
