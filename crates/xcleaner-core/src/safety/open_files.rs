use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFileStatus {
    NotOpen,
    OpenAppendSafe,
    OpenUnsafe,
}

/// Captures a snapshot of currently running process command lines once per scan.
pub fn snapshot_running_processes() -> Vec<String> {
    let output = Command::new("ps").args(["-axo", "args="]).output();
    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub fn any_process_matches(processes: &[String], needles: &[&str]) -> bool {
    processes.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        needles
            .iter()
            .any(|needle| lower.contains(&needle.to_ascii_lowercase()))
    })
}

/// Checks whether a specific file is held open by any running process and whether
/// all open write descriptors use `O_APPEND` (`AP` flag in `lsof +fg`).
pub fn check_open_file_status(path: &Path) -> OpenFileStatus {
    let output = Command::new("lsof")
        .arg("+fg")
        .arg("--")
        .arg(path)
        .output();

    let Ok(out) = output else {
        return OpenFileStatus::NotOpen;
    };

    // lsof exits non-zero (1) when no process has the file open.
    if !out.status.success() {
        return OpenFileStatus::NotOpen;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut saw_open_entry = false;
    let mut all_append = true;

    for line in stdout.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        saw_open_entry = true;
        // Columns in `lsof +fg`: COMMAND PID USER FD TYPE FILE-FLAG ...
        let flags = cols[5];
        let has_ap = flags
            .split([',', ';'])
            .any(|token| token == "AP");
        if !has_ap {
            all_append = false;
        }
    }

    if !saw_open_entry {
        OpenFileStatus::NotOpen
    } else if all_append {
        OpenFileStatus::OpenAppendSafe
    } else {
        OpenFileStatus::OpenUnsafe
    }
}

/// Checks if ANY file under a directory is currently held open by a process (`lsof +D`).
pub fn is_dir_in_use(dir: &Path) -> bool {
    let output = Command::new("lsof")
        .arg("+D")
        .arg(dir)
        .output();
    match output {
        Ok(out) => out.status.success() && out.stdout.lines_count() > 1,
        Err(_) => false,
    }
}

trait ByteLinesCount {
    fn lines_count(&self) -> usize;
}

impl ByteLinesCount for Vec<u8> {
    fn lines_count(&self) -> usize {
        self.iter().filter(|&&b| b == b'\n').count()
    }
}
