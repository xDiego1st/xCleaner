use crate::disk::physical_size;
use crate::models::{LargeFileEntry, SpaceLensReport, SpaceNode};
use chrono::Utc;
use rayon::prelude::*;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

const LARGE_FILE_THRESHOLD_BYTES: u64 = 50 * 1024 * 1024; // 50 MB
const MAX_LARGE_FILES: usize = 50;
const MAX_CHILDREN_PER_NODE: usize = 25;

/// Parallel APFS physical storage analyzer (`st_blocks * 512`) for visual drill-down.
pub fn scan_space_lens(root_path: &Path, max_depth: usize) -> SpaceLensReport {
    let started = Instant::now();
    let root = if root_path.exists() {
        root_path.to_path_buf()
    } else {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
    };

    let mut top_entries: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for entry in rd.flatten() {
            top_entries.push(entry.path());
        }
    }

    // Fan out across top-level entries in parallel with Rayon.
    let scanned_children: Vec<(SpaceNode, Vec<LargeFileEntry>)> = top_entries
        .into_par_iter()
        .filter_map(|p| scan_node(&p, max_depth.saturating_sub(1)))
        .collect();

    let mut children = Vec::with_capacity(scanned_children.len());
    let mut large_files = Vec::new();
    let mut total_phys = 0u64;
    let mut total_log = 0u64;
    let mut total_files = 0u64;

    for (node, mut lf) in scanned_children {
        total_phys = total_phys.saturating_add(node.physical_bytes);
        total_log = total_log.saturating_add(node.logical_bytes);
        total_files = total_files.saturating_add(node.file_count);
        children.push(node);
        large_files.append(&mut lf);
    }

    children.sort_by_key(|a| std::cmp::Reverse(a.physical_bytes));
    children.truncate(MAX_CHILDREN_PER_NODE);

    large_files.sort_by_key(|a| std::cmp::Reverse(a.physical_bytes));
    large_files.truncate(MAX_LARGE_FILES);

    let root_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| root.to_string_lossy().into_owned());

    let tree = SpaceNode {
        name: root_name,
        path: root.clone(),
        is_dir: true,
        physical_bytes: total_phys,
        logical_bytes: total_log,
        file_count: total_files,
        children,
    };

    SpaceLensReport {
        root_path: root,
        scanned_at: Utc::now().timestamp(),
        duration_ms: started.elapsed().as_millis() as u64,
        total_physical_bytes: total_phys,
        total_logical_bytes: total_log,
        tree,
        large_files,
    }
}

fn scan_node(path: &Path, remaining_depth: usize) -> Option<(SpaceNode, Vec<LargeFileEntry>)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    if meta.is_file() {
        let phys = physical_size(&meta);
        let log = meta.len();
        let mut lf = Vec::new();
        if phys >= LARGE_FILE_THRESHOLD_BYTES {
            lf.push(LargeFileEntry {
                name: name.clone(),
                path: path.to_path_buf(),
                physical_bytes: phys,
                logical_bytes: log,
                modified_at: Some(meta.mtime()),
            });
        }
        return Some((
            SpaceNode {
                name,
                path: path.to_path_buf(),
                is_dir: false,
                physical_bytes: phys,
                logical_bytes: log,
                file_count: 1,
                children: Vec::new(),
            },
            lf,
        ));
    }

    if remaining_depth == 0 {
        let (log, phys, files, lf) = walk_leaf_dir(path);
        return Some((
            SpaceNode {
                name,
                path: path.to_path_buf(),
                is_dir: true,
                physical_bytes: phys,
                logical_bytes: log,
                file_count: files,
                children: Vec::new(),
            },
            lf,
        ));
    }

    let mut sub_children = Vec::new();
    let mut large_files = Vec::new();
    let mut total_phys = 0u64;
    let mut total_log = 0u64;
    let mut total_files = 0u64;

    if let Ok(rd) = fs::read_dir(path) {
        for entry in rd.flatten() {
            if let Some((child_node, mut child_lf)) = scan_node(&entry.path(), remaining_depth - 1) {
                total_phys = total_phys.saturating_add(child_node.physical_bytes);
                total_log = total_log.saturating_add(child_node.logical_bytes);
                total_files = total_files.saturating_add(child_node.file_count);
                sub_children.push(child_node);
                large_files.append(&mut child_lf);
            }
        }
    }

    sub_children.sort_by_key(|a| std::cmp::Reverse(a.physical_bytes));
    sub_children.truncate(MAX_CHILDREN_PER_NODE);

    Some((
        SpaceNode {
            name,
            path: path.to_path_buf(),
            is_dir: true,
            physical_bytes: total_phys,
            logical_bytes: total_log,
            file_count: total_files,
            children: sub_children,
        },
        large_files,
    ))
}

fn walk_leaf_dir(dir: &Path) -> (u64, u64, u64, Vec<LargeFileEntry>) {
    let mut log = 0u64;
    let mut phys = 0u64;
    let mut count = 0u64;
    let mut large = Vec::new();

    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(m) = entry.metadata() {
            let p = physical_size(&m);
            let l = m.len();
            log = log.saturating_add(l);
            phys = phys.saturating_add(p);
            count += 1;
            if p >= LARGE_FILE_THRESHOLD_BYTES {
                large.push(LargeFileEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    path: entry.path().to_path_buf(),
                    physical_bytes: p,
                    logical_bytes: l,
                    modified_at: Some(m.mtime()),
                });
            }
        }
    }

    (log, phys, count, large)
}
