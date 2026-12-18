use crate::config::{config_dir, history_file_path};
use crate::error::Result;
use crate::models::HistoryEntry;
use std::fs::{self, OpenOptions};
use std::io::Write;

const MAX_HISTORY_BYTES: u64 = 2 * 1024 * 1024; // 2 MB self-bounded cap
const KEEP_RECENT_ENTRIES: usize = 300;

pub fn append_history(entry: &HistoryEntry) -> Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let path = history_file_path();

    // Auto-rotate/trim if history file ever approaches cap (xCleaner never bloats disk!).
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= MAX_HISTORY_BYTES {
            let mut entries = load_history(KEEP_RECENT_ENTRIES);
            entries.reverse(); // chronological
            let mut trimmed = String::new();
            for e in entries {
                if let Ok(line) = serde_json::to_string(&e) {
                    trimmed.push_str(&line);
                    trimmed.push('\n');
                }
            }
            let _ = fs::write(&path, trimmed);
        }
    }

    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    let line = serde_json::to_string(entry)?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// Returns newest-first history entries up to `limit`.
pub fn load_history(limit: usize) -> Vec<HistoryEntry> {
    let path = history_file_path();
    let Ok(content) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut entries: Vec<HistoryEntry> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<HistoryEntry>(l).ok())
        .collect();
    entries.reverse();
    entries.truncate(limit);
    entries
}

pub fn total_lifetime_recovered_bytes() -> u64 {
    load_history(10_000)
        .into_iter()
        .filter(|e| !e.dry_run)
        .map(|e| e.freed_logical_bytes)
        .sum()
}
