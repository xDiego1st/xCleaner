use crate::models::DiskStatus;
use std::ffi::CString;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use walkdir::WalkDir;

/// Returns actual APFS physical bytes occupied on disk (st_blocks * 512).
pub fn physical_size(meta: &Metadata) -> u64 {
    meta.blocks().saturating_mul(512)
}

/// Computes `(logical_bytes, physical_bytes, file_count)` for a file or directory,
/// skipping symlinks so we never double-count or traverse outside.
pub fn path_usage(path: &Path) -> (u64, u64, u64) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, 0, 0);
    };
    if meta.file_type().is_symlink() {
        return (0, 0, 0);
    }
    if meta.is_file() {
        return (meta.len(), physical_size(&meta), 1);
    }

    let mut logical = 0u64;
    let mut physical = 0u64;
    let mut count = 0u64;

    for entry in WalkDir::new(path).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_file() {
            if let Ok(m) = entry.metadata() {
                logical = logical.saturating_add(m.len());
                physical = physical.saturating_add(physical_size(&m));
                count = count.saturating_add(1);
            }
        }
    }

    (logical, physical, count)
}

pub fn list_local_snapshots() -> Vec<String> {
    let output = Command::new("tmutil")
        .args(["listlocalsnapshots", "/"])
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("com.apple.TimeMachine."))
        .map(ToOwned::to_owned)
        .collect()
}

pub fn get_disk_status() -> DiskStatus {
    let mount = if Path::new("/System/Volumes/Data").exists() {
        "/System/Volumes/Data"
    } else {
        "/"
    };

    let (total_bytes, used_bytes, available_bytes) = statvfs_bytes(mount).unwrap_or((0, 0, 0));
    let capacity_percent = if total_bytes > 0 {
        let used_plus_avail = used_bytes.saturating_add(available_bytes);
        if used_plus_avail > 0 {
            ((used_bytes as f64) / (used_plus_avail as f64) * 100.0 * 10.0).round() / 10.0
        } else {
            ((used_bytes as f64) / (total_bytes as f64) * 100.0 * 10.0).round() / 10.0
        }
    } else {
        0.0
    };

    DiskStatus {
        mount_point: mount.to_string(),
        total_bytes,
        used_bytes,
        available_bytes,
        capacity_percent,
        local_snapshots: list_local_snapshots(),
    }
}

/// Fast APFS available bytes without spawning `tmutil` (used by 60s Menu Bar polling).
pub fn get_available_bytes_fast() -> u64 {
    let mount = if Path::new("/System/Volumes/Data").exists() {
        "/System/Volumes/Data"
    } else {
        "/"
    };
    statvfs_bytes(mount).map(|(_, _, avail)| avail).unwrap_or(0)
}

fn statvfs_bytes(path: &str) -> Option<(u64, u64, u64)> {
    let c_path = CString::new(path).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }

    let frsize = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    let total = (stat.f_blocks as u64).saturating_mul(frsize);
    let avail = (stat.f_bavail as u64).saturating_mul(frsize);
    let free = (stat.f_bfree as u64).saturating_mul(frsize);
    let used = total.saturating_sub(free);

    Some((total, used, avail))
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut unit_idx = 0;
    while val >= 1024.0 && unit_idx < UNITS.len() - 1 {
        val /= 1024.0;
        unit_idx += 1;
    }
    if unit_idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[unit_idx])
    }
}

pub fn format_bytes_short(bytes: u64) -> String {
    let gib = (bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    if gib >= 1.0 {
        format!("{gib:.1} GB")
    } else {
        let mib = (bytes as f64) / (1024.0 * 1024.0);
        format!("{mib:.0} MB")
    }
}
