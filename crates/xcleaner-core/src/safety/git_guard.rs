use std::path::{Path, PathBuf};
use std::process::Command;

/// Walks upward to locate the enclosing Git repository root, if any.
pub fn find_git_root(path: &Path) -> Option<PathBuf> {
    let mut cur = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    };

    while let Some(dir) = cur {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Returns `true` if `path` is currently tracked by Git in its enclosing repository.
pub fn is_git_tracked(path: &Path) -> bool {
    let Some(repo_root) = find_git_root(path) else {
        return false;
    };
    let Ok(rel) = path.strip_prefix(&repo_root) else {
        return false;
    };

    let output = Command::new("git")
        .arg("-C")
        .arg(&repo_root)
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(rel)
        .output();

    matches!(output, Ok(out) if out.status.success())
}
