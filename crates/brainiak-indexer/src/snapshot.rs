//! SNAP-6503: Index snapshot save/restore.
//!
//! Provides serialization and persistence of [`IndexOutput`] to disk using
//! bincode, enabling fast index restoration without re-scanning the workspace.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::IndexOutput;

// ---------------------------------------------------------------------------
// COMP-SNAP-6605: Compression support
// ---------------------------------------------------------------------------

/// Compression level for snapshot serialization.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub enum CompressionLevel {
    /// Fast compression (level 1) — best speed.
    Fast,
    /// Default compression (level 3) — balanced.
    #[default]
    Default,
    /// Maximum compression (level 19) — best ratio.
    Max,
}

impl CompressionLevel {
    /// Map to a zstd compression level (0–22).
    fn as_zstd_level(&self) -> i32 {
        match self {
            CompressionLevel::Fast => 1,
            CompressionLevel::Default => 3,
            CompressionLevel::Max => 19,
        }
    }
}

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
    /// COMP-SNAP-6605: Compression algorithm used ("none" or "zstd").
    #[serde(default = "default_compression")]
    pub compression: String,
    /// COMP-SNAP-6605: Uncompressed size in bytes of the index data.
    #[serde(default)]
    pub uncompressed_size: usize,
}

/// Default value for the `compression` field during deserialization.
fn default_compression() -> String {
    "none".to_string()
}

/// An in-memory index snapshot containing serialized index data and metadata.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct IndexSnapshot {
    /// Metadata about the snapshot.
    pub metadata: SnapshotMetadata,
    /// Bincode-serialized [`IndexOutput`] data.
    pub index_data: Vec<u8>,
}

/// COMP-SNAP-6605: On-disk snapshot file format.
///
/// The file starts with a 4-byte magic marker to distinguish compressed
/// from uncompressed snapshots, followed by the bincode-serialized
/// [`IndexSnapshot`] (possibly with zstd-compressed `index_data`).
const MAGIC_UNCOMPRESSED: &[u8; 4] = b"BSN1"; // Brainiak Snapshot v1, no compression
const MAGIC_COMPRESSED: &[u8; 4] = b"BSZ1"; // Brainiak Snapshot v1, zstd compressed

/// Current snapshot format version.
const SNAPSHOT_VERSION: u32 = 1;

/// Create an in-memory snapshot of an [`IndexOutput`].
///
/// Serializes the index using bincode and attaches metadata.
/// The snapshot is uncompressed (compression = "none").
pub fn create_snapshot(index: &IndexOutput, workspace_root: &str) -> Result<IndexSnapshot> {
    let index_data =
        bincode::serialize(index).context("failed to serialize index data with bincode")?;
    let uncompressed_size = index_data.len();
    let metadata = SnapshotMetadata {
        version: SNAPSHOT_VERSION,
        created_at: current_timestamp_millis(),
        file_count: index.files.len(),
        symbol_count: index.symbols.len(),
        workspace_root: workspace_root.to_string(),
        compression: "none".to_string(),
        uncompressed_size,
    };
    Ok(IndexSnapshot {
        metadata,
        index_data,
    })
}

/// COMP-SNAP-6605: Create an in-memory snapshot with zstd compression.
///
/// Serializes the index using bincode, then compresses the serialized
/// data with zstd at the given compression level.
pub fn create_snapshot_compressed(
    index: &IndexOutput,
    workspace_root: &str,
    level: CompressionLevel,
) -> Result<IndexSnapshot> {
    let raw_data =
        bincode::serialize(index).context("failed to serialize index data with bincode")?;
    let uncompressed_size = raw_data.len();
    let index_data = zstd::encode_all(raw_data.as_slice(), level.as_zstd_level())
        .context("failed to compress index data with zstd")?;
    let metadata = SnapshotMetadata {
        version: SNAPSHOT_VERSION,
        created_at: current_timestamp_millis(),
        file_count: index.files.len(),
        symbol_count: index.symbols.len(),
        workspace_root: workspace_root.to_string(),
        compression: "zstd".to_string(),
        uncompressed_size,
    };
    Ok(IndexSnapshot {
        metadata,
        index_data,
    })
}

/// Restore an [`IndexOutput`] from an in-memory snapshot.
///
/// Deserializes the bincode-encoded index data. If the snapshot metadata
/// indicates zstd compression, the index data is decompressed first.
pub fn restore_snapshot(snapshot: &IndexSnapshot) -> Result<IndexOutput> {
    let raw_data = if snapshot.metadata.compression == "zstd" {
        zstd::decode_all(snapshot.index_data.as_slice())
            .context("failed to decompress index data with zstd")?
    } else {
        snapshot.index_data.clone()
    };
    let index =
        bincode::deserialize(&raw_data).context("failed to deserialize index data with bincode")?;
    Ok(index)
}

/// Create a snapshot and write it to a file.
///
/// Returns the snapshot metadata. The snapshot is stored uncompressed.
pub fn save_snapshot(
    index: &IndexOutput,
    path: impl AsRef<Path>,
    workspace_root: &str,
) -> Result<SnapshotMetadata> {
    let snapshot = create_snapshot(index, workspace_root)?;
    let snapshot_bytes =
        bincode::serialize(&snapshot).context("failed to serialize snapshot with bincode")?;
    let mut file_bytes = Vec::with_capacity(snapshot_bytes.len() + 4);
    file_bytes.extend_from_slice(MAGIC_UNCOMPRESSED);
    file_bytes.extend_from_slice(&snapshot_bytes);
    std::fs::write(path.as_ref(), &file_bytes)
        .with_context(|| format!("failed to write snapshot to {}", path.as_ref().display()))?;
    Ok(snapshot.metadata)
}

/// COMP-SNAP-6605: Create a compressed snapshot and write it to a file.
///
/// Compresses the index data with zstd at the given level before writing.
/// Returns the snapshot metadata.
pub fn save_snapshot_compressed(
    index: &IndexOutput,
    path: impl AsRef<Path>,
    workspace_root: &str,
    level: CompressionLevel,
) -> Result<SnapshotMetadata> {
    let snapshot = create_snapshot_compressed(index, workspace_root, level)?;
    let snapshot_bytes =
        bincode::serialize(&snapshot).context("failed to serialize snapshot with bincode")?;
    let mut file_bytes = Vec::with_capacity(snapshot_bytes.len() + 4);
    file_bytes.extend_from_slice(MAGIC_COMPRESSED);
    file_bytes.extend_from_slice(&snapshot_bytes);
    std::fs::write(path.as_ref(), &file_bytes)
        .with_context(|| format!("failed to write snapshot to {}", path.as_ref().display()))?;
    Ok(snapshot.metadata)
}

/// Load a snapshot from a file and restore the [`IndexOutput`].
///
/// Detects whether the file uses compression based on the magic marker
/// in the first 4 bytes. Returns both the restored index and the snapshot
/// metadata.
pub fn load_snapshot(path: impl AsRef<Path>) -> Result<(IndexOutput, SnapshotMetadata)> {
    let path_ref = path.as_ref();
    let file_bytes = std::fs::read(path_ref)
        .with_context(|| format!("failed to read snapshot from {}", path_ref.display()))?;

    if file_bytes.len() < 4 {
        return Err(anyhow::anyhow!(
            "snapshot file too small ({} bytes, expected at least 4)",
            file_bytes.len()
        ));
    }

    let magic = &file_bytes[..4];
    let payload = &file_bytes[4..];

    let snapshot: IndexSnapshot = if magic == MAGIC_UNCOMPRESSED || magic == MAGIC_COMPRESSED {
        bincode::deserialize(payload).context("failed to deserialize snapshot")?
    } else {
        // Legacy format: no magic marker — try deserializing the entire file
        bincode::deserialize(&file_bytes).context("failed to deserialize snapshot")?
    };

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
        let mut index = IndexOutput {
            files: vec!["src/main.rs".to_string(), "src/lib.rs".to_string()],
            file_infos: vec![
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
            ],
            symbols: vec![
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
            ],
            ..IndexOutput::default()
        };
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

    // -----------------------------------------------------------------------
    // COMP-SNAP-6605: Compression tests
    // -----------------------------------------------------------------------

    // Test 6: Compressed snapshot round-trips correctly.
    #[test]
    fn test_compressed_snapshot_roundtrip() {
        let original = sample_index();
        let snapshot =
            create_snapshot_compressed(&original, "/workspace/root", CompressionLevel::Default)
                .unwrap();

        assert_eq!(snapshot.metadata.compression, "zstd");
        assert!(snapshot.metadata.uncompressed_size > 0);

        let restored = restore_snapshot(&snapshot).unwrap();
        assert_eq!(restored.files, original.files);
        assert_eq!(restored.symbols.len(), original.symbols.len());
        assert_eq!(restored.file_infos.len(), original.file_infos.len());
        assert_eq!(restored.tests, original.tests);
        assert_eq!(restored.import_graph, original.import_graph);
    }

    // Test 7: Compressed save and load from file round-trips correctly.
    #[test]
    fn test_save_and_load_compressed_from_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let snapshot_path = dir.path().join("index_compressed.snapshot");

        let original = sample_index();
        let saved_metadata = save_snapshot_compressed(
            &original,
            &snapshot_path,
            "/workspace/root",
            CompressionLevel::Default,
        )
        .unwrap();

        assert!(
            snapshot_path.exists(),
            "compressed snapshot file should exist after save"
        );
        assert_eq!(saved_metadata.compression, "zstd");

        let (restored, loaded_metadata) = load_snapshot(&snapshot_path).unwrap();

        assert_eq!(restored.files, original.files);
        assert_eq!(restored.symbols.len(), original.symbols.len());
        assert_eq!(loaded_metadata.compression, "zstd");
        assert_eq!(loaded_metadata.file_count, saved_metadata.file_count);
        assert_eq!(loaded_metadata.symbol_count, saved_metadata.symbol_count);
        assert_eq!(
            loaded_metadata.workspace_root,
            saved_metadata.workspace_root
        );
    }

    // Test 8: Compressed snapshot is smaller than uncompressed.
    #[test]
    fn test_compressed_snapshot_is_smaller() {
        let original = sample_index();

        let uncompressed = create_snapshot(&original, "/workspace").unwrap();
        let compressed =
            create_snapshot_compressed(&original, "/workspace", CompressionLevel::Max).unwrap();

        // The compressed index_data should be smaller than the uncompressed one.
        // (For small payloads zstd overhead might negate gains, but with the
        // sample index it should still be smaller or at least not significantly
        // larger. We check that it's reasonably sized.)
        assert!(
            compressed.index_data.len() <= uncompressed.index_data.len(),
            "compressed data ({}) should not be larger than uncompressed ({})",
            compressed.index_data.len(),
            uncompressed.index_data.len()
        );
    }

    // Test 9: Uncompressed and compressed snapshots can both be loaded.
    #[test]
    fn test_load_detects_compression_format() {
        let dir = tempfile::TempDir::new().unwrap();
        let original = sample_index();

        // Save uncompressed
        let uncompressed_path = dir.path().join("uncompressed.snapshot");
        save_snapshot(&original, &uncompressed_path, "/workspace").unwrap();
        let (restored_uncompressed, meta_uncompressed) = load_snapshot(&uncompressed_path).unwrap();
        assert_eq!(meta_uncompressed.compression, "none");
        assert_eq!(restored_uncompressed.files, original.files);

        // Save compressed
        let compressed_path = dir.path().join("compressed.snapshot");
        save_snapshot_compressed(
            &original,
            &compressed_path,
            "/workspace",
            CompressionLevel::Fast,
        )
        .unwrap();
        let (restored_compressed, meta_compressed) = load_snapshot(&compressed_path).unwrap();
        assert_eq!(meta_compressed.compression, "zstd");
        assert_eq!(restored_compressed.files, original.files);
    }

    // Test 10: CompressionLevel maps to correct zstd levels.
    #[test]
    fn test_compression_level_as_zstd_level() {
        assert_eq!(CompressionLevel::Fast.as_zstd_level(), 1);
        assert_eq!(CompressionLevel::Default.as_zstd_level(), 3);
        assert_eq!(CompressionLevel::Max.as_zstd_level(), 19);
    }

    // Test 11: Default compression level is Default.
    #[test]
    fn test_compression_level_default() {
        assert_eq!(CompressionLevel::default(), CompressionLevel::Default);
    }
}
