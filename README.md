# xCleaner

![xCleaner — Native macOS & Laravel Herd Storage Optimizer](docs/images/xcleaner-hero-banner.jpg)

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri)](https://v2.tauri.app/)
[![macOS](https://img.shields.io/badge/macOS-12%2B%20Apple%20Silicon-000000?logo=apple)](https://www.apple.com/macos/)
[![License: MIT](https://img.shields.io/badge/License-MIT-emerald.svg)](LICENSE)

**xCleaner** adalah aplikasi desktop macOS ringan berbasis **Rust + Tauri v2 (native `WKWebView`)** yang dilengkapi **macOS Menu Bar Disk Monitor**, **headless CLI (`xcleaner`)**, dan **penjadwalan otomatis `launchd`**. Aplikasi ini dirancang khusus untuk MacBook berkapasitas SSD terbatas yang menjalankan banyak project **Laravel Herd**, database lokal (**PostgreSQL**, **MySQL/DBngin**, **Redis**), Node/PM2, Homebrew, dan dev tools modern.

Dengan profil kompilasi rilis teroptimasi (`LTO`, `opt-level = "s"`, `strip`), footprint permanen aplikasi terpasang sangat ramping:
- **`/Applications/xCleaner.app`**: ~**7,8 MB** *(tanpa Chromium / Electron)*
- **`~/.local/bin/xcleaner`**: ~**2,3 MB** *(CLI headless untuk terminal & `launchd`)*

---

## Fitur Utama

### 1. Smart Clean 3-Tier (Zero Accidents)
Setiap kandidat pembersihan dikelompokkan ke dalam 3 tingkat risiko dengan aksi yang jelas dan dapat diuji terlebih dahulu lewat **Dry-Run Preview** (0 mutasi disk):

![Antarmuka Smart Clean 3-Tier xCleaner](docs/images/xcleaner-smart-clean.jpg)

| Tier | Default Centang | Auto-Clean (`launchd`) | Metode Aksi | Cakupan Item |
| :--- | :---: | :---: | :--- | :--- |
| **Tier 1 — Aman** | Ya | **Ya** | `Truncate In-Place` / `Delete` / `Brew Cleanup` | Log aktif Laravel (`storage/logs/*.log`), rotasi log lama (`.log.gz`), Laravel Debugbar & Inertia Devtools JSON, log aktif PostgreSQL/Redis/DBngin MySQL/PM2 (terverifikasi `O_APPEND`), sisa installer updater Sparkle/ShipIt/Mozilla (mengecualikan proses aktif), log sesi lama IDE & Crashpad `.dmp`, `CachedData` commit IDE usang, cache browser headless (`Chrome for Testing-headless`, `ms-playwright-mcp`), `Herd/WebKit/NetworkCache`, `brew cleanup --prune=all`, serta `~/Library/Logs` user-owned tidak aktif. |
| **Tier 2 — Tinjauan** | Tidak | **Tidak** | `Move to Trash` (reversible) / `Info` | File non-log/ambigu di `storage/logs` (mis. dump HTML debug), `node_modules/` project dormant (>30 hari idle), `target/` Rust & `build/` Flutter lama, `Xcode/DerivedData`, info cache package manager (`_cacache`, `pnpm`, `composer`, `pip`, `uv`, `gradle`), rekomendasi `git gc` untuk `.git` >500 MB, macOS Trash, & APFS Time Machine local snapshots. |
| **Tier 3 — Izin Admin** | Tidak | **Tidak** | `Admin Truncate` (`osascript` native) | Log milik `root` seperti `Herd/Log/nginx-error.log`, `Herd/Log/*-error.log`, `Herd/bin/access.log`, dan log aplikasi milik `root`. Hanya menjalankan `/usr/bin/truncate -s 0` pada file `.log`/`.err` terverifikasi dalam satu dialog otentikasi Admin macOS. |

### 2. Laravel & Herd Center
- Membaca konfigurasi *parked paths* dan *linked sites* langsung dari `~/Library/Application Support/Herd/config/valet/config.json`, `~/Herd`, dan folder project kustom.
- Mengaudit seluruh project Laravel secara paralel: ukuran `storage/logs`, Debugbar/Inertia Devtools, file log terbesar, jumlah file ambigu, dan tampilan status proteksi penuh `storage/app`.
- **Service Health Monitor** real-time untuk Laravel Herd, Nginx, PHP-FPM, dnsmasq, PostgreSQL, MySQL/DBngin, dan Redis.
- Aksi **Truncate** per project yang selalu mempertahankan inode, permission, dan `.gitignore`.

### 3. Space Lens (APFS Physical Analyzer) & macOS Menu Bar Monitor

![Space Lens APFS Physical Analyzer dan macOS Menu Bar Monitor](docs/images/xcleaner-space-lens-menubar.jpg)

- **Space Lens Paralel (`rayon`)**: Menghitung ukuran blok fisik APFS sebenarnya (`st_blocks * 512`), bukan sekadar ukuran logis, lengkap dengan *drill-down* folder interaktif, daftar **Top 50 File Terbesar ($\ge 50\text{ MB}$)**, **Reveal in Finder**, dan aksi aman **Move to Trash** yang melewati Safety Guard.
- **macOS Menu Bar Monitor**: Ikon template monokrom adaptif Light/Dark dengan indikator kapasitas APFS tersedia real-time (polling 1 syscall `statvfs` tiap 60 detik), menu **Quick Safe Clean Sekarang**, serta notifikasi native macOS otomatis saat ruang kosong turun di bawah ambang batas (dengan cooldown 6 jam agar tidak spam).

### 4. Headless CLI & Penjadwalan Otomatis (`launchd`)
- Binary CLI `xcleaner` berbagi engine Rust yang identik dengan aplikasi desktop tanpa memuat WebView.
- Integrasi native `~/Library/LaunchAgents/dev.xcleaner.autoclean.plist` (divalidasi via `plutil -lint` sebelum `launchctl bootstrap`) untuk menjalankan **Tier 1 Safe Auto-Clean** harian atau mingguan secara otomatis.

---

## Arsitektur & Keamanan Berlapis (*Defense-in-Depth*)

![Diagram Arsitektur Cargo Workspace xCleaner](docs/images/xcleaner-architecture.svg)

Seluruh operasi pembersihan melewati lapisan pengaman wajib di `crates/xcleaner-core/src/safety/`:

- **Immutable Hardcoded Denylist**: Memblokir mutlak akses modifikasi/hapus ke `.env*`, `.gitignore`, `*.sqlite*`, `*.db`, `*.pem/*.key/*.crt`, `~/.ssh`, `~/.gnupg`, `/System`, `/Applications`, `storage/app/`, `storage/framework/`, `vendor/`, `.git/`, `Herd/config/*`, `Herd/bin/*`, dan data direktori PostgreSQL/MySQL.
- **Canonical Symlink-Escape Guard**: Memverifikasi path kanonis sehingga symlink tidak pernah dapat mengarahkan penghapusan ke luar direktori sah.
- **Git-Tracked File Guard**: Menjalankan `git ls-files --error-unmatch` sehingga file yang terdaftar di Git tidak pernah dihapus dan working tree selalu bersih.
- **Active FD & `O_APPEND` Check**: Memeriksa `lsof +fg` sebelum melakukan *truncate* log layanan aktif; hanya log dengan flag `AP` (`O_APPEND`) yang di-*truncate* in-place agar tidak menimbulkan *sparse file* maupun gangguan layanan.
- **Active Updater & IDE Commit Guard**: Mengecualikan folder staging Sparkle terbaru saat proses updater berjalan, serta membaca `commit` aktif dari `product.json` agar `CachedData` versi IDE yang sedang digunakan tidak pernah disentuh.
- **Server-Side Scan Cache**: IPC Tauri hanya menerima ID kandidat dari hasil scan yang tersimpan di memori backend Rust (mencegah *path forging* dari lapisan UI).
- **Bounded Audit Log**: Riwayat pembersihan tersimpan di `~/.config/xcleaner/history.jsonl` dengan auto-rotasi maksimal 2 MB agar xCleaner sendiri tidak pernah membebani disk.

---

## Prasyarat & Instalasi (Hemat Storage)

### Prasyarat
- **macOS 12+** (diuji pada macOS Apple Silicon `arm64`)
- **Xcode Command Line Tools** (`xcode-select --install`)
- **Node.js 20+** (otomatis terdeteksi dari PATH atau Laravel Herd NVM)
- **Rust Toolchain** (`rustup`) — gunakan skrip profil minimal untuk menghemat ~500 MB dokumentasi lokal

### Instalasi Cepat

1. **Clone repository:**
   ```bash
   git clone https://github.com/xDiego1st/xCleaner.git
   cd xCleaner
   ```

2. **Pasang Rust minimal (jika belum terpasang):**
   ```bash
   ./scripts/install-rust-minimal.sh
   ```

3. **Build, pasang ke `/Applications/xCleaner.app` & `~/.local/bin/xcleaner`, lalu bersihkan otomatis folder `target/` sementara:**
   ```bash
   ./scripts/build-and-install.sh --clean-build
   ```

4. **Jalankan aplikasi:**
   ```bash
   open -a /Applications/xCleaner.app
   ```

---

## Referensi CLI (`xcleaner`)

Pastikan `~/.local/bin` ada di `$PATH` shell Anda, lalu gunakan perintah berikut di terminal:

```bash
# Cek status disk APFS, snapshot, dan 7 layanan Herd/Database
xcleaner status

# Verifikasi kesehatan Herd, DB, .gitignore project Laravel, dan status launchd
xcleaner doctor

# Audit seluruh project Laravel & ukuran storage/logs
xcleaner laravel

# Audit menyeluruh tanpa memodifikasi disk (mendukung --json)
xcleaner scan --tier all
xcleaner scan --tier safe --json

# Simulasi pembersihan aman (0 file berubah)
xcleaner clean --safe --dry-run

# Eksekusi pembersihan Tier 1 Aman (+ notifikasi macOS opsional)
xcleaner clean --safe --notify

# Analisis blok fisik APFS direktori dan file terbesar (>= 50 MB)
xcleaner space ~ --depth 2

# Kelola jadwal Safe Auto-Clean via macOS launchd
xcleaner schedule enable --frequency daily --hour 3 --minute 0
xcleaner schedule status
xcleaner schedule disable
```

---

## Struktur Workspace

```text
xCleaner/
├── Cargo.toml                         # Cargo workspace + release size profile (LTO, strip, opt-level="s")
├── crates/
│   ├── xcleaner-core/                 # Pure Rust engine (safety, disk APFS, 7 scanners, cleaner, launchd)
│   └── xcleaner-cli/                  # Headless CLI binary (`xcleaner`)
├── src-tauri/                         # Tauri v2 macOS app + native Menu Bar tray & IPC commands
├── ui/                                # Frontend React 19 + TypeScript + Tailwind CSS (Vite)
├── docs/images/                       # Hero banner, preview UI, dan diagram arsitektur
└── scripts/
    ├── install-rust-minimal.sh        # Instalasi rustup --profile minimal (~480 MB)
    └── build-and-install.sh           # Build release, bundle .app, codesign, & --clean-build
```

---

## Pengujian & Kualitas Kode

Seluruh pengujian keamanan dijalankan pada direktori sandbox sementara (`tempfile`) tanpa menyentuh file asli sistem:

```bash
# Unit & integration tests (denylist, symlink escape, inode/perms truncate, git guard, dry-run, launchd)
cargo test --workspace

# Static analysis bebas warning
cargo clippy --workspace --all-targets -- -D warnings

# Typecheck & production build frontend
cd ui && npm run typecheck && npm run build
```

---

## Lisensi

Dirilis di bawah lisensi [MIT](LICENSE) — © 2026 Rasyid Abdul Halim (`xDiego1st`).
