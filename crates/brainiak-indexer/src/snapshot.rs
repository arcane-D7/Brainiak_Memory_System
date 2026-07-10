//! SNAP-6503: Index snapshot save/restore.
//!
//! Provides serialization and persistence of [`IndexOutput`] to disk using
//! bincode, enabling fast index restoration without re-scanning the workspace.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::IndexOutput;

/// Metadata about a snapshot, stored alongside the serialized index data.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SnapshotMetadata {
    /// Snapshot format version.
    pub version: u32,
    /// Unix timestamp (milliseconds) when the snapshot was created.
    pub created_at: u64,
    /// Number of files in the indexed workspace.
    pub file_count: usize,
    /// Number of symbols extracted from the workspace.
    pub symbol_count: usize,
    /// Root directory of the workspace that was indexed.
    pub workspace_root: String,
}

/// An in-memory index snapshot containing serialized index data and metadata.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IndexSnapshot {
    /// Metadata about the snapshot.
    pub metadata: SnapshotMetadata,
    /// Bincode-serialized [`IndexOutput`] data.
    pub index_data: Vec<u8>,
}

/// Current snapshot format version.
const SNAPSHOT_VERSION: u32 = 1;

/// Create an in-memory snapshot of an [`IndexOutput`].
///
/// Serializes the index using bincode and attaches metadata.
pub fn create_snapshot(index: &IndexOutput, workspace_root: &str) -> Result<IndexSnapshot> {
    let index_data =
        bincode::serialize(index).context("failed to serialize index data with bincode")?;
    let metadata = SnapshotMetadata {
        version: SNAPSHOT_VERSION,
        created_at: current_timestamp_millis(),
        file_count: index.files.len(),
        symbol_count: index.symbols.len(),
        workspace_root: workspace_root.to_string(),
    };
    Ok(IndexSnapshot {
        metadata,
        index_data,
    })
}

/// Restore an [`IndexOutput`] from an in-memory snapshot.
///
/// Deserializes the bincode-encoded index data.
pub fn restore_snapshot(snapshot: &IndexSnapshot) -> Result<IndexOutput> {
    let index = bincode::deserialize(&snapshot.index_data)
        .context("failed to deserialize index data with bincode")?;
    Ok(index)
}

/// Create a snapshot and write it to a file.
///
/// Returns the snapshot metadata.
pub fn save_snapshot(
    index: &IndexOutput,
    path: impl AsRef<Path>,
    workspace_root: &str,
) -> Result<SnapshotMetadata> {
    let snapshot = create_snapshot(index, workspace_root)?;
    let snapshot_bytes =
        bincode::serialize(&snapshot).context("failed to serialize snapshot with bincode")?;
    std::fs::write(path.as_ref(), &snapshot_bytes)
        .with_context(|| format!("failed to write snapshot to {}", path.as_ref().display()))?;
    Ok(snapshot.metadata)
}

/// Load a snapshot from a file and restore the [`IndexOutput`].
///
/// Returns both the restored index and the snapshot metadata.
pub fn load_snapshot(path: impl AsRef<Path>) -> Result<(IndexOutput, SnapshotMetadata)> {
    let path_ref = path.as_ref();
    let snapshot_bytes = std::fs::read(path_ref)
        .with_context(|| format!("failed to read snapshot from {}", path_ref.display()))?;
    let snapshot: IndexSnapshot =
        bincode::deserialize(&snapshot_bytes).context("failed to deserialize snapshot")?;
    let index = restore_snapshot(&snapshot)?;
    Ok((index, snapshot.metadata))
}

/// Return the current Unix timestamp in milliseconds.
fn current_timestamp_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileInfo, SymbolInfo};
    use std::collections::HashMap;

    /// Build a sample [`IndexOutput`] with 2 files and 3 symbols.
    fn sample_index() -> IndexOutput {
        let mut index = IndexOutput::default();
        index.files = vec!["src/main.rs".to_string(), "src/lib.rs".to_string()];
        index.file_infos = vec![
            FileInfo {
                path: "src/main.rs".to_string(),
                hash_sha256: "abc123".to_string(),
                size_bytes: 1024,
                language: "rust".to_string(),
                is_test: false,
                ignored: false,
            },
            FileInfo {
                path: "src/lib.rs".to_string(),
                hash_sha256: "def456".to_string(),
                size_bytes: 2048,
                language: "rust".to_string(),
                is_test: false,
                ignored: false,
            },
        ];
        index.symbols = vec![
            SymbolInfo {
                name: "main".to_string(),
                kind: "function".to_string(),
                file: "src/main.rs".to_string(),
                line: 1,
                exported: false,
            },
            SymbolInfo {
                name: "foo".to_string(),
                kind: "function".to_string(),
                file: "src/lib.rs".to_string(),
                line: 5,
                exported: true,
            },
            SymbolInfo {
                name: "Bar".to_string(),
                kind: "struct".to_string(),
                file: "src/lib.rs".to_string(),
                line: 10,
                exported: true,
            },
        ];
        index.import_graph =
            HashMap::from([("src/main.rs".to_string(), vec!["src/lib.rs".to_string()])]);
        index.tests = vec!["src/main.rs".to_string()];
        index
    }

    // Test 1: Create and restore roundtrip preserves all data.
    #[test]
    fn test_create_and_restore_roundtrip() {
        let original = sample_index();
        let snapshot = create_snapshot(&original, "/workspace/root").unwrap();
        let restored = restore_snapshot(&snapshot).unwrap();

        assert_eq!(restored.files, original.files);
        assert_eq!(restored.symbols.len(), original.symbols.len());
        assert_eq!(restored.file_infos.len(), original.file_infos.len());
        assert_eq!(restored.tests, original.tests);
        assert_eq!(restored.import_graph, original.import_graph);
    }

    // Test 2: Save and load from file round-trips correctly.
    #[test]
    fn test_save_and_load_from_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let snapshot_path = dir.path().join("index.snapshot");

        let original = sample_index();
        let saved_metadata = save_snapshot(&original, &snapshot_path, "/workspace/root").unwrap();
        assert!(
            snapshot_path.exists(),
            "snapshot file should exist after save"
        );

        let (restored, loaded_metadata) = load_snapshot(&snapshot_path).unwrap();

        assert_eq!(restored.files, original.files);
        assert_eq!(restored.symbols.len(), original.symbols.len());
        assert_eq!(loaded_metadata.file_count, saved_metadata.file_count);
        assert_eq!(loaded_metadata.symbol_count, saved_metadata.symbol_count);
        assert_eq!(
            loaded_metadata.workspace_root,
            saved_metadata.workspace_root
        );
    }

    // Test 3: Snapshot metadata is correct.
    #[test]
    fn test_snapshot_metadata_is_correct() {
        let original = sample_index();
        let snapshot = create_snapshot(&original, "/my/workspace").unwrap();

        assert_eq!(snapshot.metadata.version, 1);
        assert_eq!(snapshot.metadata.file_count, 2);
        assert_eq!(snapshot.metadata.symbol_count, 3);
        assert_eq!(snapshot.metadata.workspace_root, "/my/workspace");
        assert!(
            snapshot.metadata.created_at > 0,
            "created_at should be non-zero"
        );
    }

    // Test 4: Loading a non-existent file returns an error.
    #[test]
    fn test_load_nonexistent_file_errors() {
        let result = load_snapshot("/nonexistent/path/to/snapshot.bin");
        assert!(
            result.is_err(),
            "loading a non-existent file should return an error"
        );
    }

    // Test 5: Restore produces the same symbol count and symbol details.
    #[test]
    fn test_restore_produces_same_symbol_count() {
        let original = sample_index();
        let original_symbol_count = original.symbols.len();
        let snapshot = create_snapshot(&original, "/workspace").unwrap();
        let restored = restore_snapshot(&snapshot).unwrap();

        assert_eq!(
            restored.symbols.len(),
            original_symbol_count,
            "restored index should have the same symbol count"
        );

        // Verify symbol details are preserved.
        for (i, sym) in original.symbols.iter().enumerate() {
            assert_eq!(restored.symbols[i].name, sym.name);
            assert_eq!(restored.symbols[i].kind, sym.kind);
            assert_eq!(restored.symbols[i].file, sym.file);
            assert_eq!(restored.symbols[i].line, sym.line);
            assert_eq!(restored.symbols[i].exported, sym.exported);
        }
    }
}
