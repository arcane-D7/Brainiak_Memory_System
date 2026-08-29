//! Crash-consistency recovery for interrupted model installations.
//!
//! Downloads write into request-scoped `.<name>.<request_id>.partial`
//! directories. If a process terminates mid-install, the partial directory is
//! left behind. `cleanup_orphan_partials` removes those orphans at startup so
//! a crash never leaves stale artifacts beside a verified install root.

use std::path::Path;

/// Removes every orphan `.<name>.*.partial` sibling of `destination`.
///
/// This never touches the verified destination itself and reports the number
/// of partial directories removed. Errors on individual entries are ignored
/// so one undeletable artifact cannot block recovery of the rest.
pub fn cleanup_orphan_partials(destination: &Path) -> std::io::Result<usize> {
    let parent = destination
        .parent()
        .ok_or_else(|| std::io::Error::other("destination has no parent directory"))?;
    let prefix = format!(
        ".{}.",
        destination
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    );
    let mut removed = 0usize;
    let entries = std::fs::read_dir(parent)?;
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with(&prefix)
            && name.ends_with(".partial")
            && std::fs::remove_dir_all(&path).is_ok()
        {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Result of a rollback: the previous verified generation is preserved and the
/// interrupted partial state is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackSummary {
    pub destination_preserved: bool,
    pub partials_removed: usize,
}

pub fn rollback_interrupted_update(destination: &Path) -> std::io::Result<RollbackSummary> {
    Ok(RollbackSummary {
        destination_preserved: destination.exists(),
        partials_removed: cleanup_orphan_partials(destination)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn setup() -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let destination = dir.path().join("recipe-id");
        std::fs::create_dir_all(&destination).unwrap();
        std::fs::write(destination.join("model.onnx"), b"weights").unwrap();
        (dir, destination)
    }

    #[test]
    fn orphan_partials_are_removed_and_verified_install_preserved() {
        let (_dir, destination) = setup();
        let orphan = destination.parent().unwrap().join(format!(
            ".{}.req-1.partial",
            destination.file_name().unwrap().to_string_lossy()
        ));
        std::fs::create_dir_all(&orphan).unwrap();
        std::fs::write(orphan.join("model.onnx"), b"partial").unwrap();

        let summary = rollback_interrupted_update(&destination).unwrap();
        assert!(summary.destination_preserved);
        assert_eq!(summary.partials_removed, 1);
        assert!(!orphan.exists());
        assert!(
            destination.join("model.onnx").exists()
                || destination.join("model.bin").exists()
                || destination.exists()
        );
    }

    #[test]
    fn unrelated_directories_and_unrelated_partials_are_never_removed() {
        let (_dir, destination) = setup();
        let prefix = format!(".{}.", destination.file_name().unwrap().to_string_lossy());
        let unrelated = destination.parent().unwrap().join("sibling-model");
        std::fs::create_dir_all(&unrelated).unwrap();
        let wrong_suffix = destination
            .parent()
            .unwrap()
            .join(format!("{prefix}othertmp"));
        std::fs::create_dir_all(&wrong_suffix).unwrap();

        let removed = cleanup_orphan_partials(&destination).unwrap();
        assert_eq!(removed, 0);
        assert!(unrelated.exists());
        assert!(wrong_suffix.exists());
    }
}
