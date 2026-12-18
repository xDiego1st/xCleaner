pub mod audit_log;

use crate::disk::{get_disk_status, path_usage};
use crate::error::{Result, XCleanerError};
use crate::models::{
    AppConfig, CandidateItem, CleanAction, CleanItemResult, CleanProgressEvent, CleanSummary,
    HistoryEntry,
};
use crate::safety::git_guard::is_git_tracked;
use crate::safety::privilege::{
    approved_privileged_log_roots, execute_privileged_truncate, validate_privileged_truncate_paths,
};
use crate::safety::validate_safe_target;
use crate::scanners::macos_system::find_brew_binary;
use chrono::Utc;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use uuid::Uuid;

pub fn execute_cleanup<F>(
    candidates: &[CandidateItem],
    config: &AppConfig,
    dry_run: bool,
    allow_privileged: bool,
    source: &str,
    mut on_progress: F,
) -> CleanSummary
where
    F: FnMut(CleanProgressEvent),
{
    let started = Instant::now();
    let disk_before = get_disk_status();
    let total = candidates.len();

    let mut results = Vec::with_capacity(total);
    let mut freed_logical = 0u64;
    let mut freed_physical = 0u64;
    let mut cleaned_count = 0usize;
    let mut skipped_count = 0usize;
    let mut failed_count = 0usize;
    let mut categories_touched: BTreeSet<String> = BTreeSet::new();

    // Separate privileged items so all root log truncates happen in ONE macOS Admin prompt!
    let mut privileged_batch: Vec<&CandidateItem> = Vec::new();

    for (idx, item) in candidates.iter().enumerate() {
        on_progress(CleanProgressEvent {
            current_item: item.display_name.clone(),
            completed: idx + 1,
            total,
            freed_bytes_so_far: freed_logical,
        });

        if item.action == CleanAction::ReportOnly {
            skipped_count += 1;
            results.push(CleanItemResult {
                id: item.id.clone(),
                path: item.path.clone(),
                action: item.action,
                success: true,
                skipped: true,
                freed_logical_bytes: 0,
                freed_physical_bytes: 0,
                message: "Laporan informasi (tidak dimodifikasi)".into(),
            });
            continue;
        }

        if item.action == CleanAction::PrivilegedTruncate {
            if !allow_privileged {
                skipped_count += 1;
                results.push(CleanItemResult {
                    id: item.id.clone(),
                    path: item.path.clone(),
                    action: item.action,
                    success: true,
                    skipped: true,
                    freed_logical_bytes: 0,
                    freed_physical_bytes: 0,
                    message: "Dilewati (izin Administrator tidak diaktifkan)".into(),
                });
            } else {
                privileged_batch.push(item);
            }
            continue;
        }

        let res = execute_single_item(item, &config.whitelist_paths, dry_run);
        if res.skipped {
            skipped_count += 1;
        } else if res.success {
            cleaned_count += 1;
            freed_logical = freed_logical.saturating_add(res.freed_logical_bytes);
            freed_physical = freed_physical.saturating_add(res.freed_physical_bytes);
            categories_touched.insert(item.category.label().to_string());
        } else {
            failed_count += 1;
        }
        results.push(res);
    }

    // Handle batched privileged truncate items in a single macOS Admin authentication dialog.
    if !privileged_batch.is_empty() {
        let paths: Vec<PathBuf> = privileged_batch.iter().map(|i| i.path.clone()).collect();
        let roots = approved_privileged_log_roots();

        if dry_run {
            let validation = validate_privileged_truncate_paths(&paths, &config.whitelist_paths, &roots);
            for item in privileged_batch {
                match &validation {
                    Ok(_) => {
                        cleaned_count += 1;
                        freed_logical = freed_logical.saturating_add(item.logical_bytes);
                        freed_physical = freed_physical.saturating_add(item.physical_bytes);
                        results.push(CleanItemResult {
                            id: item.id.clone(),
                            path: item.path.clone(),
                            action: item.action,
                            success: true,
                            skipped: false,
                            freed_logical_bytes: item.logical_bytes,
                            freed_physical_bytes: item.physical_bytes,
                            message: "[DRY RUN] Terverifikasi aman untuk truncate via izin Admin".into(),
                        });
                    }
                    Err(err) => {
                        failed_count += 1;
                        results.push(CleanItemResult {
                            id: item.id.clone(),
                            path: item.path.clone(),
                            action: item.action,
                            success: false,
                            skipped: false,
                            freed_logical_bytes: 0,
                            freed_physical_bytes: 0,
                            message: err.to_string(),
                        });
                    }
                }
            }
        } else {
            match execute_privileged_truncate(&paths, &config.whitelist_paths) {
                Ok(()) => {
                    for item in privileged_batch {
                        cleaned_count += 1;
                        freed_logical = freed_logical.saturating_add(item.logical_bytes);
                        freed_physical = freed_physical.saturating_add(item.physical_bytes);
                        categories_touched.insert(item.category.label().to_string());
                        results.push(CleanItemResult {
                            id: item.id.clone(),
                            path: item.path.clone(),
                            action: item.action,
                            success: true,
                            skipped: false,
                            freed_logical_bytes: item.logical_bytes,
                            freed_physical_bytes: item.physical_bytes,
                            message: "Berhasil di-truncate dengan izin Administrator".into(),
                        });
                    }
                }
                Err(err) => {
                    for item in privileged_batch {
                        failed_count += 1;
                        results.push(CleanItemResult {
                            id: item.id.clone(),
                            path: item.path.clone(),
                            action: item.action,
                            success: false,
                            skipped: false,
                            freed_logical_bytes: 0,
                            freed_physical_bytes: 0,
                            message: err.to_string(),
                        });
                    }
                }
            }
        }
    }

    let disk_after = get_disk_status();
    let apfs_delta = (disk_after.available_bytes as i64) - (disk_before.available_bytes as i64);

    let summary = CleanSummary {
        dry_run,
        executed_at: Utc::now().timestamp(),
        duration_ms: started.elapsed().as_millis() as u64,
        disk_before,
        disk_after,
        total_freed_logical_bytes: freed_logical,
        total_freed_physical_bytes: freed_physical,
        apfs_available_delta_bytes: apfs_delta,
        cleaned_count,
        skipped_count,
        failed_count,
        results,
    };

    if !dry_run && cleaned_count > 0 {
        let entry = HistoryEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: summary.executed_at,
            source: source.to_string(),
            dry_run: false,
            cleaned_count,
            failed_count,
            freed_logical_bytes: freed_logical,
            freed_physical_bytes: freed_physical,
            apfs_available_delta_bytes: apfs_delta,
            categories: categories_touched.into_iter().collect(),
        };
        let _ = audit_log::append_history(&entry);
    }

    summary
}

fn execute_single_item(
    item: &CandidateItem,
    whitelist: &[PathBuf],
    dry_run: bool,
) -> CleanItemResult {
    if item.action == CleanAction::BrewCleanup {
        return execute_brew_cleanup(item, dry_run);
    }

    // Re-validate safety on every single item right before executing!
    let canonical = match validate_safe_target(&item.path, item.action, None, whitelist) {
        Ok(c) => c,
        Err(err) => {
            return CleanItemResult {
                id: item.id.clone(),
                path: item.path.clone(),
                action: item.action,
                success: false,
                skipped: true,
                freed_logical_bytes: 0,
                freed_physical_bytes: 0,
                message: err.to_string(),
            };
        }
    };

    // Git guard for single-file deletion inside repositories.
    if item.action == CleanAction::DeleteFile && is_git_tracked(&canonical) {
        return CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: true,
            skipped: true,
            freed_logical_bytes: 0,
            freed_physical_bytes: 0,
            message: "Dilewati oleh Git Guard (file terdaftar di Git)".into(),
        };
    }

    if dry_run {
        return CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: true,
            skipped: false,
            freed_logical_bytes: item.logical_bytes,
            freed_physical_bytes: item.physical_bytes,
            message: format!("[DRY RUN] Siap menjalankan {:?}", item.action),
        };
    }

    let op_result: Result<(u64, u64)> = (|| match item.action {
        CleanAction::TruncateInPlace => truncate_file_in_place(&canonical),
        CleanAction::DeleteFile => {
            let (l, p, _) = path_usage(&canonical);
            fs::remove_file(&canonical)?;
            Ok((l, p))
        }
        CleanAction::DeleteDir => {
            let (l, p, _) = path_usage(&canonical);
            fs::remove_dir_all(&canonical)?;
            Ok((l, p))
        }
        CleanAction::CleanDirContents => {
            clean_dir_contents(&canonical, item.target_extensions.as_deref(), whitelist)
        }
        CleanAction::MoveToTrash => {
            let (l, p, _) = path_usage(&canonical);
            trash::delete(&canonical).map_err(|e| XCleanerError::Trash(e.to_string()))?;
            Ok((l, p))
        }
        CleanAction::BrewCleanup | CleanAction::PrivilegedTruncate | CleanAction::ReportOnly => {
            unreachable!()
        }
    })();

    match op_result {
        Ok((fl, fp)) => CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: true,
            skipped: false,
            freed_logical_bytes: fl,
            freed_physical_bytes: fp,
            message: "Berhasil dibersihkan".into(),
        },
        Err(err) => CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: false,
            skipped: false,
            freed_logical_bytes: 0,
            freed_physical_bytes: 0,
            message: err.to_string(),
        },
    }
}

/// Truncates a regular file to 0 bytes in-place, preserving its inode, mode bits, and ownership.
pub fn truncate_file_in_place(path: &Path) -> Result<(u64, u64)> {
    let (logical, physical, _) = path_usage(path);
    let file = OpenOptions::new().write(true).open(path)?;
    file.set_len(0)?;
    Ok((logical, physical))
}

/// Validates a path against the immutable safety guard & user whitelist before moving to macOS Trash.
pub fn move_to_trash_safely(path: &Path, whitelist: &[PathBuf]) -> Result<PathBuf> {
    let canonical = validate_safe_target(path, CleanAction::MoveToTrash, None, whitelist)?;
    trash::delete(&canonical).map_err(|e| XCleanerError::Trash(e.to_string()))?;
    Ok(canonical)
}

/// Removes children of `dir` matching optional `extensions`, always preserving `dir` itself
/// and dotfiles such as `.gitignore`.
pub fn clean_dir_contents(
    dir: &Path,
    extensions: Option<&[String]>,
    whitelist: &[PathBuf],
) -> Result<(u64, u64)> {
    let mut freed_l = 0u64;
    let mut freed_p = 0u64;

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let child = entry.path();
        let fname = entry.file_name().to_string_lossy().into_owned();

        // Always preserve dotfiles (.gitignore, .DS_Store, .keep, etc.)
        if fname.starts_with('.') {
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&child) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }

        if let Some(exts) = extensions {
            if !meta.is_file() {
                continue;
            }
            let matched = child
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| exts.iter().any(|allowed| allowed.eq_ignore_ascii_case(e)));
            if !matched {
                continue;
            }
        }

        let action = if meta.is_dir() {
            CleanAction::DeleteDir
        } else {
            CleanAction::DeleteFile
        };

        if validate_safe_target(&child, action, Some(dir), whitelist).is_err() {
            continue;
        }

        let (l, p, _) = path_usage(&child);
        if meta.is_dir() {
            fs::remove_dir_all(&child)?;
        } else {
            fs::remove_file(&child)?;
        }
        freed_l = freed_l.saturating_add(l);
        freed_p = freed_p.saturating_add(p);
    }

    Ok((freed_l, freed_p))
}

fn execute_brew_cleanup(item: &CandidateItem, dry_run: bool) -> CleanItemResult {
    let Some(brew_bin) = find_brew_binary() else {
        return CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: false,
            skipped: true,
            freed_logical_bytes: 0,
            freed_physical_bytes: 0,
            message: "Binary Homebrew tidak ditemukan".into(),
        };
    };

    if dry_run {
        return CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: true,
            skipped: false,
            freed_logical_bytes: item.logical_bytes,
            freed_physical_bytes: item.physical_bytes,
            message: "[DRY RUN] Siap menjalankan `brew cleanup --prune=all`".into(),
        };
    }

    match Command::new(brew_bin)
        .args(["cleanup", "--prune=all"])
        .output()
    {
        Ok(out) if out.status.success() => CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: true,
            skipped: false,
            freed_logical_bytes: item.logical_bytes,
            freed_physical_bytes: item.physical_bytes,
            message: "Homebrew cleanup selesai".into(),
        },
        Ok(out) => CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: false,
            skipped: false,
            freed_logical_bytes: 0,
            freed_physical_bytes: 0,
            message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        },
        Err(err) => CleanItemResult {
            id: item.id.clone(),
            path: item.path.clone(),
            action: item.action,
            success: false,
            skipped: false,
            freed_logical_bytes: 0,
            freed_physical_bytes: 0,
            message: err.to_string(),
        },
    }
}
