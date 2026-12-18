use crate::error::{Result, XCleanerError};
use crate::models::CleanAction;
use crate::safety::validate_safe_target;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn current_uid() -> u32 {
    unsafe { libc::geteuid() }
}

pub fn is_owned_by_current_user(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.uid() == current_uid())
        .unwrap_or(false)
}

/// Approved directories where opt-in root-owned log truncation is permitted.
pub fn approved_privileged_log_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/Library/Logs"),
        PathBuf::from("/opt/homebrew/var/log"),
    ];
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Library/Application Support/Herd/Log"));
        roots.push(home.join("Library/Application Support/Herd/bin"));
        roots.push(home.join("Library/Logs"));
    }
    roots
}

/// Strictly validates a list of candidate paths for privileged `truncate -s 0`.
/// Rejects symlinks, directories, non-.log/.err files, and any path outside approved log roots.
pub fn validate_privileged_truncate_paths(
    paths: &[PathBuf],
    whitelist: &[PathBuf],
    approved_roots: &[PathBuf],
) -> Result<Vec<PathBuf>> {
    if paths.is_empty() {
        return Err(XCleanerError::PrivilegedRejected(
            "No target files provided".into(),
        ));
    }

    let canonical_roots: Vec<PathBuf> = approved_roots
        .iter()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        .collect();

    let mut validated = Vec::with_capacity(paths.len());

    for p in paths {
        let meta = std::fs::symlink_metadata(p).map_err(|_| {
            XCleanerError::PrivilegedRejected(format!("Path does not exist: {}", p.display()))
        })?;

        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(XCleanerError::PrivilegedRejected(format!(
                "Only regular non-symlink log files may be truncated with admin privileges: {}",
                p.display()
            )));
        }

        let ext_ok = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("log") || e.eq_ignore_ascii_case("err"));
        if !ext_ok {
            return Err(XCleanerError::PrivilegedRejected(format!(
                "Privileged truncate strictly requires .log or .err extension: {}",
                p.display()
            )));
        }

        let canonical = validate_safe_target(p, CleanAction::PrivilegedTruncate, None, whitelist)?;

        let in_approved_root = canonical_roots
            .iter()
            .any(|root| canonical.starts_with(root));
        if !in_approved_root {
            return Err(XCleanerError::PrivilegedRejected(format!(
                "Path is outside approved privileged log roots: {}",
                canonical.display()
            )));
        }

        validated.push(canonical);
    }

    Ok(validated)
}

/// Builds a strictly shell-escaped `truncate -s 0 -- ...` command for verified paths.
pub fn build_privileged_truncate_command(validated_paths: &[PathBuf]) -> Result<String> {
    if validated_paths.is_empty() {
        return Err(XCleanerError::PrivilegedRejected(
            "Empty privileged path list".into(),
        ));
    }

    let mut cmd = String::from("/usr/bin/truncate -s 0 --");
    for p in validated_paths {
        let s = p.to_str().ok_or_else(|| {
            XCleanerError::PrivilegedRejected(format!("Non-UTF8 path: {}", p.display()))
        })?;
        // Single-quote shell escaping: replace ' with '\''
        let escaped = s.replace('\'', "'\\''");
        cmd.push_str(" '");
        cmd.push_str(&escaped);
        cmd.push('\'');
    }
    Ok(cmd)
}

/// Executes `truncate -s 0` on validated root-owned log files via macOS native Administrator prompt.
pub fn execute_privileged_truncate(paths: &[PathBuf], whitelist: &[PathBuf]) -> Result<()> {
    let roots = approved_privileged_log_roots();
    let validated = validate_privileged_truncate_paths(paths, whitelist, &roots)?;
    let shell_cmd = build_privileged_truncate_command(&validated)?;

    // Escape double quotes and backslashes for AppleScript string literal.
    let applescript_escaped = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "do shell script \"{applescript_escaped}\" with prompt \"xCleaner membutuhkan izin Administrator untuk mengosongkan (truncate) file log milik root secara aman.\" with administrator privileges"
    );

    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(&script)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(XCleanerError::PrivilegedRejected(if stderr.is_empty() {
            "Administrator authorization was cancelled or failed".into()
        } else {
            stderr
        }));
    }

    Ok(())
}
