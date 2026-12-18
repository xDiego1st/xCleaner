use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use xcleaner_core::cleaner::execute_cleanup;
use xcleaner_core::config::load_config;
use xcleaner_core::disk::{format_bytes, format_bytes_short, get_available_bytes_fast, get_disk_status};
use xcleaner_core::models::{RiskTier, ScanOptions};
use xcleaner_core::scanners::run_full_scan;

pub const TRAY_ID: &str = "xcleaner-tray";
static LAST_LOW_DISK_ALERT: AtomicI64 = AtomicI64::new(0);
const ALERT_COOLDOWN_SECS: i64 = 6 * 3600;

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let disk = get_disk_status();
    let title = format!(" {}", format_bytes_short(disk.available_bytes));
    let disk_label = format!(
        "APFS Tersedia: {} / {} ({:.1}%)",
        format_bytes(disk.available_bytes),
        format_bytes(disk.total_bytes),
        disk.capacity_percent
    );

    let disk_info = MenuItemBuilder::with_id("disk_info", disk_label)
        .enabled(false)
        .build(app)?;
    let open_item = MenuItemBuilder::with_id("open_dashboard", "Buka xCleaner Dashboard")
        .build(app)?;
    let quick_clean = MenuItemBuilder::with_id("quick_safe_clean", "Quick Safe Clean Sekarang")
        .build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit_app", "Keluar dari xCleaner").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&disk_info)
        .separator()
        .item(&open_item)
        .item(&quick_clean)
        .separator()
        .item(&quit_item)
        .build()?;

    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

    let _tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(icon)
        .title(title)
        .tooltip("xCleaner — macOS & Laravel Herd Storage Monitor")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open_dashboard" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            "quick_safe_clean" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    run_tray_quick_safe_clean(&handle);
                });
            }
            "quit_app" => {
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;

    // Lightweight background disk monitor (1 statvfs syscall every 60s).
    let monitor_handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        refresh_tray_title(&monitor_handle);
        check_low_disk_notification(&monitor_handle);
    });

    Ok(())
}

pub fn refresh_tray_title(app: &AppHandle) {
    let avail = get_available_bytes_fast();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_title(Some(format!(" {}", format_bytes_short(avail))));
    }
}

fn check_low_disk_notification(app: &AppHandle) {
    let cfg = load_config();
    if !cfg.notifications_enabled {
        return;
    }
    let avail = get_available_bytes_fast();
    let avail_gb = avail as f64 / (1024.0 * 1024.0 * 1024.0);
    if avail_gb >= cfg.low_disk_alert_gb {
        return;
    }

    let now = chrono::Utc::now().timestamp();
    let last = LAST_LOW_DISK_ALERT.load(Ordering::Relaxed);
    if now - last < ALERT_COOLDOWN_SECS {
        return;
    }
    LAST_LOW_DISK_ALERT.store(now, Ordering::Relaxed);

    let _ = app
        .notification()
        .builder()
        .title("xCleaner: Storage MacBook Menipis")
        .body(format!(
            "Ruang APFS tersisa {:.1} GB (batas {:.0} GB). Klik ikon xCleaner di Menu Bar untuk Quick Safe Clean.",
            avail_gb, cfg.low_disk_alert_gb
        ))
        .show();
}

fn run_tray_quick_safe_clean(app: &AppHandle) {
    let cfg = load_config();
    let opts = ScanOptions {
        include_caution: false,
        include_privileged: false,
        include_heavy_dev: false,
        dormant_days: cfg.dormant_project_days,
    };
    let report = run_full_scan(&cfg, &opts, |_| {});
    let safe_items: Vec<_> = report
        .candidates
        .into_iter()
        .filter(|c| c.risk == RiskTier::Safe)
        .collect();

    let summary = execute_cleanup(&safe_items, &cfg, false, false, "menu-bar", |_| {});
    refresh_tray_title(app);
    let _ = app.emit("tray-cleanup-completed", &summary);

    if cfg.notifications_enabled {
        let body = if summary.total_freed_logical_bytes > 0 {
            format!(
                "Membebaskan {} ({} item). Tersedia sekarang: {}.",
                format_bytes(summary.total_freed_logical_bytes),
                summary.cleaned_count,
                format_bytes(summary.disk_after.available_bytes)
            )
        } else {
            format!(
                "Storage log & cache aman sudah bersih. Tersedia: {}.",
                format_bytes(summary.disk_after.available_bytes)
            )
        };
        let _ = app
            .notification()
            .builder()
            .title("xCleaner Quick Safe Clean")
            .body(body)
            .show();
    }
}
