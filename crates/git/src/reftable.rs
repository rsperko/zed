use std::path::Path;

/// Checks if a git directory uses the reftable format for storing references.
///
/// Reftable is a binary format for storing git references that will become
/// the default in Git 3.0 (end of 2026). Currently, libgit2 does not support
/// reftable, so we need to detect it and use git CLI fallback.
///
/// Detection is based on two indicators:
/// 1. HEAD file contains a reference to `.invalid` (e.g., "ref: refs/heads/.invalid")
/// 2. A `reftable` directory exists in the git directory
pub fn is_reftable_repo(git_dir: &Path) -> bool {
    // Check for reftable directory - this is the most reliable indicator
    if git_dir.join("reftable").is_dir() {
        return true;
    }

    // Check HEAD for .invalid reference as a secondary indicator
    let head_path = git_dir.join("HEAD");
    if let Ok(content) = std::fs::read_to_string(&head_path) {
        if content.contains(".invalid") {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_reftable_detection_by_directory() {
        let temp_dir = TempDir::new().unwrap();
        let git_dir = temp_dir.path();

        // Create reftable directory
        fs::create_dir(git_dir.join("reftable")).unwrap();

        assert!(is_reftable_repo(git_dir));
    }

    #[test]
    fn test_reftable_detection_by_head_content() {
        let temp_dir = TempDir::new().unwrap();
        let git_dir = temp_dir.path();

        // Create HEAD file with .invalid reference
        fs::write(git_dir.join("HEAD"), "ref: refs/heads/.invalid\n").unwrap();

        assert!(is_reftable_repo(git_dir));
    }

    #[test]
    fn test_non_reftable_repo() {
        let temp_dir = TempDir::new().unwrap();
        let git_dir = temp_dir.path();

        // Create normal HEAD file
        fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();

        // Create refs directory (normal git)
        fs::create_dir(git_dir.join("refs")).unwrap();

        assert!(!is_reftable_repo(git_dir));
    }

    #[test]
    fn test_empty_directory() {
        let temp_dir = TempDir::new().unwrap();
        assert!(!is_reftable_repo(temp_dir.path()));
    }
}
