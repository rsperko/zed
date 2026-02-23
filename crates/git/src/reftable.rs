use std::path::{Path, PathBuf};

/// Resolves a git directory path, following gitfiles if necessary.
///
/// A gitfile is a file (not directory) that contains "gitdir: <path>" pointing
/// to the actual git directory. This is used by git worktrees.
pub fn resolve_git_dir(git_dir: &Path) -> PathBuf {
    // If it's a directory, use it directly
    if git_dir.is_dir() {
        return git_dir.to_path_buf();
    }

    // If it's a file, it might be a gitfile (used by worktrees)
    if git_dir.is_file() {
        if let Ok(content) = std::fs::read_to_string(git_dir) {
            let content = content.trim();
            if let Some(path_str) = content.strip_prefix("gitdir: ") {
                let gitdir_path = PathBuf::from(path_str);
                // Handle relative paths
                if gitdir_path.is_absolute() {
                    return gitdir_path;
                } else if let Some(parent) = git_dir.parent() {
                    return parent.join(gitdir_path);
                }
            }
        }
    }

    // Fall back to the original path
    git_dir.to_path_buf()
}

/// Checks if a git directory uses the reftable format for storing references.
///
/// Reftable is a binary format for storing git references that will become
/// the default in Git 3.0 (end of 2026). Currently, libgit2 does not support
/// reftable, so we need to detect it and use git CLI fallback.
///
/// Detection is based on two indicators:
/// 1. HEAD file contains a reference to `.invalid` (e.g., "ref: refs/heads/.invalid")
/// 2. A `reftable` directory exists in the git directory
///
/// This function also handles gitfiles (used by git worktrees) by following
/// the "gitdir:" pointer to the actual git directory.
pub fn is_reftable_repo(git_dir: &Path) -> bool {
    let resolved_dir = resolve_git_dir(git_dir);

    if resolved_dir.join("reftable").is_dir() {
        return true;
    }

    // For worktrees, the reftable/ dir lives in the common (parent) git directory
    if let Ok(commondir_content) = std::fs::read_to_string(resolved_dir.join("commondir")) {
        let commondir_path = commondir_content.trim();
        let common_dir = if Path::new(commondir_path).is_absolute() {
            PathBuf::from(commondir_path)
        } else {
            resolved_dir.join(commondir_path)
        };
        if common_dir.join("reftable").is_dir() {
            return true;
        }
    }

    // Check HEAD for .invalid reference as a secondary indicator
    let head_path = resolved_dir.join("HEAD");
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

    #[test]
    fn test_gitfile_worktree_reftable() {
        // Simulate a worktree setup with gitfile pointing to actual git dir
        let temp_dir = TempDir::new().unwrap();

        // Create the actual git directory (like .git/worktrees/branch)
        let actual_git_dir = temp_dir.path().join("actual_git");
        fs::create_dir(&actual_git_dir).unwrap();
        fs::create_dir(actual_git_dir.join("reftable")).unwrap();

        // Create a gitfile (like worktree/.git) pointing to actual git dir
        let worktree_dir = temp_dir.path().join("worktree");
        fs::create_dir(&worktree_dir).unwrap();
        let gitfile_path = worktree_dir.join(".git");
        fs::write(
            &gitfile_path,
            format!("gitdir: {}", actual_git_dir.display()),
        )
        .unwrap();

        // Should detect reftable through the gitfile
        assert!(is_reftable_repo(&gitfile_path));
    }

    #[test]
    fn test_worktree_commondir_reftable() {
        // Simulate a worktree where the resolved git dir (.git/worktrees/<name>)
        // has a commondir file pointing to the parent .git/ which has reftable/
        let temp_dir = TempDir::new().unwrap();

        // Create the main .git directory with reftable/
        let main_git_dir = temp_dir.path().join(".git");
        fs::create_dir(&main_git_dir).unwrap();
        fs::create_dir(main_git_dir.join("reftable")).unwrap();

        // Create worktree git dir at .git/worktrees/my-branch
        let worktree_git_dir = main_git_dir.join("worktrees").join("my-branch");
        fs::create_dir_all(&worktree_git_dir).unwrap();

        // commondir points back to the parent .git/ (relative path, as git does)
        fs::write(worktree_git_dir.join("commondir"), "../..\n").unwrap();
        fs::write(
            worktree_git_dir.join("HEAD"),
            "ref: refs/heads/my-branch\n",
        )
        .unwrap();

        // The worktree git dir itself has no reftable/, but commondir leads to one
        assert!(is_reftable_repo(&worktree_git_dir));
    }

    #[test]
    fn test_worktree_commondir_non_reftable() {
        // Same structure but the parent .git/ does not have reftable/
        let temp_dir = TempDir::new().unwrap();

        let main_git_dir = temp_dir.path().join(".git");
        fs::create_dir(&main_git_dir).unwrap();
        fs::create_dir(main_git_dir.join("refs")).unwrap();

        let worktree_git_dir = main_git_dir.join("worktrees").join("my-branch");
        fs::create_dir_all(&worktree_git_dir).unwrap();
        fs::write(worktree_git_dir.join("commondir"), "../..\n").unwrap();
        fs::write(
            worktree_git_dir.join("HEAD"),
            "ref: refs/heads/my-branch\n",
        )
        .unwrap();

        assert!(!is_reftable_repo(&worktree_git_dir));
    }

    #[test]
    fn test_gitfile_worktree_non_reftable() {
        let temp_dir = TempDir::new().unwrap();

        // Create the actual git directory without reftable
        let actual_git_dir = temp_dir.path().join("actual_git");
        fs::create_dir(&actual_git_dir).unwrap();
        fs::write(actual_git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir(actual_git_dir.join("refs")).unwrap();

        // Create a gitfile pointing to actual git dir
        let worktree_dir = temp_dir.path().join("worktree");
        fs::create_dir(&worktree_dir).unwrap();
        let gitfile_path = worktree_dir.join(".git");
        fs::write(
            &gitfile_path,
            format!("gitdir: {}", actual_git_dir.display()),
        )
        .unwrap();

        // Should NOT detect reftable
        assert!(!is_reftable_repo(&gitfile_path));
    }
}
