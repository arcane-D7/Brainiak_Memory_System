//! SHARD-6402: Index sharding for large workspaces.
//!
//! Splits file indexing across multiple [`IndexOutput`] instances to reduce
//! memory pressure and enable parallel index builds for workspaces with
//! tens of thousands of files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use ignore::WalkBuilder;

use crate::{IndexOutput, build_index, find_files_by_intent};

// ---------------------------------------------------------------------------
// Configuration & stats
// ---------------------------------------------------------------------------

/// Configuration for shard-based indexing.
#[derive(Debug, Clone)]
pub struct ShardConfig {
    /// Maximum number of files per shard. When the total file count exceeds
    /// this value, files are split across multiple shards.
    pub max_files_per_shard: usize,
    /// Optional directory to persist shard index files. When `None`, shards
    /// are kept in memory only.
    pub shard_dir: Option<PathBuf>,
}

impl Default for ShardConfig {
    fn default() -> Self {
        Self {
            max_files_per_shard: 5000,
            shard_dir: None,
        }
    }
}

/// Statistics about a sharded index.
#[derive(Debug, Clone)]
pub struct ShardStats {
    /// Number of shards in the index.
    pub shard_count: usize,
    /// Number of files in each shard.
    pub files_per_shard: Vec<usize>,
    /// Total number of files across all shards.
    pub total_files: usize,
}

/// Statistics about a shard rebalancing operation.
#[derive(Debug, Clone)]
pub struct RebalanceStats {
    /// Whether rebalancing was performed.
    pub rebalanced: bool,
    /// File count per shard before rebalancing.
    pub before_distribution: Vec<usize>,
    /// File count per shard after rebalancing.
    pub after_distribution: Vec<usize>,
}

// ---------------------------------------------------------------------------
// Search hit
// ---------------------------------------------------------------------------

/// A single search hit from a sharded index query.
#[derive(Debug, Clone)]
pub struct SearchHit {
    /// File path that matched the query.
    pub file: String,
    /// Relevance score (higher = more relevant).
    pub score: f64,
    /// Text snippet from the matching file.
    pub snippet: String,
    /// Index of the shard that produced this hit.
    pub shard_idx: usize,
}

// ---------------------------------------------------------------------------
// ShardIndex
// ---------------------------------------------------------------------------

/// A sharded index that manages multiple [`IndexOutput`] instances.
///
/// Files are grouped by parent directory and distributed across shards,
/// each containing at most [`ShardConfig::max_files_per_shard`] files.
/// This reduces memory pressure for large workspaces and enables
/// parallel index builds.
pub struct ShardIndex {
    shards: Vec<IndexOutput>,
    shard_paths: Vec<Vec<String>>,
    config: ShardConfig,
}

impl ShardIndex {
    /// Create a new, empty `ShardIndex` with the given configuration.
    pub fn new(config: ShardConfig) -> Self {
        Self {
            shards: Vec::new(),
            shard_paths: Vec::new(),
            config,
        }
    }

    /// Build a sharded index from the given root directories using default
    /// configuration.
    ///
    /// Files are collected from all roots, grouped by parent directory,
    /// and split into shards of at most `max_files_per_shard` files each.
    /// Each shard is built independently using [`build_index`].
    pub fn build(roots: &[String]) -> Result<Self> {
        Self::build_with_config(roots, ShardConfig::default())
    }

    /// Build a sharded index with a custom configuration.
    ///
    /// If `roots` is empty or contains no files, an empty `ShardIndex` is
    /// returned. If the total file count does not exceed
    /// `max_files_per_shard`, a single shard is used.
    pub fn build_with_config(roots: &[String], config: ShardConfig) -> Result<Self> {
        if roots.is_empty() {
            return Ok(Self {
                shards: Vec::new(),
                shard_paths: Vec::new(),
                config,
            });
        }

        // Collect all files from all roots.
        let mut all_files: Vec<String> = Vec::new();
        for root in roots {
            let mut wb = WalkBuilder::new(root);
            wb.hidden(false)
                .git_ignore(true)
                .git_global(true)
                .git_exclude(true);
            for entry in wb.build().flatten() {
                if entry.file_type().map(|f| f.is_file()).unwrap_or(false) {
                    all_files.push(entry.path().to_string_lossy().to_string());
                }
            }
        }

        if all_files.is_empty() {
            return Ok(Self {
                shards: Vec::new(),
                shard_paths: Vec::new(),
                config,
            });
        }

        // Group files by parent directory for distribution.
        let mut groups: HashMap<String, Vec<String>> = HashMap::new();
        for file in all_files {
            let parent = Path::new(&file)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            groups.entry(parent).or_default().push(file);
        }

        // Sort directories and files within each directory for determinism.
        let mut sorted_groups: Vec<(String, Vec<String>)> = groups.into_iter().collect();
        sorted_groups.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, files) in &mut sorted_groups {
            files.sort();
        }

        // Split files into shards of at most max_files_per_shard.
        let max_per_shard = config.max_files_per_shard.max(1);
        let mut shard_file_groups: Vec<Vec<String>> = Vec::new();
        let mut current_shard: Vec<String> = Vec::new();

        for (_, files) in sorted_groups {
            for file in files {
                if current_shard.len() >= max_per_shard {
                    shard_file_groups.push(std::mem::take(&mut current_shard));
                }
                current_shard.push(file);
            }
        }
        if !current_shard.is_empty() {
            shard_file_groups.push(current_shard);
        }

        // Build each shard independently.
        let mut shards = Vec::new();
        let mut shard_paths = Vec::new();

        for file_group in &shard_file_groups {
            let index = build_index(file_group)?;
            shards.push(index);
            shard_paths.push(file_group.clone());
        }

        Ok(Self {
            shards,
            shard_paths,
            config,
        })
    }

    /// Search across all shards and return merged results.
    ///
    /// Queries each shard using [`find_files_by_intent`] and merges the
    /// results, sorted by score (descending). Only the top `limit` results
    /// are returned.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let mut hits: Vec<SearchHit> = Vec::new();

        for (idx, shard) in self.shards.iter().enumerate() {
            let matches = find_files_by_intent(shard, query, limit);
            for m in matches {
                hits.push(SearchHit {
                    file: m.path,
                    score: m.score,
                    snippet: m.snippet.unwrap_or_default(),
                    shard_idx: idx,
                });
            }
        }

        // Sort by score descending.
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Return top `limit` results.
        hits.truncate(limit);
        hits
    }

    /// Return a reference to the shard configuration.
    pub fn config(&self) -> &ShardConfig {
        &self.config
    }

    /// Return statistics about the sharded index.
    pub fn stats(&self) -> ShardStats {
        let files_per_shard: Vec<usize> = self.shards.iter().map(|s| s.files.len()).collect();
        let total_files: usize = files_per_shard.iter().sum();
        ShardStats {
            shard_count: self.shards.len(),
            files_per_shard,
            total_files,
        }
    }

    /// Rebuild a single shard with the given roots.
    ///
    /// This avoids a full rebuild — only the specified shard is rebuilt
    /// using [`build_index`]. The other shards remain unchanged.
    pub fn update_shard(&mut self, shard_idx: usize, roots: &[String]) -> Result<()> {
        if shard_idx >= self.shards.len() {
            anyhow::bail!(
                "shard index {} out of range (have {} shards)",
                shard_idx,
                self.shards.len()
            );
        }

        let new_index = build_index(roots)?;
        self.shards[shard_idx] = new_index;
        self.shard_paths[shard_idx] = roots.to_vec();

        Ok(())
    }

    /// Return the average number of files per shard.
    ///
    /// Returns `0.0` if there are no shards.
    pub fn average_files_per_shard(&self) -> f64 {
        if self.shards.is_empty() {
            return 0.0;
        }
        let total: usize = self.shards.iter().map(|s| s.files.len()).sum();
        total as f64 / self.shards.len() as f64
    }

    /// Check whether rebalancing is needed.
    ///
    /// Returns `true` if any shard has more than 2× the average file count,
    /// indicating an uneven distribution that could benefit from rebalancing.
    pub fn check_rebalance(&self) -> bool {
        if self.shards.len() < 2 {
            return false;
        }
        let avg = self.average_files_per_shard();
        if avg == 0.0 {
            return false;
        }
        let threshold = avg * 2.0;
        self.shards
            .iter()
            .any(|s| (s.files.len() as f64) > threshold)
    }

    /// Redistribute files across shards to balance file counts.
    ///
    /// Collects all file paths from all shards, redistributes them evenly
    /// across the same number of shards, and rebuilds each shard using
    /// [`build_index`].
    ///
    /// If the shards are already balanced (i.e. [`check_rebalance`] returns
    /// `false`), no changes are made and `rebalanced` is `false`.
    ///
    /// [`check_rebalance`]: ShardIndex::check_rebalance
    pub fn rebalance(&mut self) -> Result<RebalanceStats> {
        let before_distribution: Vec<usize> = self.shards.iter().map(|s| s.files.len()).collect();

        if !self.check_rebalance() {
            return Ok(RebalanceStats {
                rebalanced: false,
                before_distribution: before_distribution.clone(),
                after_distribution: before_distribution,
            });
        }

        // Collect all file paths from the actual indexed files in each shard.
        let mut all_files: Vec<String> = self
            .shards
            .iter()
            .flat_map(|s| s.files.iter().cloned())
            .collect();
        all_files.sort();

        let shard_count = self.shards.len();
        let files_per_shard = all_files.len() / shard_count;
        let remainder = all_files.len() % shard_count;

        // Redistribute files evenly across shards.
        let mut new_shard_paths: Vec<Vec<String>> = Vec::with_capacity(shard_count);
        let mut offset = 0;
        for i in 0..shard_count {
            let count = files_per_shard + if i < remainder { 1 } else { 0 };
            let chunk = all_files[offset..offset + count].to_vec();
            new_shard_paths.push(chunk);
            offset += count;
        }

        // Rebuild each shard with its new file set.
        for (i, file_group) in new_shard_paths.iter().enumerate() {
            let index = build_index(file_group)?;
            self.shards[i] = index;
        }
        self.shard_paths = new_shard_paths;

        let after_distribution: Vec<usize> = self.shards.iter().map(|s| s.files.len()).collect();

        Ok(RebalanceStats {
            rebalanced: true,
            before_distribution,
            after_distribution,
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn write_file(dir: &tempfile::TempDir, name: &str, content: &str) -> String {
        let p = dir.path().join(name);
        std::fs::write(&p, content).unwrap();
        p.to_string_lossy().to_string()
    }

    // Test 1: ShardConfig defaults
    #[test]
    fn shard_config_defaults() {
        let config = ShardConfig::default();
        assert_eq!(config.max_files_per_shard, 5000);
        assert!(config.shard_dir.is_none());
    }

    // Test 2: Empty roots produce no shards
    #[test]
    fn empty_roots_produce_no_shards() {
        let index = ShardIndex::build(&[]).unwrap();
        let stats = index.stats();
        assert_eq!(stats.shard_count, 0);
        assert_eq!(stats.total_files, 0);
        assert!(stats.files_per_shard.is_empty());
    }

    // Test 3: 15 files with max 5 per shard → 3 shards
    // (Simulates the 15K-files-into-3-shards scenario at a smaller scale)
    #[test]
    fn files_split_into_multiple_shards() {
        let dir = tempfile::TempDir::new().unwrap();
        let sub1 = dir.path().join("dir1");
        let sub2 = dir.path().join("dir2");
        let sub3 = dir.path().join("dir3");
        std::fs::create_dir_all(&sub1).unwrap();
        std::fs::create_dir_all(&sub2).unwrap();
        std::fs::create_dir_all(&sub3).unwrap();

        for i in 0..5 {
            std::fs::write(sub1.join(format!("file{i}.rs")), "pub fn foo() {}").unwrap();
            std::fs::write(sub2.join(format!("file{i}.rs")), "pub fn bar() {}").unwrap();
            std::fs::write(sub3.join(format!("file{i}.rs")), "pub fn baz() {}").unwrap();
        }

        let root = dir.path().to_string_lossy().to_string();
        let config = ShardConfig {
            max_files_per_shard: 5,
            shard_dir: None,
        };
        let index = ShardIndex::build_with_config(&[root], config).unwrap();
        let stats = index.stats();

        assert_eq!(
            stats.shard_count, 3,
            "15 files with max 5 per shard should produce 3 shards"
        );
        assert_eq!(stats.total_files, 15);
        for &count in &stats.files_per_shard {
            assert_eq!(count, 5, "each shard should have 5 files");
        }
    }

    // Test 4: Search returns merged results from multiple shards
    #[test]
    fn search_returns_merged_results() {
        let dir1 = tempfile::TempDir::new().unwrap();
        let dir2 = tempfile::TempDir::new().unwrap();

        write_file(&dir1, "auth.rs", "pub fn authenticate() {}");
        write_file(&dir2, "auth_helper.rs", "pub fn auth_check() {}");

        let root1 = dir1.path().to_string_lossy().to_string();
        let root2 = dir2.path().to_string_lossy().to_string();

        let config = ShardConfig {
            max_files_per_shard: 1,
            shard_dir: None,
        };
        let index = ShardIndex::build_with_config(&[root1, root2], config).unwrap();

        let hits = index.search("auth", 10);
        assert!(!hits.is_empty(), "search should return results");

        // Results should come from both shards.
        let shard_indices: std::collections::HashSet<usize> =
            hits.iter().map(|h| h.shard_idx).collect();
        assert!(
            shard_indices.len() > 1,
            "results should come from multiple shards"
        );
    }

    // Test 5: Single shard update doesn't rebuild all shards
    #[test]
    fn update_shard_only_rebuilds_one_shard() {
        let dir1 = tempfile::TempDir::new().unwrap();
        let dir2 = tempfile::TempDir::new().unwrap();

        write_file(&dir1, "a.rs", "pub fn a() {}");
        write_file(&dir2, "b.rs", "pub fn b() {}");

        let root1 = dir1.path().to_string_lossy().to_string();
        let root2 = dir2.path().to_string_lossy().to_string();

        let config = ShardConfig {
            max_files_per_shard: 1,
            shard_dir: None,
        };
        let mut index =
            ShardIndex::build_with_config(&[root1.clone(), root2.clone()], config).unwrap();

        // Record shard 1 state before update.
        let shard1_files_before = index.shards[1].files.clone();
        let shard1_paths_before = index.shard_paths[1].clone();

        // Add a new file to dir1 and update shard 0.
        write_file(&dir1, "c.rs", "pub fn c() {}");
        index.update_shard(0, std::slice::from_ref(&root1)).unwrap();

        // Shard 0 should now have 2 files (rebuilt).
        assert_eq!(
            index.shards[0].files.len(),
            2,
            "shard 0 should be rebuilt with 2 files"
        );

        // Shard 1 should be unchanged.
        assert_eq!(
            index.shards[1].files, shard1_files_before,
            "shard 1 files should not change"
        );
        assert_eq!(
            index.shard_paths[1], shard1_paths_before,
            "shard 1 paths should not change"
        );
    }

    // Test 6: check_rebalance returns false for balanced shards.
    #[test]
    fn check_rebalance_false_for_balanced_shards() {
        let dir1 = tempfile::TempDir::new().unwrap();
        let dir2 = tempfile::TempDir::new().unwrap();

        write_file(&dir1, "a.rs", "pub fn a() {}");
        write_file(&dir2, "b.rs", "pub fn b() {}");

        let root1 = dir1.path().to_string_lossy().to_string();
        let root2 = dir2.path().to_string_lossy().to_string();

        let config = ShardConfig {
            max_files_per_shard: 1,
            shard_dir: None,
        };
        let index = ShardIndex::build_with_config(&[root1, root2], config).unwrap();

        // Each shard has 1 file — perfectly balanced.
        assert!(
            !index.check_rebalance(),
            "balanced shards should not need rebalancing"
        );
    }

    // Test 7: check_rebalance returns true for unbalanced shards.
    #[test]
    fn check_rebalance_true_for_unbalanced_shards() {
        let dir1 = tempfile::TempDir::new().unwrap();
        let dir2 = tempfile::TempDir::new().unwrap();
        let dir3 = tempfile::TempDir::new().unwrap();

        // Start with 5 files in each directory → 3 balanced shards of [5, 5, 5].
        for i in 0..5 {
            std::fs::write(dir1.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
            std::fs::write(dir2.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
            std::fs::write(dir3.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
        }

        let root1 = dir1.path().to_string_lossy().to_string();
        let root2 = dir2.path().to_string_lossy().to_string();
        let root3 = dir3.path().to_string_lossy().to_string();

        let config = ShardConfig {
            max_files_per_shard: 5,
            shard_dir: None,
        };
        let mut index =
            ShardIndex::build_with_config(&[root1.clone(), root2, root3], config).unwrap();

        // Add 16 more files to dir1 (total 21) and rebuild shard 0.
        for i in 5..21 {
            std::fs::write(dir1.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
        }
        index.update_shard(0, std::slice::from_ref(&root1)).unwrap();

        // Shards: [21, 5, 5].
        // Average ≈ 10.33, threshold ≈ 20.67, 21 > 20.67 → needs rebalancing.
        assert!(
            index.check_rebalance(),
            "unbalanced shards should need rebalancing"
        );
    }

    // Test 8: rebalance redistributes files evenly across shards.
    #[test]
    fn rebalance_redistributes_files() {
        let dir1 = tempfile::TempDir::new().unwrap();
        let dir2 = tempfile::TempDir::new().unwrap();
        let dir3 = tempfile::TempDir::new().unwrap();

        // Start with 5 files in each directory → 3 balanced shards of [5, 5, 5].
        for i in 0..5 {
            std::fs::write(dir1.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
            std::fs::write(dir2.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
            std::fs::write(dir3.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
        }

        let root1 = dir1.path().to_string_lossy().to_string();
        let root2 = dir2.path().to_string_lossy().to_string();
        let root3 = dir3.path().to_string_lossy().to_string();

        let config = ShardConfig {
            max_files_per_shard: 5,
            shard_dir: None,
        };
        let mut index =
            ShardIndex::build_with_config(&[root1.clone(), root2, root3], config).unwrap();

        // Add 16 more files to dir1 (total 21) and rebuild shard 0.
        for i in 5..21 {
            std::fs::write(dir1.path().join(format!("file{i}.rs")), "pub fn f() {}").unwrap();
        }
        index.update_shard(0, std::slice::from_ref(&root1)).unwrap();

        // Before: [21, 5, 5] — unbalanced.
        let stats = index.rebalance().unwrap();
        assert!(stats.rebalanced, "rebalance should have been performed");
        assert_eq!(stats.before_distribution, vec![21, 5, 5]);

        // After: 31 files / 3 shards = 10 remainder 1 → [11, 10, 10].
        assert_eq!(stats.after_distribution, vec![11, 10, 10]);

        // Shards should no longer need rebalancing.
        assert!(
            !index.check_rebalance(),
            "shards should be balanced after rebalance"
        );
    }
}
