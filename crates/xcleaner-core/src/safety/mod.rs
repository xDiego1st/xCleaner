pub mod git_guard;
pub mod open_files;
pub mod privilege;

use crate::error::{Result, XCleanerError};
use crate::models::CleanAction;
use std::path::{Component, Path, PathBuf};

const SYSTEM_DENY_PREFIXES: &[&str] = &[
    "/System",
    "/usr",
    "/bin",
    "/sbin",
    "/Applications",
    "/private/etc",
    "/Library/Keychains",
    "/Library/Preferences",
    "/Library/PrivilegedHelperTools",
];

const PROTECTED_EXTENSIONS: &[&str] = &[
    "sqlite",
    "sqlite3",
    "sqlite-wal",
    "sqlite-shm",
    "db",
    "pem",
    "key",
    "crt",
    "csr",
    "p12",
    "pfx",
    "keystore",
    "jks",
];

const PROTECTED_FILENAMES: &[&str] = &[
    ".env",
    ".gitignore",
    ".gitattributes",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    "known_hosts",
    "authorized_keys",
    "config.json",
    "composer.json",
    "composer.lock",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "artisan",
    "HerdCoreData.sqlite",
];

/// Validates that a target path is safe to operate on under `action`.
/// Runs immutable hardcoded denylist, symlink escape checks, and user whitelist checks.
pub fn validate_safe_target(
    path: &Path,
    action: CleanAction,
    allowed_root: Option<&Path>,
    whitelist: &[PathBuf],
) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Target path must be absolute".into(),
        });
    }

    if path == Path::new("/") {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Cannot target filesystem root".into(),
        });
    }

    if let Some(home) = dirs::home_dir() {
        if path == home {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: "Cannot target home directory root".into(),
            });
        }
    }

    // Never mutate symlinks themselves.
    let meta = std::fs::symlink_metadata(path).map_err(|_| XCleanerError::SafetyViolation {
        path: path.to_path_buf(),
        reason: "Target path does not exist or cannot be inspected".into(),
    })?;

    if meta.file_type().is_symlink() {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Refusing to modify or delete a symlink".into(),
        });
    }

    // Check raw path before canonicalizing too.
    check_denylist(path, action)?;

    let canonical = std::fs::canonicalize(path)?;
    check_denylist(&canonical, action)?;

    // Symlink escape guard: ensure canonical path remains inside allowed_root.
    if let Some(root) = allowed_root {
        let canonical_root = std::fs::canonicalize(root)?;
        if !canonical.starts_with(&canonical_root) {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!(
                    "Symlink escape detected: resolved outside allowed root {}",
                    canonical_root.display()
                ),
            });
        }
    }

    // User whitelist guard.
    for wl in whitelist {
        let wl_cmp = std::fs::canonicalize(wl).unwrap_or_else(|_| wl.clone());
        if canonical == wl_cmp || canonical.starts_with(&wl_cmp) || path.starts_with(wl) {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!("Protected by user whitelist ({})", wl.display()),
            });
        }
    }

    Ok(canonical)
}

pub fn is_whitelisted(path: &Path, whitelist: &[PathBuf]) -> bool {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    whitelist.iter().any(|wl| {
        let wl_cmp = std::fs::canonicalize(wl).unwrap_or_else(|_| wl.clone());
        canonical == wl_cmp || canonical.starts_with(&wl_cmp) || path.starts_with(wl)
    })
}

fn check_denylist(path: &Path, action: CleanAction) -> Result<()> {
    let path_str = path.to_string_lossy();

    for prefix in SYSTEM_DENY_PREFIXES {
        if path == Path::new(prefix) || path.starts_with(prefix) {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!("Protected macOS system path ({prefix})"),
            });
        }
    }

    if let Some(home) = dirs::home_dir() {
        let protected_home_dirs = [
            home.join(".ssh"),
            home.join(".gnupg"),
            home.join(".aws"),
            home.join(".kube"),
            home.join("Library/Keychains"),
            home.join("Library/Application Support/Herd/config"),
            home.join("Library/Application Support/Herd/bin"),
            home.join("Library/Application Support/Herd/HerdCoreData.sqlite"),
            home.join(".gemini/antigravity/conversations"),
            home.join(".gemini/antigravity/brain"),
        ];

        for pdir in &protected_home_dirs {
            // Allow privileged truncate of Herd/bin/access.log ONLY when explicitly PrivilegedTruncate
            if action == CleanAction::PrivilegedTruncate
                && path == home.join("Library/Application Support/Herd/bin/access.log")
            {
                continue;
            }
            if path == pdir || path.starts_with(pdir) {
                return Err(XCleanerError::SafetyViolation {
                    path: path.to_path_buf(),
                    reason: format!("Protected directory ({})", pdir.display()),
                });
            }
        }
    }

    // Protect database data directories (only allow truncate of explicit *.err / *.log files).
    let is_truncate = matches!(
        action,
        CleanAction::TruncateInPlace | CleanAction::PrivilegedTruncate
    );
    let in_db_data_dir = path_str.contains("/opt/homebrew/var/postgresql")
        || path_str.contains("/opt/homebrew/var/mysql")
        || path_str.contains("com.tinyapp.DBngin/Engines/");
    if in_db_data_dir {
        let is_err_or_log = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("err") || ext.eq_ignore_ascii_case("log"));
        if !(is_truncate && is_err_or_log) {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: "Protected database engine data directory".into(),
            });
        }
    }

    // Check individual path components for forbidden directory names.
    let components: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    if components.iter().any(|c| c == ".git") {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Refusing to modify or delete .git internals".into(),
        });
    }

    if components.iter().any(|c| c == "vendor") {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Refusing to modify or delete PHP vendor directory".into(),
        });
    }

    // Protect Laravel storage/app and storage/framework as a whole.
    for window in components.windows(2) {
        if window[0] == "storage" && (window[1] == "app" || window[1] == "framework") {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!("Protected Laravel directory (storage/{})", window[1]),
            });
        }
    }

    // Never allow DeleteDir directly on `storage/logs` itself (preserve directory & .gitignore).
    if action == CleanAction::DeleteDir && path.ends_with("storage/logs") {
        return Err(XCleanerError::SafetyViolation {
            path: path.to_path_buf(),
            reason: "Must preserve storage/logs directory structure and .gitignore".into(),
        });
    }

    // Protect sensitive filenames & extensions.
    if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
        if PROTECTED_FILENAMES.contains(&fname) || fname.starts_with(".env.") {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!("Protected filename ({fname})"),
            });
        }
    }

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if PROTECTED_EXTENSIONS.contains(&lower.as_str()) {
            return Err(XCleanerError::SafetyViolation {
                path: path.to_path_buf(),
                reason: format!("Protected file extension (.{lower})"),
            });
        }
    }

    Ok(())
}
