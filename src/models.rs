use crate::i18n::{Language, tr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Current version of the mandatory user risk & liability disclaimer.
/// Bump this integer whenever the disclaimer text changes materially and requires re-acceptance.
pub const CURRENT_DISCLAIMER_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub dark_mode: bool,
    pub auto_backup_apk: bool,
    pub auto_backup_media: bool,
    pub include_usage_stats: bool,
    pub auto_watch_usb: bool,
    pub auto_check_updates: bool,
    pub dismissed_update_tag: Option<String>,
    pub last_update_check_epoch: i64,
    pub custom_adb_path: Option<String>,
    pub telemetry_install_id: String,
    pub last_heartbeat_epoch: i64,
    pub disclaimer_accepted: bool,
    pub disclaimer_version: u32,
    pub disclaimer_accepted_epoch: i64,
}

impl AppSettings {
    pub fn is_disclaimer_accepted(&self) -> bool {
        self.disclaimer_accepted && self.disclaimer_version >= CURRENT_DISCLAIMER_VERSION
    }

    pub fn accept_disclaimer(&mut self, epoch: i64) {
        self.disclaimer_accepted = true;
        self.disclaimer_version = CURRENT_DISCLAIMER_VERSION;
        self.disclaimer_accepted_epoch = epoch;
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::Id,
            dark_mode: false,
            auto_backup_apk: true,
            auto_backup_media: true,
            include_usage_stats: true,
            auto_watch_usb: true,
            auto_check_updates: true,
            dismissed_update_tag: None,
            last_update_check_epoch: 0,
            custom_adb_path: None,
            telemetry_install_id: String::new(),
            last_heartbeat_epoch: 0,
            disclaimer_accepted: false,
            disclaimer_version: 0,
            disclaimer_accepted_epoch: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdbConnectionState {
    Device,
    Unauthorized,
    Offline,
    Other(String),
}

impl AdbConnectionState {
    pub fn label(&self) -> &str {
        match self {
            Self::Device => "Authorized",
            Self::Unauthorized => "Unauthorized",
            Self::Offline => "Offline",
            Self::Other(s) => s.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdbDeviceSummary {
    pub serial: String,
    pub state: AdbConnectionState,
    pub product: Option<String>,
    pub model: Option<String>,
    pub device_codename: Option<String>,
    pub transport_id: Option<String>,
}

/// Detects whether an ADB serial represents a wireless/TCP connection — including both
/// classic `IP:PORT` addresses and Android 11–16 mDNS auto-connect serials
/// (`adb-<serial>-<rand>._adb-tls-connect._tcp`).
pub fn is_wireless_serial(serial: &str) -> bool {
    serial.contains(':')
        || serial.contains("_adb-tls-connect")
        || serial.contains("_adb-tls-pairing")
        || serial.contains("._tcp")
}

/// Compact display form for an ADB serial so verbose mDNS service names
/// (`adb-597DYL7X5DYDTGNZ-GiobcV._adb-tls-connect._tcp`) stay clean in narrow panels.
pub fn compact_serial_label(serial: &str) -> String {
    let s = serial.trim();
    if let Some(prefix) = s.strip_suffix("._adb-tls-connect._tcp") {
        let short = prefix.strip_prefix("adb-").unwrap_or(prefix);
        let core = short.split('-').next().unwrap_or(short);
        return format!("{core} (mDNS)");
    }
    if s.chars().count() > 22 {
        let head: String = s.chars().take(19).collect();
        return format!("{head}...");
    }
    s.to_string()
}

impl AdbDeviceSummary {
    pub fn display_name(&self) -> String {
        let wireless = if self.is_wireless() { " [Wi-Fi]" } else { "" };
        let short_ser = compact_serial_label(&self.serial);
        match (&self.model, &self.device_codename) {
            (Some(m), Some(d)) => format!("{m} ({d}){wireless} [{short_ser}]"),
            (Some(m), None) => format!("{m}{wireless} [{short_ser}]"),
            _ => format!("{short_ser}{wireless}"),
        }
    }

    /// Ultra-compact title for the left device-stage selector ComboBox (prevents horizontal overflow
    /// across macOS, Windows, and Linux DPI scales).
    pub fn stage_dropdown_label(&self) -> String {
        let wireless = if self.is_wireless() { " [Wi-Fi]" } else { "" };
        match (&self.model, &self.device_codename) {
            (Some(m), Some(d)) => format!("{m} ({d}){wireless}"),
            (Some(m), None) => format!("{m}{wireless}"),
            _ => format!("{}{wireless}", compact_serial_label(&self.serial)),
        }
    }

    pub fn is_wireless(&self) -> bool {
        is_wireless_serial(&self.serial)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatibilityStatus {
    Supported,
    Partial,
    Unsupported,
}

impl CompatibilityStatus {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Supported => tr(
                lang,
                "DIDUKUNG — Siap Debloat Penuh",
                "SUPPORTED — Ready for Full Debloat",
            ),
            Self::Partial => tr(
                lang,
                "SEBAGIAN — Didukung dengan Catatan",
                "PARTIAL — Supported with Notes",
            ),
            Self::Unsupported => tr(
                lang,
                "BELUM SIAP — Belum Didukung / Terblokir",
                "NOT READY — Not Ready / Blocked",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckLevel {
    Pass,
    Warn,
    Fail,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckItem {
    pub title: String,
    pub level: CheckLevel,
    pub detail: String,
    pub fix_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfileInfo {
    pub id: u32,
    pub name: String,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageInfo {
    pub size: String,
    pub used: String,
    pub available: String,
    pub use_percent: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsFlavor {
    HyperOS,
    Miui,
    OneUi,
    ColorOs,
    FuntouchOs,
    Transsion,
    Motorola,
    Nothing,
    StockAndroid,
    CarHeadUnit,
    Other,
}

impl OsFlavor {
    pub fn label(self) -> &'static str {
        match self {
            Self::HyperOS => "Xiaomi HyperOS",
            Self::Miui => "Xiaomi MIUI",
            Self::OneUi => "Samsung One UI",
            Self::ColorOs => "Oppo / Realme / OnePlus (ColorOS)",
            Self::FuntouchOs => "Vivo / iQOO (Funtouch OS)",
            Self::Transsion => "Infinix / Tecno / Itel (XOS / HiOS)",
            Self::Motorola => "Motorola MyUX / Hello UI",
            Self::Nothing => "Nothing OS",
            Self::StockAndroid => "Google Pixel / Stock Android",
            Self::CarHeadUnit => "Car Head Unit (Android Automotive / HU)",
            Self::Other => "Android OEM",
        }
    }

    pub fn brand_key(self) -> &'static str {
        match self {
            Self::HyperOS | Self::Miui => "xiaomi",
            Self::OneUi => "samsung",
            Self::ColorOs => "oppo",
            Self::FuntouchOs => "vivo",
            Self::Transsion => "transsion",
            Self::Motorola => "motorola",
            Self::Nothing => "nothing",
            Self::StockAndroid => "google",
            Self::CarHeadUnit => "carhu",
            Self::Other => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeviceFormFactor {
    #[default]
    Phone,
    Tablet,
    Stb,
    CarHeadUnit,
}

impl DeviceFormFactor {
    pub fn short_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "HP", "Phone"),
            Self::Tablet => "Tablet",
            Self::Stb => "STB",
            Self::CarHeadUnit => "Head Unit",
        }
    }

    pub fn full_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Smartphone Android", "Android Smartphone"),
            Self::Tablet => tr(lang, "Tablet Android", "Android Tablet"),
            Self::Stb => tr(lang, "STB / Android TV Box", "STB / Android TV Box"),
            Self::CarHeadUnit => tr(lang, "Car Head Unit", "Car Head Unit"),
        }
    }

    pub fn info_tab_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Info HP", "Phone"),
            Self::Tablet => tr(lang, "Info Tablet", "Tablet"),
            Self::Stb => tr(lang, "Info STB", "STB"),
            Self::CarHeadUnit => tr(lang, "Info Head Unit", "Head Unit"),
        }
    }

    pub fn rescan_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Scan Ulang HP", "Rescan Phone"),
            Self::Tablet => tr(lang, "Scan Ulang Tablet", "Rescan Tablet"),
            Self::Stb => tr(lang, "Scan Ulang STB", "Rescan STB"),
            Self::CarHeadUnit => tr(lang, "Scan Ulang Head Unit", "Rescan Head Unit"),
        }
    }

    pub fn allow_prompt_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Ketuk Allow di layar HP", "Tap Allow on phone"),
            Self::Tablet => tr(lang, "Ketuk Allow di layar Tablet", "Tap Allow on tablet"),
            Self::Stb => tr(
                lang,
                "Tekan Allow di layar TV / STB",
                "Press Allow on TV / STB",
            ),
            Self::CarHeadUnit => tr(
                lang,
                "Ketuk Allow di layar Head Unit",
                "Tap Allow on Head Unit",
            ),
        }
    }

    pub fn capturing_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Memuat layar HP...", "Capturing phone screen..."),
            Self::Tablet => tr(lang, "Memuat layar Tablet...", "Capturing tablet screen..."),
            Self::Stb => tr(lang, "Memuat layar TV / STB...", "Capturing STB display..."),
            Self::CarHeadUnit => tr(
                lang,
                "Memuat layar Head Unit...",
                "Capturing Head Unit screen...",
            ),
        }
    }

    pub fn wake_hint_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(
                lang,
                "Coba nyalakan layar HP / scrcpy",
                "Wake phone or use scrcpy",
            ),
            Self::Tablet => tr(
                lang,
                "Coba nyalakan layar Tablet / scrcpy",
                "Wake tablet or use scrcpy",
            ),
            Self::Stb => tr(
                lang,
                "Pastikan output HDMI aktif / pakai scrcpy",
                "Check HDMI output or use scrcpy",
            ),
            Self::CarHeadUnit => tr(
                lang,
                "Pastikan layar Head Unit menyala / pakai scrcpy",
                "Ensure Head Unit screen is awake or use scrcpy",
            ),
        }
    }

    pub fn type_hint_label(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(lang, "Ketik teks ke HP...", "Type to phone..."),
            Self::Tablet => tr(lang, "Ketik teks ke Tablet...", "Type to tablet..."),
            Self::Stb => tr(lang, "Ketik teks ke STB...", "Type to STB..."),
            Self::CarHeadUnit => tr(lang, "Ketik teks ke Head Unit...", "Type to Head Unit..."),
        }
    }

    pub fn live_remote_tooltip(self, lang: Language) -> &'static str {
        match self {
            Self::Phone => tr(
                lang,
                "Preview layar HP live & kontrol langsung dengan klik/tap atau drag/swipe.",
                "Live phone screen preview with direct click/tap & drag/swipe control.",
            ),
            Self::Tablet => tr(
                lang,
                "Preview layar Tablet live & kontrol langsung dengan klik/tap atau drag/swipe.",
                "Live tablet screen preview with direct click/tap & drag/swipe control.",
            ),
            Self::Stb => tr(
                lang,
                "Preview output layar TV / STB live & kirim navigasi, klik, atau teks via ADB.",
                "Live STB / TV display preview with direct ADB navigation, click & text input.",
            ),
            Self::CarHeadUnit => tr(
                lang,
                "Preview layar Car Head Unit live & kontrol sentuh + tombol samping langsung via ADB.",
                "Live Car Head Unit screen preview with direct touch & side-strip control via ADB.",
            ),
        }
    }

    pub fn scrcpy_tooltip(self, lang: Language, has_scrcpy: bool) -> &'static str {
        if !has_scrcpy {
            return tr(
                lang,
                "scrcpy belum terpasang — klik untuk melihat panduan instalasi cepat 1-baris.",
                "scrcpy not found — click for 1-line install instructions.",
            );
        }
        match self {
            Self::Phone => tr(
                lang,
                "Buka mirror layar HP 60fps via scrcpy (menggunakan ADB ColkeApp).",
                "Launch 60fps low-latency phone mirroring via scrcpy (reusing ColkeApp's ADB).",
            ),
            Self::Tablet => tr(
                lang,
                "Buka mirror layar Tablet 60fps via scrcpy (menggunakan ADB ColkeApp).",
                "Launch 60fps low-latency tablet mirroring via scrcpy (reusing ColkeApp's ADB).",
            ),
            Self::Stb => tr(
                lang,
                "Buka mirror output layar STB / TV 60fps via scrcpy (menggunakan ADB ColkeApp).",
                "Launch 60fps STB / TV display mirroring via scrcpy (reusing ColkeApp's ADB).",
            ),
            Self::CarHeadUnit => tr(
                lang,
                "Buka mirror layar Car Head Unit 60fps via scrcpy (menggunakan ADB ColkeApp).",
                "Launch 60fps Car Head Unit mirroring via scrcpy (reusing ColkeApp's ADB).",
            ),
        }
    }

    pub fn scrcpy_tag(self) -> &'static str {
        match self {
            Self::Phone => "Phone",
            Self::Tablet => "Tablet",
            Self::Stb => "STB",
            Self::CarHeadUnit => "Head Unit",
        }
    }

    pub fn standby_tag(self) -> &'static str {
        match self {
            Self::Phone => "PHONE",
            Self::Tablet => "TABLET",
            Self::Stb => "STB / TV BOX",
            Self::CarHeadUnit => "CAR HEAD UNIT",
        }
    }

    pub fn is_landscape_preferred(self) -> bool {
        matches!(self, Self::Tablet | Self::Stb | Self::CarHeadUnit)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub serial: String,
    pub connection_state: AdbConnectionState,
    pub manufacturer: String,
    pub brand: String,
    pub model: String,
    pub device_codename: String,
    pub product_name: String,
    pub android_version: String,
    pub sdk_int: u32,
    pub build_incremental: String,
    pub os_flavor: OsFlavor,
    pub os_display: String,
    #[serde(default)]
    pub form_factor: DeviceFormFactor,
    #[serde(default)]
    pub screen_size: Option<(u32, u32)>,
    pub bootloader_state: String,
    pub users: Vec<UserProfileInfo>,
    pub storage: Option<StorageInfo>,
    pub mdm_detected: bool,
    pub can_restore_existing: bool,
    pub compatibility: CompatibilityStatus,
    pub checks: Vec<CheckItem>,
}

impl DeviceInfo {
    pub fn friendly_title(&self) -> String {
        if self.brand.is_empty() && self.model.is_empty() {
            self.serial.clone()
        } else if self
            .model
            .to_lowercase()
            .starts_with(&self.brand.to_lowercase())
        {
            self.model.clone()
        } else {
            format!("{} {}", self.brand, self.model)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SafetyTier {
    Safe,
    Recommended,
    Caution,
    Unknown,
    Critical,
}

impl SafetyTier {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Safe => tr(lang, "Aman", "Safe"),
            Self::Recommended => tr(lang, "Disarankan", "Recommended"),
            Self::Caution => tr(lang, "Hati-hati", "Caution"),
            Self::Unknown => tr(lang, "Pengguna / Lainnya", "User / Other"),
            Self::Critical => tr(lang, "Kritis (Terkunci)", "Critical (Locked)"),
        }
    }

    pub fn is_blocked(self) -> bool {
        matches!(self, Self::Critical)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageCategory {
    Game,
    AdsAndTelemetry,
    StoreAndAutoInstall,
    OemBloat,
    PartnerBloat,
    GoogleOptional,
    MicrosoftOptional,
    SystemCore,
    UserApp,
}

impl PackageCategory {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::AdsAndTelemetry => tr(lang, "Iklan & Telemetri", "Ads & Telemetry"),
            Self::StoreAndAutoInstall => tr(lang, "Toko / Auto-Install", "Store / Auto-Install"),
            Self::OemBloat => "OEM Bloat",
            Self::PartnerBloat => tr(lang, "Bawaan Partner", "Partner Preinstall"),
            Self::GoogleOptional => tr(lang, "Google Opsional", "Google Optional"),
            Self::MicrosoftOptional => tr(lang, "Microsoft Opsional", "Microsoft Optional"),
            Self::SystemCore => tr(lang, "Sistem Inti", "Core System"),
            Self::UserApp => tr(lang, "Aplikasi Pengguna", "User App"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownPackageMeta {
    pub package_name: String,
    pub label: String,
    pub category: PackageCategory,
    pub safety: SafetyTier,
    pub description: String,
    #[serde(default)]
    pub from_uad: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageEntry {
    pub package_name: String,
    pub apk_path: String,
    #[serde(default)]
    pub apk_size_bytes: u64,
    pub is_system: bool,
    pub is_installed_u0: bool,
    pub is_disabled: bool,
    pub installer: Option<String>,
    pub first_install_time: Option<String>,
    pub last_used: Option<String>,
    pub launch_count: u32,
    pub is_game_flag: bool,
    pub known_meta: Option<KnownPackageMeta>,
    pub auto_flag_reason: Option<String>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes == 0 {
        "—".to_string()
    } else if (bytes as f64) < MB {
        format!("{:.0} KB", (bytes as f64 / KB).max(1.0))
    } else if (bytes as f64) < GB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{:.2} GB", bytes as f64 / GB)
    }
}

impl PackageEntry {
    pub fn effective_safety(&self) -> SafetyTier {
        if let Some(meta) = &self.known_meta {
            return meta.safety;
        }
        if self.auto_flag_reason.is_some() && !self.is_system {
            return SafetyTier::Safe;
        }
        if self.is_system && self.is_overlay_or_apex() {
            return SafetyTier::Critical;
        }
        SafetyTier::Unknown
    }

    pub fn effective_category(&self) -> PackageCategory {
        if let Some(meta) = &self.known_meta {
            return meta.category;
        }
        if self.is_game_detected() {
            return PackageCategory::Game;
        }
        if self.is_system {
            PackageCategory::SystemCore
        } else {
            PackageCategory::UserApp
        }
    }

    pub fn display_label(&self) -> String {
        if let Some(meta) = &self.known_meta {
            return meta.label.clone();
        }
        self.package_name
            .rsplit('.')
            .next()
            .unwrap_or(&self.package_name)
            .to_string()
    }

    pub fn description(&self) -> String {
        if let Some(meta) = &self.known_meta {
            return meta.description.clone();
        }
        if let Some(reason) = &self.auto_flag_reason {
            return reason.clone();
        }
        if self.is_system {
            format!("System package ({})", self.apk_path)
        } else {
            match &self.installer {
                Some(inst) => format!("3rd-party app (installer: {inst})"),
                None => "3rd-party / sideloaded app".to_string(),
            }
        }
    }

    pub fn is_overlay_or_apex(&self) -> bool {
        self.apk_path.contains("/overlay/")
            || self.apk_path.starts_with("/apex/")
            || self.package_name == "android"
            || self.package_name.contains(".overlay")
    }

    pub fn is_game_detected(&self) -> bool {
        if let Some(meta) = &self.known_meta
            && matches!(meta.category, PackageCategory::Game)
        {
            return true;
        }
        self.is_game_flag || self.auto_flag_reason.is_some()
    }

    pub fn status_badge(&self, lang: Language) -> &'static str {
        if !self.is_installed_u0 {
            "Uninstalled"
        } else if self.is_disabled {
            "Disabled"
        } else {
            tr(lang, "Aktif", "Active")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebloatAction {
    UninstallUser0,
    Disable,
    Enable,
    RestoreExisting,
}

impl DebloatAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::UninstallUser0 => "Debloat (Uninstall)",
            Self::Disable => "Disable",
            Self::Enable => "Enable",
            Self::RestoreExisting => "Restore",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub description: String,
    pub target_brands: Vec<String>,
    pub packages: Vec<String>,
    pub include_auto_detected_games: bool,
    pub is_custom: bool,
}

impl Preset {
    pub fn matches_brand(&self, brand_key: &str) -> bool {
        self.target_brands
            .iter()
            .any(|b| b == "all" || b == brand_key)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetExportFile {
    pub format: String,
    pub app: String,
    pub exported_at: String,
    pub preset: Preset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResultRecord {
    pub package_name: String,
    pub label: String,
    pub action: DebloatAction,
    pub success: bool,
    pub raw_output: String,
    pub is_system: bool,
    pub restored: bool,
    #[serde(default)]
    pub backup_apk_dir: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebloatSession {
    pub id: String,
    pub timestamp: String,
    pub preset_name: Option<String>,
    pub dry_run: bool,
    pub results: Vec<ActionResultRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WinCategory {
    Debloat,
    Cache,
    Memory,
    Media,
    Junk,
    ArtBoost,
    Hibernate,
    TuneUp,
}

impl WinCategory {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Debloat => tr(lang, "Bloatware Lenyap", "Bloatware Removed"),
            Self::Cache => tr(lang, "Cache Dibuang", "Cache Cleared"),
            Self::Memory => tr(lang, "Memory Sampah", "Memory Freed"),
            Self::Media => tr(lang, "Media Besar", "Large Media"),
            Self::Junk => tr(lang, "Deep Junk", "Deep Junk"),
            Self::ArtBoost => "ART App Booster",
            Self::Hibernate => "App Hibernate",
            Self::TuneUp => "Quick Tune-Up",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinMilestone {
    pub timestamp: String,
    pub category: WinCategory,
    pub device_name: String,
    pub headline: String,
    pub detail: String,
    #[serde(default)]
    pub bytes_reclaimed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KpiScope {
    ActiveDevice,
    AllDevices,
}

#[derive(Debug, Clone)]
pub struct KpiRankTier {
    pub badge_id: &'static str,
    pub badge_en: &'static str,
    pub title_id: &'static str,
    pub title_en: &'static str,
    pub progress: f32,
}

impl KpiRankTier {
    pub fn badge(&self, lang: Language) -> &'static str {
        tr(lang, self.badge_id, self.badge_en)
    }

    pub fn title(&self, lang: Language) -> &'static str {
        tr(lang, self.title_id, self.title_en)
    }
}

/// Persistent cumulative optimization victories for a device or across all devices.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OptimizationStats {
    pub cache_bytes_freed: u64,
    pub cache_sessions: u32,
    pub best_cache_bytes: u64,

    pub ram_bytes_freed: u64,
    pub memory_sessions: u32,
    pub best_ram_bytes: u64,
    pub best_ram_before_pct: Option<u8>,
    pub best_ram_after_pct: Option<u8>,

    pub bloat_bytes_freed: u64,
    pub bloat_packages_removed: u32,
    pub debloat_sessions: u32,
    pub apk_backups_saved: u32,

    pub media_bytes_freed: u64,
    pub media_files_deleted: u32,
    pub media_files_backed_up: u32,

    pub junk_bytes_freed: u64,
    pub junk_items_cleaned: u32,

    pub art_apps_boosted: u32,
    pub art_sessions: u32,

    pub apps_hibernated: u32,
    pub tune_applied_count: u32,

    pub last_win_timestamp: String,
    pub recent_wins: Vec<WinMilestone>,
}

impl OptimizationStats {
    pub fn files_and_junk_bytes(&self) -> u64 {
        self.media_bytes_freed.saturating_add(self.junk_bytes_freed)
    }

    pub fn files_and_junk_count(&self) -> u32 {
        self.media_files_deleted
            .saturating_add(self.junk_items_cleaned)
    }

    pub fn total_storage_bytes(&self) -> u64 {
        self.cache_bytes_freed
            .saturating_add(self.bloat_bytes_freed)
            .saturating_add(self.media_bytes_freed)
            .saturating_add(self.junk_bytes_freed)
    }

    /// Combined storage reclaimed + RAM freed so users feel the full scale of their win.
    pub fn total_reclaimed_bytes(&self) -> u64 {
        self.total_storage_bytes()
            .saturating_add(self.ram_bytes_freed)
    }

    pub fn total_sessions(&self) -> u32 {
        self.cache_sessions
            .saturating_add(self.memory_sessions)
            .saturating_add(self.debloat_sessions)
            .saturating_add(self.art_sessions)
            .saturating_add(if self.media_files_deleted > 0 { 1 } else { 0 })
            .saturating_add(if self.junk_items_cleaned > 0 { 1 } else { 0 })
            .saturating_add(if self.apps_hibernated > 0 { 1 } else { 0 })
            .saturating_add(self.tune_applied_count)
    }

    pub fn has_any_win(&self) -> bool {
        self.total_reclaimed_bytes() > 0
            || self.bloat_packages_removed > 0
            || self.art_apps_boosted > 0
            || self.apps_hibernated > 0
            || self.media_files_deleted > 0
            || self.junk_items_cleaned > 0
            || self.tune_applied_count > 0
    }

    pub fn rank_tier(&self) -> KpiRankTier {
        const MB: u64 = 1024 * 1024;
        const GB: u64 = 1024 * MB;
        let total = self.total_reclaimed_bytes();
        let pkgs = self.bloat_packages_removed;
        let boost = self.art_apps_boosted + self.apps_hibernated;

        if total >= 5 * GB || pkgs >= 40 {
            KpiRankTier {
                badge_id: "GRANDMASTER OPTIMIZER",
                badge_en: "GRANDMASTER OPTIMIZER",
                title_id: "Anda Menang Banyak!! HP Serasa Baru Lagi!",
                title_en: "Massive Win!! Your Phone Feels Brand New!",
                progress: 1.0,
            }
        } else if total >= 2 * GB || pkgs >= 20 {
            KpiRankTier {
                badge_id: "JUARA STORAGE",
                badge_en: "STORAGE CHAMPION",
                title_id: "Anda Menang Banyak!! Storage & RAM Super Lega!",
                title_en: "Big Win!! Super Spacious Storage & RAM!",
                progress: 0.82,
            }
        } else if total >= 500 * MB || pkgs >= 10 || boost >= 25 {
            KpiRankTier {
                badge_id: "TURBO CLEANER",
                badge_en: "TURBO CLEANER",
                title_id: "Anda Menang Banyak!! Performa Makin Ngebut!",
                title_en: "Big Win!! Smooth & Snappy Performance!",
                progress: 0.62,
            }
        } else if total >= 100 * MB || pkgs >= 3 || boost >= 5 {
            KpiRankTier {
                badge_id: "PEMBURU BLOATWARE",
                badge_en: "BLOATWARE HUNTER",
                title_id: "Anda Menang Banyak!! Sampah Sistem Mulai Lenyap!",
                title_en: "Nice Win!! System Bloat Is Clearing Out!",
                progress: 0.40,
            }
        } else if self.has_any_win() {
            KpiRankTier {
                badge_id: "SPEED BOOSTER",
                badge_en: "SPEED BOOSTER",
                title_id: "Awal Mantap!! Lanjutkan Optimasi HP Anda!",
                title_en: "Great Start!! Keep Optimizing Your Device!",
                progress: 0.22,
            }
        } else {
            KpiRankTier {
                badge_id: "SIAP OPTIMASI",
                badge_en: "READY TO OPTIMIZE",
                title_id: "Siap Menang Banyak Hari Ini?",
                title_en: "Ready for a Big Performance Win Today?",
                progress: 0.0,
            }
        }
    }

    /// Translates reclaimed storage into a tangible everyday comparison (HD photos & 1080p video).
    pub fn real_world_equivalent(&self, lang: Language) -> String {
        const PHOTO_BYTES: u64 = 4 * 1024 * 1024;
        const VIDEO_MIN_BYTES: u64 = 70 * 1024 * 1024;
        let bytes = self.total_reclaimed_bytes();
        let photos = bytes / PHOTO_BYTES;
        let video_mins = bytes / VIDEO_MIN_BYTES;

        if video_mins >= 2 {
            match lang {
                Language::Id => format!(
                    "Setara ~{photos} foto HD atau ~{video_mins} menit video 1080p berhasil diselamatkan!"
                ),
                Language::En => format!(
                    "Equivalent to ~{photos} HD photos or ~{video_mins} min of 1080p video reclaimed!"
                ),
            }
        } else if photos >= 2 {
            match lang {
                Language::Id => format!("Setara ruang ~{photos} foto HD lebih lega di HP Anda!"),
                Language::En => {
                    format!("Equivalent to ~{photos} extra HD photos of breathing room!")
                }
            }
        } else if self.bloat_packages_removed > 0 || self.art_apps_boosted > 0 {
            tr(
                lang,
                "HP makin enteng, bebas aplikasi pengganggu & lebih hemat baterai!",
                "Lighter system, fewer background distractions & snappier responsiveness!",
            )
            .to_string()
        } else {
            tr(
                lang,
                "Mulai bersihkan cache, RAM, atau bloatware untuk melihat rekor kemenangan Anda.",
                "Clean cache, RAM, or bloatware to start tracking your optimization wins.",
            )
            .to_string()
        }
    }

    pub fn push_win(&mut self, milestone: WinMilestone) {
        self.last_win_timestamp = milestone.timestamp.clone();
        self.recent_wins.insert(0, milestone);
        if self.recent_wins.len() > 14 {
            self.recent_wins.truncate(14);
        }
    }

    pub fn merge_from(&mut self, other: &OptimizationStats) {
        self.cache_bytes_freed = self
            .cache_bytes_freed
            .saturating_add(other.cache_bytes_freed);
        self.cache_sessions = self.cache_sessions.saturating_add(other.cache_sessions);
        if other.best_cache_bytes > self.best_cache_bytes {
            self.best_cache_bytes = other.best_cache_bytes;
        }

        self.ram_bytes_freed = self.ram_bytes_freed.saturating_add(other.ram_bytes_freed);
        self.memory_sessions = self.memory_sessions.saturating_add(other.memory_sessions);
        if other.best_ram_bytes >= self.best_ram_bytes && other.best_ram_bytes > 0 {
            self.best_ram_bytes = other.best_ram_bytes;
            if other.best_ram_before_pct.is_some() && other.best_ram_after_pct.is_some() {
                self.best_ram_before_pct = other.best_ram_before_pct;
                self.best_ram_after_pct = other.best_ram_after_pct;
            }
        }

        self.bloat_bytes_freed = self
            .bloat_bytes_freed
            .saturating_add(other.bloat_bytes_freed);
        self.bloat_packages_removed = self
            .bloat_packages_removed
            .saturating_add(other.bloat_packages_removed);
        self.debloat_sessions = self.debloat_sessions.saturating_add(other.debloat_sessions);
        self.apk_backups_saved = self
            .apk_backups_saved
            .saturating_add(other.apk_backups_saved);

        self.media_bytes_freed = self
            .media_bytes_freed
            .saturating_add(other.media_bytes_freed);
        self.media_files_deleted = self
            .media_files_deleted
            .saturating_add(other.media_files_deleted);
        self.media_files_backed_up = self
            .media_files_backed_up
            .saturating_add(other.media_files_backed_up);

        self.junk_bytes_freed = self.junk_bytes_freed.saturating_add(other.junk_bytes_freed);
        self.junk_items_cleaned = self
            .junk_items_cleaned
            .saturating_add(other.junk_items_cleaned);

        self.art_apps_boosted = self.art_apps_boosted.saturating_add(other.art_apps_boosted);
        self.art_sessions = self.art_sessions.saturating_add(other.art_sessions);

        self.apps_hibernated = self.apps_hibernated.saturating_add(other.apps_hibernated);
        self.tune_applied_count = self
            .tune_applied_count
            .saturating_add(other.tune_applied_count);

        if other.last_win_timestamp > self.last_win_timestamp {
            self.last_win_timestamp = other.last_win_timestamp.clone();
        }
        self.recent_wins.extend(other.recent_wins.iter().cloned());
        self.recent_wins
            .sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        if self.recent_wins.len() > 14 {
            self.recent_wins.truncate(14);
        }
    }

    pub fn share_card_text(&self, scope_label: &str, lang: Language) -> String {
        let total = format_bytes_or_zero(self.total_reclaimed_bytes());
        let cache = format_bytes_or_zero(self.cache_bytes_freed);
        let ram = format_bytes_or_zero(self.ram_bytes_freed);
        let bloat = format_bytes_or_zero(self.bloat_bytes_freed);
        let files = format_bytes_or_zero(self.files_and_junk_bytes());
        let ram_ba = match (self.best_ram_before_pct, self.best_ram_after_pct) {
            (Some(b), Some(a)) if b > a => format!(" (RAM {b}% -> {a}%)"),
            _ => String::new(),
        };
        let rank = self.rank_tier();

        match lang {
            Language::Id => format!(
                "ColkeApp KPI — Anda Menang Banyak!! [{badge}]\n\
                 Perangkat: {scope_label}\n\
                 Total Ruang & Memori Diselamatkan: {total}\n\
                 • Cache dibuang: {cache} ({cs} sesi)\n\
                 • Memory sampah (RAM) dibuang: {ram}{ram_ba}\n\
                 • Bloatware lenyap: {bloat} ({bp} paket, {apk} backup APK)\n\
                 • Media & Deep Junk bersih: {files} ({fc} item)\n\
                 • Boost & Hibernate: {art} app ART Boost • {hib} app Hibernate\n\
                 {eq}\n\
                 Gratis & Open-Source: https://github.com/agusiriawan/colkeapp",
                badge = rank.badge(lang),
                cs = self.cache_sessions,
                bp = self.bloat_packages_removed,
                apk = self.apk_backups_saved,
                fc = self.files_and_junk_count(),
                art = self.art_apps_boosted,
                hib = self.apps_hibernated,
                eq = self.real_world_equivalent(lang),
            ),
            Language::En => format!(
                "ColkeApp KPI — Big Win!! [{badge}]\n\
                 Device: {scope_label}\n\
                 Total Storage & Memory Reclaimed: {total}\n\
                 • Cache cleared: {cache} ({cs} sessions)\n\
                 • Junk memory (RAM) freed: {ram}{ram_ba}\n\
                 • Bloatware removed: {bloat} ({bp} pkgs, {apk} APK backups)\n\
                 • Media & Deep Junk cleaned: {files} ({fc} items)\n\
                 • Boost & Hibernate: {art} ART Boosted • {hib} Hibernated\n\
                 {eq}\n\
                 Free & Open-Source: https://github.com/agusiriawan/colkeapp",
                badge = rank.badge(lang),
                cs = self.cache_sessions,
                bp = self.bloat_packages_removed,
                apk = self.apk_backups_saved,
                fc = self.files_and_junk_count(),
                art = self.art_apps_boosted,
                hib = self.apps_hibernated,
                eq = self.real_world_equivalent(lang),
            ),
        }
    }
}

pub fn format_bytes_or_zero(bytes: u64) -> String {
    if bytes == 0 {
        "0 MB".to_string()
    } else {
        format_bytes(bytes)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceHistory {
    pub serial: String,
    pub brand: String,
    pub model: String,
    pub device_codename: String,
    pub os_display: String,
    pub android_version: String,
    pub first_seen: String,
    pub last_seen: String,
    pub initial_package_count: usize,
    pub initial_packages_snapshot: Vec<String>,
    pub sessions: Vec<DebloatSession>,
    #[serde(default)]
    pub optimization_stats: OptimizationStats,
}

impl DeviceHistory {
    pub fn friendly_name(&self) -> String {
        if self.brand.is_empty() && self.model.is_empty() {
            self.serial.clone()
        } else if self
            .model
            .to_lowercase()
            .starts_with(&self.brand.to_lowercase())
        {
            self.model.clone()
        } else {
            format!("{} {}", self.brand, self.model)
        }
    }

    /// Returns cumulative KPI stats for this device, seamlessly backfilling bloatware totals
    /// from existing historical `DebloatSession` entries created before KPI tracking was added.
    pub fn effective_kpi(&self) -> OptimizationStats {
        let mut stats = self.optimization_stats.clone();
        let mut hist_bloat_bytes = 0u64;
        let mut hist_bloat_pkgs = 0u32;
        let mut hist_sessions = 0u32;
        let mut hist_apks = 0u32;
        let mut backfilled_wins: Vec<WinMilestone> = Vec::new();
        let dev_name = self.friendly_name();

        for sess in &self.sessions {
            if sess.dry_run {
                continue;
            }
            let mut s_pkgs = 0u32;
            let mut s_bytes = 0u64;
            let mut s_apks = 0u32;
            for r in &sess.results {
                if r.success
                    && matches!(
                        r.action,
                        DebloatAction::UninstallUser0 | DebloatAction::Disable
                    )
                {
                    s_pkgs += 1;
                    s_bytes = s_bytes.saturating_add(r.size_bytes);
                    if r.backup_apk_dir.is_some() {
                        s_apks += 1;
                    }
                }
            }
            if s_pkgs > 0 {
                hist_sessions += 1;
                hist_bloat_pkgs = hist_bloat_pkgs.saturating_add(s_pkgs);
                hist_bloat_bytes = hist_bloat_bytes.saturating_add(s_bytes);
                hist_apks = hist_apks.saturating_add(s_apks);
                if stats.recent_wins.is_empty() {
                    let preset = sess
                        .preset_name
                        .clone()
                        .unwrap_or_else(|| "Debloat".to_string());
                    backfilled_wins.push(WinMilestone {
                        timestamp: sess.timestamp.clone(),
                        category: WinCategory::Debloat,
                        device_name: dev_name.clone(),
                        headline: if s_bytes > 0 {
                            format!("{s_pkgs} paket lenyap (~{})", format_bytes(s_bytes))
                        } else {
                            format!("{s_pkgs} paket lenyap")
                        },
                        detail: preset,
                        bytes_reclaimed: s_bytes,
                    });
                }
            }
        }

        if hist_bloat_bytes > stats.bloat_bytes_freed {
            stats.bloat_bytes_freed = hist_bloat_bytes;
        }
        if hist_bloat_pkgs > stats.bloat_packages_removed {
            stats.bloat_packages_removed = hist_bloat_pkgs;
        }
        if hist_sessions > stats.debloat_sessions {
            stats.debloat_sessions = hist_sessions;
        }
        if hist_apks > stats.apk_backups_saved {
            stats.apk_backups_saved = hist_apks;
        }
        if stats.recent_wins.is_empty() && !backfilled_wins.is_empty() {
            backfilled_wins.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
            backfilled_wins.truncate(14);
            if let Some(first) = backfilled_wins.first() {
                stats.last_win_timestamp = first.timestamp.clone();
            }
            stats.recent_wins = backfilled_wins;
        }
        stats
    }
    pub fn active_debloated_packages(&self) -> Vec<ActionResultRecord> {
        let mut latest: BTreeMap<String, ActionResultRecord> = BTreeMap::new();
        for session in &self.sessions {
            if session.dry_run {
                continue;
            }
            for rec in &session.results {
                if !rec.success {
                    continue;
                }
                match rec.action {
                    DebloatAction::UninstallUser0 | DebloatAction::Disable => {
                        let mut copy = rec.clone();
                        copy.restored = false;
                        latest.insert(rec.package_name.clone(), copy);
                    }
                    DebloatAction::RestoreExisting | DebloatAction::Enable => {
                        if let Some(existing) = latest.get_mut(&rec.package_name) {
                            existing.restored = true;
                        }
                    }
                }
            }
        }
        latest.into_values().filter(|r| !r.restored).collect()
    }

    pub fn total_sessions_executed(&self) -> usize {
        self.sessions.iter().filter(|s| !s.dry_run).count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryStore {
    pub version: u32,
    pub devices: BTreeMap<String, DeviceHistory>,
    pub custom_presets: Vec<Preset>,
}

impl HistoryStore {
    /// Aggregates optimization KPI victories across all saved Android devices.
    pub fn total_kpi(&self) -> OptimizationStats {
        let mut agg = OptimizationStats::default();
        for dev in self.devices.values() {
            agg.merge_from(&dev.effective_kpi());
        }
        agg
    }

    pub fn device_kpi(&self, serial: &str) -> OptimizationStats {
        self.devices
            .get(serial)
            .map(DeviceHistory::effective_kpi)
            .unwrap_or_default()
    }
}

impl Default for HistoryStore {
    fn default() -> Self {
        Self {
            version: 1,
            devices: BTreeMap::new(),
            custom_presets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdateCheckInfo {
    pub current_version: String,
    pub latest_tag: String,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_sha256_url: Option<String>,
    pub asset_size_bytes: u64,
    pub is_newer: bool,
    pub force_update: bool,
    pub min_required_version: Option<String>,
    pub force_reason: Option<String>,
    pub policy_source: String,
}

#[derive(Debug, Clone)]
pub enum UpdateDownloadOutcome {
    /// Downloaded a release archive/installer into Downloads (macOS `.dmg`, Linux `.tar.gz`).
    DownloadedFile(std::path::PathBuf),
    /// Windows in-place update replaced the running `ColkeApp.exe` directly without saving a `.zip`.
    ReplacedInPlace {
        target_exe: std::path::PathBuf,
        asset_name: String,
    },
}

#[derive(Debug, Clone)]
pub struct BackupImportSummary {
    pub devices_merged: usize,
    pub presets_added: usize,
    pub apk_files_restored: usize,
}

// ==================== DEVICE TOOLS (CACHE / MEMORY / MEDIA) ====================

#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub path: String,
    pub label: String,
    pub category: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CacheScanReport {
    pub storage: Option<StorageInfo>,
    pub external_caches: Vec<CacheEntry>,
    pub total_external_bytes: u64,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct RamInfo {
    pub total_kb: u64,
    pub available_kb: u64,
    pub free_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

impl RamInfo {
    pub fn used_kb(&self) -> u64 {
        self.total_kb.saturating_sub(self.available_kb)
    }

    pub fn used_percent(&self) -> u8 {
        if self.total_kb == 0 {
            return 0;
        }
        ((self.used_kb() as f64 / self.total_kb as f64) * 100.0).round() as u8
    }
}

#[derive(Debug, Clone)]
pub struct RunningProcessInfo {
    pub package_name: String,
    pub label: String,
    pub rss_kb: u64,
    pub process_count: usize,
    pub is_system_protected: bool,
    pub is_third_party: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryScanReport {
    pub ram: RamInfo,
    pub processes: Vec<RunningProcessInfo>,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
}

impl MediaKind {
    pub fn short_badge(self, lang: Language) -> &'static str {
        match self {
            Self::Image => tr(lang, "FOTO", "IMAGE"),
            Self::Video => "VIDEO",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaFileEntry {
    pub path: String,
    pub file_name: String,
    pub folder_display: String,
    pub extension: String,
    pub kind: MediaKind,
    pub size_bytes: u64,
    /// Last access timestamp in UNIX seconds (`stat %X`), falls back to `mtime` if zero.
    pub last_access_epoch: i64,
    /// Last modified timestamp in UNIX seconds (`stat %Y`).
    pub modified_epoch: i64,
}

impl MediaFileEntry {
    pub fn effective_access_epoch(&self) -> i64 {
        if self.last_access_epoch > 0 {
            self.last_access_epoch
        } else {
            self.modified_epoch
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaCleanResult {
    pub backed_up_count: usize,
    pub deleted_count: usize,
    pub failed_count: usize,
    pub bytes_reclaimed: u64,
    pub backup_root_dir: Option<String>,
    pub dry_run: bool,
}

pub fn format_epoch_date(epoch_secs: i64) -> String {
    use chrono::{Local, TimeZone};
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    match Local.timestamp_opt(epoch_secs, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M").to_string(),
        None => "—".to_string(),
    }
}

pub fn format_relative_age(epoch_secs: i64, now_secs: i64, lang: Language) -> String {
    if epoch_secs <= 0 {
        return tr(lang, "Tidak diketahui", "Unknown").to_string();
    }
    let diff = now_secs.saturating_sub(epoch_secs);
    if diff < 3600 {
        let mins = (diff / 60).max(1);
        match lang {
            Language::Id => format!("{mins} mnt lalu"),
            Language::En => format!("{mins}m ago"),
        }
    } else if diff < 86_400 {
        let hrs = diff / 3600;
        match lang {
            Language::Id => format!("{hrs} jam lalu"),
            Language::En => format!("{hrs}h ago"),
        }
    } else {
        let days = diff / 86_400;
        if days == 1 {
            tr(lang, "Kemarin", "Yesterday").to_string()
        } else if days < 60 {
            match lang {
                Language::Id => format!("{days} hari lalu"),
                Language::En => format!("{days}d ago"),
            }
        } else if days < 365 {
            let months = days / 30;
            match lang {
                Language::Id => format!("{months} bln lalu ({days} hr)"),
                Language::En => format!("{months}mo ago ({days}d)"),
            }
        } else {
            let years = days / 365;
            match lang {
                Language::Id => format!(">{years} thn lalu ({days} hr)"),
                Language::En => format!(">{years}y ago ({days}d)"),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompletionSummary {
    pub device_title: String,
    pub os_display: String,
    pub preset_name: String,
    pub dry_run: bool,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub backed_up_apks: usize,
    pub bytes_freed: u64,
    pub duration_ms: u128,
    pub packages: Vec<String>,
}

impl CompletionSummary {
    pub fn share_text(&self, lang: Language) -> String {
        let mode = if self.dry_run { " [Dry Run]" } else { "" };
        let space_part = if self.bytes_freed > 0 {
            format!(
                " • ~{} {}",
                format_bytes(self.bytes_freed),
                tr(lang, "dibebaskan", "freed")
            )
        } else {
            String::new()
        };
        match lang {
            Language::Id => format!(
                "ColkeApp Debloat Selesai{mode}\nHP: {} ({})\nPreset: {}\nHasil: {}/{} paket berhasil ({} backup APK{space_part}) dalam {:.1} detik\nRepo: https://github.com/agusiriawan/colkeapp",
                self.device_title,
                self.os_display,
                self.preset_name,
                self.succeeded,
                self.total,
                self.backed_up_apks,
                self.duration_ms as f64 / 1000.0
            ),
            Language::En => format!(
                "ColkeApp Debloat Complete{mode}\nDevice: {} ({})\nPreset: {}\nResult: {}/{} packages succeeded ({} APK backups{space_part}) in {:.1}s\nRepo: https://github.com/agusiriawan/colkeapp",
                self.device_title,
                self.os_display,
                self.preset_name,
                self.succeeded,
                self.total,
                self.backed_up_apks,
                self.duration_ms as f64 / 1000.0
            ),
        }
    }
}

/// Live animation scale & Private DNS configuration read from Android `settings global`.
#[derive(Debug, Clone)]
pub struct DeviceTuneState {
    pub window_scale: f32,
    pub transition_scale: f32,
    pub animator_scale: f32,
    pub private_dns_mode: String,
    pub private_dns_specifier: String,
}

impl Default for DeviceTuneState {
    fn default() -> Self {
        Self {
            window_scale: 1.0,
            transition_scale: 1.0,
            animator_scale: 1.0,
            private_dns_mode: "opportunistic".into(),
            private_dns_specifier: String::new(),
        }
    }
}

/// Summary of an ART App Booster run (`speed-profile` or `bg-dexopt-job`).
#[derive(Debug, Clone)]
pub struct ArtBoostSummary {
    pub mode_label: String,
    pub succeeded: usize,
    pub failed: usize,
    pub duration_ms: u128,
    pub dry_run: bool,
    pub detail: String,
}

/// One user/bloat app entry in the App Hibernate (Background Restrictor) view.
#[derive(Debug, Clone)]
pub struct HibernateAppEntry {
    pub package_name: String,
    pub label: String,
    pub is_restricted: bool,
    pub standby_bucket: String,
    pub is_protected: bool,
    pub protect_reason: Option<String>,
    pub is_heavy_candidate: bool,
    pub apk_size_bytes: u64,
}

/// Live CPU hog row inside Thermal & Battery Health Monitor.
#[derive(Debug, Clone)]
pub struct CpuProcessInfo {
    pub pid: u32,
    pub cpu_percent: f32,
    pub package_name: String,
    pub label: String,
    pub is_protected: bool,
}

/// Live Battery, Thermal Throttling & Top CPU telemetry report.
#[derive(Debug, Clone)]
pub struct ThermalHealthReport {
    pub battery_level: u8,
    pub battery_temp_c: f32,
    pub battery_voltage_mv: u32,
    pub battery_health: String,
    pub battery_status: String,
    pub battery_tech: String,
    pub charge_counter_mah: Option<u32>,
    pub thermal_status: String,
    pub thermal_level: u8,
    pub top_cpu: Vec<CpuProcessInfo>,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JunkItemKind {
    LeftoverApk,
    MessengerJunk,
    OrphanAppData,
}

impl JunkItemKind {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::LeftoverApk => tr(lang, "Installer APK Sisa", "Leftover APK"),
            Self::MessengerJunk => tr(lang, "Sampah Chat/Media", "Messenger Junk"),
            Self::OrphanAppData => tr(lang, "Sisa App Terhapus", "Orphan App Data"),
        }
    }
}

/// One cleanable leftover APK, messenger junk directory, or orphan `/sdcard/Android/data/<pkg>` folder.
#[derive(Debug, Clone)]
pub struct JunkEntry {
    pub path: String,
    pub label: String,
    pub kind: JunkItemKind,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct JunkScanReport {
    pub items: Vec<JunkEntry>,
    pub total_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclaimer_requires_explicit_acceptance_and_ignores_legacy_telemetry_opt_out() {
        let legacy_json = r#"{"dark_mode":true,"telemetry_enabled":false}"#;
        let mut settings: AppSettings =
            serde_json::from_str(legacy_json).expect("legacy settings JSON must deserialize");
        assert!(settings.dark_mode);
        assert!(
            !settings.is_disclaimer_accepted(),
            "new or legacy settings without disclaimer consent must gate the app"
        );

        settings.accept_disclaimer(1_798_800_000);
        assert!(settings.is_disclaimer_accepted());
        assert_eq!(settings.disclaimer_version, CURRENT_DISCLAIMER_VERSION);
        assert_eq!(settings.disclaimer_accepted_epoch, 1_798_800_000);
    }
}
