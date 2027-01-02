# Changelog

All notable changes to **ColkeApp** are documented in this file.

## [1.8.6] - 2027-01-02

### Added
- **Update Langsung Timpa `ColkeApp.exe` di Windows — Hemat Storage Tanpa File `.zip` (`src/network.rs`, `src/app.rs`, `src/main.rs`, `.github/workflows/release.yml`)**:
  - Rilis Windows kini menyertakan paket updater biner ringan **`ColkeApp-<tag>-windows-x64.exe.gz`** (~9,4 MB, ~35% lebih kecil dibanding `.zip` penuh 14,3 MB karena tidak mengunduh ulang `platform-tools/`).
  - Saat update dari dalam aplikasi di Windows, ColkeApp mengunduh biner baru di RAM, memverifikasi **SHA-256** (`SHA256SUMS.txt`) + header **Windows x64 GUI PE**, menukar `ColkeApp.exe` lama secara atomik (NTFS rename-swap dengan retry tahan scan antivirus & rollback otomatis), langsung restart ke versi baru, dan menghapus `ColkeApp.exe.old` otomatis (~200 ms) — **0 file `.zip` tersisa di `Downloads/`**.
  - Fallback otomatis ke ekstraksi in-memory dari `.zip` untuk rilis lama, dilengkapi penjaga anti-timpa pada folder pratinjau ZIP sementara (`%TEMP%\...zip\`).

### Fixed
- **Penanganan Transisi ADB `device still authorizing` saat Daemon Restart (`src/adb.rs`, `src/telemetry.rs`, Metri Issue `#4`)**:
  - Menambahkan auto-retry 1x (jeda 1,2 detik) pada `list_packages_u0()` saat `adb.exe` melaporkan `device still authorizing` tepat setelah restart server versi berbeda (`40 -> 41`), serta mengklasifikasikannya secara akurat sebagai diagnostik `ADB_UNAUTHORIZED` dengan panduan otorisasi USB Debugging.

## [1.8.5] - 2027-01-02

### Fixed
- **Unduhan Google Platform-Tools (ADB) Tahan Gangguan & Offline-Aware (`src/network.rs`, `src/app.rs`, Metri Issue `#22`)**:
  - Menambahkan retry otomatis hingga 3x dengan *backoff* pada `download_official_platform_tools()` untuk gangguan jaringan sementara.
  - Mendeteksi kondisi perangkat offline / gagal resolusi DNS (`is_offline_network_error`) dan menampilkan panduan ramah ID/EN agar pengguna menyambungkan internet atau memilih binary `adb` lokal, serta mencatatnya secara bersih sebagai diagnostik `ADB_DOWNLOAD_OFFLINE`.

## [1.8.4] - 2027-01-02

### Fixed
- **Hilangkan Kedipan Jendela Terminal / Konsol di Windows 11 Pro (`src/adb.rs`, `src/remote.rs`, `src/stb_ssh.rs`, `src/stb_flasher.rs`, `src/network.rs`)**:
  - Menambahkan helper terpusat `background_command()` dengan flag Windows `CREATE_NO_WINDOW` (`0x0800_0000`) untuk seluruh pemanggilan subprocess konsol (`adb.exe`, `where`, `powershell`, `scrcpy`, `ssh`, `cmd`).
  - Memastikan proses startup, pemindaian paket, *Live Remote*, dan *USB hotplug polling* latar belakang di Windows 10/11 Pro berjalan **100% senyap tanpa jendela berkedip**.
  - Menambahkan `-WindowStyle Hidden -STA` pada PowerShell *OpenFileDialog* (sideload APK & pilih image STB Armbian) serta unit test penjaga regresi (`windows_console_spawns_use_background_command`).

## [1.8.3] - 2027-01-02

### Fixed
- **Restore Aplikasi Sistem MIUI Tanpa Blokir `INSTALL_FAILED_USER_RESTRICTED` (`src/adb.rs`, `src/app.rs`, Metri Issue `#50`)**:
  - `scan_packages()` kini mempertahankan status `is_system = true` untuk aplikasi sistem yang pernah di-update (seperti `com.mi.globalminusscreen` di MIUI 12.5).
  - `restore_record()` otomatis mencoba `cmd package install-existing --user 0` / `pm install-existing` saat `adb install` dari backup APK ditolak ROM, serta menampilkan panduan jelas *"Pasang lewat USB"* jika tetap diblokir.
- **Fallback Soft-Freeze ColorOS 13 `new state: default` (`src/adb.rs`, Metri Issue `#23`)**:
  - Menambahkan deteksi `new state: default` pada `should_fallback_to_disable()` sehingga paket seperti `com.heytap.market` (OPPO CPH2159 / ColorOS 13) otomatis jatuh ke Tier 3 Soft-Freeze yang dapat dipulihkan.
- **Kompatibilitas Android 5.1.1 / Legacy `pm` (`src/adb.rs`, `src/app.rs`, Metri Issue `#11`)**:
  - `list_packages_u0()` kini mendeteksi output `Error: Unknown option: --user` / `usage: pm` pada Android 5.x/6.x (seperti OPPO A37f ColorOS 3.0) dan otomatis beralih ke `pm list packages` standar.
- **Fallback RAM Optimizer MIUI 12.5 (`src/adb.rs`)**:
  - Menangkap bug NPE internal MIUI 12.5 saat menjalankan `am kill-all` dan otomatis beralih ke pembersihan proses latar belakang per-paket yang aman.
- **Penanganan ADB Unauthorized, Disconnect `255` / `-1073741510` & MDM Info (`src/telemetry.rs`, `src/app.rs`, Metri Issues `#4`, `#3`, `#5`)**:
  - Membedakan status `device unauthorized` (`$ADB_VENDOR_KEYS`), `error: closed`, `ADB exit code Some(255)`, dan Windows `0xC000013A` (`-1073741510`) secara akurat sebagai diagnostik informatif dengan panduan pengguna, serta mencatat `mdm_detail` di telemetri MDM.

### Improved
- **Auto-Respawn Renderer `--glow` / `--software` di Windows (`src/main.rs`, Metri Issue `#25`)**:
  - Jika terjadi panic `egui-wgpu` staging buffer atau `EventLoopError` di Windows, ColkeApp kini otomatis me-respawn proses baru dengan renderer OpenGL (`--glow`) agar aplikasi tetap berjalan tanpa crash.
- **Retry Unduh Update 3x dengan Backoff (`src/network.rs`, `src/app.rs`, Metri Issue `#21`)**:
  - `download_release_asset()` kini mencoba ulang hingga 3 kali saat koneksi GitHub terputus mendadak (`os error 10054` / TCP reset).

## [1.8.2] - 2027-01-01

### Improved
- **Build Windows 100% Mandiri Tanpa `VCRUNTIME140.dll` (`.github/workflows/release.yml`, `scripts/verify_windows_pe.py`)**:
  - Kompilasi Windows kini menggunakan static CRT (`-C target-feature=+crt-static`) dengan verifikasi PE Import Table otomatis di CI — langsung jalan di Windows 10/11 bersih tanpa perlu memasang Visual C++ Redistributable.
  - Menggunakan subsistem GUI native Windows (tanpa jendela konsol hitam saat klik 2x `ColkeApp.exe`, tetap mendukung output terminal untuk `--check` / `--version`).
- **Fallback Grafis 3-Tingkat + Microsoft WARP Software Renderer (`src/main.rs`)**:
  - Rantai fallback tahan-panic otomatis: `wgpu Hardware (DX12/Vulkan)` → `OpenGL (Glow)` → **`Microsoft WARP Software Renderer`** (`--software` / `--safe-mode`), sehingga tetap bisa dibuka pada laptop lama, driver VGA standar Windows, RDP, maupun VM.
  - Jika seluruh renderer tetap gagal, ColkeApp kini menyimpan `%APPDATA%\ColkeApp\startup-error.log` dan menampilkan dialog error Windows native (`MessageBoxW`) beserta langkah solusi.
- **Paket ZIP Windows Ramah Pengguna (`scripts/Run-ColkeApp-SafeMode.bat`, `scripts/BACA-SAYA-WINDOWS.txt`)**:
  - Menyertakan launcher 1-klik `Run-ColkeApp-SafeMode.bat` dan panduan singkat `BACA-SAYA-WINDOWS.txt` langsung di dalam paket rilis Windows.

### Fixed
- **Fix Lock `adb.exe` saat Update Google Platform-Tools di Windows (`src/network.rs`, Metri Issue `#22`)**:
  - Menghentikan daemon `adb.exe` secara bersih (`adb kill-server` + `taskkill`) dan menerapkan retry penulisan file sebelum mengekstrak Platform-Tools sehingga error `os error 32` (*file in use*) teratasi.

## [1.8.1] - 2027-01-01

### Added
- **Persetujuan Disclaimer Risiko Wajib (`src/app.rs`, `src/models.rs`)**:
  - Dialog disclaimer bilingual (**ID & EN**) wajib centang saat pertama kali menggunakan ColkeApp — memastikan pengguna memahami risiko tindakan ADB/debloat dan bahwa pengembang tidak bertanggung jawab atas kendala perangkat meski telah melalui pengujian. Disimpan terversi (`disclaimer_version`) untuk kompatibilitas pembaruan di masa depan.

### Improved
- **Telemetri Metri Terpadu & Penandaan Kanal Distribusi (`src/telemetry.rs`, `src/ui/about_view.rs`, `.github/workflows/release.yml`)**:
  - Menyatukan telemetri diagnostik lintas platform (**macOS, Windows, Linux**) ke **Metri** (menghapus tombol opt-out agar error OEM/ADB tercatat konsisten untuk perbaikan lebih cepat) serta menambahkan tag kanal distribusi (`github` / `appx`) pada build rilis.

## [1.8.0] - 2027-01-01

### Added
- **Menu `Eksperimental` Resmi Dibuka untuk Publik (`src/app.rs`, `src/ui/experimental_view.rs`)**:
  - Tab **`Eksperimental` / `Experimental`** kini tampil langsung di navigasi utama tanpa perlu shortcut tersembunyi — memberi akses langsung ke **Android Custom ROM & SoC Inspector** (terhubung ke katalog resmi Metri) dan **STB Armbian Server Studio** (HG680-P / ZTE B860H, pilihan distro & Home Server stack: CasaOS, Cockpit, Dockge, OMV, 1Panel).
- **Input Masukan & Rating Pengguna Terintegrasi (`src/app.rs`, `src/ui/about_view.rs`, `src/ui/mod.rs`)**:
  - Tombol baru **`Masukan` / `Feedback`** di bar atas (dan tombol **`Kirim Masukan & Rating`** di *Info & Rilis*) membuka form masukan pengguna interaktif dengan **rating 1–5 bintang**, 6 kategori masukan (*Saran Fitur Baru*, *Request HP / ROM / STB*, *Peningkatan UI/UX*, *Testimoni*, *Kendala*, *Lainnya*), kolom kontak opsional (`@threads` / Telegram), dan lampiran info perangkat anonim — langsung masuk ke kotak masuk **User Feedback** di dashboard Metri.

### Improved
- **Telemetri Paket Debloat Akurat (`src/app.rs`)**:
  - Sesi debloat yang selesai kini menyertakan daftar paket yang dibersihkan (`removed_packages`, anonim) untuk memperkaya analitik bloatware lintas merek di Metri.

### Fixed
- **Idempotent Uninstall saat `pm uninstall --user 0` Exit Non-Zero (`src/adb.rs`, Metri Issue `#16`)**:
  - Menangani `Failure [not installed for 0]` yang dikembalikan via exit code non-zero pada Samsung One UI Android 11 (`SM-M307F`) sebagai sukses idempoten tanpa mencatat error palsu.
- **Guard Offline untuk Sinkronisasi UAD-ng (`src/app.rs`, Metri Issue `#20`)**:
  - Ketika komputer tidak terhubung internet / DNS gagal (`os error 11001` / `no such host`), kegagalan sinkronisasi UAD-ng dicatat sebagai diagnostik informasi (`UAD_SYNC_OFFLINE`) dan menampilkan toast ramah bahwa database bawaan tetap digunakan.

## [1.7.3] - 2026-12-31

### Added
- **Wireless ADB QR Code Pairing (`WIFI:T:ADB;S:...;P:...;;`) + Auto-Connect (`src/wireless_qr.rs`, `src/adb.rs`, `src/app.rs`)**:
  - Tab baru **`QR Code (Scan dari HP)`** di modal **Wi-Fi ADB** untuk Android 11–16 (teruji langsung di Xiaomi 13T / HyperOS): scan QR dari *Wireless Debugging → Pair device with QR code*, ColkeApp otomatis menangkap broadcast mDNS, menjalankan `adb pair`, lalu otomatis mencari port `_adb-tls-connect._tcp` dan **langsung terhubung tanpa mengetik IP maupun port**.
  - Pairing manual 6-digit kini juga otomatis mencari & menghubungkan ke port Wireless Debugging setelah pairing sukses.
  - Tombol cepat 1-klik **`USB → Wi-Fi (5555)`** (`adb tcpip 5555` + deteksi IP Wi-Fi otomatis) untuk perangkat yang terhubung via USB ketika router memblokir mDNS / AP Isolation.

### Fixed
- **Layout Panel Kiri Device Tidak Lagi Terpotong di macOS, Windows & Linux (`src/ui/phone_stage.rs`, `src/models.rs`)**:
  - Mengunci lebar panel sebelum merender pemilih perangkat dengan `.truncate()` + label serial ringkas `stage_dropdown_label()`, serta menambahkan `compute_stage_chassis_size()` dan `ScrollArea::vertical` agar seluruh 4 frame perangkat (**HP, Tablet, STB, Car Head Unit**) selalu simetris dan utuh di macOS, Windows (termasuk DPI 125%/150% & 768p), maupun Linux.
- **Deteksi Koneksi Wi-Fi mDNS (`_adb-tls-connect._tcp`) (`src/models.rs`, `src/ui/phone_stage.rs`, `src/ui/device_view.rs`)**:
  - Serial wireless mDNS kini dikenali oleh `is_wireless_serial()` sehingga status menampilkan **`WI-FI CONNECTED`** + ikon gelombang Wi-Fi & badge **`WI-FI ADB`** (bukan `USB CONNECTED` / `USB ADB`).
- **Filter Preset 1-Click Smart Clean & Glyph Lintas Platform (`src/app.rs`, `src/ui/*.rs`)**:
  - Preset `Car Head Unit` & `STB` tidak lagi direkomendasikan pada Smartphone/Tablet.
  - Mengganti glyph `✕` (`U+2715`) menjadi `×` (`U+00D7`) agar tombol tutup tampil tajam tanpa kotak kosong di macOS, Windows, dan Linux.
- **Perbaikan 2 Issue Telemetri Samsung One UI (`src/adb.rs`, Metri Issues `#11` & `#19`)**:
  - Menambahkan fallback probe `pm path com.android.settings` & `pm list packages --user 0` pada pemeriksaan awal agar Samsung One UI Android 10/11 (`SM-P205`, `SM-A750GN`) tidak salah ditandai `Unsupported` (`#11`).
  - Menambahkan deteksi `Shell cannot change component state` ke fallback 3-tier otomatis agar `com.samsung.android.game.gamehome` di Samsung One UI 5.1+ otomatis beralih ke Soft-Freeze aman (`#19`).

## [1.7.2] - 2026-12-31

### Added
- **Direktori Perangkat Didukung Live (`Didukung` / `Supported` Tab — `src/supported_devices.rs`, `src/ui/supported_devices_view.rs`)**:
  - Katalog interaktif perangkat yang didukung oleh ColkeApp — dikelompokkan rapi berdasarkan **Merek & Tipe / Model** untuk **HP Android, Tablet, STB / Android TV, dan Car Head Unit**.
  - Menampilkan badge terverifikasi untuk aktivitas nyata (**`✓ Debloat`**, **`✓ Tools`**, **`✓ Flash`** beserta jumlah sesi sukses), 4 kartu KPI ringkas, filter tipe perangkat, filter aktivitas, pencarian instan, dan chip lompat-cepat per merek.
  - Terhubung langsung secara live ke **Metri (`/api/v1/android/supported-devices`)** dengan cache offline otomatis dan katalog bawaan terkurasi.
- **Telemetri Form-Factor Akurat & Aktivitas Flash (`src/telemetry.rs`, `src/app.rs`)**:
  - Snapshot telemetri anonim kini melaporkan tipe perangkat akurat (`android_phone`, `android_tablet`, `android_stb`, `car_head_unit`) serta mencatat sesi **STB Flash** (non-dry-run) agar direktori perangkat teruji di Metri dan ColkeApp selalu mutakhir.

### Fixed
- **Guard Transient `Can't find service: package` (`src/telemetry.rs`, `src/app.rs`, Metri Issues `#4` & `#11`)**:
  - Saat perangkat masih booting atau layar terkunci sehingga service `package` belum siap, ColkeApp menampilkan toast ramah untuk membuka kunci layar lalu klik Pindai Ulang — bukan memicu error scan palsu atau status `Unsupported`.
- **Idempotent Uninstall saat Paket Sudah Tidak Terpasang di User 0 (`src/adb.rs`, Metri Issue `#16`)**:
  - Menangani `Failure [not installed for 0]` pada `pm uninstall --user 0` sebagai sukses idempoten tanpa mencatat kegagalan palsu.

## [1.7.1] - 2026-12-30

### Added
- **1-Click Smart Clean & Boost (`src/ui/device_view.rs`, `src/app.rs`)**:
  - Dedicated 1-click optimization strip on the **Device** tab with a customizable checklist modal: auto-matched safe debloat preset + `pm trim-caches` + `am kill-all` RAM boost + `0.5x` Snappy Animation Boost + optional AdGuard Private DNS — fully Dry-Run compatible and recorded directly into the **"Anda Menang Banyak!!" Victory KPI** dashboard.
- **Batch APK Sideload Installer & App APK Extractor (`src/ui/tools_view.rs`, `src/adb.rs`)**:
  - New 8th sub-tab **Tools → `Install APK` / `APK Sideload`** with drag-and-drop & native multi-file picker supporting `.apk` plus **Split APK bundles (`.apks` / `.xapk` / `.zip`)** via `adb install-multiple` (`-r`, `-g`, `-d`), ideal for sideloading navigation & media apps onto **Car Head Units** and **Android TV / STB** boxes.
  - Built-in **1-Click App APK Extractor** to pull installed base + split APKs directly to `Downloads/ColkeApp-Extracted-APKs/`.
- **Android TV / STB Debloat Presets & Core Hardware Guard (`src/presets.rs`, `src/ui/presets_view.rs`)**:
  - Added 2 curated presets: **`Android TV / STB Safe Clean (HG680-P / B860H / Mi Box)`** and **`Android TV / STB — Ultra-Light RAM Saver (1–2 GB RAM)`**, alongside hard-locked `Critical` guards protecting `tvlauncher`, `launcherx`, `tv.settings`, `com.droidlogic.*`, and `com.amlogic.*` (HDMI/CEC/Remote).
- **Wi-Fi ADB Auto-Discovery (`adb mdns services`) & Smart Input Validation (`src/adb.rs`, `src/app.rs`)**:
  - Wireless ADB modal now automatically discovers nearby Android 11–16 Wireless Debugging endpoints via mDNS with 1-click **Connect** / **Fill Pair**, defaults bare LAN IPs to `:5555`, and warns live when a 6-digit Pairing Code is accidentally entered in the Port field (resolving Metri Issue `#12`).
- **3-Track Interactive Guide (`Panduan` / `Guide`) Studio (`src/ui/help_view.rs`)**:
  - Upgraded the onboarding guide into 3 clean interactive tracks (**Debloat HP & Tablet**, **Proses Flashing STB Armbian** complete with official Ophub `.img.gz` download links & SoC filename patterns, and **Debloat Car Head Unit**) synced live with the left hardware preview stage.

### Fixed
- **Device Admin / Financing / Knox Security Lock Protection (`src/presets.rs`, `src/adb.rs`, Metri Issues `#3` & `#18`)**:
  - Hard-locked OS/Device-Owner protected packages (`com.payjoy.*`, `com.samsung.android.fmm`, `com.sec.enterprise.knox.*`, `com.samsung.android.kgclient`, `com.trustonic.*`, `com.google.android.apps.work.clouddpc`) as `Critical` and removed system-locked `com.android.providers.partnerbookmarks` from universal presets.
  - `restore_record` now verifies whether a package is already active on User 0 before reporting a restore failure.
- **HyperOS 2 / ColorOS 17 / One UI False-Positive MDM Warning (`src/adb.rs`, Metri Issue `#5`)**:
  - Refined `detect_mdm_policy()` to ignore empty/null `Profile Owner (User 0): null` placeholders and classify Xiaomi Dual Apps / XSpace (`User 999`) as non-blocking secondary profiles.
- **Tools Auto-Scan Guard on Unauthorized Devices (`src/ui/tools_view.rs`, Metri Issue `#17`)**:
  - Auto-scans in **Tools** now execute strictly when `connection_state == Device`, displaying a clear RSA authorization prompt while `Unauthorized`.

### Improved
- **Full Bilingual Consistency Audit (ID & EN)** across top navigation, status bar, console drawer, all 8 Tools sub-tabs, modals, badges, toasts, and `models.rs` labels — eliminating mixed-language labels while keeping universal technical terms clean.

## [1.7.0] - 2026-12-30

### Added
- **Car Head Unit Debloater & Automotive Critical Shield (`src/adb.rs`, `src/presets.rs`, `src/models.rs`)**:
  - Automatic detection for Android Car Head Units including **Pioneer Android 14 (9"/10" · 8GB/128GB)**, FYT/SYU (`UIS7862`/`UIS8581`), Topway (`TS10`/`TS18`), XYAuto, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, Asuka, Atoto, and Joying.
  - Dedicated **Car Head Unit Critical Shield** that hard-locks essential automotive subsystems so they can never be uninstalled by mistake: **Apple CarPlay & Android Auto** (`ZLink`, `CarLink`, `TLink`, `SpeedPlay`, `AutoKit`, `WebLink`, `Gearhead`), **Steering Wheel Controls (SWC) & CANBUS / MCU**, **FM Radio**, **Bluetooth Hands-Free & A2DP Audio**, **Reverse / 360 Camera**, **DSP / Equalizer**, **Video Out**, and **GPS / Offline Maps**.
  - Added 2 tailored presets: **`Car Head Unit Safe Clean`** and **`Car Head Unit Minimalist (CarPlay / AA Focus)`**.
- **Dedicated `Help / Panduan` Menu in Top Bar (`src/ui/help_view.rs`, `src/app.rs`)**:
  - Interactive device onboarding guide right from the top navigation bar: 3 live readiness cards (ADB Engine, Device Connection, RSA Authorization), step-by-step USB & Wi-Fi ADB instructions for every major Android brand plus **Car Head Unit (Phone Hotspot Wi-Fi ADB & Dual-USB OTG)**, 4-step safe debloat workflow, and troubleshooting FAQ.
- **Adaptive Hardware Stage, Labels, Live Remote & `scrcpy` for Phone, Tablet, STB & Car Head Unit (`src/models.rs`, `src/adb.rs`, `src/ui/phone_stage.rs`, `src/ui/device_view.rs`, `src/remote.rs`)**:
  - Automatic **`DeviceFormFactor`** classification (`Phone`, `Tablet`, `Stb`, `CarHeadUnit`) plus physical screen resolution detection (`wm size`) — accurately identifying smartphones, tablets (e.g. Redmi Pad Pro, Xiaomi Pad, Galaxy Tab via `ro.build.characteristics` & `sw600dp`), Set-Top Boxes / Android TV boxes, and Car Head Units.
  - 4 bespoke vector hardware mockups in the left stage: **Smartphone**, **Tablet** (landscape by default + automatic portrait rotation during portrait Live Remote), **Car Head Unit** (9"/10" double-DIN fascia with an **interactive left capacitive touch strip** for `⏻`, `⌂`, `◀`, `+`, `−`), and **STB / Android TV** (16:9 TV display linked via HDMI to a physical Set-Top Box chassis with LED, IR window & port strip).
  - Form-factor-aware UI labels (`Info HP` / `Info Tablet` / `Info STB` / `Info Head Unit`, `Scan Ulang ...`, Live Remote placeholders & sharper landscape preview) and tailored `scrcpy` window titles & tooltips (`ColkeApp Remote — Tablet / STB / Head Unit / Phone · ...`), plus **`TABLET`**, **`STB / TV`**, and **`CAR HU`** tiles in Standby setup preview.
- **Force Update (Mandatory Update) Support (`src/network.rs`, `src/app.rs`, `src/ui/about_view.rs`)**:
  - Supports remote mandatory update enforcement integrated with Metri's centralized update policy endpoint (`GET /api/v1/app/update-policy`) plus GitHub Releases fallback directives (`min-version`, `force-update`, `force-reason`).
  - Non-dismissible, workspace-locking **Mandatory Update** modal with custom service/plan/promo notices, in-modal download progress, post-download confirmation, re-check, and clean quit option — while keeping regular updates optional and dismissible as before.

### Coming Soon (Preview Clue)
- **Menu `Experimental` (Custom ROM, Bootloader & STB Armbian Server)**: Modul lab internal terus disempurnakan dan masih disembunyikan selama masa uji coba perangkat fisik; akan dibuka secara resmi untuk publik setelah kesiapan Custom ROM, bootloader, dan alur flashing terverifikasi penuh.

## [1.6.1] - 2026-12-30

### Fixed
- **Windows GPU / OpenGL Crash Stability (`Cargo.toml`, `src/main.rs`, Metri Issues `#13` & `#14`)**:
  - Restricted Windows `wgpu` backend selection to `DX12 | VULKAN` (excluding the crash-prone `wgpu-hal` GLES/WGL path that panicked on `wglMakeCurrent` under older Intel/AMD GPU drivers and Remote Desktop sessions), with automatic fallback to the native `egui_glow` OpenGL renderer plus optional `--glow` / `--opengl` CLI flags.
- **Samsung Device Policy Manager (`DELETE_FAILED_DEVICE_POLICY_MANAGER`) Fallback (`src/adb.rs`, Metri Issue `#15`)**:
  - Added `delete_failed_device_policy_manager` to `should_fallback_to_disable()`, allowing OEM/Microsoft packages protected by Device Policy Manager (such as `com.microsoft.appmanager` on Samsung One UI) to gracefully fall back to `pm disable-user --user 0` and reversible Soft-Freeze with full 1-Click Restore support.

### Coming Soon (Preview Clue)
- **Menu `Experimental` (Custom ROM, Bootloader & Flash ColkeApp)**: Fondasi awal menu **Experimental** mulai dipersiapkan di balik layar. Menu ini sementara masih disembunyikan untuk pengujian internal dan akan dimunculkan secara resmi nanti setelah kesiapan kompatibilitas Custom ROM, pemeriksaan Bootloader, dan alur Flash ColkeApp benar-benar matang dan lulus uji coba.

## [1.6.0] - 2026-12-29

### Added
- **"Anda Menang Banyak!!" Victory KPI Suite (`src/ui/kpi_view.rs`, `src/models.rs`, `src/history.rs`)**:
  - **Persistent Optimization Win Ledger**: Permanently tracks every real (non-dry-run) optimization win in `history.json` — **Cache cleared**, **Junk Memory (RAM) freed + Before → After %**, **Bloatware removed + APK backups**, **Media & Deep Junk cleaned**, **ART App Booster**, **App Hibernate**, and **Quick Tune-Up** — with automatic backfill of existing debloat history for upgrading users.
  - **Top Bar Trophy KPI Pill (`+X.XX GB`)**: 1-click access to the Victory KPI Dashboard from any tab.
  - **Studio Victory Banner** on `Device` and `History` tabs: Compact 1-row 4-KPI banner (*Total Diselamatkan*, *Cache Dibuang*, *Memory Sampah*, *Bloatware Lenyap*), dynamic optimizer rank tiers (*Speed Booster* → *Pemburu Bloatware* → *Turbo Cleaner* → *Juara Storage* → *Grandmaster Optimizer*), and tangible photo/video equivalents (plus a *"Potensi Menang Banyak"* invite banner for first-time devices).
  - **Full Interactive Victory KPI Modal**: Device vs All-Devices switcher, custom-painted color-coded **Stacked Reclaim Breakdown Bar**, 2×3 detailed KPI cards with personal records, **Recent Wins Timeline**, and 1-click **Copy Victory Card (Share)**.
  - **Upgraded Debloat Completion Modal**: Celebratory *"Anda Menang Banyak!! Debloat Selesai"* header with a direct **Lihat Total KPI →** button.

### Fixed
- **Android 7–8 / ColorOS 5.2.1 Soft-Freeze Compatibility (`src/adb.rs`, Metri Issue `#8`)**:
  - Added legacy Android 7–8 (SDK 24–27) Soft-Freeze fallbacks without `--user 0` (`cmd appops set <pkg> RUN_IN_BACKGROUND/WAKE_LOCK ignore`, `pm clear <pkg>`, `am set-inactive <pkg> true`) and symmetrical `lift_soft_freeze()` restoration for OEM-locked packages like `com.nearme.gamecenter` on OPPO CPH1909 (ColorOS V5.2.1 / Android 8.1).
- **Wireless ADB Routine Network Refusal Hygiene (`src/app.rs`, Metri Issue `#12`)**:
  - Routine LAN/port Wireless ADB connection failures (`connection refused (10061)`, `timed out`, `unreachable`) are now logged as informational diagnostics instead of false-alarm warning issues and display a clearer Indonesian/English Wireless Debugging reconnect tip.

### Improved
- **Live RAM Before → After % Telemetry (`src/app.rs`)**: Memory Cleaner now reports `ram_before_pct` and `ram_after_pct` alongside freed RAM to power Before vs After performance tracking.

## [1.5.2] - 2026-12-29

### Fixed
- **OPPO ColorOS 17 / Android 17 (SDK 37) System App Uninstall Fallback (`src/adb.rs`, `src/telemetry.rs`)**:
  - Expanded `should_fallback_to_disable()` to detect **`Failure [only root can delete system app for a particular user]`** (and `only root can` / `cannot uninstall system`), automatically engaging the 3-tier non-root fallback (`pm disable-user --user 0` → reversible **Soft-Freeze**) on ColorOS 17 / Android 17 devices such as OPPO CPH2819 (fixing Metri Issue `#3` reopen). Added `PM_ROOT_REQUIRED_SYSTEM_APP` telemetry classification.
- **MIUI 12.5 / Android 10 Ghost Stub (`Unknown package`) & Standby Bucket Fallback (`src/adb.rs`)**:
  - When `pm uninstall -k --user 0` returns `Failure [-1000]` and `pm disable-user --user 0` throws `IllegalArgumentException: Unknown package` (e.g. `com.miui.android.fashiongallery` on Redmi Note 7 / MIUI 12.5 / Android 10, Metri Issue `#9`), ColkeApp now retries `pm disable-user <pkg>` without `--user 0` and verifies actual User 0 presence via `pm list packages --user 0` (conservatively guarding against transport errors), succeeding cleanly when the stub is already absent from User 0.
  - Added automatic `am set-standby-bucket <pkg> rare` fallback in Tier 3 Soft-Freeze for Android ≤ 10 (SDK ≤ 29) devices that predate the Android 11 `restricted` bucket.
- **Clean USB/Wi-Fi Cable Disconnect Handling, Batch Early-Stop & Offline Diagnostics (`src/app.rs`, `src/telemetry.rs`)**:
  - Added surgical `is_adb_disconnect_error()` detection (`device ... not found`, `device offline`, `no devices/emulators found`, `protocol fault`, transport `closed`) without false-matching package/file errors (fixing Metri Issues `#4` & `#10`).
  - Batch debloat loops now **abort early** the moment an ADB cable disconnects instead of firing remaining packages against a dead link; package scan disconnects display a clear amber reconnect toast; and all transient mid-operation disconnects normalize to `diagnostic` / `info` (`ADB_DEVICE_DISCONNECTED`).
  - `Offline` or interrupted-`getprop` (`sdk_int == 0`) inspections are now logged as informational `ADB_DEVICE_OFFLINE` diagnostics instead of false-positive `SCAN_UNSUPPORTED` warnings (fixing Metri Issue `#11`).

### Improved
- **Automatic Update Modal Dialog on New GitHub Releases (`src/app.rs`)**: When background update checking detects a newer release, ColkeApp now automatically opens the centered **Update ColkeApp Tersedia!** modal dialog (once per version per session, queued politely if another dialog is active, and respecting *"Abaikan Versi Ini"* / *"Ingatkan Nanti"*), making new updates immediately noticeable with 1-click OS installer download & release notes.
- **Human-Readable MIUI Version Labels (`src/adb.rs`)**: Formats raw `ro.miui.ui.version.name` codes such as `V125`, `V130`, and `V140` into clean labels (`MIUI 12.5`, `MIUI 13`, `MIUI 14`).

## [1.5.1] - 2026-12-29

### Fixed
- **3-Tier OEM Protection Fallback & Reversible Soft-Freeze for `non-disable` / `non-forcestop` Packages (`src/adb.rs`)**:
  - Expanded protected OEM detection (`should_fallback_to_disable`) to cover `package is non-disable`, `package is protected`, `non-disableable`, and `cannot disable` on both `Uninstall` and `Disable` actions (fixing Metri Issue `#3` on Motorola `moto g45 5G` / Android 15 `com.amazon.appmanager`).
  - When a ROM hard-locks both `pm uninstall --user 0` and `pm disable-user --user 0` (and even rejects `am force-stop` with `Failure: package is non-forcestop`), ColkeApp now automatically applies a reversible **Soft-Freeze**: `am force-stop` (falling back to `am kill`) + `cmd appops set --user 0` (`RUN_ANY_IN_BACKGROUND`, `RUN_IN_BACKGROUND`, `WAKE_LOCK` → `ignore`) + `pm clear --user 0` + `am set-standby-bucket restricted` + strict `pm suspend` verification (`new suspended state: true` only, avoiding false positives on `state: false`).
  - Added stdout exception/error validation (`shell_cmd_succeeded`) so Android shell commands that exit `0` with stdout errors never produce false positives.
- **Safe 1-Click Restore for Soft-Frozen Packages (`src/adb.rs`)**:
  - `restore_record()` and `DebloatAction::Enable` now call `lift_soft_freeze()` (`pm unsuspend --user 0`, `appops` restored to `default`, `standby-bucket active`). Soft-Freeze history records restore cleanly without forcing `pm enable` on packages already disabled by OEM/carrier provisioning (`EnableDisableApps`).

### Improved
- **Motorola ROM Detection & Telemetry Classification (`src/adb.rs`, `src/telemetry.rs`)**:
  - Displays **`Motorola Hello UI`** on Android 14+ (SDK ≥ 34) and **`Motorola MyUX`** on earlier versions.
  - Added dedicated `PM_PACKAGE_NON_DISABLE` telemetry error classifier and an opt-in live-device roundtrip smoke test (`live_device_non_disable_roundtrip`, `#[ignore]`).

## [1.5.0] - 2026-12-29

### Added
- **Studio UI/UX Redesign (Sage Light & Deep Forest Dark Themes — `src/ui/mod.rs`, `src/app.rs`, `src/ui/phone_stage.rs`, `src/ui/device_view.rs`)**:
  - **Clean 4-Zone Studio Layout**: Streamlined top horizontal menu bar (`Device`, `Presets`, `Packages`, `Tools`, `History`, `What's New`, `Log`) with compact right-side utility icons (`Style`, `ID/EN`, `Wi-Fi`, `Sync`, `Bug`, `Rescan`), persistent left **Device Preview & Live Remote Stage**, spacious right content pane, and a bottom status bar with 1-click toggles (`Watch USB`, `Dry Run`, `Backup APK`) + live clock.
  - **Animated USB-C Phone Stage & Brand Setup Grid**: Vector Android smartphone chassis with smooth animated USB-C cable insertion cues in Standby mode (plus snapped cable / Wireless ADB indicator when connected) paired with an interactive 12-brand **Popular + Other Brands** identification grid (`Samsung`, `Xiaomi`, `OPPO`, `Vivo`, `Realme`, `Infinix`, `TECNO`, `Itel`, `Google`, `OnePlus`, `Motorola`, `Nothing`) and tailored 3-step USB Debugging instructions.
- **Built-in Interactive Live Screen Preview & Remote Control + `scrcpy` Launcher (`src/remote.rs`, `src/ui/phone_stage.rs`)**:
  - Toggle between **Device Info** and **Live Remote** right inside the left smartphone bezel: streams the connected phone's live display via `adb exec-out screencap -p` (zero external setup required) with **direct 1:1 mouse tap, click-drag swipe, touch ripple overlay, Android nav keys (`Back`, `Home`, `Recents`, `Power/Wake`), quick text input, and full-res PNG screenshot export**.
  - Automatic **`scrcpy`** discovery and 1-click 60fps launch (reusing ColkeApp's resolved/bundled `ADB`), plus a 1-line install guide modal if `scrcpy` is not yet installed.
- **5 New Non-Root Android Performance & Maintenance Tools (`src/perf.rs`, `src/ui/perf_views.rs`, `src/ui/tools_view.rs`)**:
  - **Quick Boost & UI Speed Tuner**: 1-click Android animation scale presets (`0.5x Snappy`, `0.75x`, `0.0x Instant`, `1.0x Default`) and **System Private DNS Ad-Blocker** (`AdGuard`, `AdGuard Family`, `Cloudflare 1.1.1.1`, custom DoT host, or `Auto`).
  - **ART App Booster**: Compiles top 25 most-used apps with `cmd package compile -m speed-profile -f` + `--compile-layouts` (plus full `bg-dexopt-job`) for noticeably faster launches & smoother scrolling across all Android brands.
  - **App Hibernate (Background Restrictor)**: Non-root background restriction (`cmd appops` `RUN_IN_BACKGROUND`/`RUN_ANY_IN_BACKGROUND ignore` + `am set-standby-bucket restricted`) with smart auto-protection locks for messaging (WhatsApp, Telegram), banking/OTP apps, alarms, keyboards, and launchers, plus 1-click restore.
  - **Thermal, Battery & Live CPU Health Monitor**: Real-time device temperature (`°C`), thermal throttling state, battery health/voltage/charge telemetry, optional 5s auto-refresh, and live top CPU processes with inline `Force Stop` & `Hibernate` actions.
  - **Deep Junk & Leftover APK Cleaner**: Safely detects and cleans leftover `.apk`/`.apks`/`.xapk` installers, WhatsApp Sent / Telegram media caches, and orphaned `/sdcard/Android/data/<pkg>` folders from uninstalled apps with strict path-safety guards.

## [1.4.3] - 2026-12-29

### Improved
- **Plug-and-Play Bundled ADB for Windows Releases (`.github/workflows/release.yml`)**: Official Google Android Platform-Tools (`platform-tools/adb.exe`, `AdbWinApi.dll`, `AdbWinUsbApi.dll`, and `NOTICE.txt`) are now bundled directly inside `ColkeApp-v*-windows-x64.zip` and verified during CI — Windows users can launch ColkeApp and connect phones immediately without waiting to download ADB manually.
- **Cleaner Onboarding Telemetry Classification (`src/app.rs`)**: Normal first-run onboarding states (`ADB_NOT_INSTALLED` on hosts without ADB yet and `ADB_UNAUTHORIZED` while waiting for the user to tap *Allow* on the phone) are now emitted as informational diagnostics (`diagnostic` / `info`) so they stay visible in Metri Events & Analytics without creating false Open Issues, while genuine ADB execution failures continue reporting as `fail` / `ADB_BINARY_ERROR`.

## [1.4.2] - 2026-12-29

### Fixed
- **Protected OEM Preload Fallback for Non-System / Updated Apps (`src/adb.rs`, `src/presets.rs`)**: Removed the `is_system`-only restriction on the automatic `Failure [-1000]` / `DELETE_FAILED_INTERNAL_ERROR` fallback so preloaded OEM packages in `/data/app` (such as Xiaomi HyperOS `com.preff.kb.xm` Facemoji/Emoji Keyboard or updated ColorOS `com.nearme.gamecenter`) automatically try `pm uninstall -k --user 0` and then fall back to `pm disable-user --user 0`, preserving full error details in both `Ok` and `Err` branches. Cataloged `com.preff.kb.xm` clearly as *Facemoji / Emoji Keyboard (Xiaomi Preload)*.
- **Portable & Windows ADB Discovery (`src/adb.rs`)**: `find_adb_binary()` now also probes `<exe_dir>/adb(.exe)`, `<exe_dir>/platform-tools/adb(.exe)`, and common Windows locations (`C:\platform-tools\adb.exe`, Scoop, Chocolatey) before falling back to `PATH`.
- **Cleaner Device & ROM Telemetry (`src/app.rs`, `src/adb.rs`)**: `ADB_UNAUTHORIZED` events no longer emit empty `Unauthorized` placeholder device snapshots; improved human-readable ROM labels for Samsung One UI (`60100` → `Samsung One UI 6.1`, `70000` → `7.0`), ColorOS / Realme UI / OxygenOS, and Vivo Funtouch OS.

## [1.4.1] - 2026-12-29

### Fixed
- **Samsung Secure Folder (User 150) & Multi-User Package Scan (`src/adb.rs`)**: Scoped all `pm list packages` and `pm path` commands explicitly to `--user 0` (with `cmd package list packages --user 0` fallback and binder `SecurityException` detection), fixing `java.lang.SecurityException: Shell does not have permission to access user 150` that caused `0 active packages indexed` on Samsung One UI / Android 14 devices with Secure Folder or Work Profiles.
- **False-Positive MDM / Device Owner Detection on Samsung Knox (`src/adb.rs`)**: Upgraded `dumpsys device_policy` parsing (`detect_mdm_policy`) to distinguish active Device Owners and User-0 Profile Owners from secondary profile owners such as Samsung Secure Folder (`User 150`) and Work Profiles (`User 10+`), preventing false `Partial` / MDM warnings on clean Samsung phones.
- **Automatic `pm disable-user --user 0` Fallback for Protected OEM System Stubs (`src/adb.rs`, `src/telemetry.rs`)**: When `pm uninstall -k --user 0` on a system package fails with OEM stub errors (such as Xiaomi MIUI `Failure [-1000]` on `com.miui.android.fashiongallery` or HyperOS `DELETE_FAILED_INTERNAL_ERROR`), ColkeApp now automatically falls back to `pm disable-user --user 0` and records `DebloatAction::Disable` so 1-Click Restore uses `pm enable --user 0`. Added `PM_UNINSTALL_PROTECTED_STUB` telemetry classification.
- **Developer Environment Protection (`.gitignore`)**: Added `.env.local` and `env.local` to `.gitignore` to prevent local Metri developer keys from ever being committed.

## [1.4.0] - 2026-12-29

### Added
- **Metri Bug Tracker & Anonymous Telemetry Integration (`src/telemetry.rs`, `https://metri.reatoz.com`):**
  - **Automatic Crash & Panic Hook (`src/main.rs`)**: Captures unhandled Rust panics with PII-scrubbed backtraces, queues locally, and attempts instant delivery (`crash` / `RUST_PANIC`).
  - **Automatic Diagnostics & Error Grouping (`src/app.rs`)**: Non-blocking background reporting (5s timeout, idempotent `event_uid`) for daily startup `heartbeat`, deduplicated per-device ROM compatibility diagnostics (`Supported` / `Partial` / `Unsupported` / `ADB_UNAUTHORIZED`), deterministic Android PM error classification (`PM_DELETE_FAILED_INTERNAL`, `PM_BLOCKED_BY_MDM`, `PM_INSTALL_USER_RESTRICTED`, etc.) for accurate regression tracking, ADB/Wi-Fi/Tools errors, and non-issue feature usage summaries.
  - **Offline Batch Queue (`telemetry_queue.json`)**: Buffers up to 50 events on network failure/`429`/`5xx` and automatically flushes via `POST /api/v1/ingest/batch` on reconnect.
  - **In-App Bug Report & Feedback Modal (`Lapor Bug` / `Report Bug`)**: Accessible directly from the Top Bar and **About & Info**, letting users submit bug reports or feature requests with optional phone model & last 25 scrubbed log lines straight to Metri.
  - **Strict Zero-PII Scrubber & Opt-Out Privacy Controls (`src/ui/about_view.rs`)**: Automatically redacts ADB device serials (`-s <serial>`), OS user home paths (`/Users/<user>`, `/home/<user>`, `C:\Users\<user>`), LAN IPs, and email addresses; uses an opaque anonymous `install_id`, includes a 1-click Opt-Out toggle, and provides a live **Test Metri Ping** button.
- **Automated Telemetry Wiring for Every Future Release (`.github/workflows/release.yml`, `scripts/bundle_macos.sh`)**:
  - Injects `COLKEAPP_METRI_URL=https://metri.reatoz.com` and `COLKEAPP_METRI_KEY` (via GitHub Actions Secret `METRI_INGEST_KEY`) into all cross-platform release builds (`macOS arm64/x64`, `Windows x64`, `Linux x64`), plus gitignored local `env.telemetry` / `.env.telemetry` support for local builds.

## [1.3.1] - 2026-12-28

### Fixed
- **Pinned Bottom Execution Bar in Packages & Selected Queue (`src/ui/packages_view.rs`)**: Docked the bottom action bar (`Debloat Selected`, `Disable`, `Restore`, `+ Preset`, `Reset`, `Dry Run`, `APK Backup`) permanently via `egui::Panel::bottom` before rendering the scrollable package table inside `CentralPanel`, with responsive 2-row wrapping on narrower windows — fixing clipped/missing action buttons when many packages are listed or queued.
- **Pinned Bottom Action Bars in Tools (`src/ui/tools_view.rs`)**: Applied the same `Panel::bottom` + `CentralPanel` layout to **Cache Cleaner**, **Memory Cleaner**, and **Largest Media Cleaner** tables so bottom controls stay 100% visible at any window size.
- **Confirmation Modal Height Guard (`src/app.rs`)**: Added dynamic scroll bounds for long package/media queues and scrollable *Active Usage Warning* boxes so modal `Execute Now` buttons never overflow off-screen.

### Updated
- Refreshed studio UI screenshots (`docs/screenshots/overview.png`, `packages.png`, `tools.png`) and README showcase.

## [1.3.0] - 2026-12-28

### Added
- **New `Tools` Tab (`src/ui/tools_view.rs`)** right below `History` in the sidebar, providing 3 safe non-root Android maintenance utilities over ADB:
  - **Cache Cleaner**: 1-click system-wide internal app cache purge (`pm trim-caches 999G`, zero logins/data lost) + external cache & `.thumbnails` folder scanner/cleaner (`/sdcard/Android/data/*/cache`, `.thumbnails`, debug logs) with strict path-safety guard and exact before/after KB space freed measurement.
  - **Memory Cleaner (RAM)**: Live `/proc/meminfo` RAM telemetry (Total, Used %, Available, Cached, Swap), 1-click background optimizer (`am kill-all`), and aggregated top RAM-consuming app process table (`ps -A -o PID,RSS,NAME`) with selective `am force-stop` and automatic locking of core system processes.
  - **Largest Media Cleaner (Photos / Images / Videos + Last Accessed)**: Scans `/sdcard` media directories (`DCIM`, `Pictures`, `Movies`, `Download`, `WhatsApp`, `Telegram`, `ScreenRecorder`, `Documents`) with exact file size, **Last Accessed (`atime`) date + relative age** (e.g. `142 hari lalu`), filter by Video/Photo & minimum MB, sort by **Largest** or **Oldest Accessed**, 1-click **Preview on PC** (`adb pull` + native viewer), **Backup to PC first (default ON)** before deleting, **Backup Only** mode, confirmation modal, and Android MediaStore refresh.
- **Automatic GitHub Update Check Routine & 1-Click Installer Download**:
  - Automatically checks GitHub Releases silently 3 seconds after launch and periodically every 6 hours (with 30-min offline backoff & toggleable in Settings / About).
  - Surfaces a top-bar **`Update vX.Y.Z ↑`** notification pill, sidebar **`UPDATE`** badge, dismissible workspace banner (per-session or per-version skip), and a dedicated **Update Available** modal displaying GitHub release notes + automatic OS/architecture-matched installer download (`.dmg` / `.zip` / `.tar.gz` straight to `Downloads`).

### Improved
- **Unified Studio UI Redesign (`src/ui/mod.rs`)**: Added 12 custom anti-aliased vector `Painter` icons and a unified proportional **Deck Card** system across `Device Check`, `Quick Presets`, `Packages`, `History`, `Tools`, and Sidebar Navigation.

## [1.2.0] - 2026-12-28

### Added
- **Per-Brand USB Debugging Guide Modal** directly in Top Wizard Steps 2 & 3 covering **Xiaomi / HyperOS**, **Samsung**, **Oppo / Realme**, **Vivo / iQOO**, **Infinix / Tecno / Itel**, and **Google Pixel / Stock** (plus official Windows OEM USB Driver link).
- **APK Size Measurement & Space Freed Estimate (MB/GB)**:
  - Fast chunked `du -sk` / `stat` size measurement during package scan (including split APKs & native libraries for `/data/app/` packages).
  - Dedicated **Size** column and **Largest Size** sort option in the `Packages` view, live selected footprint counter (`Debloat Selected (7 • ~184.2 MB)`), Quick Wizard preset size badge, and an **Est. Space** KPI card inside the shareable **Debloat Complete** summary modal.
- **Snapshot Diff (`Before vs Now`)** in the `History` tab: compares live installed packages on a connected phone against its initial snapshot (`initial_packages_snapshot`), highlighting newly installed apps/games (`+NEW`) with 1-click **Select in Packages**.
- **Portable Full Backup Export & Import (`.zip`)** in the `History` tab: archives `history.json`, `settings.json`, `presets/`, and `apk_backups/` into one `.zip` file and safely restores/merges with zip-slip protection and bootloop-package sanitization.
- **`community-presets/`** folder in the repository with ready-to-import `colkeapp-preset-v1` JSON presets for Xiaomi HyperOS, Infinix/Tecno Transsion, and Samsung One UI.
- **Automated `SHA256SUMS.txt`** checksum generation in `.github/workflows/release.yml`, plus Windows SmartScreen / macOS Gatekeeper verification guide and app screenshots in `README.md`.

## [1.1.0] - 2026-12-28

### Added
- **About & Info Tab (`src/ui/about_view.rs`)** with 3 clean sub-tabs directly inside the desktop app:
  - **About & Credits**: App branding (*Colke-Lepaskan*), author info (`Agus Iriawan / @agusiriawan`), MIT license, GitHub links, privacy/safety guarantees, and full open-source acknowledgements (Rust, `eframe`/`egui`, UAD-ng, Google Platform-Tools, `ureq`/`rustls`/`zip`).
  - **Supported Devices**: Interactive searchable brand & ROM compatibility matrix (Xiaomi/HyperOS, Infinix/Tecno/Itel Transsion, Samsung One UI, Oppo/Realme ColorOS, Vivo Funtouch OS, Pixel/Stock, Motorola/Nothing, ASUS/Sony/Honor) with Android API requirements and transparent bootloop-lock lists.
  - **In-App Changelog (*What's New*)**: Built-in release history timeline visible to users without leaving the app.
- **Check for Updates (`Check Updates`)**: Queries GitHub Releases API (`releases/latest`) to notify users whenever a newer ColkeApp release is available.
- Added [SUPPORTED_DEVICES.md](SUPPORTED_DEVICES.md) and linked Supported Devices, Changelog, Credits, and Emergency Recovery FAQ in [README.md](README.md).

## [1.0.0] - 2026-12-28

### Added (6-Pillar Open-Source Foundation)
- **Zero-Friction ADB & Connectivity:**
  - Auto-download official Google Android Platform-Tools (`adb`) directly from Step 1 of the Wizard (macOS, Windows, Linux).
  - Real-time USB hotplug auto-detection watcher (wizard advances automatically when plugging in a phone or tapping Allow).
  - Wireless ADB modal supporting Android 11+ pairing (`adb pair`) and wireless connect (`adb connect`).
- **Multi-Brand Safety & Preset Ecosystem:**
  - Added **Infinix / Tecno / Itel (Transsion XOS/HiOS)** preset and launcher bootloop protection.
  - Added 1-click **UAD-ng Community Database Sync** (1,500+ community package definitions) while strictly preserving ColkeApp bootloop locks.
  - Added **JSON Preset Export & Import** with automatic critical-package sanitization.
- **Bulletproof Backup & Full Restore:**
  - Added automatic `.apk` backup (`adb pull`, including split APKs) before uninstalling 3rd-party packages, enabling **1-click restore** for both system and 3rd-party apps.
- **Global UI/UX Polish:**
  - Live **ID / EN** bilingual switcher and **Dark / Light** theme switcher (persisted in `settings.json`).
  - Shareable **Debloat Complete Summary** dialog with one-click clipboard copy.
- **Cross-Platform CI & Release Infrastructure:**
  - GitHub Actions CI (`ci.yml`) and multi-OS release workflow (`release.yml`) for macOS Apple Silicon, macOS Intel, Windows, and Linux.

## [0.2.0] - 2026-12-28
- Added 5-step **Top Quick Debloat Wizard** (`ADB Engine -> Detect Phone -> USB Debugging -> Support Check -> Quick Debloat`).
- Redesigned UI with refined dark slate palette, vector `Painter` icons, 4-card KPI strip, 2-column preset cards, package sorting, preset caching, and dimmed modal backdrop.

## [0.1.0] - 2026-12-28
- Initial pure-Rust (`eframe`/`egui`) macOS desktop debloater with device compatibility diagnostics, HyperOS 3 bootloop protection, GetApps auto-install game detection, presets, and persistent device history + restore.
