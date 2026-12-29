use crate::i18n::{Language, tr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    pub telemetry_enabled: bool,
    pub telemetry_install_id: String,
    pub last_heartbeat_epoch: i64,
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
            telemetry_enabled: true,
            telemetry_install_id: String::new(),
            last_heartbeat_epoch: 0,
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

impl AdbDeviceSummary {
    pub fn display_name(&self) -> String {
        let wireless = if self.serial.contains(':') {
            " [Wi-Fi]"
        } else {
            ""
        };
        match (&self.model, &self.device_codename) {
            (Some(m), Some(d)) => format!("{m} ({d}){wireless} [{}]", self.serial),
            (Some(m), None) => format!("{m}{wireless} [{}]", self.serial),
            _ => format!("{}{wireless}", self.serial),
        }
    }

    pub fn is_wireless(&self) -> bool {
        self.serial.contains(':')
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
                "SUPPORTED — Siap Debloat Penuh",
                "SUPPORTED — Ready for Full Debloat",
            ),
            Self::Partial => tr(
                lang,
                "PARTIAL — Support dengan Catatan",
                "PARTIAL — Supported with Notes",
            ),
            Self::Unsupported => tr(
                lang,
                "NOT READY — Belum Support / Terblokir",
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
            Self::Other => "generic",
        }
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
            Self::Unknown => tr(lang, "User / Lainnya", "User / Other"),
            Self::Critical => tr(lang, "Kritis (Blokir)", "Critical (Locked)"),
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
            Self::AdsAndTelemetry => tr(lang, "Iklan & Telemetry", "Ads & Telemetry"),
            Self::StoreAndAutoInstall => tr(lang, "Store / Auto-Install", "Store / Auto-Install"),
            Self::OemBloat => "OEM Bloat",
            Self::PartnerBloat => tr(lang, "Partner Preinstall", "Partner Preinstall"),
            Self::GoogleOptional => tr(lang, "Google Opsional", "Google Optional"),
            Self::MicrosoftOptional => tr(lang, "Microsoft Opsional", "Microsoft Optional"),
            Self::SystemCore => tr(lang, "Sistem Inti", "Core System"),
            Self::UserApp => tr(lang, "Aplikasi User", "User App"),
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
}

impl DeviceHistory {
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
    pub asset_size_bytes: u64,
    pub is_newer: bool,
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
