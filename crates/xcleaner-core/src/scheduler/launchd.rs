use crate::config::{config_dir, load_config, save_config};
use crate::error::{Result, XCleanerError};
use crate::models::{ScheduleConfig, ScheduleFrequency, ScheduleStatus};
use crate::safety::privilege::current_uid;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LAUNCHD_LABEL: &str = "dev.xcleaner.autoclean";

pub fn plist_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("Library/LaunchAgents")
        .join(format!("{LAUNCHD_LABEL}.plist"))
}

pub fn default_cli_path() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let local_bin = home.join(".local/bin/xcleaner");
    if local_bin.is_file() {
        return local_bin;
    }
    let usr_local = PathBuf::from("/usr/local/bin/xcleaner");
    if usr_local.is_file() {
        return usr_local;
    }
    local_bin
}

pub fn render_launchd_plist(cfg: &ScheduleConfig, cli_path: &Path) -> String {
    let log_dir = config_dir();
    let stdout_log = log_dir.join("autoclean.out.log");
    let stderr_log = log_dir.join("autoclean.err.log");

    let weekday_xml = match cfg.frequency {
        ScheduleFrequency::Weekly => {
            format!(
                "        <key>Weekday</key>\n        <integer>{}</integer>\n",
                cfg.weekday.min(6)
            )
        }
        ScheduleFrequency::Daily => String::new(),
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LAUNCHD_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{cli}</string>
        <string>clean</string>
        <string>--safe</string>
        <string>--auto</string>
        <string>--notify</string>
    </array>
    <key>StartCalendarInterval</key>
    <dict>
{weekday_xml}        <key>Hour</key>
        <integer>{hour}</integer>
        <key>Minute</key>
        <integer>{minute}</integer>
    </dict>
    <key>StandardOutPath</key>
    <string>{stdout}</string>
    <key>StandardErrorPath</key>
    <string>{stderr}</string>
    <key>RunAtLoad</key>
    <false/>
    <key>LowPriorityIO</key>
    <true/>
    <key>Nice</key>
    <integer>10</integer>
</dict>
</plist>
"#,
        cli = xml_escape(&cli_path.to_string_lossy()),
        hour = cfg.hour.min(23),
        minute = cfg.minute.min(59),
        stdout = xml_escape(&stdout_log.to_string_lossy()),
        stderr = xml_escape(&stderr_log.to_string_lossy()),
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn get_schedule_status() -> ScheduleStatus {
    let app_cfg = load_config();
    let plist = plist_path();
    let cli = default_cli_path();
    let domain = format!("gui/{}/{}", current_uid(), LAUNCHD_LABEL);

    let loaded = Command::new("/bin/launchctl")
        .args(["print", &domain])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    ScheduleStatus {
        config: app_cfg.schedule,
        plist_exists: plist.is_file(),
        plist_path: plist,
        loaded_in_launchd: loaded,
        cli_installed: cli.is_file(),
        cli_path: cli,
    }
}

pub fn apply_schedule(schedule: ScheduleConfig) -> Result<ScheduleStatus> {
    let mut app_cfg = load_config();
    app_cfg.schedule = schedule.clone();
    save_config(&app_cfg)?;

    let plist = plist_path();
    let gui_domain = format!("gui/{}", current_uid());
    let service_target = format!("{gui_domain}/{LAUNCHD_LABEL}");

    // Always bootout existing agent cleanly before reloading or disabling.
    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &service_target])
        .output();

    if !schedule.enabled {
        if plist.is_file() {
            let _ = fs::remove_file(&plist);
        }
        return Ok(get_schedule_status());
    }

    let cli = default_cli_path();
    if let Some(parent) = plist.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir_all(config_dir())?;

    let xml = render_launchd_plist(&schedule, &cli);
    fs::write(&plist, xml)?;

    // Validate XML plist syntax with Apple's plutil before loading.
    let lint = Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(&plist)
        .output()?;
    if !lint.status.success() {
        return Err(XCleanerError::CommandFailed(format!(
            "Generated plist failed plutil validation: {}",
            String::from_utf8_lossy(&lint.stderr)
        )));
    }

    let bootstrap = Command::new("/bin/launchctl")
        .args(["bootstrap", &gui_domain])
        .arg(&plist)
        .output()?;

    if !bootstrap.status.success() {
        return Err(XCleanerError::CommandFailed(format!(
            "launchctl bootstrap failed: {}",
            String::from_utf8_lossy(&bootstrap.stderr)
        )));
    }

    Ok(get_schedule_status())
}
