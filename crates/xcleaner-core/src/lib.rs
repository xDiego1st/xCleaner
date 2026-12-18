pub mod cleaner;
pub mod config;
pub mod disk;
pub mod error;
pub mod models;
pub mod safety;
pub mod scanners;
pub mod scheduler;

pub use config::{add_whitelist_path, load_config, remove_whitelist_path, save_config};
pub use disk::{format_bytes, format_bytes_short, get_available_bytes_fast, get_disk_status};
pub use models::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleaner::{clean_dir_contents, execute_cleanup, truncate_file_in_place};
    use crate::safety::git_guard::is_git_tracked;
    use crate::safety::privilege::{
        build_privileged_truncate_command, validate_privileged_truncate_paths,
    };
    use crate::safety::validate_safe_target;
    use crate::scanners::app_updaters::scan_sparkle_installations;
    use crate::scanners::laravel::scan_laravel_roots;
    use crate::scheduler::launchd::render_launchd_plist;
    use std::fs;
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    use std::path::PathBuf;
    use std::process::Command;
    use tempfile::tempdir;

    #[test]
    fn test_denylist_blocks_env_ssh_db_vendor_storage_app_herd_config() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        let forbidden_files = [
            root.join(".env"),
            root.join(".env.production"),
            root.join(".gitignore"),
            root.join("database.sqlite"),
            root.join("storage/app/public/upload.pdf"),
            root.join("storage/framework/cache/data"),
            root.join("vendor/laravel/framework/foo.php"),
            root.join(".git/objects/pack/pack.idx"),
            root.join("certs/local.key"),
        ];

        for fp in &forbidden_files {
            if let Some(parent) = fp.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(fp, b"secret-or-important").unwrap();
            let res = validate_safe_target(fp, CleanAction::DeleteFile, None, &[]);
            assert!(
                res.is_err(),
                "Expected safety guard to block forbidden path: {}",
                fp.display()
            );
        }

        // Also block deleting storage/logs directory itself
        let logs_dir = root.join("storage/logs");
        fs::create_dir_all(&logs_dir).unwrap();
        assert!(validate_safe_target(&logs_dir, CleanAction::DeleteDir, None, &[]).is_err());

        // Block system root paths
        assert!(validate_safe_target(Path::new("/System"), CleanAction::DeleteDir, None, &[]).is_err());
    }

    use std::path::Path;

    #[test]
    fn test_symlink_escape_blocked() {
        let tmp = tempdir().unwrap();
        let logs_dir = tmp.path().join("project/storage/logs");
        fs::create_dir_all(&logs_dir).unwrap();

        let outside_secret = tmp.path().join("outside_secret.txt");
        fs::write(&outside_secret, b"do not touch").unwrap();

        let evil_symlink = logs_dir.join("laravel.log");
        symlink(&outside_secret, &evil_symlink).unwrap();

        let res = validate_safe_target(
            &evil_symlink,
            CleanAction::TruncateInPlace,
            Some(&logs_dir),
            &[],
        );
        assert!(res.is_err(), "Symlink directly targeted must be blocked");

        // Also test symlink directory escape
        let linked_subdir = logs_dir.join("sub");
        let outside_dir = tmp.path().join("outside_dir");
        fs::create_dir_all(&outside_dir).unwrap();
        let outside_log = outside_dir.join("app.log");
        fs::write(&outside_log, b"outside").unwrap();
        symlink(&outside_dir, &linked_subdir).unwrap();

        let escaped_file = linked_subdir.join("app.log");
        let res2 = validate_safe_target(
            &escaped_file,
            CleanAction::TruncateInPlace,
            Some(&logs_dir),
            &[],
        );
        assert!(res2.is_err(), "Symlink directory escape must be blocked");
        assert_eq!(fs::read_to_string(&outside_log).unwrap(), "outside");
    }

    #[test]
    fn test_truncate_preserves_inode_and_permissions() {
        let tmp = tempdir().unwrap();
        let log_file = tmp.path().join("laravel.log");
        fs::write(&log_file, vec![b'A'; 4096]).unwrap();
        fs::set_permissions(&log_file, fs::Permissions::from_mode(0o640)).unwrap();

        let meta_before = fs::metadata(&log_file).unwrap();
        let inode_before = meta_before.ino();
        let mode_before = meta_before.mode() & 0o777;

        let (freed_l, _) = truncate_file_in_place(&log_file).unwrap();
        assert_eq!(freed_l, 4096);

        let meta_after = fs::metadata(&log_file).unwrap();
        assert_eq!(meta_after.len(), 0);
        assert_eq!(meta_after.ino(), inode_before, "Inode must be preserved");
        assert_eq!(
            meta_after.mode() & 0o777,
            mode_before,
            "File permissions must be preserved"
        );
    }

    #[test]
    fn test_clean_dir_contents_preserves_gitignore_and_filters_extensions() {
        let tmp = tempdir().unwrap();
        let dbg_dir = tmp.path().join("storage/debugbar");
        fs::create_dir_all(&dbg_dir).unwrap();
        fs::write(dbg_dir.join(".gitignore"), b"*\n!.gitignore\n").unwrap();
        fs::write(dbg_dir.join("req1.json"), b"{\"id\":1}").unwrap();
        fs::write(dbg_dir.join("keep.txt"), b"keep me").unwrap();

        let exts = vec!["json".to_string()];
        let (freed, _) = clean_dir_contents(&dbg_dir, Some(&exts), &[]).unwrap();
        assert!(freed > 0);
        assert!(dbg_dir.join(".gitignore").exists());
        assert!(dbg_dir.join("keep.txt").exists());
        assert!(!dbg_dir.join("req1.json").exists());
    }

    #[test]
    fn test_git_tracked_file_skipped() {
        let tmp = tempdir().unwrap();
        let repo = tmp.path();

        let init = Command::new("git").args(["init", "-q"]).current_dir(repo).status();
        if !matches!(init, Ok(s) if s.success()) {
            return; // skip if git unavailable
        }
        let pw_dir = repo.join(".playwright-mcp");
        fs::create_dir_all(&pw_dir).unwrap();
        let tracked = pw_dir.join("console-2026-11-18.log");
        let untracked = pw_dir.join("console-2026-11-19.log");
        fs::write(&tracked, b"tracked log").unwrap();
        fs::write(&untracked, b"untracked log").unwrap();

        Command::new("git")
            .args(["add", ".playwright-mcp/console-2026-11-18.log"])
            .current_dir(repo)
            .status()
            .unwrap();

        assert!(is_git_tracked(&tracked));
        assert!(!is_git_tracked(&untracked));
    }

    #[test]
    fn test_dry_run_never_mutates_filesystem() {
        let tmp = tempdir().unwrap();
        let proj = tmp.path().join("DemoApp");
        fs::create_dir_all(proj.join("storage/logs")).unwrap();
        fs::create_dir_all(proj.join("storage/debugbar")).unwrap();
        fs::write(proj.join("artisan"), b"#!/usr/bin/env php").unwrap();
        fs::write(proj.join("composer.json"), b"{}").unwrap();
        fs::write(proj.join("storage/logs/.gitignore"), b"*\n").unwrap();
        fs::write(proj.join("storage/logs/laravel.log"), vec![b'X'; 2048]).unwrap();
        fs::write(proj.join("storage/logs/laravel-2025-01-01.log"), vec![b'Y'; 1024]).unwrap();
        fs::write(proj.join("storage/logs/debug_dump.html"), b"<html></html>").unwrap();
        fs::write(proj.join("storage/debugbar/01.json"), b"{\"ok\":true}").unwrap();

        let cfg = AppConfig::default();
        let (candidates, summaries) = scan_laravel_roots(std::slice::from_ref(&proj), &cfg, true);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].ambiguous_file_count, 1);

        let safe_only: Vec<CandidateItem> = candidates
            .into_iter()
            .filter(|c| c.risk == RiskTier::Safe)
            .collect();
        assert_eq!(safe_only.len(), 3); // laravel.log, rotated log, debugbar dir

        let dry = execute_cleanup(&safe_only, &cfg, true, false, "test", |_| {});
        assert!(dry.dry_run);
        assert_eq!(dry.cleaned_count, 3);
        assert!(dry.total_freed_logical_bytes >= 3072);

        // Verify NOTHING was mutated on disk!
        assert_eq!(fs::metadata(proj.join("storage/logs/laravel.log")).unwrap().len(), 2048);
        assert!(proj.join("storage/logs/laravel-2025-01-01.log").exists());
        assert!(proj.join("storage/debugbar/01.json").exists());
        assert!(proj.join("storage/logs/debug_dump.html").exists());
    }

    #[test]
    fn test_updater_skips_active_latest_folder() {
        let tmp = tempdir().unwrap();
        let caches = tmp.path();
        let inst = caches.join("com.googlecode.iterm2/org.sparkle-project.Sparkle/Installation");
        let old_dir = inst.join("OLD_COPY");
        let active_dir = inst.join("ACTIVE_COPY");
        fs::create_dir_all(&old_dir).unwrap();
        fs::create_dir_all(&active_dir).unwrap();
        fs::write(old_dir.join("iTerm.bin"), vec![0u8; 1024]).unwrap();
        fs::write(active_dir.join("iTerm.bin"), vec![0u8; 1024]).unwrap();
        // Set OLD_COPY mtime deterministically in the past.
        Command::new("touch")
            .args(["-t", "202501010000"])
            .arg(&old_dir)
            .status()
            .unwrap();

        let fake_processes = vec![
            "/Applications/iTerm.app/Contents/Frameworks/Sparkle.framework/Versions/B/Autoupdate com.googlecode.iterm2".to_string(),
        ];
        let cfg = AppConfig::default();
        let mut out = Vec::new();
        scan_sparkle_installations(caches, &cfg, &fake_processes, &mut out);

        assert_eq!(out.len(), 1, "Only old staging dir should be flagged");
        assert!(out[0].path.ends_with("OLD_COPY"));
    }

    #[test]
    fn test_privileged_validator_rejects_non_log_and_symlinks() {
        let tmp = tempdir().unwrap();
        let approved_dir = tmp.path().join("HerdLogs");
        fs::create_dir_all(&approved_dir).unwrap();

        let valid_log = approved_dir.join("nginx-error.log");
        let non_log = approved_dir.join("nginx.conf");
        let symlink_log = approved_dir.join("evil.log");
        let outside_log = tmp.path().join("outside.log");

        fs::write(&valid_log, b"err").unwrap();
        fs::write(&non_log, b"conf").unwrap();
        fs::write(&outside_log, b"out").unwrap();
        symlink(&outside_log, &symlink_log).unwrap();

        let approved = vec![approved_dir.clone()];

        // Valid log passes
        let ok = validate_privileged_truncate_paths(std::slice::from_ref(&valid_log), &[], &approved).unwrap();
        let cmd = build_privileged_truncate_command(&ok).unwrap();
        assert!(cmd.starts_with("/usr/bin/truncate -s 0 -- '"));

        // Non-.log rejected
        assert!(validate_privileged_truncate_paths(&[non_log], &[], &approved).is_err());

        // Symlink rejected
        assert!(validate_privileged_truncate_paths(&[symlink_log], &[], &approved).is_err());

        // Outside approved root rejected
        assert!(validate_privileged_truncate_paths(&[outside_log], &[], &approved).is_err());
    }

    #[test]
    fn test_launchd_plist_renders_valid_xml() {
        let cfg = ScheduleConfig {
            enabled: true,
            frequency: ScheduleFrequency::Weekly,
            hour: 3,
            minute: 30,
            weekday: 0,
        };
        let xml = render_launchd_plist(&cfg, &PathBuf::from("/Users/test/.local/bin/xcleaner"));
        assert!(xml.contains("<string>dev.xcleaner.autoclean</string>"));
        assert!(xml.contains("<string>--safe</string>"));
        assert!(xml.contains("<key>Weekday</key>"));
        assert!(xml.contains("<integer>3</integer>"));
        assert!(xml.contains("<integer>30</integer>"));
    }
}
