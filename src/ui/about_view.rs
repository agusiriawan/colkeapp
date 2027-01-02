use crate::app::{AboutSubTab, ActiveTab, ColkeApp};
use crate::i18n::{Language, tr};
use crate::models::format_epoch_date;
use crate::network::APP_VERSION;
use crate::telemetry;
use crate::ui::{
    ThemeColors, ToolIconKind, badge, brand_emblem, card_frame, kpi_card, primary_button,
    status_dot, subtle_card_frame, tool_icon,
};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

struct SupportedBrandEntry {
    brand: &'static str,
    os_rom: &'static str,
    tier_id: &'static str,
    tier_en: &'static str,
    tier_kind: BrandSupportTier,
    examples: &'static str,
    preset_id: &'static str,
    preset_en: &'static str,
    protected_locks: &'static str,
}

#[derive(Clone, Copy)]
enum BrandSupportTier {
    Verified,
    Dedicated,
    Universal,
}

const SUPPORTED_BRANDS: &[SupportedBrandEntry] = &[
    SupportedBrandEntry {
        brand: "Xiaomi / Redmi / POCO",
        os_rom: "HyperOS 1 / 2 / 3 & MIUI 12–14",
        tier_id: "TERUJI LANGSUNG",
        tier_en: "VERIFIED HARDWARE",
        tier_kind: BrandSupportTier::Verified,
        examples: "Xiaomi 13T / 14 / 15, Redmi Note 11–14, POCO X/F/M series",
        preset_id: "Preset khusus: Anti-Game & Auto-Install Killer + HyperOS Safe Clean (MSA, GetApps, Game Center, Wallpaper Carousel).",
        preset_en: "Dedicated presets: Anti-Game & Auto-Install Killer + HyperOS Safe Clean (MSA, GetApps, Game Center, Wallpaper Carousel).",
        protected_locks: "SecurityCenter, FindDevice, GlobalPackageInstaller, GPU Driver (ugd), MiuiHome, AuthManager, Daemon, Joyose",
    },
    SupportedBrandEntry {
        brand: "Infinix / Tecno / Itel (Transsion)",
        os_rom: "XOS / HiOS / itel OS",
        tier_id: "PRESET KHUSUS",
        tier_en: "DEDICATED PRESET",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Infinix Note / Hot / GT, Tecno Spark / Pova / Camon, Itel RS / S",
        preset_id: "Preset khusus: Transsion Safe Clean (AHA Games, Phoenix Browser, Palm Store, Carlcare, WeZone, Boomplay).",
        preset_en: "Dedicated preset: Transsion Safe Clean (AHA Games, Phoenix Browser, Palm Store, Carlcare, WeZone, Boomplay).",
        protected_locks: "XOSLauncher, HiOS Launcher, SystemUI, PackageInstaller",
    },
    SupportedBrandEntry {
        brand: "Samsung Galaxy",
        os_rom: "One UI 4 / 5 / 6 / 7",
        tier_id: "PRESET KHUSUS",
        tier_en: "DEDICATED PRESET",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Galaxy S, Z Fold/Flip, A, M, Tab series",
        preset_id: "Preset khusus: Samsung One UI Safe Clean (Gaming Hub, Samsung Free, Bixby Voice, AR Zone, AppCloud Aura).",
        preset_en: "Dedicated preset: Samsung One UI Safe Clean (Gaming Hub, Samsung Free, Bixby Voice, AR Zone, AppCloud Aura).",
        protected_locks: "One UI Home Launcher, Knox / Samsung Pass (tidak disentuh), Play Services",
    },
    SupportedBrandEntry {
        brand: "Oppo / Realme / OnePlus",
        os_rom: "ColorOS / Realme UI / OxygenOS",
        tier_id: "PRESET KHUSUS",
        tier_en: "DEDICATED PRESET",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Oppo Reno / A / Find, Realme GT / Narzo / C, OnePlus Nord / 12 / 13",
        preset_id: "Preset khusus: ColorOS Safe Clean (HeyTap App Market, Game Center, OPlus Games, Glance, FinShell).",
        preset_en: "Dedicated preset: ColorOS Safe Clean (HeyTap App Market, Game Center, OPlus Games, Glance, FinShell).",
        protected_locks: "ColorOS Launcher (com.oppo.launcher), SystemUI, PackageInstaller",
    },
    SupportedBrandEntry {
        brand: "Vivo / iQOO",
        os_rom: "Funtouch OS / OriginOS",
        tier_id: "PRESET KHUSUS",
        tier_en: "DEDICATED PRESET",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Vivo V / Y / X series, iQOO Z / Neo / Pro series",
        preset_id: "Preset khusus: Funtouch OS Safe Clean (V-Appstore, Vivo Game Center, Vivo Browser, Global Search).",
        preset_en: "Dedicated preset: Funtouch OS Safe Clean (V-Appstore, Vivo Game Center, Vivo Browser, Global Search).",
        protected_locks: "Vivo Launcher (com.bbk.launcher2), SystemUI, PackageInstaller",
    },
    SupportedBrandEntry {
        brand: "Google Pixel / Android One / AOSP",
        os_rom: "Stock Android 9–16",
        tier_id: "DUKUNGAN PENUH",
        tier_en: "FULL SUPPORT",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Google Pixel 5–10, Android One, Custom ROM (LineageOS, PixelOS)",
        preset_id: "Preset: Google & Microsoft Light Clean (Google TV, YT Music, Google One, Wellbeing, Screensavers).",
        preset_en: "Preset: Google & Microsoft Light Clean (Google TV, YT Music, Google One, Wellbeing, Screensavers).",
        protected_locks: "Play Services, Play Store, SystemUI, Google Authenticator",
    },
    SupportedBrandEntry {
        brand: "Car Head Unit (Pioneer / FYT / TS10 / Android HU)",
        os_rom: "Android 10–14 Head Unit (9\" / 10\" · 8GB/128GB · UIS7862 / TS10 / TS18 / XYAuto)",
        tier_id: "PRESET + PERISAI MOBIL",
        tier_en: "PRESET + CAR SHIELD",
        tier_kind: BrandSupportTier::Dedicated,
        examples: "Pioneer Android 14 (9\"/10\"), FYT UIS7862/8581, Topway TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, Asuka",
        preset_id: "2 Preset: Car Head Unit Safe Clean & Car Head Unit Minimalist (hapus toko/peta/suara China & bloat HP tak terpakai).",
        preset_en: "2 Presets: Car Head Unit Safe Clean & Minimalist (removes Chinese stores/maps/voice & unused phone bloat).",
        protected_locks: "Apple CarPlay & Android Auto (ZLink/CarLink/TLink/SpeedPlay/Gearhead), GPS/Offline Maps, Radio FM, Bluetooth, SWC/CANBUS, MCU, Kamera Mundur, DSP/EQ & Video Out",
    },
    SupportedBrandEntry {
        brand: "Motorola / Nothing / CMF",
        os_rom: "MyUX / Hello UI / Nothing OS",
        tier_id: "UNIVERSAL + UAD-ng",
        tier_en: "UNIVERSAL + UAD-ng",
        tier_kind: BrandSupportTier::Universal,
        examples: "Moto Edge / G / Razr, Nothing Phone (1)/(2)/(2a), CMF Phone",
        preset_id: "Preset Universal Games & Partner + Sync Database UAD-ng (1.500+ definisi paket komunitas).",
        preset_en: "Universal Games & Partner preset + UAD-ng Community DB Sync (1,500+ package definitions).",
        protected_locks: "System Launcher, SystemUI, PackageInstaller, Play Services",
    },
    SupportedBrandEntry {
        brand: "ASUS / Sony / Huawei / Honor / Lainnya",
        os_rom: "ZenUI / ROG UI / EMUI / MagicOS / OEM Android",
        tier_id: "UNIVERSAL + UAD-ng",
        tier_en: "UNIVERSAL + UAD-ng",
        tier_kind: BrandSupportTier::Universal,
        examples: "ROG Phone, Zenfone, Sony Xperia, Honor Magic, Nokia, Sharp, Lenovo",
        preset_id: "Didukung penuh lewat mode manual + Auto-Detect Game + Sync UAD-ng Community DB.",
        preset_en: "Supported via Manual Manager + Game Auto-Detector + UAD-ng Community DB Sync.",
        protected_locks: "Core Android Framework, SystemUI, PackageInstaller, Play Services",
    },
];

struct ChangelogItem {
    tag: &'static str,
    kind: ChangeKind,
    text_id: &'static str,
    text_en: &'static str,
}

#[derive(Clone, Copy)]
enum ChangeKind {
    Added,
    Improved,
    Security,
}

struct ChangelogRelease {
    version: &'static str,
    date: &'static str,
    headline_id: &'static str,
    headline_en: &'static str,
    items: &'static [ChangelogItem],
}

const CHANGELOG_RELEASES: &[ChangelogRelease] = &[
    ChangelogRelease {
        version: "v1.8.6",
        date: "2027-01-02",
        headline_id: "Update Langsung Timpa ColkeApp.exe di Windows (Hemat Storage Tanpa .zip) & Fix ADB still authorizing",
        headline_en: "Windows In-Place ColkeApp.exe Self-Update (Zero Leftover .zip) & ADB still authorizing Fix",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Update Hemat Storage di Windows (Timpa `ColkeApp.exe` + Restart Otomatis)**: mengunduh paket biner ringan `.exe.gz` (~9,4 MB, tanpa mengunduh ulang `platform-tools`), memverifikasi SHA-256 & header Windows x64 GUI PE, menimpa `ColkeApp.exe` lama secara atomik dengan rollback otomatis, restart ke versi terbaru, lalu membersihkan file sementara — **tanpa menyimpan file `.zip` di `Downloads/`**.",
                text_en: "**Storage-Saving Windows In-Place Update (Overwrite `ColkeApp.exe` + Auto-Restart)**: downloads a lightweight `.exe.gz` binary (~9.4 MB, skipping redundant `platform-tools`), verifies SHA-256 & Windows x64 GUI PE headers, swaps `ColkeApp.exe` atomically with rollback protection, restarts into the new version, and deletes temporary `.old` files automatically — zero leftover `.zip` in `Downloads/`.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "**Auto-Retry Transisi `device still authorizing` (`#4`)**: menunggu sejenak & mencoba ulang otomatis saat `adb.exe` baru saja me-restart daemon (`server 40 -> 41`), serta menampilkan panduan otorisasi USB Debugging jika RSA belum disetujui.",
                text_en: "**Auto-Retry for Transient `device still authorizing` (`#4`)**: pauses briefly and retries once right after ADB daemon restarts (`server 40 -> 41`), and cleanly classifies pending RSA prompts as informational `ADB_UNAUTHORIZED`.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.8.5",
        date: "2027-01-02",
        headline_id: "Unduhan ADB Platform-Tools Retry 3x & Deteksi Jaringan Offline / DNS",
        headline_en: "3x Retry for Google ADB Platform-Tools Downloads & Offline/DNS Awareness",
        items: &[ChangelogItem {
            tag: "FIXED",
            kind: ChangeKind::Improved,
            text_id: "**Retry 3x + Deteksi Offline pada Unduhan Google Platform-Tools (`#22`)**: otomatis mencoba ulang saat koneksi tersendat, dan menampilkan pesan panduan ramah ID/EN bila perangkat sedang offline / DNS tidak terjangkau.",
            text_en: "**3x Retry + Offline/DNS Detection for Google Platform-Tools Download (`#22`)**: automatically retries transient transfer drops and shows a clear reconnect/local-ADB hint when offline.",
        }],
    },
    ChangelogRelease {
        version: "v1.8.4",
        date: "2027-01-02",
        headline_id: "Fix Windows 11 Pro Zero Flashing Window: Seluruh Subprocess ADB, PowerShell, scrcpy & SSH 100% Senyap",
        headline_en: "Windows 11 Pro Zero Flashing Window Fix: Silent CREATE_NO_WINDOW Across All ADB, PowerShell, scrcpy & SSH Subprocesses",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "**Hilangkan Kedipan Jendela Terminal / CMD di Windows 11 Pro (`CREATE_NO_WINDOW`)**: menambahkan helper terpusat `background_command()` ber-flag `0x0800_0000` pada seluruh 22 titik pemanggilan `adb.exe`, `where`, `powershell`, `scrcpy`, `ssh`, dan `cmd` sehingga tidak ada lagi jendela hitam yang berkedip saat startup maupun *USB auto-monitor*.",
                text_en: "**Eliminated Flashing Terminal / Console Windows on Windows 11 Pro (`CREATE_NO_WINDOW`)**: routed all 22 `adb.exe`, `where`, `powershell`, `scrcpy`, `ssh`, and `cmd` subprocess calls through a shared `0x0800_0000` helper so startup and background USB polling stay 100% flicker-free.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Dialog File Picker Windows Lebih Bersih + Guard Test Regresi**: menambahkan `-WindowStyle Hidden -STA` pada file picker Windows (APK & Armbian `.img`) dan unit test otomatis agar subprocess tanpa `CREATE_NO_WINDOW` tidak pernah lolos lagi.",
                text_en: "**Cleaner Windows File Pickers & Automated Regression Guard**: added `-WindowStyle Hidden -STA` to Windows file pickers (APK & Armbian `.img`) plus an automated source-audit unit test preventing bare Windows console spawns.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.8.3",
        date: "2027-01-02",
        headline_id: "Perbaikan Stabilitas Lintas OEM: Restore MIUI, ColorOS 13 Soft-Freeze, Android 5.1, Respawn Renderer Windows & Telemetri Bersih",
        headline_en: "Cross-OEM Stability Release: MIUI Restore Fallback, ColorOS 13 Soft-Freeze, Android 5.1 Support, Windows Renderer Respawn & Clean Telemetry",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "**Restore MIUI Tanpa Error `INSTALL_FAILED_USER_RESTRICTED` (Metri `#50`)**: aplikasi sistem yang ter-update (mis. `com.mi.globalminusscreen`) kini otomatis dipulihkan via `install-existing` bila `adb install` diblokir, lengkap dengan panduan 'Pasang lewat USB'.",
                text_en: "**MIUI Restore Bypass for `INSTALL_FAILED_USER_RESTRICTED` (Metri `#50`)**: updated system apps (e.g. `com.mi.globalminusscreen`) now automatically fall back to `install-existing` when `adb install` is blocked, with clear 'Install via USB' guidance.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "**ColorOS 13 Soft-Freeze, Fallback MIUI RAM & Android 5.1 Legacy (Metri `#23`, `#11`)**: menangani respons no-op `new state: default` (`com.heytap.market`) ke Tier 3 Soft-Freeze, fallback aman untuk bug NPE `am kill-all` MIUI 12.5, serta dukungan `pm list packages` Android 5.x/6.x.",
                text_en: "**ColorOS 13 Soft-Freeze, MIUI RAM Fallback & Android 5.1 Legacy (Metri `#23`, `#11`)**: routes ColorOS 13 `new state: default` (`com.heytap.market`) into Tier 3 Soft-Freeze, handles MIUI 12.5 `am kill-all` NPE safely, and restores legacy `pm list packages` on Android 5.x/6.x.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Auto-Respawn `--glow` Windows, Retry Unduh 3x & Diagnostik ADB Bersih (Metri `#25`, `#21`, `#4`, `#3`, `#5`)**: otomatis memulai ulang ke mode OpenGL bila terjadi panic staging-buffer `egui-wgpu`, retry 3x saat unduh update terputus (`os error 10054`), dan klasifikasi bersih untuk RSA unauthorized / disconnect.",
                text_en: "**Windows `--glow` Auto-Respawn, 3x Update Retry & Clean ADB Diagnostics (Metri `#25`, `#21`, `#4`, `#3`, `#5`)**: respawns cleanly with OpenGL on `egui-wgpu` staging-buffer panics, retries interrupted release downloads 3x (`os error 10054`), and cleanly classifies RSA unauthorized/disconnect events.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.8.2",
        date: "2027-01-01",
        headline_id: "Windows Tahan Banting: Bebas VCRUNTIME140.dll, Fallback GPU 3-Tingkat (WARP), Tanpa Jendela CMD & Fix Lock ADB",
        headline_en: "Bulletproof Windows Release: Zero VCRUNTIME140.dll Static CRT, 3-Tier GPU Fallback (WARP), Clean GUI & ADB Lock Fix",
        items: &[
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Windows 100% Mandiri Tanpa `VCRUNTIME140.dll` & Tanpa Jendela Konsol Hitam**: kompilasi static CRT + subsistem GUI native membuat `ColkeApp.exe` langsung jalan di Windows 10/11 bersih tanpa instalasi Visual C++ tambahan.",
                text_en: "**Standalone Windows Build (Zero `VCRUNTIME140.dll`) & Clean GUI Launch**: static CRT linking + native GUI subsystem let `ColkeApp.exe` launch cleanly on fresh Windows 10/11 PCs without requiring Visual C++ Redistributable or flashing a console window.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Fallback Grafis 3-Tingkat (DX12/Vulkan → OpenGL → Microsoft WARP) + `Run-ColkeApp-SafeMode.bat`**: tahan panic driver VGA lama/VM, lengkap dengan log `startup-error.log` dan dialog error Windows native bila terjadi kendala.",
                text_en: "**3-Tier Panic-Safe GPU Fallback (DX12/Vulkan → OpenGL → Microsoft WARP) + `Run-ColkeApp-SafeMode.bat`**: runs even on legacy GPUs/VMs/RDP, with `startup-error.log` and a native Windows error dialog if startup fails.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "**Fix Lock `adb.exe` saat Unduh Google Platform-Tools di Windows (Metri `#22`)**: otomatis menghentikan server `adb.exe` sebelum ekstraksi agar tidak gagal karena file sedang dipakai.",
                text_en: "**Fixed Windows `adb.exe` File-Lock During Platform-Tools Update (Metri `#22`)**: cleanly stops running `adb.exe` before extraction with write retries to eliminate sharing violations.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.8.1",
        date: "2027-01-01",
        headline_id: "Disclaimer Risiko Wajib, Telemetri Metri Terpadu & Sinkronisasi Kanal Rilis GitHub / AppX",
        headline_en: "Mandatory Risk Disclaimer, Unified Metri Telemetry & GitHub / AppX Distribution Tagging",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Security,
                text_id: "**Dialog Disclaimer Risiko Wajib (ID & EN)**: pengguna wajib membaca dan mencentang persetujuan pemahaman risiko ADB/debloat sebelum menggunakan ColkeApp; status persetujuan tersimpan terversi secara lokal.",
                text_en: "**Mandatory Risk & Liability Disclaimer Modal (ID & EN)**: users must explicitly review and check consent acknowledging ADB/debloat risks before using ColkeApp, stored with versioned local acceptance.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Telemetri Metri Terpadu & Tag Kanal Distribusi (`github` / `appx`)**: diagnostik OEM/ADB lintas platform (macOS, Windows, Linux) kini selalu terpadu ke Metri tanpa opsi opt-out terpisah agar perbaikan bug perangkat jauh lebih akurat.",
                text_en: "**Unified Metri Telemetry & Distribution Channel Tagging (`github` / `appx`)**: cross-platform OEM/ADB diagnostics (macOS, Windows, Linux) now report consistently to Metri with distribution-channel tagging for faster device fixes.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.8.0",
        date: "2027-01-01",
        headline_id: "Edisi Tahun Baru 2027: Menu Eksperimental Resmi Dibuka, Masukan & Rating Pengguna, + Fix Samsung & Offline Sync",
        headline_en: "New Year 2027 Edition: Experimental Lab Unlocked, User Feedback & Star Rating, + Samsung & Offline Sync Fixes",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Menu `Eksperimental` Resmi Dibuka untuk Publik**: tab **`Eksperimental`** kini tampil langsung di navigasi utama — akses langsung **Android Custom ROM & SoC Inspector** (terhubung ke katalog resmi Metri) serta **STB Armbian Server Studio** (HG680-P / ZTE B860H, pilihan distro & stack Home Server seperti CasaOS, Cockpit, Dockge, OMV, 1Panel).",
                text_en: "**Public `Experimental` Lab Unlocked**: the **`Experimental`** tab is now unlocked in the main navigation bar — giving direct access to the **Android Custom ROM & SoC Inspector** (synced with Metri) and **STB Armbian Server Studio** (HG680-P / ZTE B860H with CasaOS, Cockpit, Dockge, OMV & 1Panel server stacks).",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Tombol `Masukan` & Rating Pengguna Terintegrasi**: kirim saran fitur baru, request dukungan HP/ROM/STB, testimoni, dan rating 1–5 bintang langsung dari bar atas ColkeApp (terhubung ke kotak masuk *User Feedback* Metri tanpa mencemari laporan bug).",
                text_en: "**Dedicated User `Feedback` & Star Rating Modal**: submit feature ideas, device/ROM/STB requests, reviews, and 1–5 star ratings straight from the top toolbar directly into Metri's dedicated User Feedback console.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Telemetri Paket Debloat Akurat**: sesi debloat sukses kini menyertakan daftar paket yang dibersihkan secara anonim untuk memperkaya analitik bloatware lintas merek di Metri.",
                text_en: "**Accurate Bloatware Package Telemetry**: completed debloat sessions now anonymously include cleaned package IDs to power live cross-brand bloatware insights.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "Perbaikan 2 issue telemetri live: penanganan idempoten saat `pm uninstall --user 0` mengembalikan exit non-zero `Failure [not installed for 0]` pada Samsung One UI Android 11 (`#16`), serta klasifikasi ramah saat sinkronisasi UAD-ng dijalankan tanpa internet (`#20`).",
                text_en: "Resolved 2 live telemetry issues: idempotent handling when `pm uninstall --user 0` exits non-zero with `Failure [not installed for 0]` on Samsung One UI Android 11 (`#16`), and friendly offline diagnostics when syncing UAD-ng without internet (`#20`).",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.7.3",
        date: "2026-12-31",
        headline_id: "Wireless ADB QR Code + Auto-Connect, Fix Frame Device Lintas OS, Deteksi Wi-Fi mDNS & Fix Samsung One UI",
        headline_en: "Wireless ADB QR Code + Auto-Connect, Cross-OS Device Stage Fix, mDNS Wi-Fi Detection & Samsung One UI Fixes",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Wireless ADB QR Code Pairing + Auto-Connect**: scan QR langsung dari *Wireless Debugging → Pair device with QR code* (Android 11–16 / HyperOS) — ColkeApp otomatis pairing via mDNS lalu menyambungkan ke port Wireless Debugging tanpa mengetik IP/Port, dilengkapi tombol 1-klik **`USB → Wi-Fi (5555)`** saat router memblokir mDNS.",
                text_en: "**Wireless ADB QR Code Pairing + Auto-Connect**: scan a crisp QR directly from *Wireless Debugging → Pair device with QR code* (Android 11–16 / HyperOS) — ColkeApp auto-pairs over mDNS and connects automatically, plus a 1-click **`USB → Wi-Fi (5555)`** switcher when routers block mDNS.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "**Fix Frame Device Terpotong (macOS, Windows & Linux)** & **Deteksi Wi-Fi mDNS**: mengunci lebar panel kiri dengan `.truncate()`, label serial ringkas, dan scroll vertikal agar seluruh 4 frame perangkat (**HP, Tablet, STB, Car HU**) tetap utuh di berbagai resolusi/DPI, serta mengenali serial `_adb-tls-connect._tcp` sebagai **`WI-FI CONNECTED` / `WI-FI ADB`**.",
                text_en: "**Fixed Clipped Device Stage (macOS, Windows & Linux)** & **mDNS Wi-Fi Detection**: strictly bounded left-panel widths with `.truncate()`, compact serial labels, and vertical scroll keep all 4 device frames (**Phone, Tablet, STB, Car HU**) centered across OS DPI scales, and `_adb-tls-connect._tcp` connections now properly display **`WI-FI CONNECTED` / `WI-FI ADB`**.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "Perbaikan filter preset **1-Click Smart Clean** (tidak lagi menyarankan preset Car Head Unit/STB pada Smartphone), penggantian glyph tombol tutup `×`, serta perbaikan 2 issue Samsung One UI (`pm` probe fallback di Android 10/11 & Soft-Freeze otomatis untuk `Shell cannot change component state`).",
                text_en: "Fixed **1-Click Smart Clean** preset matching (excluding Car Head Unit/STB presets on Phones/Tablets), replaced missing close-button glyph with `×`, and resolved 2 Samsung One UI telemetry issues (Android 10/11 `pm` probe fallback & automatic Soft-Freeze for `Shell cannot change component state`).",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.7.2",
        date: "2026-12-31",
        headline_id: "Direktori Perangkat Didukung Live (HP, Tablet, STB & Car HU) + Fix Scan Service & Idempotent Debloat",
        headline_en: "Live Supported Devices Directory (Phone, Tablet, STB & Car HU) + Scan Service & Idempotent Debloat Fixes",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Menu `Didukung / Supported` (Direktori Perangkat Teruji Live)**: daftar perangkat yang didukung by **Merek & Tipe** lintas **HP Android, Tablet, STB / Android TV, dan Car Head Unit**, lengkap dengan badge **`✓ Debloat`**, **`✓ Tools`**, **`✓ Flash`**, 4 kartu KPI, filter interaktif, pencarian instan, dan sinkronisasi live dari Metri (dengan cache offline).",
                text_en: "**`Supported` Tab (Live Verified Devices Directory)**: interactive catalog grouped by **Brand & Model** across **Smartphones, Tablets, STB / Android TV, and Car Head Units** with **`✓ Debloat`**, **`✓ Tools`**, and **`✓ Flash`** verified badges, 4 KPI cards, instant search, and live Metri sync with offline cache.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Deteksi Tipe Perangkat & Pelacakan Flash Akurat**: telemetri anonim kini membedakan `HP`, `Tablet`, `STB`, dan `Car Head Unit` secara akurat serta mencatat sesi Flash STB agar direktori perangkat teruji terus berkembang otomatis.",
                text_en: "**Accurate Form-Factor & Flash Telemetry**: anonymous diagnostics now accurately distinguish `Phone`, `Tablet`, `STB`, and `Car Head Unit` devices and record completed STB Flash runs so the verified device catalog stays fresh automatically.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "Perbaikan 3 issue telemetri live: guard ramah untuk kondisi transient `Can't find service: package` saat perangkat baru booting/terkunci (mencegah false error scan & `Unsupported`), serta penanganan idempoten saat paket sudah tidak terpasang di `User 0`.",
                text_en: "Resolved 3 live telemetry issues: graceful transient handling for `Can't find service: package` when a device is still booting/locked (eliminating false scan failures & `Unsupported` verdicts), plus idempotent handling when a package is already absent on `User 0`.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.7.1",
        date: "2026-12-30",
        headline_id: "1-Click Smart Clean, Batch APK Sideload/Extractor, Wi-Fi mDNS, Panduan 3-Track & Penyelarasan Bahasa ID/EN",
        headline_en: "1-Click Smart Clean, Batch APK Sideload/Extractor, Wi-Fi mDNS, 3-Track Guide & Full ID/EN Polish",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**1-Click Smart Clean & Boost**: tombol sapu bersih aman di tab **Perangkat** yang menggabungkan preset debloat otomatis, `pm trim-caches`, optimasi RAM `am kill-all`, Boost Animasi `0.5x`, dan opsi Private DNS AdGuard — lengkap dengan Dry Run & pencatatan ke Victory KPI.",
                text_en: "**1-Click Smart Clean & Boost**: safe 1-click optimization strip on the **Device** tab combining auto-matched preset debloat, `pm trim-caches`, `am kill-all` RAM boost, `0.5x` Snappy Animation Boost, and optional AdGuard Private DNS with full Victory KPI tracking.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Batch APK Sideload & App Extractor** (tab **Alat → Install APK**): mendukung drag-and-drop & multi-pilih `.apk`, **Split APK (`.apks` / `.xapk` / `.zip`)**, serta 1-klik ekstrak APK dari perangkat ke komputer (mantap untuk Car Head Unit & STB Android TV).",
                text_en: "**Batch APK Sideload & App Extractor** (**Tools → APK Sideload**): supports drag-and-drop & multi-file `.apk`, **Split APK bundles (`.apks` / `.xapk` / `.zip`)**, plus 1-click APK extraction to PC (ideal for Car Head Units & Android TV/STB).",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Wi-Fi ADB Auto-Discovery (`mDNS`)** + validasi port pintar (mencegah salah ketik Kode Pairing 6 digit ke kolom Port), **2 Preset Debloat Android TV / STB**, serta **Panduan 3-Track** (Debloat HP/Tablet, Proses Flashing STB + link resmi `.img.gz` Ophub, & Debloat Car Head Unit).",
                text_en: "**Wi-Fi ADB Auto-Discovery (`mDNS`)** + smart port validation, **2 Android TV / STB Debloat Presets** with TV/HDMI hardware locks, and a **3-Track Interactive Guide** (Phone/Tablet Debloat, STB Armbian Flashing with official Ophub `.img.gz` links, and Car Head Unit Debloat).",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "Perbaikan 5 issue telemetri live: kunci `Critical` paket Device Admin/Financing/Knox (`PayJoy`, `Samsung FMM`, `Knox Cloud MDM`), perbaikan false-positive MDM di HyperOS 2 / ColorOS 17, guard auto-scan Tools saat `Unauthorized`, dan penyelarasan penuh konsistensi bahasa **ID & EN** di seluruh aplikasi.",
                text_en: "Resolved 5 live telemetry issues: `Critical` locks for Device Admin/Financing/Knox packages (`PayJoy`, `Samsung FMM`, `Knox Cloud MDM`), HyperOS 2 / ColorOS 17 false-positive MDM fix, Tools auto-scan guard while `Unauthorized`, and full **ID / EN** UI consistency polish.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.7.0",
        date: "2026-12-30",
        headline_id: "Debloater Car Head Unit, Menu Help/Panduan, Visual Adaptif HP/Tablet/STB/Head Unit & Opsi Force Update",
        headline_en: "Car Head Unit Debloater, Help/Guide Menu, Adaptive Phone/Tablet/STB/Head Unit Stage & Force Update",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "**Car Head Unit Debloater + Perisai Keamanan Mobil**: deteksi otomatis Pioneer Android 14 (9\"/10\" · 8GB/128GB), FYT UIS7862/8581, Topway TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, dll., lengkap dengan 2 preset khusus dan kunci keras pelindung **Apple CarPlay / Android Auto, SWC / CANBUS, MCU, Radio FM, Bluetooth, Kamera Mundur, DSP/EQ, Video Out & GPS/Peta Offline**.",
                text_en: "**Car Head Unit Debloater + Automotive Critical Shield**: auto-detects Pioneer Android 14 (9\"/10\" · 8GB/128GB), FYT UIS7862/8581, Topway TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, etc., with 2 tailored presets and hard protection locks for **Apple CarPlay / Android Auto, SWC / CANBUS, MCU, FM Radio, Bluetooth, Reverse Camera, DSP/EQ, Video Out & GPS/Offline Maps**.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Menu khusus **`Help / Panduan`** di bar atas: 3 kartu cek kesiapan koneksi live, panduan USB & Wi-Fi ADB tiap merek HP/Tablet + panduan khusus Car Head Unit (Hotspot Wi-Fi ADB & Dual-USB OTG), alur kerja 4 langkah, dan FAQ.",
                text_en: "Dedicated **`Help / Guide`** menu in the top bar: 3 live readiness cards, per-brand USB & Wi-Fi ADB setup steps plus a Car Head Unit guide (Hotspot Wi-Fi ADB & Dual-USB OTG), 4-step workflow, and FAQ.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "**Gambar Device, Info, Live Remote & `scrcpy` Adaptif**: bezel kiri, layout layar, label (`Info HP` / `Info Tablet` / `Info STB` / `Info Head Unit`), preview Standby (`TABLET`, `STB / TV`, `CAR HU`), serta judul & tooltip `scrcpy` otomatis menyesuaikan perangkat yang terkoneksi — lengkap dengan tombol sentuh kapasitif kiri interaktif pada Car Head Unit dan orientasi otomatis Live Remote Tablet.",
                text_en: "**Adaptive Device Stage, Info, Live Remote & `scrcpy`**: left hardware bezel, screen layouts, labels (`Phone` / `Tablet` / `STB` / `Head Unit`), Standby tiles (`TABLET`, `STB / TV`, `CAR HU`), and `scrcpy` window titles/tooltips automatically match the connected hardware — including an interactive capacitive touch strip on Car Head Units and auto-orientation for Tablet Live Remote.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Security,
                text_id: "**Opsi Force Update (Update Wajib)**: dukungan kebijakan pembaruan wajib terpusat (dengan fallback direktif GitHub Releases) dan modal pengunci profesional untuk kesiapan paket layanan/promo ke depan, sambil menjaga update biasa tetap opsional.",
                text_en: "**Force Update (Mandatory Update) Support**: centralized mandatory update policy enforcement (with GitHub Releases directive fallback) and a non-dismissible upgrade dialog for future plan/promo transitions while keeping standard updates optional.",
            },
            ChangelogItem {
                tag: "PREVIEW",
                kind: ChangeKind::Security,
                text_id: "Clue fitur mendatang — **Menu Experimental**: fondasi Custom ROM & STB Armbian Server terus disempurnakan di balik layar dan akan dimunculkan untuk publik setelah seluruh pengujian perangkat fisik selesai.",
                text_en: "Upcoming feature clue — **Experimental Menu**: Custom ROM & STB Armbian Server foundations continue to be refined internally and will unlock publicly once physical hardware validation is complete.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.6.1",
        date: "2026-12-30",
        headline_id: "Fix Crash GPU/OpenGL di Windows, Fallback Samsung Device Policy Manager & Clue Menu Experimental",
        headline_en: "Windows GPU/OpenGL Crash Fix, Samsung Device Policy Manager Fallback & Experimental Menu Clue",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Perbaikan stabilitas grafis di **Windows**: `wgpu` kini memprioritaskan backend `DX12 | VULKAN` (menghindari crash driver GLES/WGL pada GPU lawas/Remote Desktop) dilengkapi fallback otomatis ke renderer native `OpenGL (glow)` serta flag CLI `--glow`.",
                text_en: "Fixed **Windows** GPU/graphics startup & rendering crashes by restricting `wgpu` to `DX12 | VULKAN` (bypassing crash-prone GLES/WGL paths on older drivers/RDP) with automatic fallback to native `egui_glow` OpenGL and a `--glow` CLI flag.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Perluasan fallback non-root otomatis untuk paket yang diblokir `DELETE_FAILED_DEVICE_POLICY_MANAGER` (seperti `com.microsoft.appmanager` di Samsung One UI) agar otomatis beralih ke `pm disable-user` / Soft-Freeze yang aman & bisa di-restore 1-klik.",
                text_en: "Expanded automatic non-root fallback for packages blocked by `DELETE_FAILED_DEVICE_POLICY_MANAGER` (e.g. `com.microsoft.appmanager` on Samsung One UI) to gracefully engage `pm disable-user` / reversible Soft-Freeze with 1-click restore.",
            },
            ChangelogItem {
                tag: "PREVIEW",
                kind: ChangeKind::Security,
                text_id: "Clue fitur mendatang — **Menu Experimental**: fondasi awal sedang disiapkan & diujicoba secara internal. Menu ini akan dimunculkan nanti setelah kesiapan Custom ROM, Bootloader, dan modul Flash ColkeApp benar-benar matang dan lolos uji coba.",
                text_en: "Upcoming feature clue — **Experimental Menu**: early foundations are being prepared & tested internally and will be revealed publicly once Custom ROM readiness, Bootloader checks, and ColkeApp's Flash workflow are battle-tested.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.6.0",
        date: "2026-12-29",
        headline_id: "Dashboard KPI 'Anda Menang Banyak!!' (Cache, RAM, Bloatware & Share) + Fix ColorOS 5.2 / Android 8",
        headline_en: "'You Won Big!!' Victory KPI Dashboard (Cache, RAM, Bloatware & Share) + Android 8 / ColorOS 5.2 Fix",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Dashboard KPI **'Anda Menang Banyak!!'** lengkap: Banner Kemenangan 4-kartu di tab Device & History, pil Trofi KPI (`+X.XX GB`) di top bar, Modal KPI interaktif dengan grafik bar proporsi (Cache, Bloatware, RAM, Media/Junk), peringkat (*Turbo Cleaner* hingga *Grandmaster Optimizer*), padanan nyata foto/video, riwayat kemenangan terbaru, dan 1-klik **Salin Kartu Kemenangan (Share)**.",
                text_en: "Full **'You Won Big!!' Victory KPI Dashboard**: 4-card Victory Banner on Device & History tabs, top bar Trophy pill (`+X.XX GB`), interactive KPI modal with color-coded reclaim breakdown bar (Cache, Bloatware, RAM, Media/Junk), optimizer ranks, photo/video equivalence, recent wins timeline, and 1-click **Copy Victory Card (Share)**.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Pencatatan kemenangan permanen di `history.json` untuk semua optimasi (Debloat, Cache Cleaner, Memory Cleaner + RAM Before->After %, Media Cleaner, Deep Junk, ART Booster, App Hibernate & Quick Tune-Up) serta *backfill* otomatis bagi pengguna yang upgrade dari versi lama.",
                text_en: "Persistent optimization win ledger in `history.json` across Debloat, Cache Cleaner, Memory Cleaner (+ RAM Before->After %), Media Cleaner, Deep Junk, ART Booster, App Hibernate, and Quick Tune-Up, with automatic backfill for existing users.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Perbaikan fallback Soft-Freeze untuk **Android 7–8 / ColorOS 5.2.1** (seperti `com.nearme.gamecenter` di OPPO CPH1909) menggunakan sintaks `appops` tanpa `--user 0`, `pm clear <pkg>`, dan `am set-inactive` lengkap dengan 1-Click Restore.",
                text_en: "Added Android 7–8 / ColorOS 5.2.1 Soft-Freeze fallback (`cmd appops set <pkg>` without `--user 0`, `pm clear <pkg>`, `am set-inactive`) with full 1-Click Restore support.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Security,
                text_id: "Pesan panduan koneksi ulang Wi-Fi ADB yang lebih jelas saat port ditolak (`10061`) atau timeout, plus pengiriman metrik `ram_before_pct` & `ram_after_pct` untuk analisis performa Before vs After.",
                text_en: "Clearer Wi-Fi ADB reconnect guidance on refused/timed-out ports plus `ram_before_pct` & `ram_after_pct` reporting for Before vs After performance analytics.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.5.2",
        date: "2026-12-29",
        headline_id: "Support ColorOS 17 / Android 17 Fallback, Fix MIUI 12.5 Stub & Auto-Stop saat Kabel Putus",
        headline_en: "ColorOS 17 / Android 17 Fallback, MIUI 12.5 Stub Fix & Clean USB Disconnect Handling",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Dukungan penuh **ColorOS 17 / Android 17 (SDK 37)**: saat ROM menolak uninstall sistem dengan `only root can delete system app for a particular user`, ColkeApp kini otomatis masuk ke fallback non-root 3 tahap (`pm disable-user` -> **Soft-Freeze**).",
                text_en: "Full **ColorOS 17 / Android 17 (SDK 37)** support: when firmware rejects system uninstalls with `only root can delete system app for a particular user`, ColkeApp now automatically falls back to non-root `pm disable-user` -> reversible **Soft-Freeze**.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Penanganan khusus stub OEM MIUI 12.5 / Android 10 (seperti `com.miui.android.fashiongallery` di Redmi Note 7) saat `Failure [-1000]` + `Unknown package`: mencoba `pm disable-user <pkg>`, memverifikasi langsung via `pm list packages --user 0`, plus fallback standby bucket `rare` di Android ≤ 10 dan label rapi `MIUI 12.5`.",
                text_en: "Dedicated MIUI 12.5 / Android 10 OEM stub handling (`Failure [-1000]` + `Unknown package`): retries `pm disable-user <pkg>`, verifies User 0 presence via `pm list packages --user 0`, falls back to the `rare` standby bucket on Android <= 10, and formats labels cleanly as `MIUI 12.5`.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "Putus kabel USB/Wi-Fi di tengah proses kini **menghentikan sisa batch otomatis**, menampilkan notifikasi sambung ulang yang ramah, serta tidak salah melabeli perangkat `Offline` sebagai `Unsupported`.",
                text_en: "Mid-operation USB/Wi-Fi cable disconnects now **abort remaining batch actions early**, display a clear reconnect prompt, and no longer misreport `Offline` devices as `Unsupported`.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Added,
                text_id: "Saat rilis baru tersedia di GitHub, **modal dialog Update Tersedia** kini otomatis muncul (1x per versi, menunggu rapi jika ada dialog lain aktif) lengkap dengan changelog & tombol 1-klik Download Installer.",
                text_en: "When a newer GitHub release is detected in the background, the **Update Available modal dialog** now pops up automatically (once per version, queued if another modal is open) with release notes & 1-click installer download.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.5.1",
        date: "2026-12-29",
        headline_id: "Fix Paket Terkunci OEM `non-disable` / `non-forcestop` (Soft-Freeze Otomatis + 1-Click Restore)",
        headline_en: "Fix OEM-Locked `non-disable` / `non-forcestop` Packages (Auto Soft-Freeze + 1-Click Restore)",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Upgrade fallback OEM menjadi 3 tahap (`uninstall -k` -> `disable-user` -> **Soft-Freeze** otomatis): saat ROM mengunci keras paket seperti `com.amazon.appmanager` di Motorola Android 15 (`Failure: package is non-disable` & `non-forcestop`), ColkeApp otomatis menetralkannya lewat `am kill`, `appops` background/wakelock `ignore`, `pm clear`, dan standby `restricted` dengan validasi stdout ketat (`pm suspend` hanya dianggap aktif jika `state: true`).",
                text_en: "Upgraded OEM protection fallback to a 3-tier ladder (`uninstall -k` -> `disable-user` -> automatic **Soft-Freeze**): when firmware hard-locks packages such as `com.amazon.appmanager` on Motorola Android 15 (`Failure: package is non-disable` & `non-forcestop`), ColkeApp automatically neutralizes them via `am kill`, `appops` background/wakelock `ignore`, `pm clear`, and `restricted` standby bucket with strict stdout validation.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Security,
                text_id: "1-Click Restore di tab History kini mengenali riwayat **Soft-Freeze** dan mencabutnya dengan aman (`pm unsuspend` + `appops default` + standby `active`) tanpa memaksa `pm enable` pada paket yang memang dinonaktifkan bawaan OEM.",
                text_en: "1-Click Restore in History now recognizes **Soft-Freeze** records and cleanly lifts them (`pm unsuspend` + `appops default` + `active` standby bucket) without forcing `pm enable` on OEM-disabled packages.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Deteksi label OS Motorola kini menampilkan `Motorola Hello UI` (Android 14+/SDK 34+) atau `Motorola MyUX`, plus klasifikasi telemetri khusus `PM_PACKAGE_NON_DISABLE`.",
                text_en: "Motorola OS detection now displays `Motorola Hello UI` (Android 14+/SDK 34+) or `Motorola MyUX`, plus dedicated `PM_PACKAGE_NON_DISABLE` telemetry classification.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.5.0",
        date: "2026-12-29",
        headline_id: "Redesign Studio UI/UX, Live Screen Remote (Tap/Swipe & scrcpy) + 5 Tool Performa Baru",
        headline_en: "Studio UI/UX Redesign, Interactive Live Screen Remote (Tap/Swipe & scrcpy) + 5 Performance Tools",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Redesign antarmuka Studio baru (Sage Light & Forest Dark): menu bar atas ringkas, preview perangkat + animasi kabel USB-C di kiri, grid identifikasi 12 brand di kanan, serta bottom status bar lengkap dengan quick toggle (`Watch USB`, `Dry Run`, `Backup APK`) dan jam live.",
                text_en: "All-new Studio UI/UX (Sage Light & Forest Dark): clean top menu bar, left phone preview with animated USB-C cable cue, 12-brand setup grid on the right, and bottom status bar with quick toggles (`Watch USB`, `Dry Run`, `Backup APK`) & live clock.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Built-in Live Remote & Screen Preview di bezel HP kiri: kontrol layar Android langsung dengan klik (tap), drag (swipe), tombol Back/Home/Recents/Power, kirim teks, simpan PNG resolusi penuh, plus tombol 1-klik `scrcpy` 60fps.",
                text_en: "Built-in Live Remote & Screen Preview inside the left phone bezel: control Android screens directly via click (tap), drag (swipe), Back/Home/Recents/Power keys, text input, full-res PNG export, plus 1-click 60fps `scrcpy` launch.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "5 Tool Performa Baru di tab Tools (total 7 utilitas): Quick Boost (Skala Animasi `0.5x` + Private DNS Ad-Blocker + ART App Booster), App Hibernate non-root (dengan proteksi otomatis Chat/Banking/Alarm), Monitor Suhu/Baterai/CPU, dan Deep Junk / Leftover APK Cleaner.",
                text_en: "5 new non-root performance tools in Tools (7 utilities total): Quick Boost (`0.5x` Animation Tuner + Private DNS Ad-Blocker + ART App Booster), App Hibernate with auto-protection for Chat/Banking/Alarms, Thermal/Battery/CPU Health Monitor, and Deep Junk / Leftover APK Cleaner.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.4.3",
        date: "2026-12-29",
        headline_id: "Bundle ADB Resmi Langsung di Rilis Windows (Plug-and-Play) & Telemetri Onboarding Bersih",
        headline_en: "Bundled Official ADB in Windows Releases (Plug-and-Play) & Cleaner Onboarding Telemetry",
        items: &[
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Added,
                text_id: "Rilis Windows (`ColkeApp-v*-windows-x64.zip`) kini langsung menyertakan Google Android Platform-Tools (`platform-tools/adb.exe` + DLL resmi), sehingga pengguna Windows baru bisa langsung colok HP tanpa perlu unduh ADB manual terlebih dahulu.",
                text_en: "Windows releases (`ColkeApp-v*-windows-x64.zip`) now bundle official Google Android Platform-Tools (`platform-tools/adb.exe` + DLLs) out of the box so new Windows users can connect phones immediately without manual ADB downloads.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Status onboarding normal (`ADB belum terpasang` dan `menunggu izin RSA di HP`) kini diklasifikasikan sebagai diagnostik informasional (`info`) sehingga hanya error ADB nyata yang masuk antrean issue.",
                text_en: "Normal onboarding states (missing host ADB and waiting for RSA USB debugging approval) are now classified as informational diagnostics (`info`) so only real ADB execution errors trigger issue alerts.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.4.2",
        date: "2026-12-29",
        headline_id: "Fix Fallback Preload OEM (Facemoji HyperOS & ColorOS), Deteksi ADB Portable & Label ROM Rapi",
        headline_en: "Fix OEM Preload Fallback (HyperOS Facemoji & ColorOS), Portable ADB Discovery & Clean ROM Labels",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Perluasan fallback otomatis `pm uninstall -k` -> `pm disable-user --user 0` untuk paket preload OEM non-sistem / ter-update di `/data/app` (seperti `com.preff.kb.xm` Facemoji Keyboard di HyperOS 2.0 dan `com.nearme.gamecenter` di ColorOS) yang menolak uninstall dengan `Failure [-1000]` atau `DELETE_FAILED_INTERNAL_ERROR`.",
                text_en: "Expanded automatic `pm uninstall -k` -> `pm disable-user --user 0` fallback to cover non-system and updated OEM preloads in `/data/app` (such as `com.preff.kb.xm` Facemoji Keyboard on HyperOS 2.0 and `com.nearme.gamecenter` on ColorOS) when rejected with `Failure [-1000]` or `DELETE_FAILED_INTERNAL_ERROR`.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Pencarian binary ADB otomatis kini ikut mengecek folder portable di samping executable (`platform-tools/adb.exe`) serta lokasi umum Windows (`C:\\platform-tools`, Scoop, Chocolatey).",
                text_en: "Automatic ADB binary discovery now also checks portable directories beside the executable (`platform-tools/adb.exe`) and common Windows paths (`C:\\platform-tools`, Scoop, Chocolatey).",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Format label ROM lebih rapi untuk Samsung One UI (`6.1` / `7.0`), ColorOS / Realme UI / OxygenOS, dan Vivo Funtouch OS, serta data perangkat `Unauthorized` tidak lagi mengotori analitik perangkat.",
                text_en: "Cleaner ROM version formatting for Samsung One UI (`6.1` / `7.0`), ColorOS / Realme UI / OxygenOS, and Vivo Funtouch OS, plus cleaner `ADB_UNAUTHORIZED` telemetry without empty device placeholders.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.4.1",
        date: "2026-12-29",
        headline_id: "Fix Scan Samsung Secure Folder (User 150), Deteksi MDM Akurat & Auto-Fallback Disable MIUI",
        headline_en: "Fix Samsung Secure Folder (User 150) Scan, Accurate MDM Detection & MIUI Auto-Disable Fallback",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Perbaikan scan paket di HP Samsung One UI (Android 14) yang memiliki Secure Folder (User 150) / Work Profile: seluruh perintah `pm list packages` kini menargetkan `--user 0` secara eksplisit sehingga tidak lagi gagal dengan `SecurityException`.",
                text_en: "Fixed package scanning on Samsung One UI (Android 14) devices with Secure Folder (User 150) or Work Profiles by explicitly scoping `pm list packages` to `--user 0` with `cmd package` fallback.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Deteksi MDM/Device Owner kini membedakan kebijakan pada User 0 dari profil sekunder (Samsung Secure Folder / Work Profile) agar tidak memicu peringatan MDM palsu.",
                text_en: "MDM/Device Owner check now distinguishes User-0 policies from secondary profiles (Samsung Secure Folder / Work Profiles) to eliminate false-positive MDM warnings.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Fallback otomatis ke `pm disable-user --user 0` ketika `pm uninstall -k --user 0` pada aplikasi sistem ditolak OEM (seperti `Failure [-1000]` di MIUI atau `DELETE_FAILED_INTERNAL_ERROR` di HyperOS), tetap kompatibel penuh dengan 1-Click Restore.",
                text_en: "Automatic fallback to `pm disable-user --user 0` when OEM-protected system stubs reject `pm uninstall -k --user 0` (such as MIUI `Failure [-1000]` or HyperOS `DELETE_FAILED_INTERNAL_ERROR`), fully compatible with 1-Click Restore.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.4.0",
        date: "2026-12-29",
        headline_id: "Bug Tracker & Telemetri Anonim Metri + Modal Lapor Bug In-App",
        headline_en: "Metri Bug Tracker & Anonymous Telemetry + In-App Bug Report Modal",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Integrasi Bug Tracker & Telemetri anonim ke Metri (metri.reatoz.com): tangkap crash/panic Rust otomatis, kegagalan ADB/debloat/restore terkelompok, diagnostik kompatibilitas HP/ROM, serta antrean offline batch otomatis.",
                text_en: "Anonymous Bug Tracker & Telemetry via Metri (metri.reatoz.com): automatic Rust panic/crash hook, grouped ADB/debloat/restore error tracking, ROM compatibility diagnostics, and offline batch retry queue.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Tombol 'Lapor Bug' di Top Bar & tab About untuk mengirim laporan bug atau saran fitur langsung ke Metri dengan opsi lampirkan info model HP & log terakhir.",
                text_en: "New 'Report Bug' button in the Top Bar & About tab to submit bug reports or feature feedback straight to Metri with optional device info & scrubbed logs.",
            },
            ChangelogItem {
                tag: "SECURITY",
                kind: ChangeKind::Security,
                text_id: "Zero-PII Scrubber otomatis (sensor nomor serial ADB, username komputer, IP LAN, & email) lengkap dengan toggle opt-out 1-klik dan Uji Koneksi di About & Info.",
                text_en: "Automatic Zero-PII Scrubber (redacts ADB serials, local usernames, LAN IPs & emails) plus 1-click Opt-Out toggle and live Metri connection test in About & Info.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.3.1",
        date: "2026-12-28",
        headline_id: "Perbaikan Bar Tombol Eksekusi Antrean Debloat & Tools agar Selalu Terlihat",
        headline_en: "Fixed Pinned Action Bar Layout in Debloat Queue, Tools & Confirmation Modals",
        items: &[
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Bar tombol eksekusi bawah di halaman Packages & Antrean Terpilih (Debloat Terpilih, Disable, Restore, + Preset) kini di-pin permanen sehingga tidak lagi terpotong atau hilang saat banyak aplikasi dipilih.",
                text_en: "Bottom execution bar in Packages & Selected Queue (Debloat Selected, Disable, Restore, + Preset) is now permanently docked so buttons never clip off-screen when many packages are queued.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Layout docking bawah yang sama diterapkan pada menu Tools (Cache Cleaner, Memory Cleaner, Media Terbesar) serta dukungan wrap otomatis di jendela sempit.",
                text_en: "Applied the same pinned bottom action bar layout to Tools (Cache, Memory, and Largest Media Cleaner) with responsive wrapping on narrower windows.",
            },
            ChangelogItem {
                tag: "FIXED",
                kind: ChangeKind::Improved,
                text_id: "Modal konfirmasi Debloat & Hapus Media kini memiliki batas tinggi scroll dinamis (termasuk daftar peringatan pemakaian aktif) agar tombol Eksekusi Sekarang selalu mudah diakses.",
                text_en: "Debloat & Media confirmation modals now dynamically bound list and active-usage warning scroll heights so the Execute Now button always stays reachable.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.3.0",
        date: "2026-12-28",
        headline_id: "Menu Tools Baru: Cache Cleaner, Memory Cleaner (RAM) & Media Terbesar Cleaner",
        headline_en: "New Tools Tab: Cache Cleaner, Memory Cleaner (RAM) & Largest Media Cleaner",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Menu baru 'Tools' di bawah History berisi 3 utilitas pembersihan non-root langsung via ADB.",
                text_en: "New 'Tools' navigation tab right below History with 3 safe non-root Android maintenance utilities.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Cache Cleaner: 1-klik `pm trim-caches` untuk seluruh cache internal aplikasi + pemindai & pembersih folder cache eksternal & `.thumbnails` dengan pengukur ruang bebas sebelum/sesudah.",
                text_en: "Cache Cleaner: 1-click `pm trim-caches` across all internal app caches + external cache & `.thumbnails` scanner/cleaner with before/after space reclaimed.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Memory Cleaner (RAM): pantau RAM live (`/proc/meminfo`), 1-klik `am kill-all` background optimizer, serta daftar aplikasi terberat untuk force-stop selektif dengan proteksi proses inti sistem.",
                text_en: "Memory Cleaner (RAM): live RAM telemetry (`/proc/meminfo`), 1-click `am kill-all` optimizer, and top RAM-consuming apps list for selective force-stop with core system process locks.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Media Cleaner (Foto / Gambar / Video Terbesar): pindai media di DCIM/Pictures/Movies/WhatsApp/Telegram/Download lengkap dengan ukuran, tanggal & usia terakhir diakses, tombol Lihat (Preview) di PC, serta auto-backup ke PC sebelum hapus.",
                text_en: "Largest Media Cleaner (Photos / Images / Videos): scans DCIM/Pictures/Movies/WhatsApp/Telegram/Download with exact size, last accessed date & relative age, quick Preview on PC, and auto-backup to PC before deleting.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Rutin cek update otomatis ke GitHub Releases saat aplikasi dibuka & berkala tiap 6 jam, lengkap dengan banner notifikasi, catatan rilis, dan 1-klik unduh installer sesuai OS.",
                text_en: "Automatic background GitHub Releases update checker on launch & every 6 hours, with dismissible notification banner, release notes modal, and 1-click OS-matched installer download.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Redesign seragam dengan Deck Card interaktif & 12 ikon vektor kustom di Device Check, Quick Presets, Packages, History, Tools, dan Sidebar.",
                text_en: "Unified studio redesign with interactive Deck Cards & 12 custom vector icons across Device Check, Quick Presets, Packages, History, Tools, and Sidebar.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.2.0",
        date: "2026-12-28",
        headline_id: "Panduan USB per Brand, Ukuran APK & Ruang Dibebaskan, Snapshot Diff & Full Backup ZIP",
        headline_en: "Per-Brand USB Guide, APK Size & Space Freed, Snapshot Diff & Full ZIP Backup",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Modal 'Panduan USB Debugging per Brand' langsung di Wizard Step 2/3 (Xiaomi/HyperOS, Samsung, Oppo/Realme, Vivo/iQOO, Infinix/Tecno/Itel, Pixel + tips driver Windows).",
                text_en: "Interactive 'USB Debugging Guide by Brand' modal inside Wizard Steps 2/3 (Xiaomi/HyperOS, Samsung, Oppo/Realme, Vivo/iQOO, Infinix/Tecno/Itel, Pixel + Windows USB driver tips).",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Kolom Ukuran APK (MB/GB) & sortir 'Terbesar' di tab Packages, estimasi ruang dibebaskan di modal Ringkasan Debloat, serta badge ukuran pada Quick Wizard.",
                text_en: "APK Size column (MB/GB) & 'Largest Size' sort in Packages, estimated space freed KPI in Debloat Complete summary, and size badge in Quick Wizard.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Snapshot Diff (Sebelum vs Sekarang) di tab History untuk mendeteksi aplikasi/game baru yang terinstal diam-diam lengkap dengan 1-klik 'Pilih di Packages'.",
                text_en: "Snapshot Diff (Before vs Now) card in History to spot newly auto-installed apps/games since initial scan with 1-click 'Select in Packages'.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Export & Import Full Backup (.zip) yang mengarsipkan history.json, settings, custom preset, dan seluruh folder backup .apk secara aman.",
                text_en: "Portable Full Backup Export & Import (.zip) archiving history.json, settings, custom presets, and all backed-up .apk folders safely.",
            },
            ChangelogItem {
                tag: "SECURITY",
                kind: ChangeKind::Security,
                text_id: "Otomatis menghasilkan SHA256SUMS.txt pada setiap GitHub Release serta koleksi preset komunitas siap-impor di folder community-presets/.",
                text_en: "Automated SHA256SUMS.txt checksum generation on every GitHub Release plus curated ready-to-import presets in community-presets/.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.1.0",
        date: "2026-12-28",
        headline_id: "About & Credits, Supported Devices Matrix, In-App Changelog & Cek Update",
        headline_en: "About & Credits, Supported Devices Matrix, In-App Changelog & Update Checker",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Halaman baru 'About & Info' berisi profil aplikasi, credit open-source, dan pernyataan privasi lokal.",
                text_en: "New 'About & Info' tab featuring app profile, open-source credits, and local-only privacy promise.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Daftar interaktif 'Supported Devices' lengkap dengan pencarian brand/ROM, syarat Android, dan daftar paket anti-bootloop yang dikunci.",
                text_en: "Interactive 'Supported Devices' matrix with brand/ROM search, Android version requirements, and transparent bootloop lock list.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "In-App Changelog (What's New) agar pengguna dapat membaca riwayat perubahan tiap versi langsung di dalam aplikasi.",
                text_en: "In-App Changelog (What's New) timeline so users can view release history right inside the desktop app.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Tombol 'Cek Update Otomatis' yang memeriksa rilis terbaru dari GitHub Releases API.",
                text_en: "'Check for Updates' button querying the official GitHub Releases API.",
            },
        ],
    },
    ChangelogRelease {
        version: "v1.0.0",
        date: "2026-12-28",
        headline_id: "Rilis Publik 6 Pilar Open-Source (macOS, Windows, Linux)",
        headline_en: "Public 6-Pillar Cross-Platform Release (macOS, Windows, Linux)",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Auto-Download Google Android Platform-Tools (ADB) 1-klik langsung dari Step 1 Wizard.",
                text_en: "1-click auto-download of official Google Android Platform-Tools (ADB) directly from Wizard Step 1.",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Real-Time USB Hotplug Auto-Detect & modal Wireless ADB (Android 11+ Pair & Connect).",
                text_en: "Real-time USB hotplug auto-detection & built-in Wireless ADB modal (Android 11+ Pair & Connect).",
            },
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Preset Infinix/Tecno/Itel (Transsion XOS/HiOS), 1-click sync UAD-ng Community DB (1.500+ paket), serta Export/Import Preset JSON.",
                text_en: "Infinix/Tecno/Itel (Transsion XOS/HiOS) preset, 1-click UAD-ng Community DB sync (1,500+ packages), and JSON Preset Export/Import.",
            },
            ChangelogItem {
                tag: "SECURITY",
                kind: ChangeKind::Security,
                text_id: "Auto-Backup .apk (termasuk split APKs) sebelum uninstall aplikasi pihak ketiga untuk 1-Click Restore penuh.",
                text_en: "Automatic .apk backup (including split APKs) before uninstalling 3rd-party apps for full 1-Click Restore.",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Switcher bahasa ID/EN, Dark/Light theme, kartu ringkasan shareable, serta GitHub Actions release multi-OS.",
                text_en: "Live ID/EN language switcher, Dark/Light theme, shareable completion summary card, and automated multi-OS GitHub Releases.",
            },
        ],
    },
    ChangelogRelease {
        version: "v0.2.0",
        date: "2026-12-28",
        headline_id: "Top Quick Debloat Wizard 5-Langkah & Redesign UI Pro",
        headline_en: "5-Step Top Quick Debloat Wizard & Pro UI Redesign",
        items: &[
            ChangelogItem {
                tag: "ADDED",
                kind: ChangeKind::Added,
                text_id: "Quick Debloat Wizard 5 langkah di paling atas (ADB -> Deteksi HP -> USB Debugging -> Cek Support -> Quick Debloat).",
                text_en: "5-step Quick Debloat Wizard pinned at top (ADB -> Detect Phone -> USB Debugging -> Support Check -> Quick Debloat).",
            },
            ChangelogItem {
                tag: "IMPROVED",
                kind: ChangeKind::Improved,
                text_id: "Desain sistem baru dengan ikon vektor Painter, 4-KPI cards, grid preset 2 kolom, sorting tabel, cache preset, dan modal backdrop.",
                text_en: "New design system with vector Painter icons, 4-card KPI strip, 2-column preset grid, table sorting, preset caching, and modal scrim.",
            },
        ],
    },
    ChangelogRelease {
        version: "v0.1.0",
        date: "2026-12-28",
        headline_id: "Rilis Awal Pure Rust macOS Desktop Debloater",
        headline_en: "Initial Pure-Rust macOS Desktop Debloater Release",
        items: &[ChangelogItem {
            tag: "ADDED",
            kind: ChangeKind::Added,
            text_id: "Scanner kesiapan debloat HP, proteksi paket bootloop HyperOS 3, deteksi game GetApps, history per perangkat, dan export laporan Markdown.",
            text_en: "Device debloat readiness scanner, HyperOS 3 bootloop protection, GetApps game auto-detector, per-device history, and Markdown report export.",
        }],
    },
];

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Tentang ColkeApp, Daftar HP & Changelog",
                    "About ColkeApp, Supported Devices & Changelog",
                ))
                .size(19.0)
                .strong(),
            );
            ui.label(
                RichText::new(tr(
                    lang,
                    "Informasi proyek open-source, kredit pengembang, kompatibilitas brand HP, dan riwayat rilis.",
                    "Open-source project info, credits, supported Android brands, and version changelog.",
                ))
                .size(12.0)
                .color(c.muted),
            );
        });
    });

    ui.add_space(10.0);

    // Sub-tab segmented navigation
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut app.about_subtab,
            AboutSubTab::AboutAndCredits,
            tr(lang, "About & Credits", "About & Credits"),
        );
        ui.selectable_value(
            &mut app.about_subtab,
            AboutSubTab::SupportedDevices,
            format!(
                "{} ({})",
                tr(lang, "Kunci & Preset OEM", "OEM Locks & Tiers"),
                SUPPORTED_BRANDS.len()
            ),
        );
        ui.selectable_value(
            &mut app.about_subtab,
            AboutSubTab::Changelog,
            format!("Changelog ({})", CHANGELOG_RELEASES.len()),
        );
    });
    ui.add_space(10.0);

    match app.about_subtab {
        AboutSubTab::AboutAndCredits => render_about_and_credits(app, ui, &c, lang),
        AboutSubTab::SupportedDevices => render_supported_devices(app, ui, &c, lang),
        AboutSubTab::Changelog => render_changelog(ui, &c, lang),
    }
}

fn render_about_and_credits(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    ScrollArea::vertical()
        .id_salt("about_credits_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Hero Brand & Version Card
            card_frame(c).show(ui, |ui| {
                ui.horizontal(|ui| {
                    brand_emblem(ui, c, 46.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("ColkeApp").size(22.0).strong());
                            badge(ui, &format!("v{APP_VERSION}"), c.accent, c.blue_bg);
                            badge(ui, "MIT Open Source", c.green, c.green_bg);
                            badge(ui, "100% Pure Rust", c.blue, c.blue_bg);
                        });
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Colke-Lepaskan — Tools Desktop Lintas OS untuk Debloat Android Secara Aman Tanpa Root",
                                "Colke-Lepaskan — Cross-Platform Desktop Android Debloater Without Root",
                            ))
                            .size(13.0)
                            .color(c.text_secondary),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(
                            ui,
                            c,
                            tr(lang, "Cek Update Sekarang", "Check Updates Now"),
                            !busy,
                            c.accent_btn,
                        )
                        .clicked()
                        {
                            app.trigger_check_updates();
                        }
                    });
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(
                            &mut app.settings.auto_check_updates,
                            tr(
                                lang,
                                "Cek update GitHub otomatis (saat start & tiap 6 jam)",
                                "Auto-check GitHub updates (on startup & every 6 hours)",
                            ),
                        )
                        .changed()
                    {
                        app.persist_settings();
                    }
                    if app.settings.last_update_check_epoch > 0 {
                        ui.label(
                            RichText::new(format!(
                                "• {}: {}",
                                tr(lang, "Terakhir dicek", "Last checked"),
                                format_epoch_date(app.settings.last_update_check_epoch)
                            ))
                            .size(11.0)
                            .color(c.muted),
                        );
                    }
                });

                // Live Update Check Result Banner
                let mut open_upd_modal = false;
                if let Some(res) = &app.update_check_status {
                    ui.add_space(10.0);
                    subtle_card_frame(c).show(ui, |ui| match res {
                        Ok(info) if info.is_newer => {
                            ui.horizontal_wrapped(|ui| {
                                if info.force_update {
                                    badge(
                                        ui,
                                        tr(lang, "UPDATE WAJIB", "REQUIRED UPDATE"),
                                        c.red,
                                        c.red_bg,
                                    );
                                } else {
                                    badge(
                                        ui,
                                        tr(lang, "UPDATE TERSEDIA", "UPDATE AVAILABLE"),
                                        c.amber,
                                        c.amber_bg,
                                    );
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} {} ({}: {})",
                                        tr(lang, "Versi baru tersedia:", "New version available:"),
                                        info.latest_tag,
                                        tr(lang, "terpasang", "installed"),
                                        info.current_version
                                    ))
                                    .strong(),
                                );
                                if ui
                                    .button(if cfg!(target_os = "windows") {
                                        tr(
                                            lang,
                                            "Lihat & Update Langsung",
                                            "View & Update in Place",
                                        )
                                    } else {
                                        tr(
                                            lang,
                                            "Lihat & Download Installer",
                                            "View & Download Installer",
                                        )
                                    })
                                    .clicked()
                                {
                                    open_upd_modal = true;
                                }
                                ui.hyperlink_to(
                                    RichText::new(tr(
                                        lang,
                                        "Buka Halaman Update →",
                                        "Open Update Page →",
                                    ))
                                    .color(c.accent)
                                    .strong(),
                                    &info.release_url,
                                );
                            });
                            if let Some(reason) = &info.force_reason
                                && !reason.trim().is_empty()
                            {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(reason)
                                        .size(11.5)
                                        .color(if info.force_update {
                                            c.red
                                        } else {
                                            c.text_secondary
                                        }),
                                );
                            }
                        }
                        Ok(info) => {
                            ui.horizontal(|ui| {
                                badge(
                                    ui,
                                    tr(lang, "VERSI TERBARU", "UP TO DATE"),
                                    c.green,
                                    c.green_bg,
                                );
                                ui.label(format!(
                                    "{} ({} / latest {})",
                                    tr(
                                        lang,
                                        "Anda sudah menggunakan ColkeApp versi terbaru.",
                                        "You are running the latest version of ColkeApp."
                                    ),
                                    info.current_version,
                                    info.latest_tag
                                ));
                            });
                        }
                        Err(err) => {
                            ui.horizontal(|ui| {
                                badge(ui, "INFO", c.amber, c.amber_bg);
                                ui.label(RichText::new(err).size(12.0).color(c.text_secondary));
                            });
                        }
                    });
                }
                if open_upd_modal {
                    app.show_update_modal = true;
                }
            });

            ui.add_space(12.0);

            // 2-Column Proportional Details: Creator & Safety vs Open-Source Credits
            ui.columns(2, |cols| {
                // Left column
                cols[0].vertical(|ui| {
                    card_frame(c).show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Pengembang & Tautan Resmi",
                                "Author & Official Links",
                            ))
                            .size(14.5)
                            .strong(),
                        );
                        ui.add_space(8.0);
                        egui::Grid::new("about_author_grid")
                            .num_columns(2)
                            .spacing([14.0, 7.0])
                            .show(ui, |ui| {
                                info_row(ui, c, tr(lang, "Pembuat", "Author"), "Agus Iriawan (@agusiriawan)");
                                info_row(ui, c, tr(lang, "Lisensi", "License"), "MIT License (Free & Open Source)");
                                info_row(ui, c, tr(lang, "Platform", "Platforms"), "macOS (Apple Silicon & Intel), Windows, Linux");
                                info_row(ui, c, tr(lang, "Filosofi Nama", "Name Meaning"), "Colke = Lepaskan (bebaskan HP dari bloatware)");
                            });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.hyperlink_to(
                                RichText::new("GitHub Repository →").color(c.accent).strong(),
                                "https://github.com/agusiriawan/colkeapp",
                            );
                            ui.separator();
                            ui.hyperlink_to(
                                RichText::new("Releases & Download →").color(c.accent),
                                "https://github.com/agusiriawan/colkeapp/releases",
                            );
                            ui.separator();
                            ui.hyperlink_to(
                                RichText::new(tr(lang, "Laporkan Bug / Request Preset →", "Issues & Preset Request →"))
                                    .color(c.accent),
                                "https://github.com/agusiriawan/colkeapp/issues",
                            );
                        });
                    });

                    ui.add_space(10.0);

                    card_frame(c).show(ui, |ui| {
                        let configured = telemetry::is_configured();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Keamanan, Disclaimer & Telemetri (Metri)",
                                    "Safety, Disclaimer & Telemetry (Metri)",
                                ))
                                .size(14.5)
                                .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if configured {
                                        badge(
                                            ui,
                                            tr(lang, "METRI AKTIF", "METRI ACTIVE"),
                                            c.green,
                                            c.green_bg,
                                        );
                                    } else {
                                        badge(ui, "DEV BUILD (NO KEY)", c.muted, c.bg_card_alt);
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        privacy_bullet(
                            ui,
                            c,
                            tr(
                                lang,
                                "Telemetri Diagnostik & Error Aktif — ColkeApp mengirim data diagnostik perangkat, hasil pembersihan, error ADB/debloat, dan crash ke Metri (metri.reatoz.com) untuk membantu pengembangan dan perbaikan bug lintas merek HP.",
                                "Active Diagnostic & Error Telemetry — ColkeApp sends device diagnostics, cleanup summaries, ADB/debloat errors, and crash reports to Metri (metri.reatoz.com) to support ongoing development and cross-OEM bug fixes.",
                            ),
                        );
                        privacy_bullet(
                            ui,
                            c,
                            tr(
                                lang,
                                "Non-Root & Tanpa Unlock Bootloader — Hanya memakai perintah ADB standar (`--user 0`); partisi sistem tetap utuh.",
                                "No Root / No Bootloader Unlock — Uses standard ADB (`--user 0`); read-only system partitions remain intact.",
                            ),
                        );
                        privacy_bullet(
                            ui,
                            c,
                            tr(
                                lang,
                                "Proteksi Bootloop Berlapis — Paket inti OEM dikunci otomatis, ditambah backup .apk & 1-Click Restore. Penggunaan tetap menjadi tanggung jawab pengguna sesuai Disclaimer.",
                                "Multi-Layer Bootloop Guard — Critical OEM packages are hard-locked, plus .apk backups & 1-Click Restore. Usage remains under user responsibility per the Disclaimer.",
                            ),
                        );

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        let queued = telemetry::pending_queue_len();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Install ID: {}",
                                    app.settings.telemetry_install_id
                                ))
                                .monospace()
                                .size(10.5)
                                .color(c.muted),
                            );
                            if app.is_disclaimer_accepted() {
                                badge(
                                    ui,
                                    tr(lang, "DISCLAIMER DISETUJUI", "DISCLAIMER ACCEPTED"),
                                    c.green,
                                    c.green_bg,
                                );
                            }
                            if queued > 0 {
                                badge(
                                    ui,
                                    &format!("{queued} antrean offline"),
                                    c.amber,
                                    c.amber_bg,
                                );
                            }
                        });

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(
                                ui,
                                c,
                                tr(lang, "Kirim Masukan & Rating", "Send Feedback & Rating"),
                                true,
                                c.green,
                            )
                            .clicked()
                            {
                                app.bug_report_is_feedback = true;
                                app.show_bug_report_modal = true;
                            }
                            if primary_button(
                                ui,
                                c,
                                tr(lang, "Laporkan Bug", "Report Bug"),
                                true,
                                c.accent_btn,
                            )
                            .clicked()
                            {
                                app.bug_report_is_feedback = false;
                                app.show_bug_report_modal = true;
                            }
                            if ui
                                .button(tr(
                                    lang,
                                    "Lihat Disclaimer",
                                    "View Disclaimer",
                                ))
                                .clicked()
                            {
                                app.show_disclaimer_modal = true;
                            }
                            if ui
                                .add_enabled(
                                    configured && !busy,
                                    egui::Button::new(tr(
                                        lang,
                                        "Uji Koneksi Metri",
                                        "Test Metri Ping",
                                    )),
                                )
                                .clicked()
                            {
                                app.trigger_test_telemetry_connection();
                            }
                        });

                        if let Some(status) = &app.telemetry_test_status {
                            ui.add_space(6.0);
                            match status {
                                Ok(msg) => {
                                    ui.label(RichText::new(msg).size(11.5).color(c.green));
                                }
                                Err(err) => {
                                    ui.label(RichText::new(err).size(11.5).color(c.amber));
                                }
                            }
                        }
                    });
                });

                // Right column: Open-Source Credits
                cols[1].vertical(|ui| {
                    card_frame(c).show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Credit & Teknologi Open-Source",
                                "Open-Source Credits & Acknowledgements",
                            ))
                            .size(14.5)
                            .strong(),
                        );
                        ui.add_space(8.0);

                        let credits: &[(&str, &str, &str)] = &[
                            (
                                "Rust Programming Language",
                                "MIT / Apache-2.0",
                                "Performa native cepat, hemat memori, dan aman lintas macOS/Windows/Linux.",
                            ),
                            (
                                "eframe & egui (Emil Ernerfeldt)",
                                "MIT / Apache-2.0",
                                "Immediate-mode GUI native murni Rust untuk antarmuka desktop responsif.",
                            ),
                            (
                                "Universal Android Debloater Next Generation (UAD-ng)",
                                "GPL-3.0 / Community DB",
                                "Inspirasi & sumber opsional database klasifikasi 1.500+ paket Android komunitas.",
                            ),
                            (
                                "Google Android Platform-Tools (ADB)",
                                "Apache-2.0",
                                "Binary resmi Android Debug Bridge untuk komunikasi USB & Wi-Fi Debugging.",
                            ),
                            (
                                "Metri Telemetry Hub (metri.reatoz.com)",
                                "Self-Hosted Go + SQLite",
                                "Pelacakan bug, crash panic, diagnostik kompatibilitas ROM, dan deteksi regresi rilis secara terpusat.",
                            ),
                            (
                                "ureq, rustls (ring), zip, serde, chrono, dirs",
                                "MIT / Apache-2.0",
                                "Ekosistem crate Rust untuk HTTPS TLS murni, ekstraksi ZIP, dan penyimpanan history.",
                            ),
                        ];

                        for (name, license, desc) in credits {
                            subtle_card_frame(c).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(*name).strong().size(12.5));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            badge(ui, license, c.muted, c.bg_card);
                                        },
                                    );
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(*desc).size(11.5).color(c.text_secondary),
                                );
                            });
                            ui.add_space(5.0);
                        }
                    });
                });
            });
        });
}

fn render_supported_devices(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    // Quick banner jumping straight into the Live Metri Supported Devices Directory
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Direktori Perangkat Teruji Live (By Merek & Tipe)",
                        "Live Verified Devices Directory (By Brand & Model)",
                    ))
                    .size(13.5)
                    .strong()
                    .color(c.text),
                );
                ui.label(
                    RichText::new(format!(
                        "{} {} • {} {} • HP, Tablet, STB & Car Head Unit (Debloat / Tools / Flash)",
                        app.supported_devices.summary.total_models,
                        tr(lang, "model terverifikasi", "verified models"),
                        app.supported_devices.summary.total_brands,
                        tr(lang, "merek", "brands"),
                    ))
                    .size(11.5)
                    .color(c.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(
                    ui,
                    c,
                    tr(
                        lang,
                        "Buka Direktori Perangkat →",
                        "Open Device Directory →",
                    ),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    app.active_tab = ActiveTab::SupportedDevices;
                }
            });
        });
    });
    ui.add_space(10.0);

    // Requirement KPI Strip
    ui.columns(3, |cols| {
        kpi_card(
            &mut cols[0],
            c,
            tr(lang, "SYARAT MINIMUM DEBLOAT", "MINIMUM FOR DEBLOAT"),
            "Android 5.0+ (API 21)",
            tr(
                lang,
                "Mendukung uninstall --user 0 & disable tanpa root",
                "Supports non-root --user 0 uninstall & disable",
            ),
            c.accent,
        );
        kpi_card(
            &mut cols[1],
            c,
            tr(lang, "SYARAT 1-CLICK RESTORE", "1-CLICK RESTORE SUPPORT"),
            "Android 9.0+ (API 28)",
            tr(
                lang,
                "Restore sistem via install-existing + backup .apk 3rd-party",
                "System restore via install-existing + 3rd-party .apk backup",
            ),
            c.green,
        );
        kpi_card(
            &mut cols[2],
            c,
            tr(lang, "WIRELESS ADB (WI-FI)", "WIRELESS ADB (WI-FI)"),
            "Android 11+ (API 30)",
            tr(
                lang,
                "Pairing kode 6-digit tanpa kabel USB data",
                "6-digit code pairing without a USB cable",
            ),
            c.blue,
        );
    });

    ui.add_space(10.0);

    // Search bar
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(
                lang,
                "Cari brand / ROM / seri HP:",
                "Filter brand / ROM / model:",
            ))
            .size(12.5),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.supported_search_query)
                .desired_width(290.0)
                .hint_text("Xiaomi, HyperOS, Infinix, Samsung, Vivo..."),
        );
        if !app.supported_search_query.is_empty() && ui.small_button("×").clicked() {
            app.supported_search_query.clear();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.hyperlink_to(
                RichText::new(tr(
                    lang,
                    "+ Request Preset HP Baru di GitHub →",
                    "+ Request New Device Preset on GitHub →",
                ))
                .color(c.accent)
                .strong(),
                "https://github.com/agusiriawan/colkeapp/issues/new?template=preset_request.md",
            );
        });
    });

    ui.add_space(8.0);

    let q = app.supported_search_query.trim().to_lowercase();
    let matched: Vec<&SupportedBrandEntry> = SUPPORTED_BRANDS
        .iter()
        .filter(|b| {
            if q.is_empty() {
                return true;
            }
            b.brand.to_lowercase().contains(&q)
                || b.os_rom.to_lowercase().contains(&q)
                || b.examples.to_lowercase().contains(&q)
                || b.preset_id.to_lowercase().contains(&q)
                || b.preset_en.to_lowercase().contains(&q)
        })
        .collect();

    let two_cols = ui.available_width() >= 860.0;

    ScrollArea::vertical()
        .id_salt("supported_devices_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if two_cols {
                for pair in matched.chunks(2) {
                    ui.columns(2, |cols| {
                        render_brand_card(&mut cols[0], c, lang, pair[0]);
                        if let Some(second) = pair.get(1) {
                            render_brand_card(&mut cols[1], c, lang, second);
                        }
                    });
                    ui.add_space(10.0);
                }
            } else {
                for b in &matched {
                    render_brand_card(ui, c, lang, b);
                    ui.add_space(10.0);
                }
            }
        });
}

fn render_brand_card(ui: &mut Ui, c: &ThemeColors, lang: Language, b: &SupportedBrandEntry) {
    card_frame(c).show(ui, |ui| {
        ui.set_min_height(145.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(b.brand).size(15.0).strong());
                ui.label(RichText::new(b.os_rom).size(11.5).color(c.accent));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                let (fg, bg) = match b.tier_kind {
                    BrandSupportTier::Verified => (c.green, c.green_bg),
                    BrandSupportTier::Dedicated => (c.blue, c.blue_bg),
                    BrandSupportTier::Universal => (c.amber, c.amber_bg),
                };
                badge(ui, tr(lang, b.tier_id, b.tier_en), fg, bg);
            });
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "{}: {}",
                tr(lang, "Contoh Seri", "Examples"),
                b.examples
            ))
            .size(11.5)
            .color(c.muted),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(lang, b.preset_id, b.preset_en))
                .size(12.0)
                .color(c.text_secondary),
        );
        ui.add_space(6.0);
        subtle_card_frame(c).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "{}: {}",
                    tr(lang, "Dikunci Anti-Bootloop", "Bootloop-Locked"),
                    b.protected_locks
                ))
                .size(11.0)
                .color(c.red),
            );
        });
    });
}

fn render_changelog(ui: &mut Ui, c: &ThemeColors, lang: Language) {
    ScrollArea::vertical()
        .id_salt("changelog_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Riwayat Pembaruan ColkeApp",
                        "ColkeApp Release History",
                    ))
                    .size(15.0)
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.hyperlink_to(
                        RichText::new("GitHub Releases →").color(c.accent).strong(),
                        "https://github.com/agusiriawan/colkeapp/releases",
                    );
                });
            });
            ui.add_space(8.0);

            // Upcoming Roadmap / Teaser Clue for Experimental Lab (hidden for developer testing)
            Frame::new()
                .fill(c.amber_bg)
                .stroke(Stroke::new(1.1, c.amber_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::Flask, 34.0, c.amber, c.bg_card, true);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                badge(
                                    ui,
                                    tr(lang, "SEGERA HADIR", "COMING SOON"),
                                    c.amber,
                                    c.bg_card,
                                );
                                badge(
                                    ui,
                                    tr(lang, "EKSPERIMENTAL", "EXPERIMENTAL"),
                                    c.text_secondary,
                                    c.bg_card,
                                );
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Sneak Peek: Menu Experimental (Custom ROM, Bootloader & Flash)",
                                        "Sneak Peek: Experimental Menu (Custom ROM, Bootloader & Flash)",
                                    ))
                                    .size(13.5)
                                    .strong()
                                    .color(c.text),
                                );
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Menu Experimental saat ini sedang disiapkan dan diujicoba secara internal. Menu ini akan dimunculkan untuk semua pengguna nanti setelah kesiapan kompatibilitas Custom ROM, pemeriksaan Bootloader, dan modul Flash ColkeApp benar-benar siap dan teruji aman.",
                                    "The Experimental menu is currently under internal preparation and testing. It will be revealed publicly once Custom ROM readiness, Bootloader checks, and ColkeApp's Flash workflow are fully tested and ready for safe everyday use.",
                                ))
                                .size(12.0)
                                .color(c.text_secondary),
                            );
                        });
                    });
                });
            ui.add_space(10.0);

            for (idx, rel) in CHANGELOG_RELEASES.iter().enumerate() {
                card_frame(c).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        badge(
                            ui,
                            rel.version,
                            if idx == 0 { c.green } else { c.accent },
                            if idx == 0 { c.green_bg } else { c.blue_bg },
                        );
                        if idx == 0 {
                            badge(
                                ui,
                                tr(lang, "TERPASANG", "CURRENT"),
                                c.green,
                                c.green_bg,
                            );
                        }
                        ui.label(
                            RichText::new(tr(lang, rel.headline_id, rel.headline_en))
                                .size(14.5)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(rel.date).size(11.5).color(c.muted));
                        });
                    });

                    ui.add_space(8.0);
                    for item in rel.items {
                        subtle_card_frame(c).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let (fg, bg) = match item.kind {
                                    ChangeKind::Added => (c.green, c.green_bg),
                                    ChangeKind::Improved => (c.blue, c.blue_bg),
                                    ChangeKind::Security => (c.amber, c.amber_bg),
                                };
                                badge(ui, item.tag, fg, bg);
                                ui.label(
                                    RichText::new(tr(lang, item.text_id, item.text_en))
                                        .size(12.5)
                                        .color(c.text_secondary),
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(10.0);
            }
        });
}

fn info_row(ui: &mut Ui, c: &ThemeColors, key: &str, val: &str) {
    ui.label(RichText::new(key).size(12.0).color(c.muted));
    ui.label(RichText::new(val).size(12.5).strong());
    ui.end_row();
}

fn privacy_bullet(ui: &mut Ui, c: &ThemeColors, text: &str) {
    ui.horizontal_wrapped(|ui| {
        status_dot(ui, c.green, 2.5);
        ui.label(RichText::new(text).size(12.0).color(c.text_secondary));
    });
    ui.add_space(4.0);
}
