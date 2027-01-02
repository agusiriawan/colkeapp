use crate::adb::{
    AdbClient, ApkInstallItemResult, ApkInstallOptions, MdnsAdbService, open_file_default,
    reveal_in_file_manager, validate_pairing_code, validate_wireless_endpoint,
};
use crate::experimental::{self, CustomRomReport, ExperimentalDeviceProfile};
use crate::history::{
    export_full_backup_zip, import_full_backup_zip, load_history, load_settings,
    record_art_boost_win, record_cache_win, record_hibernate_win, record_junk_win,
    record_media_win, record_memory_win, record_session, record_tune_win, save_custom_preset,
    save_history, save_settings, upsert_device_snapshot,
};
use crate::i18n::{Language, tr};
use crate::models::{
    ActionResultRecord, AdbDeviceSummary, AppSettings, ArtBoostSummary, CacheScanReport,
    CompletionSummary, DebloatAction, DeviceFormFactor, DeviceInfo, DeviceTuneState,
    HibernateAppEntry, HistoryStore, JunkScanReport, KnownPackageMeta, KpiScope, MediaCleanResult,
    MediaFileEntry, MemoryScanReport, PackageEntry, Preset, RamInfo, ThermalHealthReport,
    UpdateCheckInfo, UpdateDownloadOutcome, format_bytes, is_wireless_serial,
};
use crate::network::{
    APP_VERSION, check_app_updates, download_official_platform_tools, download_or_apply_update,
    load_cached_uad_database, sync_uad_database,
};
use crate::perf;
use crate::presets::{builtin_presets, import_preset_from_file, resolve_preset_matches};
use crate::remote::{RemoteController, launch_scrcpy, save_device_screenshot};
use crate::stb_flasher::{
    self, AdbStbHint, RemovableDisk, StbCatalogResponse, StbDeviceProfile, StbFlashProgress,
    StbFlashReport, StbServerStack,
};
use crate::stb_ssh::{self, LanSshHost, StbLiveTelemetry, StbSshConfig, StbSshTaskResult};
use crate::supported_devices::{
    self, DeviceClassFilter, SupportedDevicesCatalog, VerifiedActivityFilter,
};
use crate::telemetry::{
    self, DeviceTelemetrySnapshot, TelemetryIngestReceipt, TelemetryReportBuilder,
    classify_action_failure, ensure_install_id,
};
use crate::ui::{
    ThemeColors, ToolIconKind, about_view, apply_pro_theme, badge, brand_emblem, device_view,
    experimental_view, help_view, history_view, kpi_card, kpi_view, packages_view, paint_mini_icon,
    phone_stage, presets_view, primary_button, status_dot, supported_devices_view, tool_icon,
    tools_view, wizard_bar,
};
use crate::wireless_qr::{self, QrPairingPhase, QrPairingSession};
use chrono::Local;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    DeviceCheck,
    Presets,
    Packages,
    History,
    Tools,
    Experimental,
    SupportedDevices,
    Help,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentalSubTab {
    AndroidRom,
    StbServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StbStudioStep {
    Catalog,
    Flasher,
    Multiboot,
    ServerSsh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentalRomFilter {
    All,
    SupportedOnly,
    CustomRomsOnly,
    RecoveryAndGsi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneStageMode {
    DeviceInfo,
    LiveRemote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WirelessModalTab {
    #[default]
    QrCode,
    ManualAndMdns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupBrand {
    Samsung,
    Xiaomi,
    Oppo,
    Vivo,
    Realme,
    Infinix,
    Tecno,
    Itel,
    Google,
    OnePlus,
    Motorola,
    Nothing,
    Tablet,
    StbBox,
    CarHeadUnit,
}

impl SetupBrand {
    pub const POPULAR: &'static [SetupBrand] = &[
        Self::Samsung,
        Self::Xiaomi,
        Self::Oppo,
        Self::Vivo,
        Self::Realme,
        Self::Infinix,
        Self::Tecno,
        Self::Itel,
    ];

    pub const OTHER: &'static [SetupBrand] = &[
        Self::Google,
        Self::OnePlus,
        Self::Motorola,
        Self::Nothing,
        Self::Tablet,
        Self::StbBox,
        Self::CarHeadUnit,
    ];

    pub const ALL: &'static [SetupBrand] = &[
        Self::Samsung,
        Self::Xiaomi,
        Self::Oppo,
        Self::Vivo,
        Self::Realme,
        Self::Infinix,
        Self::Tecno,
        Self::Itel,
        Self::Google,
        Self::OnePlus,
        Self::Motorola,
        Self::Nothing,
        Self::Tablet,
        Self::StbBox,
        Self::CarHeadUnit,
    ];

    pub fn form_factor(self) -> DeviceFormFactor {
        match self {
            Self::Tablet => DeviceFormFactor::Tablet,
            Self::StbBox => DeviceFormFactor::Stb,
            Self::CarHeadUnit => DeviceFormFactor::CarHeadUnit,
            _ => DeviceFormFactor::Phone,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Samsung => "Samsung",
            Self::Xiaomi => "Xiaomi / HyperOS",
            Self::Oppo => "OPPO",
            Self::Vivo => "Vivo / iQOO",
            Self::Realme => "Realme",
            Self::Infinix => "Infinix",
            Self::Tecno => "TECNO",
            Self::Itel => "Itel",
            Self::Google => "Google Pixel",
            Self::OnePlus => "OnePlus",
            Self::Motorola => "Motorola",
            Self::Nothing => "Nothing",
            Self::Tablet => "Android Tablet (Pad / Tab)",
            Self::StbBox => "STB / Android TV Box",
            Self::CarHeadUnit => "Car Head Unit (Pioneer / HU)",
        }
    }

    pub fn card_mark(self) -> &'static str {
        match self {
            Self::Samsung => "SAMSUNG",
            Self::Xiaomi => "xiaomi",
            Self::Oppo => "oppo",
            Self::Vivo => "vivo",
            Self::Realme => "realme",
            Self::Infinix => "Infinix",
            Self::Tecno => "TECNO",
            Self::Itel => "itel",
            Self::Google => "Google",
            Self::OnePlus => "1+ OnePlus",
            Self::Motorola => "M moto",
            Self::Nothing => "NOTHING",
            Self::Tablet => "TABLET",
            Self::StbBox => "STB / TV",
            Self::CarHeadUnit => "CAR HU",
        }
    }

    pub fn phone_wordmark(self) -> &'static str {
        match self {
            Self::Samsung => "SAMSUNG",
            Self::Xiaomi => "xiaomi",
            Self::Oppo => "oppo",
            Self::Vivo => "vivo",
            Self::Realme => "realme",
            Self::Infinix => "Infinix",
            Self::Tecno => "TECNO",
            Self::Itel => "itel",
            Self::Google => "Google",
            Self::OnePlus => "OnePlus",
            Self::Motorola => "motorola",
            Self::Nothing => "NOTHING",
            Self::Tablet => "ANDROID TABLET",
            Self::StbBox => "STB / TV BOX",
            Self::CarHeadUnit => "CAR HEAD UNIT",
        }
    }

    pub fn usb_guide_steps(self, lang: Language) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Xiaomi => (
                tr(
                    lang,
                    "Pengaturan -> Tentang Ponsel -> ketuk Versi OS / HyperOS 7x.",
                    "Settings -> About Phone -> tap OS / HyperOS Version 7 times.",
                ),
                tr(
                    lang,
                    "Setelan Tambahan -> Opsi Pengembang -> aktifkan USB Debugging + USB Debugging (Setelan Keamanan).",
                    "Additional Settings -> Developer Options -> enable USB Debugging + USB Debugging (Security Settings).",
                ),
                tr(
                    lang,
                    "Colok kabel data USB (pilih Transfer File / MTP) lalu tekan Izinkan pada pop-up RSA.",
                    "Plug USB data cable (choose File Transfer / MTP) and tap Allow on the RSA prompt.",
                ),
            ),
            Self::Samsung => (
                tr(
                    lang,
                    "Pengaturan -> Tentang Ponsel -> Informasi Perangkat Lunak -> ketuk Nomor Versi (Build Number) 7x.",
                    "Settings -> About Phone -> Software Information -> tap Build Number 7 times.",
                ),
                tr(
                    lang,
                    "Pilihan Pengembang -> aktifkan Debugging USB (Secure Folder / Knox aman, tidak perlu dihapus).",
                    "Developer Options -> enable USB Debugging (Secure Folder / Knox stays safe).",
                ),
                tr(
                    lang,
                    "Di Windows, pastikan Samsung USB Driver terpasang jika HP tidak muncul, lalu tekan Allow di layar HP.",
                    "On Windows, install Samsung USB Driver if undetected, then tap Allow on the phone screen.",
                ),
            ),
            Self::Oppo | Self::Realme | Self::OnePlus => (
                tr(
                    lang,
                    "Pengaturan -> Tentang Perangkat -> Versi -> ketuk Nomor Kompilasi (Build Number) 7x.",
                    "Settings -> About Device -> Version -> tap Build Number 7 times.",
                ),
                tr(
                    lang,
                    "Pengaturan Sistem -> Opsi Developer -> nyalakan Debugging USB & Nonaktifkan Pemantauan Izin.",
                    "System Settings -> Developer Options -> enable USB Debugging & Disable Permission Monitoring.",
                ),
                tr(
                    lang,
                    "Colok kabel USB, pilih mode Transfer File / Android Auto, lalu setujui pop-up RSA.",
                    "Plug USB cable, choose File Transfer / Android Auto mode, then accept the RSA prompt.",
                ),
            ),
            Self::Vivo => (
                tr(
                    lang,
                    "Pengaturan -> Tentang Ponsel -> Informasi Perangkat Lunak -> ketuk Nomor Build 7x.",
                    "Settings -> About Phone -> Software Information -> tap Build Number 7 times.",
                ),
                tr(
                    lang,
                    "Pengaturan Sistem -> Opsi Pengembang -> aktifkan Debugging USB (dan USB Debugging Security bila ada).",
                    "System Settings -> Developer Options -> enable USB Debugging (and Security Settings if present).",
                ),
                tr(
                    lang,
                    "Colok USB ke PC (mode Transfer File), lalu tekan Allow pada dialog RSA di layar HP.",
                    "Plug USB into PC (File Transfer mode), then tap Allow on the RSA dialog.",
                ),
            ),
            Self::Infinix | Self::Tecno | Self::Itel => (
                tr(
                    lang,
                    "Pengaturan -> Ponsel Saya (My Phone) -> ketuk Nomor Bentukan (Build Number) 7x.",
                    "Settings -> My Phone -> tap Build Number 7 times.",
                ),
                tr(
                    lang,
                    "Sistem -> Opsi Pengembang -> aktifkan Debugging USB.",
                    "System -> Developer Options -> enable USB Debugging.",
                ),
                tr(
                    lang,
                    "Gunakan kabel USB data (bukan kabel charger saja), ubah ke Transfer File, lalu klik Izinkan.",
                    "Use a data-capable USB cable (not charge-only), switch to File Transfer, then tap Allow.",
                ),
            ),
            Self::Tablet => (
                tr(
                    lang,
                    "Buka Settings -> About Tablet -> ketuk Build Number / OS Version 7x hingga Opsi Pengembang aktif.",
                    "Open Settings -> About Tablet -> tap Build Number / OS Version 7 times to enable Developer Options.",
                ),
                tr(
                    lang,
                    "Aktifkan USB Debugging (pada Xiaomi/Redmi Pad aktifkan juga USB Debugging Security Settings).",
                    "Enable USB Debugging (on Xiaomi/Redmi Pad also enable USB Debugging Security Settings).",
                ),
                tr(
                    lang,
                    "Sambungkan kabel USB-C data (Transfer File) atau Wireless ADB, lalu tekan Allow pada pop-up RSA di layar Tablet.",
                    "Connect a USB-C data cable (File Transfer) or Wireless ADB, then tap Allow on the RSA dialog on your tablet.",
                ),
            ),
            Self::StbBox => (
                tr(
                    lang,
                    "Buka Settings -> Device Preferences -> About -> tekan Build 7x untuk mengaktifkan Developer Options di STB / Android TV.",
                    "Open Settings -> Device Preferences -> About -> click Build 7 times to enable Developer Options on your STB / Android TV.",
                ),
                tr(
                    lang,
                    "Aktifkan USB Debugging / Network ADB (port 5555) dan catat alamat IP STB dari menu Network / Wi-Fi / Ethernet.",
                    "Enable USB Debugging / Network ADB (port 5555) and note the STB IP address from Network / Wi-Fi / Ethernet settings.",
                ),
                tr(
                    lang,
                    "Klik tombol Wi-Fi ADB di ColkeApp lalu masukkan IP_STB:5555 (atau pakai kabel USB-A Male-to-Male ke port USB OTG STB).",
                    "Click Wi-Fi ADB in ColkeApp and enter STB_IP:5555 (or connect a USB-A Male-to-Male cable to the STB USB OTG port).",
                ),
            ),
            Self::CarHeadUnit => (
                tr(
                    lang,
                    "Buka Settings -> System -> About Device -> ketuk Build Number 7x (atau Factory Settings: 8888 / 3368 / 123456).",
                    "Open Settings -> System -> About Device -> tap Build Number 7 times (or Factory Settings: 8888 / 3368 / 123456).",
                ),
                tr(
                    lang,
                    "Aktifkan USB Debugging & Wireless Debugging (atau ubah USB Mode ke Device bila memakai kabel USB ganda).",
                    "Enable USB Debugging & Wireless Debugging (or switch USB Mode to Device when using dual-USB cable).",
                ),
                tr(
                    lang,
                    "Paling mudah di mobil: hubungkan ke Hotspot HP yang sama lalu konek via tombol Wi-Fi ADB! CarPlay/AA, Radio FM, BT & tombol setir dilindungi otomatis.",
                    "Easiest in-car: join the same phone hotspot and connect via Wi-Fi ADB! CarPlay/AA, FM Radio, BT & steering controls are protected automatically.",
                ),
            ),
            Self::Google | Self::Motorola | Self::Nothing => (
                tr(
                    lang,
                    "Pengaturan -> Tentang Ponsel -> ketuk Build Number 7x hingga Opsi Pengembang aktif.",
                    "Settings -> About Phone -> tap Build Number 7 times to unlock Developer Options.",
                ),
                tr(
                    lang,
                    "Sistem -> Opsi Pengembang -> aktifkan USB Debugging.",
                    "System -> Developer Options -> enable USB Debugging.",
                ),
                tr(
                    lang,
                    "Sambungkan kabel USB-C (Transfer File) atau gunakan Wi-Fi ADB, lalu setujui pop-up RSA.",
                    "Connect USB-C cable (File Transfer) or use Wi-Fi ADB, then approve the RSA prompt.",
                ),
            ),
        }
    }

    pub fn to_usb_guide_brand(self) -> UsbGuideBrand {
        match self {
            Self::Xiaomi => UsbGuideBrand::Xiaomi,
            Self::Samsung => UsbGuideBrand::Samsung,
            Self::Oppo | Self::Realme | Self::OnePlus => UsbGuideBrand::OppoRealme,
            Self::Vivo => UsbGuideBrand::VivoIqoo,
            Self::Infinix | Self::Tecno | Self::Itel => UsbGuideBrand::InfinixTecno,
            Self::Google | Self::Motorola | Self::Nothing | Self::StbBox => {
                UsbGuideBrand::PixelStock
            }
            Self::Tablet => UsbGuideBrand::Xiaomi,
            Self::CarHeadUnit => UsbGuideBrand::CarHeadUnit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsSubTab {
    Boost,
    Hibernate,
    Health,
    Cache,
    Memory,
    Media,
    Junk,
    ApkManager,
}

#[derive(Debug, Clone)]
pub struct SmartCleanConfig {
    pub run_debloat: bool,
    pub run_trim_cache: bool,
    pub run_ram_boost: bool,
    pub run_anim_boost: bool,
    pub run_private_dns: bool,
}

impl Default for SmartCleanConfig {
    fn default() -> Self {
        Self {
            run_debloat: true,
            run_trim_cache: true,
            run_ram_boost: true,
            run_anim_boost: true,
            run_private_dns: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmartCleanReport {
    pub serial: String,
    pub device_title: String,
    pub preset_name: String,
    pub dry_run: bool,
    pub duration_ms: u128,
    pub debloat_results: Vec<ActionResultRecord>,
    pub cache_freed_bytes: u64,
    pub ram_freed_kb: u64,
    pub ram_before_pct: u8,
    pub ram_after_pct: u8,
    pub anim_applied: bool,
    pub dns_applied: bool,
    pub step_notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HibernateFilter {
    All,
    SuggestedHeavy,
    Hibernated,
    Protected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKindFilter {
    All,
    VideoOnly,
    ImageOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaSort {
    Largest,
    OldestAccess,
    NewestAccess,
    NameAsc,
}

impl MediaSort {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Largest => tr(lang, "Terbesar (Ukuran)", "Largest Size"),
            Self::OldestAccess => tr(lang, "Terlama Diakses", "Oldest Accessed"),
            Self::NewestAccess => tr(lang, "Terbaru Diakses", "Recently Accessed"),
            Self::NameAsc => tr(lang, "Nama A-Z", "Name A-Z"),
        }
    }
}

pub struct PendingMediaModal {
    pub files: Vec<MediaFileEntry>,
    pub backup_to_pc: bool,
    pub delete_from_phone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutSubTab {
    AboutAndCredits,
    SupportedDevices,
    Changelog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetFilterMode {
    RecommendedForDevice,
    All,
    CustomOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageFilter {
    All,
    GamesAndAuto,
    SafeBloat,
    Caution,
    System,
    ThirdParty,
    DebloatedOrDisabled,
    Selected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpGuideTrack {
    PhoneTablet,
    StbFlashing,
    CarHeadUnit,
}

impl HelpGuideTrack {
    pub fn from_form_factor(ff: DeviceFormFactor) -> Self {
        match ff {
            DeviceFormFactor::Phone | DeviceFormFactor::Tablet => Self::PhoneTablet,
            DeviceFormFactor::Stb => Self::StbFlashing,
            DeviceFormFactor::CarHeadUnit => Self::CarHeadUnit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbGuideBrand {
    Xiaomi,
    Samsung,
    OppoRealme,
    VivoIqoo,
    InfinixTecno,
    PixelStock,
    CarHeadUnit,
}

impl UsbGuideBrand {
    pub fn label(self) -> &'static str {
        match self {
            Self::Xiaomi => "Xiaomi / HyperOS",
            Self::Samsung => "Samsung",
            Self::OppoRealme => "Oppo / Realme",
            Self::VivoIqoo => "Vivo / iQOO",
            Self::InfinixTecno => "Infinix / Tecno / Itel",
            Self::PixelStock => "Pixel / Stock",
            Self::CarHeadUnit => "Car Head Unit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageSort {
    Safety,
    Largest,
    NameAsc,
    MostUsed,
    LeastUsed,
}

impl PackageSort {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Safety => tr(lang, "Keamanan", "Safety"),
            Self::Largest => tr(lang, "Terbesar (Ukuran)", "Largest Size"),
            Self::NameAsc => tr(lang, "Nama A-Z", "Name A-Z"),
            Self::MostUsed => tr(lang, "Sering Dipakai", "Most Used"),
            Self::LeastUsed => tr(lang, "Jarang Dipakai", "Least Used"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BugReportCategory {
    Debloat,
    Adb,
    WirelessAdb,
    Restore,
    Tools,
    DeviceCheck,
    Ui,
    Other,
}

impl BugReportCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debloat => "debloat",
            Self::Adb => "adb",
            Self::WirelessAdb => "wireless_adb",
            Self::Restore => "restore",
            Self::Tools => "tools",
            Self::DeviceCheck => "device_check",
            Self::Ui => "ui",
            Self::Other => "general",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Debloat => tr(lang, "Debloat / Paket", "Debloat / Packages"),
            Self::Adb => tr(lang, "ADB / Koneksi USB", "ADB / USB Connection"),
            Self::WirelessAdb => "Wi-Fi ADB",
            Self::Restore => tr(lang, "Restore / Backup APK", "Restore / APK Backup"),
            Self::Tools => tr(
                lang,
                "Tools (Cache / RAM / Media)",
                "Tools (Cache / RAM / Media)",
            ),
            Self::DeviceCheck => tr(lang, "Deteksi & Support HP", "Device Check / Support"),
            Self::Ui => tr(lang, "Tampilan / UI", "UI / Layout"),
            Self::Other => tr(lang, "Lainnya / Saran Fitur", "Other / Feature Request"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackCategory {
    FeatureRequest,
    DeviceRequest,
    UxImprovement,
    Praise,
    BugHint,
    Other,
}

impl FeedbackCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FeatureRequest => "feature_request",
            Self::DeviceRequest => "device_request",
            Self::UxImprovement => "ux_improvement",
            Self::Praise => "praise",
            Self::BugHint => "bug_hint",
            Self::Other => "other",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::FeatureRequest => tr(lang, "Saran Fitur Baru", "New Feature Request"),
            Self::DeviceRequest => tr(
                lang,
                "Request Dukungan HP / ROM / STB",
                "Device / ROM / STB Support Request",
            ),
            Self::UxImprovement => tr(lang, "Peningkatan Tampilan / UX", "UI / UX Improvement"),
            Self::Praise => tr(
                lang,
                "Testimoni / Review Positif",
                "Review / Positive Feedback",
            ),
            Self::BugHint => tr(
                lang,
                "Kendala / Pengalaman Kurang Nyaman",
                "Issue / Friction",
            ),
            Self::Other => tr(lang, "Masukan Lainnya", "Other Suggestion"),
        }
    }
}

pub struct PendingActionModal {
    pub title: String,
    pub preset_name: Option<String>,
    pub action: DebloatAction,
    pub packages: Vec<String>,
}

enum WorkerEvent {
    FullRefreshDone {
        adb_version: Result<String, String>,
        devices: Result<Vec<AdbDeviceSummary>, String>,
        selected_serial: Option<String>,
        device_info: Option<Box<DeviceInfo>>,
        packages: Result<Vec<PackageEntry>, String>,
    },
    HotplugCheckResult(Vec<AdbDeviceSummary>),
    AdbDownloadDone(Result<String, String>),
    UadSyncDone(Result<(HashMap<String, KnownPackageMeta>, usize), String>),
    UpdateCheckDone {
        silent: bool,
        res: Result<UpdateCheckInfo, String>,
    },
    UpdateDownloadDone(Result<UpdateDownloadOutcome, String>),
    WirelessResult(Result<String, String>),
    WirelessPairOutcome {
        ip: String,
        res: Result<String, String>,
        paired_needs_port: bool,
    },
    QrPairingPhaseUpdate {
        session_id: u64,
        phase: QrPairingPhase,
    },
    MdnsServicesDone(Result<Vec<MdnsAdbService>, String>),
    ApkInstallDone(Vec<ApkInstallItemResult>),
    ApkExtractDone {
        package_name: String,
        res: Result<(PathBuf, usize, u64), String>,
    },
    SmartCleanStep(String),
    SmartCleanDone(Box<SmartCleanReport>),
    ActionFinished {
        serial: String,
        preset_name: Option<String>,
        dry_run: bool,
        duration_ms: u128,
        results: Vec<ActionResultRecord>,
    },
    CacheScanDone(Result<CacheScanReport, String>),
    CacheCleanDone {
        freed_bytes: u64,
        dry_run: bool,
        message: String,
    },
    MemoryScanDone(Result<MemoryScanReport, String>),
    MemoryCleanDone {
        before: RamInfo,
        after: RamInfo,
        dry_run: bool,
        message: String,
    },
    MediaScanDone(Result<Vec<MediaFileEntry>, String>),
    MediaPreviewReady(Result<PathBuf, String>),
    MediaProcessDone(Result<MediaCleanResult, String>),
    BugReportSent(Result<TelemetryIngestReceipt, String>),
    TelemetryTestDone(Result<TelemetryIngestReceipt, String>),
    ScreenshotSaved(Result<PathBuf, String>),
    TuneStateDone(Result<DeviceTuneState, String>),
    TuneApplied(Result<String, String>),
    ArtBoostProgress(usize, usize, String),
    ArtBoostDone(Result<ArtBoostSummary, String>),
    HibernateScanDone(Result<Vec<HibernateAppEntry>, String>),
    HibernateApplyDone {
        restrict: bool,
        count: usize,
        skipped: usize,
        dry_run: bool,
    },
    HealthScanDone(Result<ThermalHealthReport, String>),
    JunkScanDone(Result<JunkScanReport, String>),
    JunkCleanDone {
        cleaned: usize,
        freed_bytes: u64,
        dry_run: bool,
    },
    ExperimentalProbeDone(Result<Box<ExperimentalDeviceProfile>, String>),
    ExperimentalRomCheckDone(CustomRomReport),
    StbCatalogLoaded(Result<Box<StbCatalogResponse>, String>),
    StbDisksRefreshed(Result<Vec<RemovableDisk>, String>),
    StbFlashProgressUpdate(StbFlashProgress),
    StbImageDownloaded(Result<PathBuf, String>),
    StbFlashDone(Result<Box<StbFlashReport>, String>),
    StbAdbHintDone(AdbStbHint),
    StbAdbRebootDone(Result<String, String>),
    StbLanScanDone(Result<Vec<LanSshHost>, String>),
    StbSshTelemetryDone(Result<Box<StbLiveTelemetry>, String>),
    StbSshLogLine(String),
    StbSshTaskDone(Result<StbSshTaskResult, String>),
    SupportedDevicesLoaded(Result<Box<SupportedDevicesCatalog>, String>, bool),
    LogLine(String),
}

pub struct ColkeApp {
    pub active_tab: ActiveTab,
    pub phone_stage_mode: PhoneStageMode,
    pub setup_brand: SetupBrand,
    pub remote: RemoteController,
    pub show_scrcpy_modal: bool,
    pub settings: AppSettings,
    pub adb: AdbClient,
    pub adb_path_input: String,
    pub adb_version_text: String,

    pub devices: Vec<AdbDeviceSummary>,
    pub selected_serial: Option<String>,
    pub active_device_info: Option<DeviceInfo>,
    pub packages: Vec<PackageEntry>,
    pub uad_db: HashMap<String, KnownPackageMeta>,

    pub hide_overlays_and_apex: bool,
    pub dry_run: bool,

    // Top Quick Debloat Wizard
    pub wizard_expanded: bool,
    pub wizard_focused_step: Option<usize>,
    pub wizard_preset_id: String,

    // Wireless ADB & USB Guide modals
    pub show_wireless_modal: bool,
    pub wireless_modal_tab: WirelessModalTab,
    pub wireless_connect_addr: String,
    pub wireless_pair_addr: String,
    pub wireless_pair_code: String,
    pub mdns_services: Vec<MdnsAdbService>,
    pub mdns_scanning: bool,
    pub mdns_auto_scanned: bool,
    pub mdns_last_note: Option<String>,
    pub qr_pairing_session: Option<QrPairingSession>,
    pub qr_pairing_phase: QrPairingPhase,
    qr_pairing_cancel: Option<Arc<AtomicBool>>,
    pub show_usb_guide_modal: bool,
    pub usb_guide_brand: UsbGuideBrand,
    pub help_guide_track: HelpGuideTrack,

    // APK Sideload Installer & App Extractor state
    pub apk_queue: Vec<PathBuf>,
    pub apk_install_opts: ApkInstallOptions,
    pub apk_install_results: Vec<ApkInstallItemResult>,
    pub apk_extract_search: String,
    pub apk_extract_include_system: bool,
    pub apk_last_extract_dir: Option<PathBuf>,

    // 1-Click Smart Clean & Boost state
    pub show_smart_clean_modal: bool,
    pub smart_clean_cfg: SmartCleanConfig,
    pub smart_clean_last_report: Option<SmartCleanReport>,

    // Presets & Packages UI state
    pub preset_filter: PresetFilterMode,
    pub show_import_preset_bar: bool,
    pub import_preset_path: String,
    pub package_filter: PackageFilter,
    pub package_sort: PackageSort,
    pub search_query: String,
    pub selected_packages: BTreeSet<String>,
    pub show_save_preset_bar: bool,
    pub new_preset_name: String,

    pub history: HistoryStore,
    pub selected_history_serial: Option<String>,
    pub show_import_backup_bar: bool,
    pub import_backup_path: String,

    // Tools tab state (Boost / Hibernate / Health / Cache / Memory / Media / Deep Junk)
    pub tools_subtab: ToolsSubTab,
    pub tune_state: Option<DeviceTuneState>,
    pub tune_auto_scanned: bool,
    pub custom_dns_input: String,
    pub art_boost_progress: Option<(usize, usize, String)>,
    pub last_art_boost: Option<ArtBoostSummary>,
    pub hibernate_apps: Vec<HibernateAppEntry>,
    pub hibernate_auto_scanned: bool,
    pub hibernate_filter: HibernateFilter,
    pub hibernate_search: String,
    pub selected_hibernate_pkgs: BTreeSet<String>,
    pub health_report: Option<ThermalHealthReport>,
    pub health_auto_scanned: bool,
    pub health_auto_refresh: bool,
    pub last_health_poll: Instant,
    pub junk_report: Option<JunkScanReport>,
    pub selected_junk_paths: BTreeSet<String>,
    pub cache_report: Option<CacheScanReport>,
    pub cache_auto_scanned: bool,
    pub selected_cache_paths: BTreeSet<String>,
    pub last_cache_freed_bytes: Option<u64>,
    pub last_cache_message: Option<String>,
    pub memory_report: Option<MemoryScanReport>,
    pub memory_auto_scanned: bool,
    pub selected_memory_pkgs: BTreeSet<String>,
    pub last_memory_delta_kb: Option<i64>,
    pub last_memory_message: Option<String>,
    pub media_files: Vec<MediaFileEntry>,
    pub media_scanned: bool,
    pub media_min_mb: u64,
    pub media_kind_filter: MediaKindFilter,
    pub media_sort: MediaSort,
    pub media_search: String,
    pub selected_media_paths: BTreeSet<String>,
    pub pending_media_modal: Option<PendingMediaModal>,
    pub last_media_result: Option<MediaCleanResult>,

    // Experimental tab state (Developer preview, hidden until Cmd+Shift+X / Ctrl+Shift+X)
    pub experimental_unlocked: bool,
    pub experimental_subtab: ExperimentalSubTab,
    pub experimental_profile: Option<ExperimentalDeviceProfile>,
    pub experimental_rom_report: Option<CustomRomReport>,
    pub experimental_auto_probed: bool,
    pub experimental_rom_checking: bool,
    pub experimental_codename_input: String,
    pub experimental_rom_filter: ExperimentalRomFilter,

    // STB Armbian & CasaOS Studio (Phase 1 + Phase 2 inside Experimental)
    pub stb_step: StbStudioStep,
    pub stb_catalog: Option<StbCatalogResponse>,
    pub stb_catalog_loading: bool,
    pub stb_catalog_auto_loaded: bool,
    pub stb_search_query: String,
    pub stb_os_filter: String,
    pub stb_stack_filter: String,
    pub stb_selected_key: String,
    pub stb_local_image_path: String,
    pub stb_write_casaos_helper: bool,
    pub stb_disks: Vec<RemovableDisk>,
    pub stb_disks_loading: bool,
    pub stb_selected_disk_path: String,
    pub stb_confirm_disk_input: String,
    pub stb_flash_busy: bool,
    pub stb_flash_progress: Option<StbFlashProgress>,
    pub stb_last_flash_report: Option<StbFlashReport>,
    pub stb_adb_ip_input: String,
    pub stb_adb_hint: Option<AdbStbHint>,
    pub stb_lan_subnet_input: String,
    pub stb_lan_scanning: bool,
    pub stb_lan_hosts: Vec<LanSshHost>,
    pub stb_ssh_config: StbSshConfig,
    pub stb_ssh_telemetry: Option<StbLiveTelemetry>,
    pub stb_ssh_probing: bool,
    pub stb_ssh_busy: bool,
    pub stb_emmc_board_id_input: String,
    pub stb_ssh_logs: Vec<String>,
    pub stb_last_ssh_result: Option<StbSshTaskResult>,

    // Supported Devices Directory (Live Metri + offline curated catalog)
    pub supported_devices: SupportedDevicesCatalog,
    pub supported_devices_busy: bool,
    pub supported_devices_sync_started: bool,
    pub supported_devices_error: Option<String>,
    pub supported_class_filter: DeviceClassFilter,
    pub supported_activity_filter: VerifiedActivityFilter,
    pub supported_brand_filter: String,
    pub supported_devices_search: String,

    // About & Info + Auto-Update / Force-Update state
    pub about_subtab: AboutSubTab,
    pub supported_search_query: String,
    pub update_check_status: Option<Result<UpdateCheckInfo, String>>,
    pub show_update_modal: bool,
    pub hide_update_banner_session: bool,
    pub downloaded_update_path: Option<PathBuf>,
    pub inplace_updated_exe_path: Option<PathBuf>,
    pending_relaunch_close: bool,
    auto_prompted_update_tag: Option<String>,
    pending_auto_update_modal: bool,

    // Metri Bug Tracker & User Feedback UI state
    pub show_bug_report_modal: bool,
    pub bug_report_is_feedback: bool,
    pub bug_report_category: BugReportCategory,
    pub feedback_category: FeedbackCategory,
    pub feedback_rating: u8,
    pub feedback_contact: String,
    pub bug_report_title: String,
    pub bug_report_message: String,
    pub bug_report_include_logs: bool,
    pub bug_report_sending: bool,
    pub telemetry_test_status: Option<Result<String, String>>,
    reported_telemetry_keys: HashSet<String>,

    // Mandatory User Disclaimer & Risk Agreement modal state
    pub show_disclaimer_modal: bool,
    disclaimer_checkbox_checked: bool,

    pub pending_modal: Option<PendingActionModal>,
    pub completion_summary: Option<CompletionSummary>,
    pub show_kpi_modal: bool,
    pub kpi_scope: KpiScope,
    pub toast: Option<(String, Color32)>,
    pub show_console: bool,
    pub logs: Vec<String>,

    preset_match_cache: HashMap<String, Vec<String>>,
    busy_message: Option<String>,
    hotplug_in_flight: bool,
    last_hotplug_poll: Instant,
    startup_at: Instant,
    update_check_in_flight: bool,
    last_auto_update_attempt: Option<Instant>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl ColkeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings = load_settings();
        let (install_id, generated_new_id) = ensure_install_id(&settings.telemetry_install_id);
        settings.telemetry_install_id = install_id;
        if generated_new_id {
            let _ = save_settings(&settings);
        }
        apply_pro_theme(&cc.egui_ctx, settings.dark_mode);

        let adb = AdbClient::detect_default(settings.custom_adb_path.as_deref());
        let adb_path_input = adb.binary.clone();
        let history = load_history();
        let uad_db = load_cached_uad_database();
        let (tx, rx) = mpsc::channel();

        let mut app = Self {
            active_tab: ActiveTab::DeviceCheck,
            phone_stage_mode: PhoneStageMode::DeviceInfo,
            setup_brand: SetupBrand::Xiaomi,
            remote: RemoteController::new(),
            show_scrcpy_modal: false,
            settings,
            adb,
            adb_path_input,
            adb_version_text: "Checking ADB...".into(),
            devices: Vec::new(),
            selected_serial: None,
            active_device_info: None,
            packages: Vec::new(),
            uad_db,
            hide_overlays_and_apex: true,
            dry_run: false,
            wizard_expanded: false,
            wizard_focused_step: None,
            wizard_preset_id: String::new(),
            show_wireless_modal: false,
            wireless_modal_tab: WirelessModalTab::QrCode,
            wireless_connect_addr: String::new(),
            wireless_pair_addr: String::new(),
            wireless_pair_code: String::new(),
            mdns_services: Vec::new(),
            mdns_scanning: false,
            mdns_auto_scanned: false,
            mdns_last_note: None,
            qr_pairing_session: None,
            qr_pairing_phase: QrPairingPhase::WaitingForScan,
            qr_pairing_cancel: None,
            show_usb_guide_modal: false,
            usb_guide_brand: UsbGuideBrand::Xiaomi,
            help_guide_track: HelpGuideTrack::PhoneTablet,
            apk_queue: Vec::new(),
            apk_install_opts: ApkInstallOptions::default(),
            apk_install_results: Vec::new(),
            apk_extract_search: String::new(),
            apk_extract_include_system: false,
            apk_last_extract_dir: None,
            show_smart_clean_modal: false,
            smart_clean_cfg: SmartCleanConfig::default(),
            smart_clean_last_report: None,
            preset_filter: PresetFilterMode::RecommendedForDevice,
            show_import_preset_bar: false,
            import_preset_path: String::new(),
            package_filter: PackageFilter::All,
            package_sort: PackageSort::Safety,
            search_query: String::new(),
            selected_packages: BTreeSet::new(),
            show_save_preset_bar: false,
            new_preset_name: String::new(),
            history,
            selected_history_serial: None,
            show_import_backup_bar: false,
            import_backup_path: String::new(),
            tools_subtab: ToolsSubTab::Boost,
            tune_state: None,
            tune_auto_scanned: false,
            custom_dns_input: String::new(),
            art_boost_progress: None,
            last_art_boost: None,
            hibernate_apps: Vec::new(),
            hibernate_auto_scanned: false,
            hibernate_filter: HibernateFilter::All,
            hibernate_search: String::new(),
            selected_hibernate_pkgs: BTreeSet::new(),
            health_report: None,
            health_auto_scanned: false,
            health_auto_refresh: false,
            last_health_poll: Instant::now(),
            junk_report: None,
            selected_junk_paths: BTreeSet::new(),
            cache_report: None,
            cache_auto_scanned: false,
            selected_cache_paths: BTreeSet::new(),
            last_cache_freed_bytes: None,
            last_cache_message: None,
            memory_report: None,
            memory_auto_scanned: false,
            selected_memory_pkgs: BTreeSet::new(),
            last_memory_delta_kb: None,
            last_memory_message: None,
            media_files: Vec::new(),
            media_scanned: false,
            media_min_mb: 1,
            media_kind_filter: MediaKindFilter::All,
            media_sort: MediaSort::Largest,
            media_search: String::new(),
            selected_media_paths: BTreeSet::new(),
            pending_media_modal: None,
            last_media_result: None,
            experimental_unlocked: true,
            experimental_subtab: ExperimentalSubTab::AndroidRom,
            experimental_profile: None,
            experimental_rom_report: None,
            experimental_auto_probed: false,
            experimental_rom_checking: false,
            experimental_codename_input: String::new(),
            experimental_rom_filter: ExperimentalRomFilter::All,
            stb_step: StbStudioStep::Catalog,
            stb_catalog: None,
            stb_catalog_loading: false,
            stb_catalog_auto_loaded: false,
            stb_search_query: String::new(),
            stb_os_filter: String::new(),
            stb_stack_filter: String::new(),
            stb_selected_key: "hg680p::armbian-ophub-bookworm".to_string(),
            stb_local_image_path: String::new(),
            stb_write_casaos_helper: true,
            stb_disks: Vec::new(),
            stb_disks_loading: false,
            stb_selected_disk_path: String::new(),
            stb_confirm_disk_input: String::new(),
            stb_flash_busy: false,
            stb_flash_progress: None,
            stb_last_flash_report: None,
            stb_adb_ip_input: String::new(),
            stb_adb_hint: None,
            stb_lan_subnet_input: stb_ssh::detect_local_subnet_prefix()
                .unwrap_or_else(|| "192.168.1".to_string()),
            stb_lan_scanning: false,
            stb_lan_hosts: Vec::new(),
            stb_ssh_config: StbSshConfig::default(),
            stb_ssh_telemetry: None,
            stb_ssh_probing: false,
            stb_ssh_busy: false,
            stb_emmc_board_id_input: "105".to_string(),
            stb_ssh_logs: Vec::new(),
            stb_last_ssh_result: None,
            supported_devices: supported_devices::load_initial_catalog(),
            supported_devices_busy: false,
            supported_devices_sync_started: false,
            supported_devices_error: None,
            supported_class_filter: DeviceClassFilter::All,
            supported_activity_filter: VerifiedActivityFilter::All,
            supported_brand_filter: String::new(),
            supported_devices_search: String::new(),
            about_subtab: AboutSubTab::AboutAndCredits,
            supported_search_query: String::new(),
            update_check_status: None,
            show_update_modal: false,
            hide_update_banner_session: false,
            downloaded_update_path: None,
            inplace_updated_exe_path: None,
            pending_relaunch_close: false,
            auto_prompted_update_tag: None,
            pending_auto_update_modal: false,
            show_bug_report_modal: false,
            bug_report_is_feedback: false,
            bug_report_category: BugReportCategory::Debloat,
            feedback_category: FeedbackCategory::FeatureRequest,
            feedback_rating: 5,
            feedback_contact: String::new(),
            bug_report_title: String::new(),
            bug_report_message: String::new(),
            bug_report_include_logs: true,
            bug_report_sending: false,
            telemetry_test_status: None,
            reported_telemetry_keys: HashSet::new(),
            show_disclaimer_modal: false,
            disclaimer_checkbox_checked: false,
            pending_modal: None,
            completion_summary: None,
            show_kpi_modal: false,
            kpi_scope: KpiScope::ActiveDevice,
            toast: None,
            show_console: false,
            logs: Vec::new(),
            preset_match_cache: HashMap::new(),
            busy_message: None,
            hotplug_in_flight: false,
            last_hotplug_poll: Instant::now(),
            startup_at: Instant::now(),
            update_check_in_flight: false,
            last_auto_update_attempt: None,
            tx,
            rx,
        };

        if !app.uad_db.is_empty() {
            let n = app.uad_db.len();
            app.log(format!(
                "Loaded cached UAD-ng community database ({n} packages)."
            ));
        }
        app.log(format!(
            "ColkeApp v{APP_VERSION} ready. Scanning connected Android devices..."
        ));
        app.startup_telemetry_handshake();
        app.trigger_full_refresh();
        app
    }

    fn known_serials_owned(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(info) = &self.active_device_info {
            out.push(info.serial.clone());
        }
        for d in &self.devices {
            if !out.contains(&d.serial) {
                out.push(d.serial.clone());
            }
        }
        out
    }

    fn current_device_telemetry(&self) -> Option<DeviceTelemetrySnapshot> {
        self.active_device_info
            .as_ref()
            .map(DeviceTelemetrySnapshot::from_device_info)
    }

    fn emit_telemetry(&self, mut report: TelemetryReportBuilder) {
        if !telemetry::is_configured() {
            return;
        }
        // Transient USB/Wi-Fi cable disconnects mid-operation are normal physical events,
        // not application regressions — log them as informational diagnostics instead of
        // opening/reopening Metri error issues (e.g. Issue #4 on Xiaomi 12T).
        if matches!(report.event_type, "error" | "fail")
            && (report.error_code == "ADB_DEVICE_DISCONNECTED"
                || telemetry::is_adb_disconnect_error(&report.message)
                || telemetry::is_adb_disconnect_error(&report.stack_trace))
        {
            report.event_type = "diagnostic";
            report.severity = "info";
            report.error_code = "ADB_DEVICE_DISCONNECTED".into();
            report.title = "ADB device disconnected mid-operation".into();
        }
        let serials_owned = self.known_serials_owned();
        let serial_refs: Vec<&str> = serials_owned.iter().map(String::as_str).collect();
        let event = report.build(
            &self.settings.telemetry_install_id,
            self.settings.language.code(),
            &serial_refs,
        );
        telemetry::send_async(event);
    }

    fn startup_telemetry_handshake(&mut self) {
        if !telemetry::is_configured() {
            return;
        }
        // Drain any offline queued events (including previous crash reports)
        telemetry::flush_queue_async();

        // Send at most 1 lightweight daily heartbeat for active-install & version analytics
        const HEARTBEAT_COOLDOWN_SECS: i64 = 20 * 3600;
        let now_epoch = Local::now().timestamp();
        if self.settings.last_heartbeat_epoch <= 0
            || now_epoch.saturating_sub(self.settings.last_heartbeat_epoch)
                >= HEARTBEAT_COOLDOWN_SECS
        {
            self.settings.last_heartbeat_epoch = now_epoch;
            self.persist_settings();
            self.emit_telemetry(TelemetryReportBuilder {
                event_type: "heartbeat",
                severity: "info",
                category: "lifecycle",
                error_code: String::new(),
                title: "ColkeApp session started".into(),
                message: String::new(),
                stack_trace: String::new(),
                device: None,
                tags: vec![
                    "heartbeat".into(),
                    self.settings.language.code().to_lowercase(),
                ],
                payload: Some(json!({
                    "distribution": telemetry::distribution_channel(),
                    "dark_mode": self.settings.dark_mode,
                    "auto_check_updates": self.settings.auto_check_updates,
                    "auto_backup_apk": self.settings.auto_backup_apk,
                    "uad_cached_packages": self.uad_db.len(),
                })),
            });
        }
    }

    pub fn trigger_send_manual_bug_report(&mut self) {
        if self.bug_report_sending {
            return;
        }
        let title = self.bug_report_title.trim().to_string();
        if title.is_empty() {
            return;
        }
        let is_fb = self.bug_report_is_feedback;
        let message = self.bug_report_message.trim().to_string();
        let event_type = if is_fb { "feedback" } else { "error" };
        let severity = if is_fb { "info" } else { "error" };
        let error_code = if is_fb {
            "USER_FEEDBACK".to_string()
        } else {
            "USER_BUG_REPORT".to_string()
        };
        let category_str = if is_fb {
            self.feedback_category.as_str()
        } else {
            self.bug_report_category.as_str()
        };
        let device = self.current_device_telemetry();
        let stack_trace = if !is_fb && self.bug_report_include_logs && !self.logs.is_empty() {
            let start = self.logs.len().saturating_sub(25);
            self.logs[start..].join("\n")
        } else {
            String::new()
        };

        let mut tags = vec![
            if is_fb {
                "feedback".into()
            } else {
                "bug-report".into()
            },
            category_str.into(),
        ];
        if let Some(d) = &device
            && !d.brand.is_empty()
        {
            tags.push(d.brand.to_lowercase());
        }

        let payload_val = if is_fb {
            json!({
                "source": "feedback_modal",
                "feedback_category": self.feedback_category.as_str(),
                "rating": self.feedback_rating.clamp(1, 5),
                "contact": self.feedback_contact.trim(),
                "active_tab": format!("{:?}", self.active_tab),
                "included_device": device.is_some(),
            })
        } else {
            json!({
                "source": "manual_report_modal",
                "active_tab": format!("{:?}", self.active_tab),
                "included_logs": self.bug_report_include_logs,
                "included_device": device.is_some(),
            })
        };

        let serials_owned = self.known_serials_owned();
        let serial_refs: Vec<&str> = serials_owned.iter().map(String::as_str).collect();
        let event = TelemetryReportBuilder {
            event_type,
            severity,
            category: category_str,
            error_code,
            title,
            message,
            stack_trace,
            device,
            tags,
            payload: Some(payload_val),
        }
        .build(
            &self.settings.telemetry_install_id,
            self.settings.language.code(),
            &serial_refs,
        );

        self.bug_report_sending = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = telemetry::send_event_sync(&event, 8).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::BugReportSent(res));
        });
    }

    pub fn trigger_test_telemetry_connection(&mut self) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Menguji koneksi ke Metri Bug Tracker...",
                "Testing connection to Metri Bug Tracker...",
            )
            .into(),
        );
        let serials_owned = self.known_serials_owned();
        let serial_refs: Vec<&str> = serials_owned.iter().map(String::as_str).collect();
        let event = TelemetryReportBuilder {
            event_type: "diagnostic",
            severity: "info",
            category: "lifecycle",
            error_code: "TELEMETRY_PING".into(),
            title: "Manual Metri telemetry connectivity check".into(),
            message: "User triggered connectivity test from About & Info.".into(),
            stack_trace: String::new(),
            device: self.current_device_telemetry(),
            tags: vec!["diagnostic".into(), "ping".into()],
            payload: Some(json!({ "source": "about_test_button" })),
        }
        .build(
            &self.settings.telemetry_install_id,
            self.settings.language.code(),
            &serial_refs,
        );

        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = telemetry::send_event_sync(&event, 6).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::TelemetryTestDone(res));
        });
    }

    pub fn colors(&self) -> ThemeColors {
        ThemeColors::from_dark(self.settings.dark_mode)
    }

    pub fn is_busy(&self) -> bool {
        self.busy_message.is_some()
    }

    pub fn persist_settings(&self) {
        let _ = save_settings(&self.settings);
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        let ts = Local::now().format("%H:%M:%S");
        self.logs.push(format!("[{ts}] {}", msg.into()));
        if self.logs.len() > 300 {
            let excess = self.logs.len() - 300;
            self.logs.drain(0..excess);
        }
    }

    pub fn all_presets(&self) -> Vec<Preset> {
        let mut list = builtin_presets();
        list.extend(self.history.custom_presets.clone());
        list
    }

    pub fn recommended_presets_for_active_device(&self) -> Vec<Preset> {
        let Some(dev) = self.active_device_info.as_ref() else {
            return self.all_presets();
        };
        let brand_key = dev.os_flavor.brand_key();
        let is_stb = dev.form_factor == DeviceFormFactor::Stb;
        let is_carhu = dev.form_factor == DeviceFormFactor::CarHeadUnit;
        let list: Vec<Preset> = self
            .all_presets()
            .into_iter()
            .filter(|p| {
                // Keep specialized Car Head Unit & STB presets exclusively for matching form factors
                // so a Smartphone/Tablet never recommends "Car Head Unit Safe Clean" in Smart Clean.
                let is_carhu_preset = p.id.starts_with("carhu_");
                let is_stb_preset = p.id.starts_with("stb_");
                if is_carhu_preset && !is_carhu {
                    return false;
                }
                if is_stb_preset && !is_stb {
                    return false;
                }
                p.matches_brand(brand_key)
                    || (is_stb && p.matches_brand("stb"))
                    || (is_carhu && p.matches_brand("carhu"))
            })
            .collect();
        if list.is_empty() {
            self.all_presets()
        } else {
            list
        }
    }

    /// Picks the best safe debloat preset + matched packages & footprint for 1-Click Smart Clean.
    pub fn recommended_smart_clean_preset(&self) -> Option<(String, Vec<String>, u64)> {
        let recs = self.recommended_presets_for_active_device();
        let preferred_id = self.active_device_info.as_ref().map(|d| {
            if d.form_factor == DeviceFormFactor::CarHeadUnit {
                "carhu_safe_clean"
            } else if d.form_factor == DeviceFormFactor::Stb {
                "stb_android_tv_safe"
            } else {
                match d.os_flavor.brand_key() {
                    "xiaomi" => "xiaomi_safe_clean",
                    "samsung" => "samsung_safe",
                    "transsion" => "transsion_safe",
                    "oppo" => "coloros_safe",
                    "vivo" => "vivo_safe",
                    _ => "universal_games_partner",
                }
            }
        });

        let chosen = preferred_id
            .and_then(|pid| {
                recs.iter()
                    .find(|p| p.id == pid && !self.cached_preset_matches(&p.id).is_empty())
            })
            .or_else(|| {
                recs.iter()
                    .find(|p| !self.cached_preset_matches(&p.id).is_empty())
            })?;

        let matches = self.cached_preset_matches(&chosen.id);
        let bytes: u64 = matches
            .iter()
            .filter_map(|name| self.packages.iter().find(|p| &p.package_name == name))
            .map(|p| p.apk_size_bytes)
            .sum();
        Some((chosen.name.clone(), matches, bytes))
    }

    pub fn rebuild_preset_cache(&mut self) {
        self.preset_match_cache.clear();
        for preset in self.all_presets() {
            let names: Vec<String> = resolve_preset_matches(&preset, &self.packages)
                .into_iter()
                .map(|p| p.package_name.clone())
                .collect();
            self.preset_match_cache.insert(preset.id, names);
        }
        let recs = self.recommended_presets_for_active_device();
        if !recs.iter().any(|p| p.id == self.wizard_preset_id) {
            self.wizard_preset_id = recs
                .iter()
                .find(|p| {
                    self.preset_match_cache
                        .get(&p.id)
                        .map(|v| !v.is_empty())
                        .unwrap_or(false)
                })
                .or_else(|| recs.first())
                .map(|p| p.id.clone())
                .unwrap_or_default();
        }
    }

    pub fn cached_preset_matches(&self, preset_id: &str) -> Vec<String> {
        self.preset_match_cache
            .get(preset_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn wizard_selected_preset_matches(&self) -> Vec<String> {
        self.cached_preset_matches(&self.wizard_preset_id)
    }

    pub fn apply_adb_path(&mut self) {
        let trimmed = self.adb_path_input.trim().to_string();
        if !trimmed.is_empty() {
            self.adb = AdbClient::new(trimmed.clone());
            self.settings.custom_adb_path = Some(trimmed.clone());
            self.persist_settings();
            self.log(format!("Using ADB binary: {trimmed}"));
            self.trigger_full_refresh();
        }
    }

    pub fn trigger_download_adb(&mut self) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Mengunduh Google Platform-Tools (ADB)...",
                "Downloading official Google Platform-Tools (ADB)...",
            )
            .into(),
        );
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(
                "Downloading official Android Platform-Tools from dl.google.com...".into(),
            ));
            let res = download_official_platform_tools().map(|p| p.to_string_lossy().to_string());
            let _ = tx.send(WorkerEvent::AdbDownloadDone(res));
        });
    }

    pub fn trigger_sync_uad(&mut self) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Menyinkronkan database komunitas UAD-ng...",
                "Syncing UAD-ng community package database...",
            )
            .into(),
        );
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(
                "Syncing uad_lists.json from Universal-Debloater-Alliance...".into(),
            ));
            let res = sync_uad_database().map(|(_, count)| (load_cached_uad_database(), count));
            let _ = tx.send(WorkerEvent::UadSyncDone(res));
        });
    }

    pub fn available_update(&self) -> Option<&UpdateCheckInfo> {
        match self.update_check_status.as_ref() {
            Some(Ok(info)) if info.is_newer => Some(info),
            _ => None,
        }
    }

    pub fn is_force_update_locked(&self) -> bool {
        self.available_update().is_some_and(|u| u.force_update)
    }

    pub fn trigger_check_updates(&mut self) {
        if self.is_busy() || self.update_check_in_flight {
            return;
        }
        let lang = self.settings.language;
        self.update_check_in_flight = true;
        self.busy_message = Some(
            tr(
                lang,
                "Mengecek rilis & kebijakan update...",
                "Checking latest release & update policy...",
            )
            .into(),
        );
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(
                "Checking Metri update policy & GitHub Releases API for latest ColkeApp version..."
                    .into(),
            ));
            let res = check_app_updates();
            let _ = tx.send(WorkerEvent::UpdateCheckDone { silent: false, res });
        });
    }

    fn trigger_background_update_check(&mut self) {
        if self.update_check_in_flight {
            return;
        }
        self.update_check_in_flight = true;
        self.last_auto_update_attempt = Some(Instant::now());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = check_app_updates();
            let _ = tx.send(WorkerEvent::UpdateCheckDone { silent: true, res });
        });
    }

    pub fn trigger_download_update_installer(
        &mut self,
        url: String,
        filename: String,
        sha256_url: Option<String>,
    ) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(if cfg!(target_os = "windows") {
            format!(
                "{} ({filename})...",
                tr(
                    lang,
                    "Mengunduh & menimpa ColkeApp.exe tanpa .zip",
                    "Downloading & replacing ColkeApp.exe in place",
                )
            )
        } else {
            format!(
                "{} {filename}...",
                tr(lang, "Mengunduh update", "Downloading update")
            )
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(if cfg!(target_os = "windows") {
                format!(
                    "Downloading {filename} in memory for Windows in-place ColkeApp.exe replacement..."
                )
            } else {
                format!("Downloading release asset {filename} from GitHub...")
            }));
            let res = download_or_apply_update(&url, &filename, sha256_url.as_deref());
            let _ = tx.send(WorkerEvent::UpdateDownloadDone(res));
        });
    }

    /// Background routine: checks Metri update policy & GitHub Releases automatically 3s after launch
    /// and every 6 hours thereafter (30-min retry backoff if offline).
    /// Even when `auto_check_updates` is turned off, a silent policy check still runs so mandatory
    /// Force Updates can never be bypassed (optional updates remain quiet if disabled).
    fn maybe_poll_github_updates(&mut self, ctx: &egui::Context) {
        if self.update_check_in_flight {
            return;
        }
        // Wait 3s after launch so ADB scan completes smoothly first
        if self.startup_at.elapsed() < Duration::from_secs(3) {
            ctx.request_repaint_after(Duration::from_secs(3));
            return;
        }
        // Respect 30-minute retry backoff if a previous background check failed (e.g. offline)
        if let Some(last_attempt) = self.last_auto_update_attempt
            && last_attempt.elapsed() < Duration::from_secs(30 * 60)
        {
            return;
        }

        const PERIODIC_INTERVAL_SECS: i64 = 6 * 3600;
        let now_epoch = Local::now().timestamp();
        let overdue = self.settings.last_update_check_epoch <= 0
            || now_epoch.saturating_sub(self.settings.last_update_check_epoch)
                >= PERIODIC_INTERVAL_SECS
            || self.update_check_status.is_none();

        if overdue {
            self.trigger_background_update_check();
        }
    }

    pub fn trigger_wireless_connect(&mut self, addr: String) {
        if self.is_busy() || addr.trim().is_empty() {
            return;
        }
        self.busy_message = Some(format!("Connecting Wi-Fi ADB ({})...", addr.trim()));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> adb connect {}",
                addr.trim()
            )));
            let res = adb.connect_wireless(&addr);
            let _ = tx.send(WorkerEvent::WirelessResult(res));
        });
    }

    pub fn trigger_wireless_pair(&mut self, addr: String, code: String) {
        if self.is_busy() || addr.trim().is_empty() || code.trim().is_empty() {
            return;
        }
        self.busy_message = Some(format!(
            "Pairing & connecting Wi-Fi ADB ({})...",
            addr.trim()
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!("-> adb pair {}", addr.trim())));
            let ip = wireless_qr::extract_host_ip(&addr);
            match adb.pair_wireless(&addr, &code) {
                Ok(pair_msg) => {
                    let _ = tx.send(WorkerEvent::LogLine(format!(
                        "Pair OK: {pair_msg} — mencari port Wireless Debugging di {ip}..."
                    )));
                    match adb.auto_connect_after_pair(&ip) {
                        Ok(conn_msg) => {
                            let _ = tx.send(WorkerEvent::WirelessPairOutcome {
                                ip,
                                res: Ok(format!("{pair_msg} -> {conn_msg}")),
                                paired_needs_port: false,
                            });
                        }
                        Err(hint) => {
                            let _ = tx.send(WorkerEvent::WirelessPairOutcome {
                                ip,
                                res: Ok(format!("{pair_msg}. {hint}")),
                                paired_needs_port: true,
                            });
                        }
                    }
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::WirelessPairOutcome {
                        ip,
                        res: Err(err),
                        paired_needs_port: false,
                    });
                }
            }
        });
    }

    pub fn trigger_enable_wifi_from_usb(&mut self, usb_serial: String) {
        if self.is_busy() || usb_serial.trim().is_empty() {
            return;
        }
        self.busy_message = Some(format!(
            "Mengaktifkan Wi-Fi ADB (tcpip 5555) via USB ({usb_serial})..."
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> adb -s {usb_serial} tcpip 5555 + auto-connect WLAN"
            )));
            let res = adb.enable_wifi_adb_from_usb(&usb_serial);
            let _ = tx.send(WorkerEvent::WirelessResult(res));
        });
    }

    pub fn start_qr_pairing_session(&mut self) {
        self.stop_qr_pairing_session();
        match QrPairingSession::generate() {
            Ok(session) => {
                let cancel = Arc::new(AtomicBool::new(false));
                let cancel_bg = Arc::clone(&cancel);
                let session_bg = session.clone();
                let session_id = session.session_id;
                let adb = self.adb.clone();
                let tx = self.tx.clone();

                self.qr_pairing_session = Some(session);
                self.qr_pairing_phase = QrPairingPhase::WaitingForScan;
                self.qr_pairing_cancel = Some(cancel);

                thread::spawn(move || {
                    wireless_qr::watch_qr_pairing(&adb, &session_bg, &cancel_bg, |phase| {
                        let _ = tx.send(WorkerEvent::QrPairingPhaseUpdate { session_id, phase });
                    });
                });
            }
            Err(err) => {
                self.qr_pairing_session = None;
                self.qr_pairing_phase = QrPairingPhase::Failed(err);
            }
        }
    }

    pub fn stop_qr_pairing_session(&mut self) {
        if let Some(flag) = self.qr_pairing_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn trigger_discover_mdns(&mut self) {
        if self.mdns_scanning {
            return;
        }
        self.mdns_scanning = true;
        self.mdns_auto_scanned = true;
        self.mdns_last_note = None;
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = adb.discover_mdns_services();
            let _ = tx.send(WorkerEvent::MdnsServicesDone(res));
        });
    }

    pub fn trigger_install_apk_queue(&mut self) {
        if self.is_busy() || self.apk_queue.is_empty() {
            return;
        }
        let Some(info) = self.active_device_info.as_ref() else {
            return;
        };
        if info.connection_state != crate::models::AdbConnectionState::Device {
            return;
        }
        let serial = info.serial.clone();
        let files = self.apk_queue.clone();
        let opts = self.apk_install_opts;
        let dry_run = self.dry_run;
        self.busy_message = Some(format!(
            "Installing {} APK file(s){}...",
            files.len(),
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut results = Vec::with_capacity(files.len());
            for (idx, path) in files.iter().enumerate() {
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("app.apk");
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "-> APK Sideload [{}/{}]: {name}",
                    idx + 1,
                    files.len()
                )));
                let res = adb.install_apk_or_bundle(&serial, path, opts, dry_run);
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "   [{}] {} — {}",
                    if res.success { "OK" } else { "FAIL" },
                    res.file_name,
                    res.detail
                )));
                results.push(res);
            }
            let _ = tx.send(WorkerEvent::ApkInstallDone(results));
        });
    }

    pub fn trigger_extract_package_apk(&mut self, package_name: String) {
        if self.is_busy() {
            return;
        }
        let Some(info) = self.active_device_info.as_ref() else {
            return;
        };
        if info.connection_state != crate::models::AdbConnectionState::Device {
            return;
        }
        let serial = info.serial.clone();
        let dev_title = info.friendly_title();
        self.busy_message = Some(format!("Extracting APK {package_name}..."));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> Extract APK: {package_name}"
            )));
            let res = adb.extract_package_apks_to_downloads(&serial, &dev_title, &package_name);
            let _ = tx.send(WorkerEvent::ApkExtractDone { package_name, res });
        });
    }

    pub fn trigger_smart_clean(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(info) = self.active_device_info.clone() else {
            return;
        };
        if info.connection_state != crate::models::AdbConnectionState::Device {
            return;
        }

        let cfg = self.smart_clean_cfg.clone();
        let dry_run = self.dry_run;
        let auto_backup = self.settings.auto_backup_apk;
        let serial = info.serial.clone();
        let device_title = info.friendly_title();

        let (preset_name, debloat_entries) = if cfg.run_debloat {
            if let Some((pname, pkg_names, _)) = self.recommended_smart_clean_preset() {
                let entries: Vec<PackageEntry> = pkg_names
                    .iter()
                    .filter_map(|n| self.packages.iter().find(|p| &p.package_name == n).cloned())
                    .collect();
                (pname, entries)
            } else {
                ("Safe Clean".into(), Vec::new())
            }
        } else {
            ("Quick Boost Only".into(), Vec::new())
        };

        let lang = self.settings.language;
        let busy_txt = if dry_run {
            tr(
                lang,
                "Smart Clean & Boost berjalan [DRY RUN]...",
                "Running Smart Clean & Boost [DRY RUN]...",
            )
            .to_string()
        } else {
            tr(
                lang,
                "Smart Clean & Boost berjalan...",
                "Running Smart Clean & Boost...",
            )
            .to_string()
        };
        self.smart_clean_last_report = None;
        self.busy_message = Some(busy_txt);
        let adb = self.adb.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let started = Instant::now();
            let mut debloat_results = Vec::new();
            let mut cache_freed_bytes = 0u64;
            let mut ram_freed_kb = 0u64;
            let mut ram_before_pct = 0u8;
            let mut ram_after_pct = 0u8;
            let mut anim_applied = false;
            let mut dns_applied = false;
            let mut step_notes = Vec::new();

            if cfg.run_debloat && !debloat_entries.is_empty() {
                let total = debloat_entries.len();
                let _ = tx.send(WorkerEvent::SmartCleanStep(format!(
                    "{} ({total} {})...",
                    tr(lang, "Langkah 1: Debloat aman", "Step 1: Safe debloat"),
                    tr(lang, "paket", "packages")
                )));
                for entry in debloat_entries {
                    let rec = adb.execute_package_action(
                        &serial,
                        &entry,
                        DebloatAction::UninstallUser0,
                        dry_run,
                        auto_backup,
                    );
                    let raw_low = rec.raw_output.to_lowercase();
                    let disconnected = !rec.success
                        && (raw_low.contains("device offline")
                            || raw_low.contains("device not found")
                            || raw_low.contains("closed"));
                    debloat_results.push(rec);
                    if disconnected {
                        step_notes.push(
                            tr(
                                lang,
                                "Koneksi ADB terputus saat debloat.",
                                "ADB connection dropped during debloat.",
                            )
                            .into(),
                        );
                        break;
                    }
                }
                let ok_n = debloat_results.iter().filter(|r| r.success).count();
                step_notes.push(format!(
                    "{}: {ok_n}/{total} {}",
                    tr(lang, "Debloat preset", "Preset debloat"),
                    tr(lang, "paket dibersihkan", "packages cleaned")
                ));
            }

            if cfg.run_trim_cache {
                let _ = tx.send(WorkerEvent::SmartCleanStep(
                    tr(
                        lang,
                        "Langkah 2: Membersihkan cache sistem (pm trim-caches)...",
                        "Step 2: Trimming system caches (pm trim-caches)...",
                    )
                    .into(),
                ));
                match adb.trim_system_caches(&serial, dry_run) {
                    Ok((freed, _)) => {
                        cache_freed_bytes = freed;
                        step_notes.push(format!(
                            "{} (+{})",
                            tr(lang, "Trim cache sistem selesai", "System cache trimmed"),
                            format_bytes(freed)
                        ));
                    }
                    Err(e) => step_notes.push(format!(
                        "{}: {e}",
                        tr(lang, "Trim cache dilewati", "Cache trim skipped")
                    )),
                }
            }

            if cfg.run_ram_boost {
                let _ = tx.send(WorkerEvent::SmartCleanStep(
                    tr(
                        lang,
                        "Langkah 3: Mengoptimalkan RAM latar belakang (am kill-all)...",
                        "Step 3: Optimizing background RAM (am kill-all)...",
                    )
                    .into(),
                ));
                match adb.optimize_memory_kill_all(&serial, dry_run) {
                    Ok((before, after, _)) => {
                        ram_freed_kb = after.available_kb.saturating_sub(before.available_kb);
                        ram_before_pct = before.used_percent();
                        ram_after_pct = after.used_percent();
                        step_notes.push(format!(
                            "{} (+{})",
                            tr(lang, "Optimasi RAM selesai", "RAM optimization done"),
                            format_bytes(ram_freed_kb.saturating_mul(1024))
                        ));
                    }
                    Err(e) => step_notes.push(format!(
                        "{}: {e}",
                        tr(lang, "Optimasi RAM dilewati", "RAM optimization skipped")
                    )),
                }
            }

            if cfg.run_anim_boost {
                let _ = tx.send(WorkerEvent::SmartCleanStep(
                    tr(
                        lang,
                        "Langkah 4: Menerapkan Boost Animasi 0.5x...",
                        "Step 4: Applying 0.5x Snappy Animation Boost...",
                    )
                    .into(),
                ));
                match perf::apply_animation_scale(&adb, &serial, 0.5, dry_run) {
                    Ok(_) => {
                        anim_applied = true;
                        step_notes.push(
                            tr(
                                lang,
                                "Animasi UI dipercepat ke 0.5x",
                                "UI animation speed boosted to 0.5x",
                            )
                            .into(),
                        );
                    }
                    Err(e) => step_notes.push(format!(
                        "{}: {e}",
                        tr(lang, "Animasi 0.5x dilewati", "0.5x animation skipped")
                    )),
                }
            }

            if cfg.run_private_dns {
                let _ = tx.send(WorkerEvent::SmartCleanStep(
                    tr(
                        lang,
                        "Langkah 5: Mengaktifkan Private DNS AdGuard...",
                        "Step 5: Enabling AdGuard Private DNS...",
                    )
                    .into(),
                ));
                match perf::apply_private_dns(
                    &adb,
                    &serial,
                    "hostname",
                    Some("dns.adguard-dns.com"),
                    dry_run,
                ) {
                    Ok(_) => {
                        dns_applied = true;
                        step_notes.push(
                            tr(
                                lang,
                                "Private DNS AdGuard aktif (dns.adguard-dns.com)",
                                "AdGuard Private DNS enabled (dns.adguard-dns.com)",
                            )
                            .into(),
                        );
                    }
                    Err(e) => step_notes.push(format!(
                        "{}: {e}",
                        tr(lang, "Private DNS dilewati", "Private DNS skipped")
                    )),
                }
            }

            let report = SmartCleanReport {
                serial,
                device_title,
                preset_name,
                dry_run,
                duration_ms: started.elapsed().as_millis(),
                debloat_results,
                cache_freed_bytes,
                ram_freed_kb,
                ram_before_pct,
                ram_after_pct,
                anim_applied,
                dns_applied,
                step_notes,
            };
            let _ = tx.send(WorkerEvent::SmartCleanDone(Box::new(report)));
        });
    }

    pub fn trigger_full_refresh(&mut self) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Memindai perangkat & paket via ADB...",
                "Scanning device & packages via ADB...",
            )
            .into(),
        );
        let adb = self.adb.clone();
        let preferred_serial = self.selected_serial.clone();
        let include_usage = self.settings.include_usage_stats;
        let uad_db = self.uad_db.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let adb_version = adb.check_version();
            let devices_res = adb.list_devices();

            let mut selected_serial = None;
            let mut device_info = None;
            let mut packages_res = Ok(Vec::new());

            if let Ok(ref devs) = devices_res {
                let chosen = preferred_serial
                    .as_deref()
                    .and_then(|s| devs.iter().find(|d| d.serial == s))
                    .or_else(|| devs.first());

                if let Some(summary) = chosen {
                    selected_serial = Some(summary.serial.clone());
                    let _ = tx.send(WorkerEvent::LogLine(format!(
                        "Inspecting device {}...",
                        summary.serial
                    )));
                    let info = adb.inspect_device(summary);
                    if matches!(
                        info.connection_state,
                        crate::models::AdbConnectionState::Device
                    ) {
                        let _ = tx.send(WorkerEvent::LogLine(format!(
                            "Scanning packages{} on {}...",
                            if include_usage { " + usage stats" } else { "" },
                            info.friendly_title()
                        )));
                        packages_res = adb.scan_packages(&summary.serial, include_usage, &uad_db);
                    }
                    device_info = Some(Box::new(info));
                }
            }

            let _ = tx.send(WorkerEvent::FullRefreshDone {
                adb_version,
                devices: devices_res,
                selected_serial,
                device_info,
                packages: packages_res,
            });
        });
    }

    fn maybe_poll_usb_hotplug(&mut self, ctx: &egui::Context) {
        if !self.settings.auto_watch_usb || self.is_busy() || self.hotplug_in_flight {
            return;
        }
        if self.adb_version_text.starts_with("Error:") {
            return;
        }
        let interval = Duration::from_secs(2);
        if self.last_hotplug_poll.elapsed() >= interval {
            self.last_hotplug_poll = Instant::now();
            self.hotplug_in_flight = true;
            let adb = self.adb.clone();
            let tx = self.tx.clone();
            thread::spawn(move || {
                if let Ok(devs) = adb.list_devices() {
                    let _ = tx.send(WorkerEvent::HotplugCheckResult(devs));
                } else {
                    let _ = tx.send(WorkerEvent::HotplugCheckResult(Vec::new()));
                }
            });
        }
        // Schedule low-power wakeup in 2s so hotplug triggers even when mouse isn't moving
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    pub fn trigger_execute_modal(&mut self, modal: PendingActionModal) {
        if self.is_busy() {
            return;
        }
        let Some(info) = self.active_device_info.clone() else {
            return;
        };
        let serial = info.serial.clone();
        let dry_run = self.dry_run;
        let auto_backup = self.settings.auto_backup_apk;
        let entries: Vec<PackageEntry> = modal
            .packages
            .iter()
            .filter_map(|name| {
                self.packages
                    .iter()
                    .find(|p| &p.package_name == name)
                    .cloned()
            })
            .collect();

        if entries.is_empty() {
            return;
        }

        self.busy_message = Some(format!(
            "{} ({} pkgs){}",
            modal.action.label(),
            entries.len(),
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        let action = modal.action;
        let preset_name = modal.preset_name;

        thread::spawn(move || {
            let started = Instant::now();
            let total_entries = entries.len();
            let mut results = Vec::with_capacity(total_entries);
            for (idx, entry) in entries.into_iter().enumerate() {
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "-> {} : {}",
                    action.label(),
                    entry.package_name
                )));
                let rec = adb.execute_package_action(&serial, &entry, action, dry_run, auto_backup);
                let disconnected =
                    !rec.success && telemetry::is_adb_disconnect_error(&rec.raw_output);
                let bkp_tag = if rec.backup_apk_dir.is_some() {
                    " [APK backed up]"
                } else {
                    ""
                };
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "   [{}] {}{} ({})",
                    if rec.success { "OK" } else { "FAIL" },
                    rec.package_name,
                    bkp_tag,
                    rec.raw_output
                )));
                results.push(rec);
                if disconnected {
                    let remaining = total_entries.saturating_sub(idx + 1);
                    if remaining > 0 {
                        let _ = tx.send(WorkerEvent::LogLine(format!(
                            "!! Koneksi ADB terputus — {remaining} paket tersisa dibatalkan otomatis."
                        )));
                    }
                    break;
                }
            }
            let _ = tx.send(WorkerEvent::ActionFinished {
                serial,
                preset_name,
                dry_run,
                duration_ms: started.elapsed().as_millis(),
                results,
            });
        });
    }

    pub fn trigger_restore_records(&mut self, serial: String, records: Vec<ActionResultRecord>) {
        if self.is_busy() || records.is_empty() {
            return;
        }
        let dry_run = self.dry_run;
        self.busy_message = Some(format!(
            "Restoring {} packages on {}{}...",
            records.len(),
            serial,
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let started = Instant::now();
            let mut results = Vec::with_capacity(records.len());
            for rec in records {
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "-> Restore: {}",
                    rec.package_name
                )));
                let res = adb.restore_record(&serial, &rec, dry_run);
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "   [{}] {} ({})",
                    if res.success { "OK" } else { "FAIL" },
                    res.package_name,
                    res.raw_output
                )));
                results.push(res);
            }
            let _ = tx.send(WorkerEvent::ActionFinished {
                serial,
                preset_name: Some("History Restore".into()),
                dry_run,
                duration_ms: started.elapsed().as_millis(),
                results,
            });
        });
    }

    pub fn create_custom_preset_from_selection(&mut self) {
        let name = self.new_preset_name.trim().to_string();
        if name.is_empty() || self.selected_packages.is_empty() {
            return;
        }
        let pkgs: Vec<String> = self.selected_packages.iter().cloned().collect();
        save_custom_preset(&mut self.history, name.clone(), pkgs);
        self.new_preset_name.clear();
        self.rebuild_preset_cache();
        let c = self.colors();
        match save_history(&self.history) {
            Ok(_) => {
                self.toast = Some((format!("Preset '{name}' saved!"), c.green));
                self.log(format!("Custom preset '{name}' saved."));
            }
            Err(e) => {
                self.toast = Some((e, c.red));
            }
        }
    }

    pub fn import_preset_from_input(&mut self) {
        let path_str = self.import_preset_path.trim().to_string();
        if path_str.is_empty() {
            return;
        }
        let c = self.colors();
        match import_preset_from_file(Path::new(&path_str)) {
            Ok(preset) => {
                let name = preset.name.clone();
                let count = preset.packages.len();
                self.history.custom_presets.push(preset);
                let _ = save_history(&self.history);
                self.rebuild_preset_cache();
                self.import_preset_path.clear();
                self.show_import_preset_bar = false;
                self.toast = Some((format!("Imported preset '{name}' ({count} pkgs)!"), c.green));
            }
            Err(e) => {
                self.toast = Some((e, c.red));
            }
        }
    }

    pub fn delete_custom_preset(&mut self, id: &str) {
        self.history.custom_presets.retain(|p| p.id != id);
        self.rebuild_preset_cache();
        let _ = save_history(&self.history);
        let c = self.colors();
        self.toast = Some(("Custom preset deleted.".into(), c.amber));
    }

    pub fn export_full_backup_now(&mut self) {
        let c = self.colors();
        let lang = self.settings.language;
        let _ = save_history(&self.history);
        match export_full_backup_zip() {
            Ok(path) => {
                self.log(format!("Full backup ZIP exported: {}", path.display()));
                self.toast = Some((
                    format!(
                        "{}: {}",
                        tr(lang, "Full backup tersimpan", "Full backup saved"),
                        path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("backup.zip")
                    ),
                    c.green,
                ));
                reveal_in_file_manager(&path, true);
            }
            Err(e) => {
                self.toast = Some((e, c.red));
            }
        }
    }

    pub fn import_full_backup_from_input(&mut self) {
        let path_str = self.import_backup_path.trim().to_string();
        if path_str.is_empty() {
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        match import_full_backup_zip(Path::new(&path_str), &mut self.history) {
            Ok(sum) => {
                self.rebuild_preset_cache();
                self.import_backup_path.clear();
                self.show_import_backup_bar = false;
                let msg = format!(
                    "{}: {} HP, {} preset, {} file APK",
                    tr(lang, "Backup berhasil diimpor", "Backup imported"),
                    sum.devices_merged,
                    sum.presets_added,
                    sum.apk_files_restored
                );
                self.log(msg.clone());
                self.toast = Some((msg, c.green));
            }
            Err(e) => {
                self.toast = Some((e, c.red));
            }
        }
    }

    // ==================== TOOLS WORKERS (CACHE / MEMORY / MEDIA) ====================

    pub fn trigger_scan_caches(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Scanning external caches...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "Scanning external caches & thumbnails on {serial}..."
            )));
            let res = adb.scan_external_caches(&serial);
            let _ = tx.send(WorkerEvent::CacheScanDone(res));
        });
    }

    pub fn trigger_trim_system_caches(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(if dry_run {
            "Simulating pm trim-caches...".into()
        } else {
            "Cleaning app caches (pm trim-caches)...".into()
        });
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> pm trim-caches 999G{}",
                if dry_run { " [DRY RUN]" } else { "" }
            )));
            match adb.trim_system_caches(&serial, dry_run) {
                Ok((freed, msg)) => {
                    let _ = tx.send(WorkerEvent::LogLine(format!(
                        "   [OK] {msg} (+{})",
                        format_bytes(freed)
                    )));
                    let _ = tx.send(WorkerEvent::CacheCleanDone {
                        freed_bytes: freed,
                        dry_run,
                        message: msg,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::LogLine(format!("   [FAIL] {e}")));
                    let _ = tx.send(WorkerEvent::CacheCleanDone {
                        freed_bytes: 0,
                        dry_run,
                        message: e,
                    });
                }
            }
        });
    }

    pub fn trigger_clean_external_caches(&mut self, targets: Vec<(String, u64)>) {
        if self.is_busy() || targets.is_empty() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(format!(
            "Cleaning {} cache folders{}...",
            targets.len(),
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(
            move || match adb.clean_external_cache_paths(&serial, &targets, dry_run) {
                Ok((cnt, bytes)) => {
                    let msg = format!(
                        "{cnt} folder cache dibersihkan (~{}){}",
                        format_bytes(bytes),
                        if dry_run { " [DRY RUN]" } else { "" }
                    );
                    let _ = tx.send(WorkerEvent::LogLine(format!("   [OK] {msg}")));
                    let _ = tx.send(WorkerEvent::CacheCleanDone {
                        freed_bytes: bytes,
                        dry_run,
                        message: msg,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::CacheCleanDone {
                        freed_bytes: 0,
                        dry_run,
                        message: e,
                    });
                }
            },
        );
    }

    pub fn trigger_scan_memory(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Scanning RAM & running processes...".into());
        let adb = self.adb.clone();
        let pkgs = self.packages.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "Reading /proc/meminfo & running processes on {serial}..."
            )));
            let res = adb.scan_memory(&serial, &pkgs);
            let _ = tx.send(WorkerEvent::MemoryScanDone(res));
        });
    }

    pub fn trigger_optimize_memory(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(if dry_run {
            "Simulating am kill-all...".into()
        } else {
            "Optimizing background RAM (am kill-all)...".into()
        });
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> am kill-all{}",
                if dry_run { " [DRY RUN]" } else { "" }
            )));
            match adb.optimize_memory_kill_all(&serial, dry_run) {
                Ok((before, after, msg)) => {
                    let _ = tx.send(WorkerEvent::MemoryCleanDone {
                        before,
                        after,
                        dry_run,
                        message: msg,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::MemoryCleanDone {
                        before: RamInfo::default(),
                        after: RamInfo::default(),
                        dry_run,
                        message: e,
                    });
                }
            }
        });
    }

    pub fn trigger_force_stop_selected(&mut self, packages: Vec<String>) {
        if self.is_busy() || packages.is_empty() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(format!(
            "Force-stopping {} apps{}...",
            packages.len(),
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(
            move || match adb.force_stop_packages(&serial, &packages, dry_run) {
                Ok((stopped, before, after)) => {
                    let msg = format!(
                        "{stopped} aplikasi dihentikan (am force-stop){}",
                        if dry_run { " [DRY RUN]" } else { "" }
                    );
                    let _ = tx.send(WorkerEvent::LogLine(format!("   [OK] {msg}")));
                    let _ = tx.send(WorkerEvent::MemoryCleanDone {
                        before,
                        after,
                        dry_run,
                        message: msg,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::MemoryCleanDone {
                        before: RamInfo::default(),
                        after: RamInfo::default(),
                        dry_run,
                        message: e,
                    });
                }
            },
        );
    }

    pub fn trigger_scan_media(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let min_kb = self.media_min_mb.max(1) * 1024;
        self.busy_message = Some(format!(
            "Scanning photos/videos (>= {} MB)...",
            self.media_min_mb
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "Scanning media files (>= {min_kb} KB) on {serial}..."
            )));
            let res = adb.scan_large_media(&serial, min_kb);
            let _ = tx.send(WorkerEvent::MediaScanDone(res));
        });
    }

    pub fn trigger_preview_media(&mut self, remote_path: String) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Pulling media preview...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "Pulling preview: {remote_path}"
            )));
            let res = adb.pull_media_for_preview(&serial, &remote_path);
            let _ = tx.send(WorkerEvent::MediaPreviewReady(res));
        });
    }

    pub fn trigger_process_media(&mut self, modal: PendingMediaModal) {
        if self.is_busy() || modal.files.is_empty() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(format!(
            "{} ({} files){}...",
            if modal.delete_from_phone {
                if modal.backup_to_pc {
                    "Backup & deleting media"
                } else {
                    "Deleting media"
                }
            } else {
                "Backing up media to PC"
            },
            modal.files.len(),
            if dry_run { " [DRY RUN]" } else { "" }
        ));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = adb.process_media_files(
                &serial,
                &modal.files,
                modal.backup_to_pc,
                modal.delete_from_phone,
                dry_run,
            );
            let _ = tx.send(WorkerEvent::MediaProcessDone(res));
        });
    }

    fn poll_worker(&mut self) {
        let c = self.colors();
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                WorkerEvent::LogLine(line) => self.log(line),
                WorkerEvent::HotplugCheckResult(new_devs) => {
                    self.hotplug_in_flight = false;
                    if new_devs != self.devices {
                        self.log(format!(
                            "USB/ADB topology changed ({} -> {} devices), refreshing...",
                            self.devices.len(),
                            new_devs.len()
                        ));
                        self.wizard_focused_step = None;
                        self.trigger_full_refresh();
                    }
                }
                WorkerEvent::AdbDownloadDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(path) => {
                            self.adb_path_input = path.clone();
                            self.adb = AdbClient::new(path.clone());
                            self.settings.custom_adb_path = Some(path.clone());
                            self.persist_settings();
                            self.log(format!("Official Google ADB installed at: {path}"));
                            self.toast = Some((
                                "Google Platform-Tools (ADB) berhasil diunduh & aktif!".into(),
                                c.green,
                            ));
                            self.trigger_full_refresh();
                        }
                        Err(e) => {
                            self.log(format!("Download ADB failed: {e}"));
                            if crate::network::is_offline_network_error(&e) {
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_DOWNLOAD_OFFLINE".into(),
                                    title: "Google Platform-Tools download skipped (offline / DNS unreachable)".into(),
                                    message: e.clone(),
                                    stack_trace: String::new(),
                                    device: None,
                                    tags: vec!["adb".into(), "download".into(), "offline".into()],
                                    payload: None,
                                });
                                let hint = if self.settings.language == Language::En {
                                    "No internet connection (DNS lookup failed) while downloading ADB Platform-Tools. Connect to the internet and retry, or select a local adb binary."
                                } else {
                                    "Tidak ada koneksi internet (DNS gagal) saat mengunduh ADB Platform-Tools. Sambungkan internet lalu coba lagi, atau pilih file adb lokal."
                                };
                                self.toast = Some((hint.into(), c.amber));
                            } else {
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "error",
                                    severity: "error",
                                    category: "adb",
                                    error_code: "ADB_DOWNLOAD_FAILED".into(),
                                    title: "Official Google Platform-Tools download failed".into(),
                                    message: e.clone(),
                                    stack_trace: String::new(),
                                    device: None,
                                    tags: vec!["adb".into(), "download".into()],
                                    payload: None,
                                });
                                self.toast = Some((e, c.red));
                            }
                        }
                    }
                }
                WorkerEvent::UadSyncDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok((db, count)) => {
                            self.uad_db = db;
                            self.log(format!("UAD-ng database synced: {count} packages."));
                            self.toast = Some((
                                format!("UAD-ng Community DB tersinkron ({count} paket)!"),
                                c.green,
                            ));
                            if self.active_device_info.is_some() {
                                self.trigger_full_refresh();
                            }
                        }
                        Err(e) => {
                            self.log(format!("UAD-ng sync failed: {e}"));
                            let offline = is_expected_internet_offline_error(&e);
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: if offline { "diagnostic" } else { "error" },
                                severity: if offline { "info" } else { "warning" },
                                category: "uad_sync",
                                error_code: if offline {
                                    "UAD_SYNC_OFFLINE".into()
                                } else {
                                    "UAD_SYNC_FAILED".into()
                                },
                                title: if offline {
                                    "UAD-ng sync skipped (host offline / DNS unreachable)".into()
                                } else {
                                    "UAD-ng community database sync failed".into()
                                },
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["uad".into(), "network".into()],
                                payload: Some(json!({ "offline": offline })),
                            });
                            let toast_msg = if offline {
                                tr(
                                    self.settings.language,
                                    "Tidak ada koneksi internet untuk sinkronisasi UAD-ng — menggunakan database bawaan ColkeApp.",
                                    "No internet connection for UAD-ng sync — continuing with ColkeApp built-in database.",
                                )
                                .to_string()
                            } else {
                                e
                            };
                            self.toast = Some((toast_msg, if offline { c.amber } else { c.red }));
                        }
                    }
                }
                WorkerEvent::UpdateCheckDone { silent, res } => {
                    self.update_check_in_flight = false;
                    if !silent {
                        self.busy_message = None;
                    }
                    match &res {
                        Ok(info) => {
                            self.settings.last_update_check_epoch = Local::now().timestamp();
                            self.persist_settings();
                            if info.is_newer {
                                self.log(format!(
                                    "New ColkeApp update available ({}): {} (installed {}, force={})",
                                    info.policy_source,
                                    info.latest_tag,
                                    info.current_version,
                                    info.force_update
                                ));
                                if info.force_update {
                                    // Mandatory Force Update overrides all dismissals and closes secondary popups
                                    self.hide_update_banner_session = false;
                                    self.pending_auto_update_modal = false;
                                    self.pending_modal = None;
                                    self.pending_media_modal = None;
                                    self.show_kpi_modal = false;
                                    self.show_wireless_modal = false;
                                    self.show_usb_guide_modal = false;
                                    self.show_bug_report_modal = false;
                                    self.show_scrcpy_modal = false;
                                    self.auto_prompted_update_tag = Some(info.latest_tag.clone());
                                    self.show_update_modal = true;
                                    self.toast = Some((
                                        format!(
                                            "Update wajib ColkeApp {} diperlukan untuk melanjutkan.",
                                            info.latest_tag
                                        ),
                                        c.red,
                                    ));
                                } else if !silent {
                                    self.hide_update_banner_session = false;
                                    self.pending_auto_update_modal = false;
                                    self.auto_prompted_update_tag = Some(info.latest_tag.clone());
                                    self.show_update_modal = true;
                                    self.toast = Some((
                                        format!("Update ColkeApp {} tersedia!", info.latest_tag),
                                        c.amber,
                                    ));
                                } else if should_auto_popup_update_modal(
                                    true,
                                    false,
                                    self.settings.auto_check_updates,
                                    &info.latest_tag,
                                    self.settings.dismissed_update_tag.as_deref(),
                                    self.auto_prompted_update_tag.as_deref(),
                                ) {
                                    self.hide_update_banner_session = false;
                                    self.auto_prompted_update_tag = Some(info.latest_tag.clone());
                                    if self.has_other_modal_open() {
                                        self.pending_auto_update_modal = true;
                                    } else {
                                        self.show_update_modal = true;
                                    }
                                }
                            } else {
                                self.downloaded_update_path = None;
                                self.log(format!(
                                    "ColkeApp is up to date ({}).",
                                    info.current_version
                                ));
                                if !silent {
                                    self.toast = Some((
                                        format!(
                                            "ColkeApp sudah versi terbaru ({}).",
                                            info.current_version
                                        ),
                                        c.green,
                                    ));
                                }
                            }
                            self.update_check_status = Some(res);
                        }
                        Err(e) => {
                            self.log(format!("Update check skipped/failed: {e}"));
                            if !silent {
                                self.update_check_status = Some(Err(e.clone()));
                                self.toast = Some((e.clone(), c.amber));
                            }
                        }
                    }
                }
                WorkerEvent::UpdateDownloadDone(res) => {
                    self.busy_message = None;
                    let lang = self.settings.language;
                    match res {
                        Ok(UpdateDownloadOutcome::DownloadedFile(path)) => {
                            let fname = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("ColkeApp update")
                                .to_string();
                            self.log(format!("Update installer downloaded: {}", path.display()));
                            self.toast = Some((
                                format!(
                                    "{}: {fname}",
                                    tr(
                                        lang,
                                        "Update diunduh ke Downloads",
                                        "Update downloaded to Downloads",
                                    )
                                ),
                                c.green,
                            ));
                            self.downloaded_update_path = Some(path.clone());
                            reveal_in_file_manager(&path, true);
                            #[cfg(target_os = "macos")]
                            if path.extension().and_then(|s| s.to_str()) == Some("dmg") {
                                open_file_default(&path);
                            }
                            // Only close the update modal for optional updates; keep Force Update locked
                            // so users install the new version instead of continuing on the deprecated binary.
                            if !self.is_force_update_locked() {
                                self.show_update_modal = false;
                            }
                        }
                        Ok(UpdateDownloadOutcome::ReplacedInPlace {
                            target_exe,
                            asset_name,
                        }) => {
                            self.log(format!(
                                "In-place Windows update applied from {asset_name} -> {} (no .zip saved to Downloads).",
                                target_exe.display()
                            ));
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "diagnostic",
                                severity: "info",
                                category: "update",
                                error_code: "UPDATE_INPLACE_REPLACED".into(),
                                title: "Windows ColkeApp.exe replaced in place".into(),
                                message: format!(
                                    "Replaced {} from {asset_name}",
                                    target_exe.display()
                                ),
                                stack_trace: String::new(),
                                device: None,
                                tags: vec!["update".into(), "windows".into(), "in-place".into()],
                                payload: None,
                            });
                            self.inplace_updated_exe_path = Some(target_exe.clone());
                            match spawn_relaunch_updated_exe(&target_exe) {
                                Ok(()) => {
                                    self.log(
                                        "Relaunching updated ColkeApp.exe and closing current window...",
                                    );
                                    self.toast = Some((
                                        tr(
                                            lang,
                                            "ColkeApp.exe berhasil ditimpa! Memulai ulang versi terbaru...",
                                            "ColkeApp.exe updated in place! Restarting new version...",
                                        )
                                        .into(),
                                        c.green,
                                    ));
                                    self.pending_relaunch_close = true;
                                }
                                Err(e) => {
                                    self.log(format!(
                                        "Updated ColkeApp.exe in place, manual reopen needed ({e})."
                                    ));
                                    self.toast = Some((
                                        tr(
                                            lang,
                                            "ColkeApp.exe sudah ditimpa ke versi terbaru! Tutup lalu buka ulang ColkeApp.exe.",
                                            "ColkeApp.exe was updated in place! Close and reopen ColkeApp.exe.",
                                        )
                                        .into(),
                                        c.green,
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            self.log(format!("Update download/apply failed: {e}"));
                            let transient = telemetry::is_transient_network_error(&e)
                                || crate::network::is_offline_network_error(&e);
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: if transient { "diagnostic" } else { "error" },
                                severity: if transient { "info" } else { "warning" },
                                category: "update",
                                error_code: if transient {
                                    "UPDATE_DOWNLOAD_NETWORK_ERROR".into()
                                } else if cfg!(target_os = "windows") {
                                    "UPDATE_INPLACE_FAILED".into()
                                } else {
                                    "UPDATE_DOWNLOAD_FAILED".into()
                                },
                                title: if transient {
                                    "Release installer download interrupted by network reset".into()
                                } else if cfg!(target_os = "windows") {
                                    "Windows in-place ColkeApp.exe update failed".into()
                                } else {
                                    "Release installer download failed".into()
                                },
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: None,
                                tags: vec!["update".into(), "download".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::WirelessResult(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(msg) => {
                            self.log(format!("Wireless ADB: {msg}"));
                            self.toast = Some((msg, c.green));
                            self.trigger_full_refresh();
                        }
                        Err(e) => {
                            self.log(format!("Wireless ADB error: {e}"));
                            let expected_net = is_expected_wireless_network_error(&e);
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: if expected_net { "diagnostic" } else { "fail" },
                                severity: if expected_net { "info" } else { "warning" },
                                category: "wireless_adb",
                                error_code: "WIRELESS_ADB_FAILED".into(),
                                title: "Wireless ADB pair/connect failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["wireless-adb".into(), "adb".into()],
                                payload: None,
                            });
                            let toast_msg = if expected_net {
                                format!(
                                    "{} ({e})",
                                    tr(
                                        self.settings.language,
                                        "Koneksi Wi-Fi ADB ditolak — pastikan Wireless Debugging di HP aktif & IP:Port sesuai layar HP",
                                        "Wi-Fi ADB connection refused — make sure Wireless Debugging is ON and IP:Port matches your phone"
                                    )
                                )
                            } else {
                                e
                            };
                            self.toast = Some((toast_msg, c.amber));
                        }
                    }
                }
                WorkerEvent::WirelessPairOutcome {
                    ip,
                    res,
                    paired_needs_port,
                } => {
                    self.busy_message = None;
                    match res {
                        Ok(msg) => {
                            self.log(format!("Wireless ADB Pair: {msg}"));
                            if paired_needs_port {
                                if !ip.is_empty() {
                                    self.wireless_connect_addr = format!("{ip}:");
                                }
                                self.toast = Some((msg, c.amber));
                                self.trigger_discover_mdns();
                            } else {
                                self.show_wireless_modal = false;
                                self.stop_qr_pairing_session();
                                self.toast = Some((msg, c.green));
                                self.trigger_full_refresh();
                            }
                        }
                        Err(e) => {
                            self.log(format!("Wireless ADB pair error: {e}"));
                            let expected_net = is_expected_wireless_network_error(&e);
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: if expected_net { "diagnostic" } else { "fail" },
                                severity: if expected_net { "info" } else { "warning" },
                                category: "wireless_adb",
                                error_code: "WIRELESS_ADB_FAILED".into(),
                                title: "Wireless ADB pair/connect failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["wireless-adb".into(), "adb".into(), "pair".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.amber));
                        }
                    }
                }
                WorkerEvent::QrPairingPhaseUpdate { session_id, phase } => {
                    let is_current = self
                        .qr_pairing_session
                        .as_ref()
                        .is_some_and(|s| s.session_id == session_id);
                    if !is_current {
                        continue;
                    }
                    match &phase {
                        QrPairingPhase::Pairing { addr } => {
                            self.log(format!(
                                "QR Code terdeteksi di {addr} — menjalankan adb pair..."
                            ));
                        }
                        QrPairingPhase::Connecting { ip } => {
                            self.log(format!(
                                "QR Pair sukses! Mencari port Wireless Debugging di {ip}..."
                            ));
                        }
                        QrPairingPhase::Connected { msg } => {
                            self.log(format!("Wireless ADB QR sukses: {msg}"));
                            self.toast = Some((msg.clone(), c.green));
                            self.show_wireless_modal = false;
                            self.stop_qr_pairing_session();
                            self.trigger_full_refresh();
                        }
                        QrPairingPhase::PairedNeedsPort { ip, msg } => {
                            self.log(format!("Wireless ADB QR paired: {msg}"));
                            if !ip.is_empty() {
                                self.wireless_connect_addr = format!("{ip}:");
                            }
                            self.wireless_modal_tab = WirelessModalTab::ManualAndMdns;
                            self.trigger_discover_mdns();
                            self.toast = Some((msg.clone(), c.amber));
                        }
                        QrPairingPhase::Failed(err) => {
                            self.log(format!("Wireless ADB QR: {err}"));
                        }
                        QrPairingPhase::WaitingForScan => {}
                    }
                    self.qr_pairing_phase = phase;
                }
                WorkerEvent::MdnsServicesDone(res) => {
                    self.mdns_scanning = false;
                    match res {
                        Ok(list) => {
                            let n = list.len();
                            self.mdns_last_note = Some(if n == 0 {
                                tr(
                                    self.settings.language,
                                    "Belum ditemukan perangkat Wireless Debugging di Wi-Fi lokal. Pastikan Wireless Debugging aktif di HP/Head Unit.",
                                    "No Wireless Debugging services found on local Wi-Fi. Ensure Wireless Debugging is turned ON.",
                                )
                                .to_string()
                            } else {
                                format!(
                                    "{n} {}",
                                    tr(
                                        self.settings.language,
                                        "layanan Wi-Fi ADB ditemukan otomatis!",
                                        "Wi-Fi ADB service(s) discovered automatically!",
                                    )
                                )
                            });
                            self.mdns_services = list;
                        }
                        Err(e) => {
                            self.mdns_last_note = Some(format!("mDNS tidak tersedia: {e}"));
                            self.mdns_services.clear();
                        }
                    }
                }
                WorkerEvent::ApkInstallDone(results) => {
                    self.busy_message = None;
                    let lang = self.settings.language;
                    let ok_n = results.iter().filter(|r| r.success).count();
                    let fail_n = results.len().saturating_sub(ok_n);
                    self.apk_install_results = results;
                    if fail_n == 0 {
                        self.apk_queue.clear();
                        self.toast = Some((
                            if lang == Language::Id {
                                format!("Install APK selesai: {ok_n} file berhasil dipasang!")
                            } else {
                                format!("APK sideload complete: {ok_n} package(s) installed!")
                            },
                            c.green,
                        ));
                    } else {
                        self.toast = Some((
                            if lang == Language::Id {
                                format!("Install APK selesai: {ok_n} sukses, {fail_n} gagal.")
                            } else {
                                format!("APK sideload finished: {ok_n} succeeded, {fail_n} failed.")
                            },
                            c.amber,
                        ));
                    }
                    if ok_n > 0 && !self.dry_run {
                        self.trigger_full_refresh();
                    }
                }
                WorkerEvent::ApkExtractDone { package_name, res } => {
                    self.busy_message = None;
                    let lang = self.settings.language;
                    match res {
                        Ok((dir, count, bytes)) => {
                            self.log(format!(
                                "Extracted {package_name} ({count} APK, {}) -> {}",
                                format_bytes(bytes),
                                dir.display()
                            ));
                            self.apk_last_extract_dir = Some(dir.clone());
                            self.toast = Some((
                                if lang == Language::Id {
                                    format!(
                                        "APK {package_name} berhasil diekstrak ({count} file • {})!",
                                        format_bytes(bytes)
                                    )
                                } else {
                                    format!(
                                        "Extracted {package_name} ({count} APK file(s) • {})!",
                                        format_bytes(bytes)
                                    )
                                },
                                c.green,
                            ));
                            reveal_in_file_manager(&dir, false);
                        }
                        Err(e) => {
                            self.log(format!("Extract APK failed ({package_name}): {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::SmartCleanStep(msg) => {
                    self.busy_message = Some(msg.clone());
                    self.log(format!("[Smart Clean] {msg}"));
                }
                WorkerEvent::SmartCleanDone(report_box) => {
                    self.busy_message = None;
                    let rep = *report_box;
                    if !rep.dry_run
                        && let Some(dev_info) = self.active_device_info.as_ref()
                        && dev_info.serial == rep.serial
                    {
                        if !rep.debloat_results.is_empty() {
                            record_session(
                                &mut self.history,
                                dev_info,
                                Some(format!("Smart Clean: {}", rep.preset_name)),
                                false,
                                rep.debloat_results.clone(),
                            );
                        }
                        if rep.cache_freed_bytes > 0 {
                            record_cache_win(&mut self.history, dev_info, rep.cache_freed_bytes);
                        }
                        if rep.ram_freed_kb > 0 {
                            record_memory_win(
                                &mut self.history,
                                dev_info,
                                rep.ram_freed_kb.saturating_mul(1024),
                                rep.ram_before_pct,
                                rep.ram_after_pct,
                            );
                        }
                        if rep.anim_applied {
                            record_tune_win(
                                &mut self.history,
                                dev_info,
                                "Smart Clean: Animation 0.5x",
                            );
                        }
                        if rep.dns_applied {
                            record_tune_win(
                                &mut self.history,
                                dev_info,
                                "Smart Clean: Private DNS AdGuard",
                            );
                        }
                        let _ = save_history(&self.history);
                    }
                    let debloat_ok = rep.debloat_results.iter().filter(|r| r.success).count();
                    let debloat_bytes: u64 = rep
                        .debloat_results
                        .iter()
                        .filter(|r| r.success)
                        .map(|r| r.size_bytes)
                        .sum();
                    let total_freed = debloat_bytes.saturating_add(rep.cache_freed_bytes);
                    let lang = self.settings.language;
                    self.toast = Some((
                        if rep.dry_run {
                            if lang == Language::Id {
                                format!(
                                    "Simulasi Smart Clean selesai ({debloat_ok} paket + boost siap dijalankan)!"
                                )
                            } else {
                                format!(
                                    "Smart Clean dry run complete ({debloat_ok} packages + boosts ready)!"
                                )
                            }
                        } else if lang == Language::Id {
                            format!(
                                "Anda Menang Banyak!! Smart Clean selesai: {debloat_ok} bloatware dibersihkan, +{} ruang & RAM lebih lega!",
                                format_bytes(total_freed)
                            )
                        } else {
                            format!(
                                "You Won Big!! Smart Clean complete: {debloat_ok} bloat removed, +{} space & RAM freed!",
                                format_bytes(total_freed)
                            )
                        },
                        c.green,
                    ));
                    let should_refresh = !rep.dry_run && debloat_ok > 0;
                    self.smart_clean_last_report = Some(rep);
                    self.show_smart_clean_modal = true;
                    if should_refresh {
                        self.trigger_full_refresh();
                    }
                }
                WorkerEvent::FullRefreshDone {
                    adb_version,
                    devices,
                    selected_serial,
                    device_info,
                    packages,
                } => {
                    self.busy_message = None;
                    match adb_version {
                        Ok(v) => self.adb_version_text = v,
                        Err(e) => {
                            self.adb_version_text = format!("Error: {e}");
                            if self
                                .reported_telemetry_keys
                                .insert("adb_binary_error".to_string())
                            {
                                let err_low = e.to_lowercase();
                                let missing_binary = err_low.contains("program not found")
                                    || err_low.contains("cannot find the file")
                                    || err_low.contains("no such file");
                                if missing_binary {
                                    self.emit_telemetry(TelemetryReportBuilder {
                                        event_type: "diagnostic",
                                        severity: "info",
                                        category: "adb",
                                        error_code: "ADB_NOT_INSTALLED".into(),
                                        title: "ADB binary not yet installed on host".into(),
                                        message: e,
                                        stack_trace: String::new(),
                                        device: None,
                                        tags: vec!["adb".into(), "onboarding".into()],
                                        payload: None,
                                    });
                                } else {
                                    self.emit_telemetry(TelemetryReportBuilder {
                                        event_type: "fail",
                                        severity: "warning",
                                        category: "adb",
                                        error_code: "ADB_BINARY_ERROR".into(),
                                        title: "ADB binary check failed".into(),
                                        message: e,
                                        stack_trace: String::new(),
                                        device: None,
                                        tags: vec!["adb".into()],
                                        payload: None,
                                    });
                                }
                            }
                        }
                    }

                    match devices {
                        Ok(list) => {
                            self.devices = list;
                            self.selected_serial = selected_serial;
                        }
                        Err(e) => {
                            self.devices.clear();
                            self.selected_serial = None;
                            self.log(format!("Failed to list devices: {e}"));
                        }
                    }

                    let prev_serial = self.active_device_info.as_ref().map(|d| d.serial.clone());
                    self.active_device_info = device_info.map(|b| *b);
                    let next_serial = self.active_device_info.as_ref().map(|d| d.serial.clone());
                    if prev_serial != next_serial {
                        self.tune_state = None;
                        self.tune_auto_scanned = false;
                        self.art_boost_progress = None;
                        self.last_art_boost = None;
                        self.hibernate_apps.clear();
                        self.hibernate_auto_scanned = false;
                        self.selected_hibernate_pkgs.clear();
                        self.health_report = None;
                        self.health_auto_scanned = false;
                        self.junk_report = None;
                        self.selected_junk_paths.clear();
                        self.cache_report = None;
                        self.cache_auto_scanned = false;
                        self.selected_cache_paths.clear();
                        self.memory_report = None;
                        self.memory_auto_scanned = false;
                        self.selected_memory_pkgs.clear();
                        self.media_files.clear();
                        self.media_scanned = false;
                        self.selected_media_paths.clear();
                        self.last_media_result = None;
                        self.experimental_profile = None;
                        self.experimental_auto_probed = false;
                        if next_serial.is_some() {
                            self.experimental_rom_report = None;
                        }
                    }

                    let mut package_scan_transient_err = false;
                    match packages {
                        Ok(list) => {
                            self.log(format!("Scan finished: {} packages indexed.", list.len()));
                            self.packages = list;
                            if let Some(info) = &self.active_device_info {
                                upsert_device_snapshot(&mut self.history, info, &self.packages);
                                let _ = save_history(&self.history);
                            }
                        }
                        Err(e) => {
                            self.packages.clear();
                            self.log(format!("Package scan error: {e}"));
                            if telemetry::is_adb_disconnect_error(&e) {
                                package_scan_transient_err = true;
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_DEVICE_DISCONNECTED".into(),
                                    title: "ADB device disconnected during package scan".into(),
                                    message: e,
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["adb".into(), "scan".into(), "disconnect".into()],
                                    payload: None,
                                });
                                self.toast = Some((
                                    tr(
                                        self.settings.language,
                                        "Koneksi USB/Wi-Fi terputus saat memindai paket — sambungkan ulang kabel lalu klik Rescan.",
                                        "USB/Wi-Fi connection dropped during package scan — reconnect cable and click Rescan.",
                                    )
                                    .to_string(),
                                    c.amber,
                                ));
                            } else if telemetry::is_adb_service_unavailable_error(&e) {
                                package_scan_transient_err = true;
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_SERVICE_UNAVAILABLE".into(),
                                    title: "Android package service temporarily unavailable (booting/locked)".into(),
                                    message: e,
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["adb".into(), "scan".into(), "booting".into()],
                                    payload: None,
                                });
                                self.toast = Some((
                                    tr(
                                        self.settings.language,
                                        "Layanan paket Android masih booting atau layar terkunci — buka kunci layar lalu klik Pindai Ulang.",
                                        "Android package service is still starting or screen is locked — unlock the device and click Rescan.",
                                    )
                                    .to_string(),
                                    c.amber,
                                ));
                            } else if telemetry::is_adb_unauthorized_error(&e) {
                                package_scan_transient_err = true;
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_UNAUTHORIZED".into(),
                                    title: "Device waiting for RSA USB debugging authorization"
                                        .into(),
                                    message: e,
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["adb".into(), "scan".into(), "unauthorized".into()],
                                    payload: None,
                                });
                                self.toast = Some((
                                    tr(
                                        self.settings.language,
                                        "HP belum mengizinkan USB Debugging — buka layar HP, tekan 'Izinkan / Allow' lalu klik Pindai Ulang.",
                                        "Phone hasn't authorized USB Debugging — unlock phone, tap 'Allow' on the RSA prompt, and click Rescan.",
                                    )
                                    .to_string(),
                                    c.amber,
                                ));
                            } else {
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "error",
                                    severity: "error",
                                    category: "adb",
                                    error_code: "PACKAGE_SCAN_FAILED".into(),
                                    title: "Android package scan failed".into(),
                                    message: e.clone(),
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["adb".into(), "scan".into()],
                                    payload: None,
                                });
                                self.toast = Some((e, c.red));
                            }
                        }
                    }

                    // Report one deduplicated device compatibility diagnostic per device/status per session
                    if !package_scan_transient_err
                        && let Some(info) = self.active_device_info.clone()
                    {
                        let dedup_key = format!(
                            "dev:{}:{}:{:?}:{:?}",
                            info.brand, info.model, info.connection_state, info.compatibility
                        );
                        if self.reported_telemetry_keys.insert(dedup_key) {
                            let dev_snap = DeviceTelemetrySnapshot::from_device_info(&info);
                            let brand_tag = info.os_flavor.brand_key().to_string();
                            if matches!(
                                info.connection_state,
                                crate::models::AdbConnectionState::Unauthorized
                            ) {
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_UNAUTHORIZED".into(),
                                    title: "Device waiting for RSA USB debugging authorization"
                                        .into(),
                                    message: "RSA debugging prompt not yet accepted on phone."
                                        .into(),
                                    stack_trace: String::new(),
                                    device: None,
                                    tags: vec![
                                        "adb".into(),
                                        "unauthorized".into(),
                                        "onboarding".into(),
                                    ],
                                    payload: Some(json!({
                                        "wireless": is_wireless_serial(&info.serial),
                                        "connection_state": info.connection_state.label(),
                                    })),
                                });
                            } else if matches!(
                                info.connection_state,
                                crate::models::AdbConnectionState::Offline
                                    | crate::models::AdbConnectionState::Other(_)
                            ) || info.sdk_int == 0
                            {
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: "info",
                                    category: "adb",
                                    error_code: "ADB_DEVICE_OFFLINE".into(),
                                    title: "Device offline or disconnected during inspection"
                                        .into(),
                                    message: format!(
                                        "Device state: {} (USB/Wi-Fi link interrupted before properties could be read).",
                                        info.connection_state.label()
                                    ),
                                    stack_trace: String::new(),
                                    device: None,
                                    tags: vec![
                                        "adb".into(),
                                        "offline".into(),
                                        "disconnect".into(),
                                    ],
                                    payload: Some(json!({
                                        "wireless": is_wireless_serial(&info.serial),
                                        "connection_state": info.connection_state.label(),
                                    })),
                                });
                            } else {
                                let (code, sev, title) = match info.compatibility {
                                    crate::models::CompatibilityStatus::Supported => (
                                        "SCAN_SUPPORTED",
                                        "info",
                                        "Device check completed with Supported verdict",
                                    ),
                                    crate::models::CompatibilityStatus::Partial => {
                                        if info.mdm_detected {
                                            (
                                                "SCAN_PARTIAL_MDM",
                                                "info",
                                                "Device check detected MDM / Device Owner lock",
                                            )
                                        } else if info.users.len() > 1 {
                                            (
                                                "SCAN_PARTIAL_MULTIUSER",
                                                "info",
                                                "Dual Apps / multi-user profile detected during device scan",
                                            )
                                        } else {
                                            (
                                                "SCAN_PARTIAL",
                                                "info",
                                                "Device check completed with Partial support",
                                            )
                                        }
                                    }
                                    crate::models::CompatibilityStatus::Unsupported => {
                                        if info.sdk_int > 0 && info.sdk_int <= 22 {
                                            (
                                                "SCAN_LEGACY_ANDROID",
                                                "info",
                                                "Legacy Android <= 5.1 device detected (limited ADB pm support)",
                                            )
                                        } else {
                                            (
                                                "SCAN_UNSUPPORTED",
                                                "warning",
                                                "Device check marked device as Unsupported",
                                            )
                                        }
                                    }
                                };
                                let mdm_detail = info
                                    .checks
                                    .iter()
                                    .find(|chk| chk.title.contains("MDM"))
                                    .map(|chk| chk.detail.clone())
                                    .unwrap_or_default();
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "diagnostic",
                                    severity: sev,
                                    category: "device_check",
                                    error_code: code.into(),
                                    title: title.into(),
                                    message: format!(
                                        "{} ({}) — {} active packages indexed",
                                        info.friendly_title(),
                                        info.os_display,
                                        self.packages.iter().filter(|p| p.is_installed_u0).count()
                                    ),
                                    stack_trace: String::new(),
                                    device: Some(dev_snap),
                                    tags: vec![
                                        brand_tag,
                                        "device-check".into(),
                                        format!("{:?}", info.compatibility).to_lowercase(),
                                    ],
                                    payload: Some(json!({
                                        "compatibility": format!("{:?}", info.compatibility),
                                        "os_flavor": info.os_flavor.label(),
                                        "mdm_detected": info.mdm_detected,
                                        "mdm_detail": mdm_detail,
                                        "can_restore_existing": info.can_restore_existing,
                                        "users_count": info.users.len(),
                                        "wireless": is_wireless_serial(&info.serial),
                                        "indexed_packages": self.packages.len(),
                                    })),
                                });
                            }
                        }
                    }

                    self.rebuild_preset_cache();
                }
                WorkerEvent::ActionFinished {
                    serial,
                    preset_name,
                    dry_run,
                    duration_ms,
                    results,
                } => {
                    self.busy_message = None;
                    let succeeded = results.iter().filter(|r| r.success).count();
                    let total = results.len();
                    let failed = total.saturating_sub(succeeded);
                    let backed_up_apks = results
                        .iter()
                        .filter(|r| r.backup_apk_dir.is_some())
                        .count();
                    let bytes_freed: u64 = results
                        .iter()
                        .filter(|r| {
                            r.success
                                && matches!(
                                    r.action,
                                    DebloatAction::UninstallUser0 | DebloatAction::Disable
                                )
                        })
                        .map(|r| r.size_bytes)
                        .sum();

                    let (dev_title, os_disp) = self
                        .active_device_info
                        .as_ref()
                        .map(|d| (d.friendly_title(), d.os_display.clone()))
                        .unwrap_or_else(|| (serial.clone(), String::new()));

                    if let Some(info) = self.active_device_info.clone()
                        && info.serial == serial
                    {
                        record_session(
                            &mut self.history,
                            &info,
                            preset_name.clone(),
                            dry_run,
                            results.clone(),
                        );
                        if let Err(e) = save_history(&self.history) {
                            self.log(format!("Failed to save history: {e}"));
                        }
                    }

                    if !dry_run {
                        // Emit grouped failure events (1 event per distinct error_code) to Metri
                        let mut grouped_failures: HashMap<
                            (&'static str, &'static str, &'static str),
                            Vec<&ActionResultRecord>,
                        > = HashMap::new();
                        for r in results.iter().filter(|r| !r.success) {
                            let (code, title) = classify_action_failure(r.action, &r.raw_output);
                            let cat = match r.action {
                                DebloatAction::RestoreExisting | DebloatAction::Enable => "restore",
                                DebloatAction::UninstallUser0 | DebloatAction::Disable => "debloat",
                            };
                            grouped_failures
                                .entry((cat, code, title))
                                .or_default()
                                .push(r);
                        }
                        let dev_snap = self.current_device_telemetry();
                        let brand_tag = self
                            .active_device_info
                            .as_ref()
                            .map(|d| d.os_flavor.brand_key().to_string())
                            .unwrap_or_else(|| "android".into());

                        for ((cat, code, title), group) in grouped_failures {
                            let pkg_list: Vec<String> =
                                group.iter().map(|r| r.package_name.clone()).collect();
                            let sample_stderr: String = group
                                .iter()
                                .take(5)
                                .map(|r| format!("{}: {}", r.package_name, r.raw_output))
                                .collect::<Vec<_>>()
                                .join("\n");
                            let is_env_diag = matches!(
                                code,
                                "ADB_DEVICE_DISCONNECTED"
                                    | "ADB_UNAUTHORIZED"
                                    | "PM_INSTALL_USER_RESTRICTED"
                            );
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: if is_env_diag { "diagnostic" } else { "error" },
                                severity: if is_env_diag { "info" } else { "error" },
                                category: cat,
                                error_code: code.into(),
                                title: title.into(),
                                message: format!(
                                    "{} package(s) failed during {} ({})",
                                    group.len(),
                                    cat,
                                    pkg_list
                                        .iter()
                                        .take(5)
                                        .cloned()
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                                stack_trace: sample_stderr,
                                device: dev_snap.clone(),
                                tags: vec![brand_tag.clone(), cat.into()],
                                payload: Some(json!({
                                    "failed_count": group.len(),
                                    "packages": pkg_list,
                                    "preset": preset_name.as_deref().unwrap_or("Manual Selection"),
                                    "compatibility": self
                                        .active_device_info
                                        .as_ref()
                                        .map(|d| format!("{:?}", d.compatibility)),
                                })),
                            });
                        }

                        if succeeded > 0 {
                            let removed_packages: Vec<String> = results
                                .iter()
                                .filter(|r| {
                                    r.success
                                        && matches!(
                                            r.action,
                                            DebloatAction::UninstallUser0 | DebloatAction::Disable
                                        )
                                })
                                .map(|r| r.package_name.clone())
                                .take(50)
                                .collect();
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "feature",
                                severity: "info",
                                category: "debloat",
                                error_code: String::new(),
                                title: "Completed package action session".into(),
                                message: format!(
                                    "{succeeded}/{total} packages succeeded (~{})",
                                    format_bytes(bytes_freed)
                                ),
                                stack_trace: String::new(),
                                device: dev_snap,
                                tags: vec![brand_tag, "debloat".into(), "feature".into()],
                                payload: Some(json!({
                                    "preset": preset_name.as_deref().unwrap_or("Manual Selection"),
                                    "succeeded": succeeded,
                                    "failed": failed,
                                    "backed_up_apks": backed_up_apks,
                                    "reclaimed_mb": bytes_freed / (1024 * 1024),
                                    "duration_ms": duration_ms as u64,
                                    "removed_packages": removed_packages,
                                })),
                            });
                        }
                    }

                    self.completion_summary = Some(CompletionSummary {
                        device_title: dev_title,
                        os_display: os_disp,
                        preset_name: preset_name.unwrap_or_else(|| "Manual Selection".into()),
                        dry_run,
                        total,
                        succeeded,
                        failed,
                        backed_up_apks,
                        bytes_freed,
                        duration_ms,
                        packages: results
                            .iter()
                            .filter(|r| r.success)
                            .map(|r| format!("{} ({})", r.label, r.package_name))
                            .collect(),
                    });

                    if !dry_run {
                        self.selected_packages.clear();
                        self.trigger_full_refresh();
                    }
                }
                WorkerEvent::CacheScanDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(rep) => {
                            self.log(format!(
                                "Cache scan done: {} external cache folders ({}).",
                                rep.external_caches.len(),
                                format_bytes(rep.total_external_bytes)
                            ));
                            self.cache_report = Some(rep);
                            self.selected_cache_paths.clear();
                        }
                        Err(e) => {
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "error",
                                severity: "warning",
                                category: "tools",
                                error_code: "CACHE_SCAN_FAILED".into(),
                                title: "External cache scan failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["tools".into(), "cache-cleaner".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::CacheCleanDone {
                    freed_bytes,
                    dry_run,
                    message,
                } => {
                    self.busy_message = None;
                    self.last_cache_freed_bytes = Some(freed_bytes);
                    self.last_cache_message = Some(message.clone());
                    self.toast = Some((
                        if freed_bytes > 0 {
                            format!("{message} (+{} dibebaskan)", format_bytes(freed_bytes))
                        } else {
                            message
                        },
                        c.green,
                    ));
                    if !dry_run {
                        if let Some(info) = self.active_device_info.clone() {
                            record_cache_win(&mut self.history, &info, freed_bytes);
                            let _ = save_history(&self.history);
                        }
                        self.emit_telemetry(TelemetryReportBuilder {
                            event_type: "feature",
                            severity: "info",
                            category: "tools",
                            error_code: String::new(),
                            title: "Completed Cache Cleaner session".into(),
                            message: format!(
                                "Cache cleanup finished (~{} freed)",
                                format_bytes(freed_bytes)
                            ),
                            stack_trace: String::new(),
                            device: self.current_device_telemetry(),
                            tags: vec!["feature".into(), "cache-cleaner".into()],
                            payload: Some(json!({
                                "feature": "cache_cleaner",
                                "reclaimed_mb": freed_bytes / (1024 * 1024),
                            })),
                        });
                        self.selected_cache_paths.clear();
                        self.trigger_scan_caches();
                    }
                }
                WorkerEvent::MemoryScanDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(rep) => {
                            self.log(format!(
                                "RAM scan done: {}% used ({} available), {} processes.",
                                rep.ram.used_percent(),
                                format_bytes(rep.ram.available_kb * 1024),
                                rep.processes.len()
                            ));
                            self.memory_report = Some(rep);
                            self.selected_memory_pkgs.clear();
                        }
                        Err(e) => {
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "error",
                                severity: "warning",
                                category: "tools",
                                error_code: "MEMORY_SCAN_FAILED".into(),
                                title: "Memory / RAM scan failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["tools".into(), "memory-cleaner".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::MemoryCleanDone {
                    before,
                    after,
                    dry_run,
                    message,
                } => {
                    self.busy_message = None;
                    let delta_kb = after.available_kb as i64 - before.available_kb as i64;
                    self.last_memory_delta_kb = Some(delta_kb);
                    self.last_memory_message = Some(message.clone());
                    let toast_msg = if delta_kb > 0 {
                        format!(
                            "{message} (+{} RAM dibebaskan)",
                            format_bytes(delta_kb as u64 * 1024)
                        )
                    } else {
                        message
                    };
                    self.toast = Some((toast_msg, c.green));
                    if !dry_run {
                        let freed_ram_bytes = delta_kb.max(0) as u64 * 1024;
                        let before_pct = before.used_percent();
                        let after_pct = after.used_percent();
                        if let Some(info) = self.active_device_info.clone() {
                            record_memory_win(
                                &mut self.history,
                                &info,
                                freed_ram_bytes,
                                before_pct,
                                after_pct,
                            );
                            let _ = save_history(&self.history);
                        }
                        self.emit_telemetry(TelemetryReportBuilder {
                            event_type: "feature",
                            severity: "info",
                            category: "tools",
                            error_code: String::new(),
                            title: "Completed Memory Cleaner session".into(),
                            message: format!(
                                "RAM optimizer finished (delta {} MB)",
                                delta_kb / 1024
                            ),
                            stack_trace: String::new(),
                            device: self.current_device_telemetry(),
                            tags: vec!["feature".into(), "memory-cleaner".into()],
                            payload: Some(json!({
                                "feature": "memory_cleaner",
                                "freed_ram_mb": delta_kb.max(0) / 1024,
                                "ram_before_pct": before_pct,
                                "ram_after_pct": after_pct,
                            })),
                        });
                        self.selected_memory_pkgs.clear();
                        self.trigger_scan_memory();
                    }
                }
                WorkerEvent::MediaScanDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(list) => {
                            let total_b: u64 = list.iter().map(|m| m.size_bytes).sum();
                            self.log(format!(
                                "Media scan done: {} files ({}).",
                                list.len(),
                                format_bytes(total_b)
                            ));
                            self.media_files = list;
                            self.media_scanned = true;
                            self.selected_media_paths.clear();
                        }
                        Err(e) => {
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "error",
                                severity: "warning",
                                category: "tools",
                                error_code: "MEDIA_SCAN_FAILED".into(),
                                title: "Largest media scan failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["tools".into(), "media-cleaner".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::MediaPreviewReady(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(local_path) => {
                            self.log(format!("Opening preview: {}", local_path.display()));
                            open_file_default(&local_path);
                        }
                        Err(e) => {
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "error",
                                severity: "warning",
                                category: "tools",
                                error_code: "MEDIA_PREVIEW_FAILED".into(),
                                title: "Media file preview pull failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["tools".into(), "media-cleaner".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::MediaProcessDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(summary) => {
                            let msg = format!(
                                "Media selesai{}: {} backup, {} dihapus (~{})",
                                if summary.dry_run { " [DRY RUN]" } else { "" },
                                summary.backed_up_count,
                                summary.deleted_count,
                                format_bytes(summary.bytes_reclaimed)
                            );
                            self.log(msg.clone());
                            let dry = summary.dry_run;
                            let del_cnt = summary.deleted_count;
                            if !dry {
                                if let Some(info) = self.active_device_info.clone() {
                                    record_media_win(
                                        &mut self.history,
                                        &info,
                                        del_cnt,
                                        summary.backed_up_count,
                                        summary.bytes_reclaimed,
                                    );
                                    let _ = save_history(&self.history);
                                }
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "feature",
                                    severity: "info",
                                    category: "tools",
                                    error_code: String::new(),
                                    title: "Completed Largest Media Cleaner session".into(),
                                    message: format!(
                                        "{} backed up, {} deleted (~{})",
                                        summary.backed_up_count,
                                        summary.deleted_count,
                                        format_bytes(summary.bytes_reclaimed)
                                    ),
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["feature".into(), "media-cleaner".into()],
                                    payload: Some(json!({
                                        "feature": "media_cleaner",
                                        "backed_up": summary.backed_up_count,
                                        "deleted": summary.deleted_count,
                                        "reclaimed_mb": summary.bytes_reclaimed / (1024 * 1024),
                                        "auto_backup": self.settings.auto_backup_media,
                                    })),
                                });
                            }
                            self.last_media_result = Some(summary);
                            self.toast = Some((msg, c.green));
                            if !dry && del_cnt > 0 {
                                self.selected_media_paths.clear();
                                self.trigger_scan_media();
                            }
                        }
                        Err(e) => {
                            self.emit_telemetry(TelemetryReportBuilder {
                                event_type: "error",
                                severity: "error",
                                category: "tools",
                                error_code: "MEDIA_CLEAN_FAILED".into(),
                                title: "Media backup/delete operation failed".into(),
                                message: e.clone(),
                                stack_trace: String::new(),
                                device: self.current_device_telemetry(),
                                tags: vec!["tools".into(), "media-cleaner".into()],
                                payload: None,
                            });
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::BugReportSent(res) => {
                    self.bug_report_sending = false;
                    match res {
                        Ok(receipt) => {
                            let was_feedback =
                                self.bug_report_is_feedback || receipt.feedback_id > 0;
                            self.log(format!(
                                "{} delivered to Metri (event #{}, issue #{}, feedback #{}).",
                                if was_feedback {
                                    "User feedback"
                                } else {
                                    "Bug report"
                                },
                                receipt.event_id,
                                receipt.issue_id,
                                receipt.feedback_id
                            ));
                            self.bug_report_title.clear();
                            self.bug_report_message.clear();
                            self.feedback_contact.clear();
                            self.show_bug_report_modal = false;
                            let suffix = if was_feedback && receipt.feedback_id > 0 {
                                format!(" (#{})", receipt.feedback_id)
                            } else if receipt.event_id > 0 {
                                format!(" (Event #{})", receipt.event_id)
                            } else {
                                String::new()
                            };
                            let base_msg = if was_feedback {
                                tr(
                                    self.settings.language,
                                    "Terima kasih! Masukan Anda sudah diterima tim ColkeApp",
                                    "Thank you! Your feedback has been received by the ColkeApp team",
                                )
                            } else {
                                tr(
                                    self.settings.language,
                                    "Terima kasih! Laporan terkirim ke Bug Tracker Metri",
                                    "Thank you! Report delivered to Metri Bug Tracker",
                                )
                            };
                            self.toast = Some((format!("{base_msg}{suffix}"), c.green));
                        }
                        Err(e) => {
                            self.log(format!("Feedback/bug delivery failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::TelemetryTestDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(receipt) => {
                            let msg = format!(
                                "Terkoneksi ke {} (Event #{})",
                                telemetry::resolve_base_url(),
                                receipt.event_id
                            );
                            self.log(format!("Metri telemetry ping OK: {msg}"));
                            self.telemetry_test_status = Some(Ok(msg.clone()));
                            self.toast = Some((msg, c.green));
                        }
                        Err(e) => {
                            self.log(format!("Metri telemetry ping failed: {e}"));
                            self.telemetry_test_status = Some(Err(e.clone()));
                            self.toast = Some((e, c.amber));
                        }
                    }
                }
                WorkerEvent::ScreenshotSaved(res) => match res {
                    Ok(path) => {
                        let msg = format!(
                            "{}: {}",
                            tr(
                                self.settings.language,
                                "Screenshot tersimpan",
                                "Screenshot saved"
                            ),
                            path.file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("screenshot.png")
                        );
                        self.log(format!("Saved phone screenshot to {}", path.display()));
                        reveal_in_file_manager(&path, true);
                        self.toast = Some((msg, c.green));
                    }
                    Err(e) => {
                        self.log(format!("Screenshot failed: {e}"));
                        self.toast = Some((e, c.red));
                    }
                },
                WorkerEvent::TuneStateDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(st) => {
                            if st.private_dns_mode == "hostname"
                                && !st.private_dns_specifier.is_empty()
                            {
                                self.custom_dns_input = st.private_dns_specifier.clone();
                            }
                            self.tune_state = Some(st);
                        }
                        Err(e) => {
                            self.log(format!("Tune scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::TuneApplied(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(msg) => {
                            if let Some(info) = self.active_device_info.clone() {
                                record_tune_win(&mut self.history, &info, &msg);
                                let _ = save_history(&self.history);
                            }
                            self.log(format!("Quick Tune-Up: {msg}"));
                            self.toast = Some((msg, c.green));
                            self.trigger_scan_tune_state();
                        }
                        Err(e) => {
                            self.log(format!("Quick Tune-Up failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::ArtBoostProgress(done, total, pkg) => {
                    self.busy_message = Some(format!("ART Boost {done}/{total}..."));
                    self.art_boost_progress = Some((done, total, pkg));
                }
                WorkerEvent::ArtBoostDone(res) => {
                    self.busy_message = None;
                    self.art_boost_progress = None;
                    match res {
                        Ok(sum) => {
                            let msg = format!("{}: {}", sum.mode_label, sum.detail);
                            self.log(msg.clone());
                            if !sum.dry_run {
                                if sum.succeeded > 0
                                    && let Some(info) = self.active_device_info.clone()
                                {
                                    record_art_boost_win(
                                        &mut self.history,
                                        &info,
                                        sum.succeeded,
                                        &sum.mode_label,
                                    );
                                    let _ = save_history(&self.history);
                                }
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "feature",
                                    severity: "info",
                                    category: "tools",
                                    error_code: String::new(),
                                    title: "Completed ART App Booster session".into(),
                                    message: msg.clone(),
                                    stack_trace: String::new(),
                                    device: self.current_device_telemetry(),
                                    tags: vec!["feature".into(), "art-booster".into()],
                                    payload: Some(json!({
                                        "feature": "art_booster",
                                        "mode": sum.mode_label,
                                        "succeeded": sum.succeeded,
                                        "failed": sum.failed,
                                        "duration_ms": sum.duration_ms,
                                    })),
                                });
                            }
                            self.last_art_boost = Some(sum);
                            self.toast = Some((msg, c.green));
                        }
                        Err(e) => {
                            self.log(format!("ART Boost failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::HibernateScanDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(list) => {
                            self.log(format!(
                                "Hibernate scan done: {} apps inspected.",
                                list.len()
                            ));
                            self.hibernate_apps = list;
                        }
                        Err(e) => {
                            self.log(format!("Hibernate scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::HibernateApplyDone {
                    restrict,
                    count,
                    skipped,
                    dry_run,
                } => {
                    self.busy_message = None;
                    let action_lbl = if restrict {
                        tr(self.settings.language, "di-hibernate", "hibernated")
                    } else {
                        tr(self.settings.language, "dipulihkan normal", "restored")
                    };
                    let mut msg = format!(
                        "{count} aplikasi {action_lbl}{}",
                        if dry_run { " [DRY RUN]" } else { "" }
                    );
                    if skipped > 0 {
                        msg.push_str(&format!(" ({skipped} dilindungi dilewati)"));
                    }
                    self.log(msg.clone());
                    self.toast = Some((msg, c.green));
                    if !dry_run {
                        if restrict
                            && count > 0
                            && let Some(info) = self.active_device_info.clone()
                        {
                            record_hibernate_win(&mut self.history, &info, count);
                            let _ = save_history(&self.history);
                        }
                        self.selected_hibernate_pkgs.clear();
                        self.trigger_scan_hibernate();
                    }
                }
                WorkerEvent::HealthScanDone(res) => {
                    self.busy_message = None;
                    self.last_health_poll = Instant::now();
                    match res {
                        Ok(rep) => {
                            self.health_report = Some(rep);
                        }
                        Err(e) => {
                            self.log(format!("Health scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::JunkScanDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(rep) => {
                            self.log(format!(
                                "Deep junk scan: {} items ({}).",
                                rep.items.len(),
                                format_bytes(rep.total_bytes)
                            ));
                            self.junk_report = Some(rep);
                            self.selected_junk_paths.clear();
                        }
                        Err(e) => {
                            self.log(format!("Deep junk scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::JunkCleanDone {
                    cleaned,
                    freed_bytes,
                    dry_run,
                } => {
                    self.busy_message = None;
                    let msg = format!(
                        "{cleaned} item sampah dibersihkan{} (~{})",
                        if dry_run { " [DRY RUN]" } else { "" },
                        format_bytes(freed_bytes)
                    );
                    self.log(msg.clone());
                    self.toast = Some((msg, c.green));
                    if !dry_run && cleaned > 0 {
                        if let Some(info) = self.active_device_info.clone() {
                            record_junk_win(&mut self.history, &info, cleaned, freed_bytes);
                            let _ = save_history(&self.history);
                        }
                        self.selected_junk_paths.clear();
                        self.trigger_scan_deep_junk();
                    }
                }
                WorkerEvent::ExperimentalProbeDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(prof_box) => {
                            let prof = *prof_box;
                            self.log(format!(
                                "Experimental probe OK: {} ({}) • SoC: {} • Kernel: {} ({}) • Android {} (API {})",
                                prof.model,
                                prof.codename,
                                prof.soc_marketing_name,
                                prof.kernel_short,
                                prof.gki_status.badge_label(),
                                prof.android_version,
                                prof.sdk_int
                            ));
                            let code = prof.codename.clone();
                            let brand = prof.brand.clone();
                            let model = prof.model.clone();
                            self.experimental_codename_input = code.clone();
                            self.experimental_profile = Some(prof.clone());
                            if !code.is_empty() {
                                self.trigger_experimental_rom_check(code, brand, model, Some(prof));
                            }
                        }
                        Err(e) => {
                            self.log(format!("Experimental hardware probe failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::ExperimentalRomCheckDone(report) => {
                    self.experimental_rom_checking = false;
                    self.log(format!(
                        "Custom ROM repo check for `{}`: {} official ROM, {} archive, {} recovery.",
                        report.codename,
                        report.official_rom_count(),
                        report.archive_rom_count(),
                        report.official_recovery_count()
                    ));
                    self.experimental_rom_report = Some(report);
                }
                WorkerEvent::StbCatalogLoaded(res) => {
                    self.stb_catalog_loading = false;
                    match res {
                        Ok(cat_box) => {
                            let cat = *cat_box;
                            self.log(format!(
                                "STB Armbian catalog loaded ({}): {} profiles, {} server stacks.",
                                cat.source,
                                cat.devices.len(),
                                cat.server_stacks.len()
                            ));
                            if let Some(first) = cat
                                .devices
                                .iter()
                                .find(|d| d.selection_key() == self.stb_selected_key)
                                .or_else(|| {
                                    let code_part =
                                        self.stb_selected_key.split("::").next().unwrap_or("");
                                    cat.devices.iter().find(|d| d.codename == code_part)
                                })
                                .or_else(|| cat.devices.first())
                            {
                                self.stb_selected_key = first.selection_key();
                                if !first.armbian_install_id.is_empty() {
                                    self.stb_emmc_board_id_input = first.armbian_install_id.clone();
                                }
                                if self.stb_ssh_config.username.is_empty() {
                                    self.stb_ssh_config.username = first.default_ssh_user.clone();
                                }
                            }
                            self.stb_catalog = Some(cat);
                        }
                        Err(e) => {
                            self.log(format!("STB catalog load failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbDisksRefreshed(res) => {
                    self.stb_disks_loading = false;
                    match res {
                        Ok(disks) => {
                            self.log(format!(
                                "Removable disk scan: {} SD/USB disk(s) found.",
                                disks.len()
                            ));
                            if !disks
                                .iter()
                                .any(|d| d.device_path == self.stb_selected_disk_path)
                            {
                                self.stb_selected_disk_path = disks
                                    .first()
                                    .map(|d| d.device_path.clone())
                                    .unwrap_or_default();
                                self.stb_confirm_disk_input.clear();
                            }
                            self.stb_disks = disks;
                        }
                        Err(e) => {
                            self.log(format!("Removable disk scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbFlashProgressUpdate(prog) => {
                    self.stb_flash_progress = Some(prog);
                }
                WorkerEvent::StbImageDownloaded(res) => {
                    self.stb_flash_busy = false;
                    self.stb_flash_progress = None;
                    match res {
                        Ok(path) => {
                            let s = path.to_string_lossy().to_string();
                            self.log(format!("STB Armbian image ready: {s}"));
                            self.stb_local_image_path = s;
                            self.toast = Some((
                                "Image Armbian berhasil diunduh & siap diflash!".into(),
                                c.green,
                            ));
                        }
                        Err(e) => {
                            self.log(format!("STB image download failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbFlashDone(res) => {
                    self.stb_flash_busy = false;
                    self.stb_flash_progress = None;
                    match res {
                        Ok(rep_box) => {
                            let rep = *rep_box;
                            self.log(format!(
                                "STB {} selesai -> {} (DTB: {:?}, u-boot: {:?})",
                                if rep.dry_run { "Dry-Run" } else { "Flash" },
                                rep.target_desc,
                                rep.dtb_patched,
                                rep.uboot_patched
                            ));
                            self.toast = Some((
                                if rep.dry_run {
                                    "Simulasi Dry-Run Auto-DTB & u-boot berhasil!".into()
                                } else {
                                    "Flash SD/USB Armbian & Auto-DTB selesai!".into()
                                },
                                c.green,
                            ));
                            self.stb_confirm_disk_input.clear();
                            if !rep.dry_run {
                                let selected = self.selected_stb_profile();
                                let (brand, model_name, codename, os_name) =
                                    if let Some(ref p) = selected {
                                        (
                                            p.brand.clone(),
                                            p.device_name.clone(),
                                            p.codename.clone(),
                                            p.distro_label.clone(),
                                        )
                                    } else {
                                        (
                                            "STB".to_string(),
                                            "Armbian STB".to_string(),
                                            self.stb_selected_key
                                                .split("::")
                                                .next()
                                                .unwrap_or("stb")
                                                .to_string(),
                                            "Armbian Linux".to_string(),
                                        )
                                    };
                                self.emit_telemetry(TelemetryReportBuilder {
                                    event_type: "feature",
                                    severity: "info",
                                    category: "flash",
                                    error_code: String::new(),
                                    title: format!("STB Armbian Flash completed ({model_name})"),
                                    message: format!(
                                        "Flashed {} ({} bytes), dtb_patched={}, uboot_patched={}",
                                        model_name,
                                        rep.image_bytes_written,
                                        rep.dtb_patched.is_some(),
                                        rep.uboot_patched.is_some()
                                    ),
                                    stack_trace: String::new(),
                                    device: Some(DeviceTelemetrySnapshot {
                                        device_type: "android_stb".to_string(),
                                        brand,
                                        model: model_name,
                                        codename,
                                        os: os_name,
                                        os_version: "Armbian / Debian".to_string(),
                                    }),
                                    tags: vec!["stb".into(), "flash".into(), "armbian".into()],
                                    payload: Some(json!({
                                        "bytes_written": rep.image_bytes_written,
                                        "dtb_patched": rep.dtb_patched.is_some(),
                                        "uboot_patched": rep.uboot_patched.is_some(),
                                    })),
                                });
                            }
                            self.stb_last_flash_report = Some(rep);
                        }
                        Err(e) => {
                            self.log(format!("STB flash failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbAdbHintDone(hint) => {
                    if let Some(ref code) = hint.suggested_codename {
                        if let Some(matched) = self
                            .stb_catalog
                            .as_ref()
                            .and_then(|cat| cat.devices.iter().find(|d| d.codename == *code))
                        {
                            self.stb_selected_key = matched.selection_key();
                        } else {
                            self.stb_selected_key = format!("{code}::armbian-ophub-bookworm");
                        }
                    }
                    self.stb_adb_hint = Some(hint);
                }
                WorkerEvent::StbAdbRebootDone(res) => {
                    self.busy_message = None;
                    match res {
                        Ok(msg) => {
                            self.log(msg.clone());
                            self.toast = Some((msg, c.green));
                        }
                        Err(e) => {
                            self.log(format!("ADB reboot update failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbLanScanDone(res) => {
                    self.stb_lan_scanning = false;
                    match res {
                        Ok(hosts) => {
                            self.log(format!(
                                "LAN SSH scan found {} host(s) on port 22.",
                                hosts.len()
                            ));
                            if self.stb_ssh_config.host.trim().is_empty()
                                && let Some(first) = hosts.first()
                            {
                                self.stb_ssh_config.host = first.ip.clone();
                            }
                            self.stb_lan_hosts = hosts;
                        }
                        Err(e) => {
                            self.log(format!("LAN scan failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbSshTelemetryDone(res) => {
                    self.stb_ssh_probing = false;
                    match res {
                        Ok(tel_box) => {
                            let tel = *tel_box;
                            self.log(format!(
                                "STB SSH connected: {} ({} | Kernel {} | Media: {})",
                                tel.hostname,
                                tel.os_pretty,
                                tel.kernel,
                                tel.boot_media_label()
                            ));
                            self.toast = Some((
                                format!(
                                    "Terhubung ke STB Armbian: {} ({})",
                                    tel.hostname, tel.ip_addr
                                ),
                                c.green,
                            ));
                            self.stb_ssh_telemetry = Some(tel);
                        }
                        Err(e) => {
                            self.log(format!("STB SSH probe failed: {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::StbSshLogLine(line) => {
                    self.stb_ssh_logs.push(line);
                    if self.stb_ssh_logs.len() > 800 {
                        let excess = self.stb_ssh_logs.len() - 800;
                        self.stb_ssh_logs.drain(0..excess);
                    }
                }
                WorkerEvent::StbSshTaskDone(res) => {
                    self.stb_ssh_busy = false;
                    match res {
                        Ok(task_res) => {
                            let color = if task_res.success { c.green } else { c.amber };
                            self.log(format!(
                                "STB SSH task [{}]: {}",
                                task_res.action_title, task_res.summary
                            ));
                            self.toast = Some((task_res.summary.clone(), color));
                            self.stb_last_ssh_result = Some(task_res);
                            // Refresh live telemetry after task completes
                            self.trigger_stb_ssh_probe();
                        }
                        Err(e) => {
                            self.log(format!("STB SSH task error: {e}"));
                            self.stb_ssh_logs.push(format!("[ERROR] {e}"));
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::SupportedDevicesLoaded(res, silent) => {
                    self.supported_devices_busy = false;
                    match res {
                        Ok(cat_box) => {
                            let cat = *cat_box;
                            let count = cat.summary.total_models;
                            let brands = cat.summary.total_brands;
                            self.log(format!(
                                "Synced live supported devices from Metri: {count} models across {brands} brands."
                            ));
                            self.supported_devices = cat;
                            self.supported_devices_error = None;
                            if !silent {
                                let lang = self.settings.language;
                                self.toast = Some((
                                    format!(
                                        "{} ({count} {}, {brands} {})",
                                        tr(
                                            lang,
                                            "Direktori perangkat tersinkron dari Metri",
                                            "Device directory synced from Metri"
                                        ),
                                        tr(lang, "model", "models"),
                                        tr(lang, "merek", "brands"),
                                    ),
                                    c.green,
                                ));
                            }
                        }
                        Err(e) => {
                            self.log(format!("Supported devices Metri sync skipped/failed: {e}"));
                            if !silent {
                                self.supported_devices_error = Some(e.clone());
                                self.toast = Some((e, c.amber));
                            }
                        }
                    }
                }
            }
        }
    }

    // ==================== EXPERIMENTAL (SOC / KERNEL / CUSTOM ROM) ====================

    pub fn toggle_experimental_mode(&mut self) {
        let (next_unlocked, next_tab) =
            toggle_experimental_state(self.experimental_unlocked, self.active_tab);
        self.experimental_unlocked = next_unlocked;
        self.active_tab = next_tab;
    }

    pub fn trigger_experimental_probe(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(info) = self.active_device_info.clone() else {
            return;
        };
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Membaca SoC, Kernel & info Custom ROM...",
                "Probing SoC, Kernel & Custom ROM specs...",
            )
            .into(),
        );
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = experimental::probe_device_hardware(
                &adb,
                &info.serial,
                info.os_flavor,
                &info.os_display,
            )
            .map(Box::new);
            let _ = tx.send(WorkerEvent::ExperimentalProbeDone(res));
        });
    }

    pub fn trigger_experimental_rom_check(
        &mut self,
        codename: String,
        brand: String,
        model: String,
        profile: Option<ExperimentalDeviceProfile>,
    ) {
        let trimmed = codename.trim().to_lowercase();
        if self.experimental_rom_checking || trimmed.is_empty() {
            return;
        }
        self.experimental_rom_checking = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "Checking live Custom ROM & Recovery repos for codename `{trimmed}`..."
            )));
            let report =
                experimental::check_custom_rom_repos(&trimmed, &brand, &model, profile.as_ref());
            let _ = tx.send(WorkerEvent::ExperimentalRomCheckDone(report));
        });
    }

    // ==================== STB ARMBIAN & CASAOS STUDIO (PHASE 1 + 2) ====================

    pub fn selected_stb_profile(&self) -> Option<StbDeviceProfile> {
        let cat = self.stb_catalog.as_ref()?;
        cat.devices
            .iter()
            .find(|d| d.selection_key() == self.stb_selected_key)
            .or_else(|| {
                let code_part = self.stb_selected_key.split("::").next().unwrap_or("");
                cat.devices.iter().find(|d| d.codename == code_part)
            })
            .or_else(|| cat.devices.first())
            .cloned()
    }

    pub fn trigger_stb_catalog_refresh(&mut self) {
        if self.stb_catalog_loading {
            return;
        }
        self.stb_catalog_loading = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_flasher::fetch_metri_stb_catalog().map(Box::new);
            let _ = tx.send(WorkerEvent::StbCatalogLoaded(res));
        });
    }

    pub fn trigger_sync_supported_devices(&mut self, silent: bool) {
        if self.supported_devices_busy {
            return;
        }
        self.supported_devices_busy = true;
        self.supported_devices_sync_started = true;
        if !silent {
            self.supported_devices_error = None;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = supported_devices::fetch_metri_supported_devices().map(Box::new);
            let _ = tx.send(WorkerEvent::SupportedDevicesLoaded(res, silent));
        });
    }

    pub fn trigger_stb_refresh_disks(&mut self) {
        if self.stb_disks_loading {
            return;
        }
        self.stb_disks_loading = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_flasher::list_removable_disks();
            let _ = tx.send(WorkerEvent::StbDisksRefreshed(res));
        });
    }

    pub fn trigger_stb_download_image(&mut self, profile: StbDeviceProfile) {
        if self.stb_flash_busy || profile.download_url.trim().is_empty() {
            return;
        }
        self.stb_flash_busy = true;
        self.stb_flash_progress = Some(StbFlashProgress {
            stage: "Memulai Download".into(),
            percent: 0.02,
            detail: profile.image_filename.clone(),
        });
        let tx = self.tx.clone();
        let url = profile.download_url.clone();
        let fname = if profile.image_filename.trim().is_empty() {
            format!("armbian-{}.img.gz", profile.codename)
        } else {
            profile.image_filename.clone()
        };
        thread::spawn(move || {
            let res = stb_flasher::download_stb_image(&url, &fname, |p| {
                let _ = tx.send(WorkerEvent::StbFlashProgressUpdate(p));
            });
            let _ = tx.send(WorkerEvent::StbImageDownloaded(res));
        });
    }

    pub fn trigger_stb_dry_run_flash(&mut self, profile: StbDeviceProfile) {
        if self.stb_flash_busy {
            return;
        }
        self.stb_flash_busy = true;
        self.stb_last_flash_report = None;
        let local_path = if self.stb_local_image_path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(self.stb_local_image_path.trim()))
        };
        let write_helper = self.stb_write_casaos_helper;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_flasher::simulate_stb_flash_dry_run(
                &profile,
                local_path.as_deref(),
                write_helper,
                |p| {
                    let _ = tx.send(WorkerEvent::StbFlashProgressUpdate(p));
                },
            )
            .map(Box::new);
            let _ = tx.send(WorkerEvent::StbFlashDone(res));
        });
    }

    pub fn trigger_stb_real_flash(&mut self, profile: StbDeviceProfile, disk: RemovableDisk) {
        if self.stb_flash_busy {
            return;
        }
        let img = PathBuf::from(self.stb_local_image_path.trim());
        if !img.is_file() {
            let c = self.colors();
            self.toast = Some((
                "Pilih atau unduh file image Armbian (.img / .img.gz) terlebih dahulu.".into(),
                c.red,
            ));
            return;
        }
        if self.stb_confirm_disk_input.trim() != disk.confirm_token {
            let c = self.colors();
            self.toast = Some((
                format!(
                    "Konfirmasi keamanan: ketik persis `{}` sebelum menulis ke SD/USB.",
                    disk.confirm_token
                ),
                c.amber,
            ));
            return;
        }
        self.stb_flash_busy = true;
        self.stb_last_flash_report = None;
        let write_helper = self.stb_write_casaos_helper;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_flasher::flash_stb_image_to_removable_disk(
                &img,
                &disk,
                &profile,
                write_helper,
                |p| {
                    let _ = tx.send(WorkerEvent::StbFlashProgressUpdate(p));
                },
            )
            .map(Box::new);
            let _ = tx.send(WorkerEvent::StbFlashDone(res));
        });
    }

    pub fn trigger_stb_adb_probe_hint(&mut self) {
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let hint = stb_flasher::detect_amlogic_adb_hints(&adb, &serial);
            let _ = tx.send(WorkerEvent::StbAdbHintDone(hint));
        });
    }

    pub fn trigger_stb_adb_reboot_update(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Mengirim perintah adb reboot update ke STB...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_flasher::adb_reboot_stb_multiboot(&adb, &serial);
            let _ = tx.send(WorkerEvent::StbAdbRebootDone(res));
        });
    }

    pub fn trigger_stb_lan_scan(&mut self) {
        if self.stb_lan_scanning {
            return;
        }
        let subnet = self.stb_lan_subnet_input.trim().to_string();
        self.stb_lan_scanning = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_ssh::scan_lan_ssh_hosts(&subnet);
            let _ = tx.send(WorkerEvent::StbLanScanDone(res));
        });
    }

    pub fn trigger_stb_ssh_probe(&mut self) {
        if self.stb_ssh_probing || self.stb_ssh_config.host.trim().is_empty() {
            return;
        }
        self.stb_ssh_probing = true;
        let cfg = self.stb_ssh_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_ssh::probe_armbian_stb_telemetry(&cfg).map(Box::new);
            let _ = tx.send(WorkerEvent::StbSshTelemetryDone(res));
        });
    }

    pub fn trigger_stb_install_stack(&mut self, stack: StbServerStack) {
        if self.stb_ssh_busy || self.stb_ssh_config.host.trim().is_empty() {
            return;
        }
        self.stb_ssh_busy = true;
        self.stb_last_ssh_result = None;
        let cfg = self.stb_ssh_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_ssh::install_stb_server_stack(&cfg, &stack, |line| {
                let _ = tx.send(WorkerEvent::StbSshLogLine(line));
            });
            let _ = tx.send(WorkerEvent::StbSshTaskDone(res));
        });
    }

    pub fn trigger_stb_system_update(&mut self) {
        if self.stb_ssh_busy || self.stb_ssh_config.host.trim().is_empty() {
            return;
        }
        self.stb_ssh_busy = true;
        self.stb_last_ssh_result = None;
        let cfg = self.stb_ssh_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_ssh::run_stb_system_update(&cfg, |line| {
                let _ = tx.send(WorkerEvent::StbSshLogLine(line));
            });
            let _ = tx.send(WorkerEvent::StbSshTaskDone(res));
        });
    }

    pub fn trigger_stb_emmc_install(&mut self) {
        if self.stb_ssh_busy || self.stb_ssh_config.host.trim().is_empty() {
            return;
        }
        let board_id = self.stb_emmc_board_id_input.trim().to_string();
        self.stb_ssh_busy = true;
        self.stb_last_ssh_result = None;
        let cfg = self.stb_ssh_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = stb_ssh::run_stb_emmc_install(&cfg, &board_id, |line| {
                let _ = tx.send(WorkerEvent::StbSshLogLine(line));
            });
            let _ = tx.send(WorkerEvent::StbSshTaskDone(res));
        });
    }

    pub fn trigger_stb_poweroff(&mut self) {
        if self.stb_ssh_busy || self.stb_ssh_config.host.trim().is_empty() {
            return;
        }
        let c = self.colors();
        match stb_ssh::poweroff_stb(&self.stb_ssh_config) {
            Ok(msg) => {
                self.log(msg.clone());
                self.stb_ssh_logs.push(format!("[POWEROFF] {msg}"));
                self.toast = Some((msg, c.amber));
            }
            Err(e) => {
                self.toast = Some((e, c.red));
            }
        }
    }

    // ==================== PERFORMANCE SUITE WORKERS ====================

    pub fn trigger_scan_tune_state(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Reading animation & DNS settings...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::scan_tune_state(&adb, &serial);
            let _ = tx.send(WorkerEvent::TuneStateDone(res));
        });
    }

    pub fn trigger_apply_animation_scale(&mut self, scale: f32) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(format!("Setting animation scale {scale:.2}x..."));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::apply_animation_scale(&adb, &serial, scale, dry_run);
            let _ = tx.send(WorkerEvent::TuneApplied(res));
        });
    }

    pub fn trigger_apply_private_dns(&mut self, mode: &str, specifier: Option<&str>) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        let mode_s = mode.to_string();
        let spec_s = specifier.map(str::to_string);
        self.busy_message = Some("Updating Private DNS...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::apply_private_dns(&adb, &serial, &mode_s, spec_s.as_deref(), dry_run);
            let _ = tx.send(WorkerEvent::TuneApplied(res));
        });
    }

    pub fn trigger_art_boost_fast(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let mut candidates: Vec<&PackageEntry> = self
            .packages
            .iter()
            .filter(|p| p.is_installed_u0 && !p.is_disabled && !p.is_system)
            .collect();
        candidates.sort_by(|a, b| {
            b.launch_count
                .cmp(&a.launch_count)
                .then_with(|| b.apk_size_bytes.cmp(&a.apk_size_bytes))
        });
        let target_pkgs: Vec<String> = candidates
            .into_iter()
            .take(25)
            .map(|p| p.package_name.clone())
            .collect();
        if target_pkgs.is_empty() {
            let c = self.colors();
            self.toast = Some((
                tr(
                    self.settings.language,
                    "Tidak ada aplikasi user terindeks — coba Scan Ulang HP dulu.",
                    "No user apps indexed — try Rescan Device first.",
                )
                .into(),
                c.amber,
            ));
            return;
        }
        let dry_run = self.dry_run;
        self.busy_message = Some(format!("ART Boost 0/{}...", target_pkgs.len()));
        self.art_boost_progress = Some((0, target_pkgs.len(), String::new()));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_prog = tx.clone();
            let res = perf::run_art_boost_fast(
                &adb,
                &serial,
                &target_pkgs,
                dry_run,
                move |done, total, pkg| {
                    let _ =
                        tx_prog.send(WorkerEvent::ArtBoostProgress(done, total, pkg.to_string()));
                },
            );
            let _ = tx.send(WorkerEvent::ArtBoostDone(res));
        });
    }

    pub fn trigger_art_bg_dexopt(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some("Running ART bg-dexopt-job...".into());
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!(
                "-> cmd package bg-dexopt-job{}",
                if dry_run { " [DRY RUN]" } else { "" }
            )));
            let res = perf::run_art_bg_dexopt(&adb, &serial, dry_run);
            let _ = tx.send(WorkerEvent::ArtBoostDone(res));
        });
    }

    pub fn trigger_scan_hibernate(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Inspecting background app policies...".into());
        let adb = self.adb.clone();
        let pkgs = self.packages.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::scan_hibernate_apps(&adb, &serial, &pkgs);
            let _ = tx.send(WorkerEvent::HibernateScanDone(res));
        });
    }

    pub fn trigger_set_hibernate(&mut self, packages: Vec<String>, restrict: bool) {
        if self.is_busy() || packages.is_empty() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let dry_run = self.dry_run;
        self.busy_message = Some(if restrict {
            format!("Hibernating {} apps...", packages.len())
        } else {
            format!("Restoring {} apps...", packages.len())
        });
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            match perf::set_packages_hibernate(&adb, &serial, &packages, restrict, dry_run) {
                Ok((count, skipped)) => {
                    let _ = tx.send(WorkerEvent::HibernateApplyDone {
                        restrict,
                        count,
                        skipped,
                        dry_run,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::LogLine(format!("Hibernate error: {e}")));
                    let _ = tx.send(WorkerEvent::HibernateApplyDone {
                        restrict,
                        count: 0,
                        skipped: 0,
                        dry_run,
                    });
                }
            }
        });
    }

    pub fn trigger_scan_health(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Reading battery, thermal & CPU...".into());
        let adb = self.adb.clone();
        let pkgs = self.packages.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::scan_thermal_health(&adb, &serial, &pkgs);
            let _ = tx.send(WorkerEvent::HealthScanDone(res));
        });
    }

    pub fn trigger_scan_deep_junk(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        self.busy_message = Some("Scanning leftover APKs & orphan junk...".into());
        let adb = self.adb.clone();
        let pkgs = self.packages.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = perf::scan_deep_junk(&adb, &serial, &pkgs);
            let _ = tx.send(WorkerEvent::JunkScanDone(res));
        });
    }

    pub fn trigger_clean_selected_junk(&mut self) {
        if self.is_busy() || self.selected_junk_paths.is_empty() {
            return;
        }
        let Some(serial) = self.active_device_info.as_ref().map(|d| d.serial.clone()) else {
            return;
        };
        let Some(rep) = &self.junk_report else {
            return;
        };
        let targets: Vec<_> = rep
            .items
            .iter()
            .filter(|i| self.selected_junk_paths.contains(&i.path))
            .cloned()
            .collect();
        if targets.is_empty() {
            return;
        }
        let dry_run = self.dry_run;
        self.busy_message = Some(format!("Cleaning {} junk items...", targets.len()));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(
            move || match perf::clean_junk_entries(&adb, &serial, &targets, dry_run) {
                Ok((cleaned, freed_bytes)) => {
                    let _ = tx.send(WorkerEvent::JunkCleanDone {
                        cleaned,
                        freed_bytes,
                        dry_run,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::LogLine(format!("Junk clean error: {e}")));
                    let _ = tx.send(WorkerEvent::JunkCleanDone {
                        cleaned: 0,
                        freed_bytes: 0,
                        dry_run,
                    });
                }
            },
        );
    }

    pub fn trigger_launch_scrcpy(&mut self) {
        self.remote.refresh_scrcpy();
        let c = self.colors();
        let Some(scrcpy_bin) = self.remote.scrcpy_binary.clone() else {
            self.show_scrcpy_modal = true;
            return;
        };
        let Some(serial) = self.selected_serial.clone() else {
            self.toast = Some((
                tr(
                    self.settings.language,
                    "Hubungkan perangkat Android (HP / Tablet / STB / Head Unit) terlebih dahulu sebelum menjalankan scrcpy.",
                    "Connect an Android device (Phone / Tablet / STB / Head Unit) first before launching scrcpy.",
                )
                .into(),
                c.amber,
            ));
            return;
        };
        let (title, form_factor) = self
            .active_device_info
            .as_ref()
            .map(|d| (d.friendly_title(), d.form_factor))
            .unwrap_or_else(|| (serial.clone(), DeviceFormFactor::Phone));
        match launch_scrcpy(&scrcpy_bin, &self.adb.binary, &serial, &title, form_factor) {
            Ok(msg) => {
                self.log(format!(
                    "Launched scrcpy ({scrcpy_bin}) for {} · {title}",
                    form_factor.scrcpy_tag()
                ));
                self.toast = Some((msg, c.green));
            }
            Err(e) => {
                self.log(format!("Failed to launch scrcpy: {e}"));
                self.toast = Some((e, c.red));
            }
        }
    }

    pub fn trigger_save_screenshot(&mut self) {
        let Some(serial) = self.selected_serial.clone() else {
            return;
        };
        let adb_bin = self.adb.binary.clone();
        let label = self
            .active_device_info
            .as_ref()
            .map(|d| d.friendly_title())
            .unwrap_or_else(|| "android".into());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = save_device_screenshot(&adb_bin, &serial, &label);
            let _ = tx.send(WorkerEvent::ScreenshotSaved(res));
        });
    }

    fn render_scrcpy_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        if !self.show_scrcpy_modal {
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut launch_now = false;
        egui::Window::new(tr(
            lang,
            "Pasang scrcpy untuk Remote 60fps",
            "Install scrcpy for 60fps Remote",
        ))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "ColkeApp sudah memiliki built-in ADB Live Remote (klik & drag langsung pada preview perangkat di kiri tanpa instalasi tambahan). Jika Anda ingin mirror 60fps ultra-halus dengan audio untuk HP, Tablet, STB, atau Car Head Unit, pasang scrcpy:",
                    "ColkeApp already includes built-in ADB Live Remote (click & drag directly on the left device preview with zero setup). For ultra-smooth 60fps mirroring + audio on Phone, Tablet, STB, or Car Head Unit, install scrcpy:",
                ))
                .size(12.5)
                .color(c.text_secondary),
            );
            ui.add_space(10.0);

            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(RichText::new("Windows (Winget / Scoop):").strong().size(12.0));
                    ui.label(
                        RichText::new("winget install Genymobile.scrcpy")
                            .monospace()
                            .size(11.5)
                            .color(c.accent),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new("macOS (Homebrew):").strong().size(12.0));
                    ui.label(
                        RichText::new("brew install scrcpy")
                            .monospace()
                            .size(11.5)
                            .color(c.accent),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new("Linux (Ubuntu/Debian):").strong().size(12.0));
                    ui.label(
                        RichText::new("sudo apt install scrcpy")
                            .monospace()
                            .size(11.5)
                            .color(c.accent),
                    );
                });

            ui.add_space(8.0);
            ui.hyperlink_to(
                RichText::new("GitHub Releases: Genymobile/scrcpy →")
                    .size(12.0)
                    .color(c.accent),
                "https://github.com/Genymobile/scrcpy/releases",
            );
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if ui
                    .button(tr(lang, "Cek Ulang scrcpy", "Re-detect scrcpy"))
                    .clicked()
                {
                    self.remote.refresh_scrcpy();
                    if self.remote.scrcpy_binary.is_some() {
                        launch_now = true;
                        close = true;
                    }
                }
                if let Some(p) = &self.remote.scrcpy_binary {
                    badge(ui, p, c.green, c.green_bg);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Pakai Built-in Live Remote", "Use Built-in Live Remote"),
                        self.selected_serial.is_some(),
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        self.phone_stage_mode = PhoneStageMode::LiveRemote;
                        close = true;
                    }
                    if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

        if close {
            self.show_scrcpy_modal = false;
        }
        if launch_now {
            self.trigger_launch_scrcpy();
        }
    }

    pub(crate) fn render_backdrop(&self, ctx: &egui::Context, id: egui::Id) {
        self.render_backdrop_alpha(ctx, id, if self.settings.dark_mode { 175 } else { 110 });
    }

    fn render_backdrop_alpha(&self, ctx: &egui::Context, id: egui::Id, alpha: u8) {
        let screen_rect = ctx.content_rect();
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                let _ = ui.allocate_response(screen_rect.size(), egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(6, 9, 14, alpha),
                );
            });
    }

    fn render_confirmation_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        let Some(modal) = self.pending_modal.take() else {
            return;
        };

        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut keep_open = true;
        let mut confirmed = false;

        let active_used_warnings: Vec<String> = modal
            .packages
            .iter()
            .filter_map(|pkg_name| self.packages.iter().find(|p| &p.package_name == pkg_name))
            .filter(|p| p.launch_count >= 5)
            .map(|p| format!("{} ({}x)", p.display_label(), p.launch_count))
            .collect();

        egui::Window::new(&modal.title)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(540.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if self.dry_run {
                        badge(
                            ui,
                            tr(lang, "MODE SIMULASI (DRY RUN)", "SIMULATION (DRY RUN)"),
                            c.accent,
                            c.blue_bg,
                        );
                    }
                    if self.settings.auto_backup_apk
                        && matches!(modal.action, DebloatAction::UninstallUser0)
                    {
                        badge(
                            ui,
                            tr(lang, "Auto-Backup .apk Aktif", "Auto .apk Backup ON"),
                            c.green,
                            c.green_bg,
                        );
                    }
                });
                ui.add_space(6.0);

                ui.label(
                    RichText::new(format!(
                        "{}: {} ({} {}) — {}",
                        tr(lang, "Aksi", "Action"),
                        modal.action.label(),
                        modal.packages.len(),
                        tr(lang, "paket", "packages"),
                        self.active_device_info
                            .as_ref()
                            .map(|d| d.friendly_title())
                            .unwrap_or_default()
                    ))
                    .size(13.0)
                    .strong(),
                );

                if matches!(
                    modal.action,
                    DebloatAction::UninstallUser0 | DebloatAction::Disable
                ) && !active_used_warnings.is_empty()
                {
                    ui.add_space(8.0);
                    Frame::new()
                        .fill(c.amber_bg)
                        .stroke(Stroke::new(1.0, c.amber_border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Peringatan Pemakaian Aktif",
                                    "Active Usage Warning",
                                ))
                                .strong()
                                .color(c.amber),
                            );
                            ScrollArea::vertical()
                                .id_salt("confirm_warn_scroll")
                                .max_height(64.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {}",
                                            tr(
                                                lang,
                                                "Aplikasi berikut tercatat sering Anda buka",
                                                "These apps were actively launched on this device"
                                            ),
                                            active_used_warnings.join(", ")
                                        ))
                                        .size(12.0),
                                    );
                                });
                        });
                }

                ui.add_space(8.0);
                let list_max_h = (ctx.content_rect().height() * 0.34).clamp(110.0, 220.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("confirm_pkg_list_scroll")
                            .max_height(list_max_h)
                            .show(ui, |ui| {
                                for pkg_name in &modal.packages {
                                    let label = self
                                        .packages
                                        .iter()
                                        .find(|p| &p.package_name == pkg_name)
                                        .map(|p| p.display_label())
                                        .unwrap_or_else(|| pkg_name.clone());
                                    ui.horizontal(|ui| {
                                        status_dot(ui, c.accent, 2.5);
                                        ui.label(RichText::new(label).strong().size(12.5));
                                        ui.label(
                                            RichText::new(pkg_name)
                                                .monospace()
                                                .size(11.0)
                                                .color(c.muted),
                                        );
                                    });
                                }
                            });
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cta_lbl = if self.dry_run {
                            tr(lang, "Jalankan Simulasi", "Run Simulation")
                        } else {
                            tr(lang, "Eksekusi Sekarang", "Execute Now")
                        };
                        let cta_col = if self.dry_run
                            || matches!(
                                modal.action,
                                DebloatAction::RestoreExisting | DebloatAction::Enable
                            ) {
                            c.accent_btn
                        } else {
                            c.danger_btn
                        };
                        if primary_button(ui, &c, cta_lbl, true, cta_col).clicked() {
                            confirmed = true;
                            keep_open = false;
                        }
                        if ui.button(tr(lang, "Batal", "Cancel")).clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if confirmed {
            self.trigger_execute_modal(modal);
        } else if keep_open {
            self.pending_modal = Some(modal);
        }
    }

    fn render_wireless_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        if !self.show_wireless_modal {
            self.mdns_auto_scanned = false;
            if self.qr_pairing_cancel.is_some() {
                self.stop_qr_pairing_session();
            }
            return;
        }
        if !self.mdns_auto_scanned && !self.mdns_scanning {
            self.trigger_discover_mdns();
        }
        if self.wireless_modal_tab == WirelessModalTab::QrCode
            && self.qr_pairing_cancel.is_none()
            && (self.qr_pairing_session.is_none()
                || matches!(
                    self.qr_pairing_phase,
                    QrPairingPhase::Connected { .. }
                        | QrPairingPhase::PairedNeedsPort { .. }
                        | QrPairingPhase::WaitingForScan
                ))
        {
            self.start_qr_pairing_session();
        }
        if self.wireless_modal_tab == WirelessModalTab::QrCode
            && matches!(
                self.qr_pairing_phase,
                QrPairingPhase::WaitingForScan
                    | QrPairingPhase::Pairing { .. }
                    | QrPairingPhase::Connecting { .. }
            )
        {
            ctx.request_repaint_after(Duration::from_millis(350));
        }

        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut do_connect = None;
        let mut do_pair = None;
        let mut do_rescan_mdns = false;
        let mut do_regen_qr = false;
        let mut do_usb_to_wifi: Option<String> = None;
        let busy = self.is_busy();

        let usb_connected_serial = self
            .devices
            .iter()
            .find(|d| d.state == crate::models::AdbConnectionState::Device && !d.is_wireless())
            .map(|d| (d.serial.clone(), d.display_name()));

        let pair_addr_err = if self.wireless_pair_addr.trim().is_empty() {
            None
        } else {
            validate_wireless_endpoint(&self.wireless_pair_addr, false).err()
        };
        let pair_code_err = if self.wireless_pair_code.trim().is_empty() {
            None
        } else {
            validate_pairing_code(&self.wireless_pair_code).err()
        };
        let conn_addr_err = if self.wireless_connect_addr.trim().is_empty() {
            None
        } else {
            validate_wireless_endpoint(&self.wireless_connect_addr, true).err()
        };

        egui::Window::new(tr(
            lang,
            "Wireless ADB (QR Code, Auto-Discovery & Wi-Fi)",
            "Wireless ADB (QR Code, Auto-Discovery & Wi-Fi)",
        ))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(570.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Hubungkan HP Android, Tablet, STB, atau Car Head Unit tanpa kabel USB pada jaringan Wi-Fi / Hotspot yang sama.",
                    "Connect Android Phones, Tablets, STBs, or Car Head Units wirelessly over the same Wi-Fi / Hotspot.",
                ))
                .size(12.0)
                .color(c.text_secondary),
            );
            ui.add_space(8.0);

            // Clean 2-Tab Switcher: QR Code (Instant) vs 6-Digit Code & Manual IP
            ui.horizontal(|ui| {
                let qr_active = self.wireless_modal_tab == WirelessModalTab::QrCode;
                let manual_active = self.wireless_modal_tab == WirelessModalTab::ManualAndMdns;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr(
                                lang,
                                "QR Code (Scan dari HP)",
                                "QR Code (Scan on Phone)",
                            ))
                            .size(12.0)
                            .strong()
                            .color(if qr_active { c.btn_on_solid } else { c.text }),
                        )
                        .fill(if qr_active { c.accent_btn } else { c.bg_card_alt })
                        .stroke(Stroke::new(
                            1.0,
                            if qr_active { c.accent_btn } else { c.border },
                        ))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    self.wireless_modal_tab = WirelessModalTab::QrCode;
                    if self.qr_pairing_cancel.is_none() {
                        do_regen_qr = true;
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr(
                                lang,
                                "Kode 6-Digit & IP Manual",
                                "6-Digit Code & Manual IP",
                            ))
                            .size(12.0)
                            .strong()
                            .color(if manual_active {
                                c.btn_on_solid
                            } else {
                                c.text
                            }),
                        )
                        .fill(if manual_active {
                            c.accent_btn
                        } else {
                            c.bg_card_alt
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if manual_active { c.accent_btn } else { c.border },
                        ))
                        .corner_radius(CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    self.wireless_modal_tab = WirelessModalTab::ManualAndMdns;
                    self.stop_qr_pairing_session();
                }
            });

            ui.add_space(9.0);

            match self.wireless_modal_tab {
                WirelessModalTab::QrCode => {
                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.green_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Left: Crisp pure-white-bordered QR Code canvas
                                ui.vertical(|ui| {
                                    if let Some(ref session) = self.qr_pairing_session {
                                        wireless_qr::paint_qr_code(ui, session, 206.0);
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(&session.service_name)
                                                .monospace()
                                                .size(9.5)
                                                .color(c.muted),
                                        );
                                    } else {
                                        ui.allocate_space(egui::vec2(206.0, 206.0));
                                    }
                                });

                                ui.add_space(12.0);

                                // Right: Live Status + Step-by-step Xiaomi/Android guide
                                ui.vertical(|ui| {
                                    let (st_col, st_bg, st_txt) = match &self.qr_pairing_phase {
                                        QrPairingPhase::WaitingForScan => (
                                            c.green,
                                            c.green_bg,
                                            tr(
                                                lang,
                                                "● Menunggu scan QR dari HP...",
                                                "● Waiting for QR scan on phone...",
                                            )
                                            .to_string(),
                                        ),
                                        QrPairingPhase::Pairing { addr } => (
                                            c.blue,
                                            c.blue_bg,
                                            format!(
                                                "{} ({addr})...",
                                                tr(lang, "● Memasangkan", "● Pairing")
                                            ),
                                        ),
                                        QrPairingPhase::Connecting { ip } => (
                                            c.blue,
                                            c.blue_bg,
                                            format!(
                                                "{} ({ip})...",
                                                tr(
                                                    lang,
                                                    "● Terpasang! Menghubungkan otomatis",
                                                    "● Paired! Auto-connecting"
                                                )
                                            ),
                                        ),
                                        QrPairingPhase::Connected { msg } => {
                                            (c.green, c.green_bg, format!("✓ {msg}"))
                                        }
                                        QrPairingPhase::PairedNeedsPort { msg, .. } => {
                                            (c.amber, c.amber_bg, format!("⚠ {msg}"))
                                        }
                                        QrPairingPhase::Failed(err) => {
                                            (c.red, c.red_bg, format!("× {err}"))
                                        }
                                    };
                                    badge(ui, &st_txt, st_col, st_bg);
                                    ui.add_space(8.0);

                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "Cara Scan (Android 11–16 / HyperOS):",
                                            "How to Scan (Android 11–16 / HyperOS):",
                                        ))
                                        .strong()
                                        .size(12.2)
                                        .color(c.text),
                                    );
                                    ui.add_space(4.0);
                                    for step in [
                                        tr(
                                            lang,
                                            "1. Pastikan Mac/PC & HP di Wi-Fi yang sama (matikan VPN).",
                                            "1. Keep PC & phone on the same Wi-Fi (disable VPN).",
                                        ),
                                        tr(
                                            lang,
                                            "2. Di HP: Opsi Pengembang → Wireless Debugging (Aktifkan).",
                                            "2. On phone: Developer Options → Wireless Debugging (ON).",
                                        ),
                                        tr(
                                            lang,
                                            "3. Ketuk 'Pair device with QR code' lalu scan QR di kiri.",
                                            "3. Tap 'Pair device with QR code' and scan the QR left.",
                                        ),
                                        tr(
                                            lang,
                                            "4. Tetap di layar Wireless Debugging — ColkeApp akan otomatis Pair & Connect!",
                                            "4. Stay on the Wireless Debugging screen — ColkeApp auto-pairs & connects!",
                                        ),
                                    ] {
                                        ui.label(
                                            RichText::new(step)
                                                .size(11.2)
                                                .color(c.text_secondary),
                                        );
                                        ui.add_space(2.0);
                                    }

                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .button(tr(lang, "Buat QR Baru", "New QR Code"))
                                            .clicked()
                                        {
                                            do_regen_qr = true;
                                        }
                                        if ui
                                            .button(tr(
                                                lang,
                                                "Pakai Kode 6-Digit →",
                                                "Use 6-Digit Code →",
                                            ))
                                            .clicked()
                                        {
                                            self.wireless_modal_tab =
                                                WirelessModalTab::ManualAndMdns;
                                            self.stop_qr_pairing_session();
                                        }
                                    });
                                });
                            });
                        });

                    ui.add_space(8.0);
                    // Xiaomi / HyperOS specific wireless troubleshooting tip box
                    Frame::new()
                        .fill(c.amber_bg)
                        .stroke(Stroke::new(1.0, c.amber_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Tip Xiaomi / HyperOS (13T, Redmi, POCO): Pastikan izin 'Local Network' macOS aktif, jangan keluar dari layar Wireless Debugging saat scan, dan aktifkan 'USB debugging (Security settings)'. Jika router memblokir mDNS/AP Isolation, pakai tab Kode 6-Digit atau tombol USB → Wi-Fi di bawah.",
                                    "Xiaomi / HyperOS Tip (13T, Redmi, POCO): Keep macOS Local Network permission allowed, stay on the Wireless Debugging screen during scan, and enable 'USB debugging (Security settings)'. If your router blocks mDNS/AP Isolation, use the 6-Digit Code tab or the USB → Wi-Fi button below.",
                                ))
                                .size(10.8)
                                .color(c.text_secondary),
                            );
                        });
                }

                WirelessModalTab::ManualAndMdns => {
                    // Auto-Discovery mDNS Panel
                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.green_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                status_dot(
                                    ui,
                                    if self.mdns_services.is_empty() {
                                        c.amber
                                    } else {
                                        c.green
                                    },
                                    4.0,
                                );
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Auto-Discovery Perangkat Wi-Fi (mDNS)",
                                        "Nearby Wi-Fi ADB Auto-Discovery (mDNS)",
                                    ))
                                    .strong()
                                    .size(12.3)
                                    .color(c.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add_enabled(
                                                !self.mdns_scanning,
                                                egui::Button::new(if self.mdns_scanning {
                                                    tr(lang, "Memindai...", "Scanning...")
                                                } else {
                                                    tr(lang, "Pindai Ulang Wi-Fi", "Scan Wi-Fi")
                                                }),
                                            )
                                            .clicked()
                                        {
                                            do_rescan_mdns = true;
                                        }
                                    },
                                );
                            });

                            if !self.mdns_services.is_empty() {
                                ui.add_space(6.0);
                                let services = self.mdns_services.clone();
                                for svc in services {
                                    Frame::new()
                                        .fill(c.bg_card)
                                        .stroke(Stroke::new(1.0, c.border))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                if svc.is_pairing {
                                                    badge(
                                                        ui,
                                                        tr(lang, "PASANGKAN", "PAIRING"),
                                                        c.amber,
                                                        c.amber_bg,
                                                    );
                                                } else {
                                                    badge(
                                                        ui,
                                                        tr(lang, "SIAP HUBUNG", "CONNECT"),
                                                        c.green,
                                                        c.green_bg,
                                                    );
                                                }
                                                ui.label(
                                                    RichText::new(&svc.addr)
                                                        .monospace()
                                                        .strong()
                                                        .size(11.8)
                                                        .color(c.text),
                                                );
                                                ui.label(
                                                    RichText::new(&svc.name)
                                                        .size(10.5)
                                                        .color(c.muted),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if svc.is_pairing {
                                                            if ui
                                                                .small_button(tr(
                                                                    lang,
                                                                    "Isi ke Pair",
                                                                    "Fill Pair",
                                                                ))
                                                                .clicked()
                                                            {
                                                                self.wireless_pair_addr =
                                                                    svc.addr.clone();
                                                            }
                                                        } else if primary_button(
                                                            ui,
                                                            &c,
                                                            tr(lang, "Hubungkan", "Connect"),
                                                            !busy,
                                                            c.accent_btn,
                                                        )
                                                        .clicked()
                                                        {
                                                            self.wireless_connect_addr =
                                                                svc.addr.clone();
                                                            do_connect = Some(svc.addr.clone());
                                                            close = true;
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            } else if let Some(note) = &self.mdns_last_note {
                                ui.add_space(4.0);
                                ui.label(RichText::new(note).size(11.0).color(c.muted));
                            }
                        });

                    ui.add_space(9.0);

                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Langkah A — Pairing Perangkat Baru (otomatis Connect setelah Pair)",
                                    "Step A — Pair New Device (auto-connects after pairing)",
                                ))
                                .strong()
                                .size(12.4)
                                .color(c.accent),
                            );
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Buka Wireless Debugging → Pair device with pairing code. Masukkan IP:Port (kiri) dan 6 digit Kode Pairing (kanan).",
                                    "Open Wireless Debugging → Pair device with pairing code. Enter IP:Port (left) and 6-digit Pairing Code (right).",
                                ))
                                .size(11.0)
                                .color(c.muted),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.wireless_pair_addr)
                                        .desired_width(235.0)
                                        .hint_text("192.168.1.25:37421"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.wireless_pair_code)
                                        .desired_width(130.0)
                                        .hint_text(tr(lang, "Kode 6 digit", "6-digit code")),
                                );
                                let ok = !busy
                                    && !self.wireless_pair_addr.trim().is_empty()
                                    && !self.wireless_pair_code.trim().is_empty()
                                    && pair_addr_err.is_none()
                                    && pair_code_err.is_none();
                                if primary_button(
                                    ui,
                                    &c,
                                    tr(lang, "Pasangkan", "Pair"),
                                    ok,
                                    c.accent_btn,
                                )
                                .clicked()
                                {
                                    do_pair = Some((
                                        self.wireless_pair_addr.clone(),
                                        self.wireless_pair_code.clone(),
                                    ));
                                }
                            });
                            if let Some(err) = pair_addr_err.or(pair_code_err) {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("⚠ {err}")).size(11.0).color(c.amber),
                                );
                            }
                        });

                    ui.add_space(9.0);

                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Langkah B — Connect (IP:Port layar utama Wireless Debugging atau IP Car HU / STB)",
                                    "Step B — Connect (main Wireless Debugging IP:Port or Car HU / STB IP)",
                                ))
                                .strong()
                                .size(12.4)
                                .color(c.green),
                            );
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Catat: Port di layar utama Wireless Debugging BERBEDA dari Port Pairing! Untuk Car HU/STB, cukup ketik IP (otomatis :5555).",
                                    "Note: The main Wireless Debugging port DIFFERS from the Pairing port! For Car HU/STB, typing just the IP defaults to :5555.",
                                ))
                                .size(10.8)
                                .color(c.muted),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.wireless_connect_addr)
                                        .desired_width(375.0)
                                        .hint_text(tr(
                                            lang,
                                            "192.168.1.25:41283 atau 192.168.43.88",
                                            "192.168.1.25:41283 or 192.168.43.88",
                                        )),
                                );
                                let ok = !busy
                                    && !self.wireless_connect_addr.trim().is_empty()
                                    && conn_addr_err.is_none();
                                if primary_button(
                                    ui,
                                    &c,
                                    tr(lang, "Hubungkan", "Connect"),
                                    ok,
                                    c.accent_btn,
                                )
                                .clicked()
                                {
                                    do_connect = Some(self.wireless_connect_addr.clone());
                                    close = true;
                                }
                            });
                            if let Some(err) = conn_addr_err {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("⚠ {err}")).size(11.0).color(c.amber),
                                );
                            }
                        });
                }
            }

            // Bonus 1-Click USB -> Wi-Fi (adb tcpip 5555) bar whenever a USB device is plugged in!
            if let Some((usb_serial, usb_label)) = usb_connected_serial {
                ui.add_space(9.0);
                Frame::new()
                    .fill(c.blue_bg)
                    .stroke(Stroke::new(1.0, c.border_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Pindah Cepat USB → Wi-Fi (Anti Gagal mDNS)",
                                        "Quick USB → Wi-Fi Switch (Bypasses mDNS)",
                                    ))
                                    .strong()
                                    .size(11.8)
                                    .color(c.blue),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{usb_label} — {}",
                                        tr(
                                            lang,
                                            "aktifkan tcpip 5555 & hubungkan via IP Wi-Fi otomatis.",
                                            "enables tcpip 5555 & connects over Wi-Fi IP automatically."
                                        )
                                    ))
                                    .size(10.6)
                                    .color(c.text_secondary),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if primary_button(
                                    ui,
                                    &c,
                                    tr(lang, "USB → Wi-Fi (5555)", "USB → Wi-Fi (5555)"),
                                    !busy,
                                    c.blue,
                                )
                                .clicked()
                                {
                                    do_usb_to_wifi = Some(usb_serial);
                                    close = true;
                                }
                            });
                        });
                    });
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

        if do_regen_qr {
            self.start_qr_pairing_session();
        }
        if do_rescan_mdns {
            self.trigger_discover_mdns();
        }
        if let Some((addr, code)) = do_pair {
            self.trigger_wireless_pair(addr, code);
        }
        if let Some(addr) = do_connect {
            self.trigger_wireless_connect(addr);
        }
        if let Some(serial) = do_usb_to_wifi {
            self.trigger_enable_wifi_from_usb(serial);
        }
        if close {
            self.show_wireless_modal = false;
            self.stop_qr_pairing_session();
        }
    }

    fn render_smart_clean_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        if !self.show_smart_clean_modal {
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut run_now = false;
        let mut open_kpi = false;
        let busy = self.is_busy();
        let recommended = self.recommended_smart_clean_preset();
        let last_rep = self.smart_clean_last_report.clone();

        egui::Window::new(tr(
            lang,
            "1-Click Smart Clean & Boost",
            "1-Click Smart Clean & Boost",
        ))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(540.0)
        .show(ctx, |ui| {
            if let Some(rep) = last_rep {
                let debloat_ok = rep.debloat_results.iter().filter(|r| r.success).count();
                let debloat_bytes: u64 = rep
                    .debloat_results
                    .iter()
                    .filter(|r| r.success)
                    .map(|r| r.size_bytes)
                    .sum();
                let total_freed = debloat_bytes.saturating_add(rep.cache_freed_bytes);

                ui.horizontal(|ui| {
                    tool_icon(ui, ToolIconKind::Trophy, 34.0, c.green, c.green_bg, true);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if rep.dry_run {
                                    tr(lang, "Simulasi Smart Clean Selesai", "Smart Clean Dry Run Done")
                                } else {
                                    tr(lang, "Anda Menang Banyak!! Smart Clean Selesai", "You Won Big!! Smart Clean Complete")
                                })
                                .size(15.5)
                                .strong(),
                            );
                            badge(
                                ui,
                                if rep.dry_run {
                                    "DRY RUN"
                                } else {
                                    tr(lang, "SELESAI", "DONE")
                                },
                                c.green,
                                c.green_bg,
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} • {:.1}s",
                                rep.device_title,
                                rep.duration_ms as f64 / 1000.0
                            ))
                            .size(11.5)
                            .color(c.muted),
                        );
                    });
                });

                ui.add_space(10.0);
                ui.columns(3, |cols| {
                    kpi_card(
                        &mut cols[0],
                        &c,
                        tr(lang, "BLOAT DIBERSIHKAN", "BLOAT CLEANED"),
                        &format!("{debloat_ok} pkg"),
                        &format!("~{}", format_bytes(debloat_bytes)),
                        c.green,
                    );
                    kpi_card(
                        &mut cols[1],
                        &c,
                        tr(lang, "TOTAL RUANG BEBAS", "SPACE RECLAIMED"),
                        &format!("+{}", format_bytes(total_freed)),
                        tr(lang, "Debloat + Trim Cache", "Debloat + Cache Trim"),
                        c.blue,
                    );
                    kpi_card(
                        &mut cols[2],
                        &c,
                        tr(lang, "RAM DILEPAS", "RAM FREED"),
                        &format!("+{}", format_bytes(rep.ram_freed_kb.saturating_mul(1024))),
                        if rep.anim_applied {
                            tr(lang, "Animasi 0.5x ✓", "0.5x Animation ✓")
                        } else {
                            tr(lang, "Optimasi Latar ✓", "Background Boost ✓")
                        },
                        c.amber,
                    );
                });

                ui.add_space(8.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        for note in &rep.step_notes {
                            ui.label(RichText::new(format!("✓  {note}")).size(11.8).color(c.text));
                        }
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(tr(lang, "Jalankan Ulang", "Run Again"))
                        .clicked()
                    {
                        self.smart_clean_last_report = None;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(
                            ui,
                            &c,
                            tr(lang, "Lihat Dashboard KPI ->", "Open Victory KPI ->"),
                            true,
                            c.green,
                        )
                        .clicked()
                        {
                            open_kpi = true;
                            close = true;
                        }
                        if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                            close = true;
                        }
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    tool_icon(ui, ToolIconKind::Bolt, 34.0, c.green, c.green_bg, true);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Sapu Bersih & Percepat Perangkat dalam 1 Klik Aman",
                                "Safe 1-Click Cleanup & Performance Boost",
                            ))
                            .size(14.8)
                            .strong(),
                        );
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "100% Non-Root, Bootloop Guard aktif, Auto-Backup APK otomatis & bisa di-restore 1 klik kapan saja.",
                                "100% Non-Root, Bootloop Guard ON, automatic APK backup & instant 1-click restore.",
                            ))
                            .size(11.4)
                            .color(c.text_secondary),
                        );
                    });
                });

                ui.add_space(10.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        let debloat_lbl = if let Some((ref pname, ref pkgs, bytes)) = recommended {
                            format!(
                                "{} — {} ({} {} • ~{})",
                                tr(lang, "1. Debloat Preset Aman", "1. Safe Preset Debloat"),
                                pname,
                                pkgs.len(),
                                tr(lang, "paket", "packages"),
                                format_bytes(bytes)
                            )
                        } else {
                            tr(
                                lang,
                                "1. Debloat Preset Aman (perangkat sudah bersih dari bloat preset!)",
                                "1. Safe Preset Debloat (device already clean of preset bloat!)",
                            )
                            .to_string()
                        };
                        ui.checkbox(&mut self.smart_clean_cfg.run_debloat, debloat_lbl);
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.smart_clean_cfg.run_trim_cache,
                            tr(
                                lang,
                                "2. Bersihkan Cache Sistem (pm trim-caches — aman, tidak hapus login)",
                                "2. Purge System App Caches (pm trim-caches — safe, preserves logins)",
                            ),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.smart_clean_cfg.run_ram_boost,
                            tr(
                                lang,
                                "3. Optimasi RAM Latar Belakang (am kill-all)",
                                "3. Optimize Background RAM (am kill-all)",
                            ),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.smart_clean_cfg.run_anim_boost,
                            tr(
                                lang,
                                "4. Quick Boost Animasi UI ke 0.5x Snappy (layar terasa 2× lebih responsif)",
                                "4. Quick Boost UI Animation Scale to 0.5x Snappy (2× snappier feel)",
                            ),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.smart_clean_cfg.run_private_dns,
                            tr(
                                lang,
                                "5. (Opsional) Aktifkan Private DNS AdGuard (blokir iklan in-app tanpa VPN)",
                                "5. (Optional) Enable AdGuard Private DNS (block in-app ads without VPN)",
                            ),
                        );
                    });

                ui.add_space(8.0);
                ui.checkbox(
                    &mut self.dry_run,
                    tr(
                        lang,
                        "Jalankan sebagai Simulasi (Dry Run — tanpa mengubah perangkat)",
                        "Run as Simulation (Dry Run — no device changes)",
                    ),
                );

                let any_selected = self.smart_clean_cfg.run_debloat
                    || self.smart_clean_cfg.run_trim_cache
                    || self.smart_clean_cfg.run_ram_boost
                    || self.smart_clean_cfg.run_anim_boost
                    || self.smart_clean_cfg.run_private_dns;

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(
                            ui,
                            &c,
                            if self.dry_run {
                                tr(lang, "Mulai Simulasi Smart Clean", "Start Dry Run Smart Clean")
                            } else {
                                tr(lang, "Mulai Smart Clean Sekarang", "Start Smart Clean Now")
                            },
                            !busy && any_selected,
                            c.green,
                        )
                        .clicked()
                        {
                            run_now = true;
                        }
                        if ui.button(tr(lang, "Batal", "Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
        });

        if run_now {
            self.trigger_smart_clean();
        }
        if open_kpi {
            self.kpi_scope = KpiScope::ActiveDevice;
            self.show_kpi_modal = true;
        }
        if close {
            self.show_smart_clean_modal = false;
            self.smart_clean_last_report = None;
        }
    }

    fn render_completion_summary_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        let Some(summary) = self.completion_summary.clone() else {
            return;
        };
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut go_history = false;
        let mut open_kpi = false;
        let mut copied = false;

        egui::Window::new(if !summary.dry_run && summary.succeeded > 0 {
            tr(
                lang,
                "Anda Menang Banyak!! Debloat Selesai",
                "You Won Big!! Debloat Complete",
            )
        } else {
            tr(lang, "Ringkasan Debloat Selesai", "Debloat Complete")
        })
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                brand_emblem(ui, &c, 30.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&summary.device_title).size(16.0).strong());
                    ui.label(
                        RichText::new(format!("{} • {}", summary.os_display, summary.preset_name))
                            .size(11.5)
                            .color(c.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if summary.dry_run {
                        badge(ui, "DRY RUN", c.accent, c.blue_bg);
                    } else if summary.failed == 0 {
                        badge(
                            ui,
                            tr(lang, "100% SUKSES", "100% SUCCESS"),
                            c.green,
                            c.green_bg,
                        );
                    } else {
                        badge(
                            ui,
                            &format!("{} {}", summary.failed, tr(lang, "GAGAL", "FAILED")),
                            c.amber,
                            c.amber_bg,
                        );
                    }
                });
            });

            ui.add_space(10.0);
            let freed_text = if summary.bytes_freed > 0 {
                format!("~{}", format_bytes(summary.bytes_freed))
            } else {
                "—".to_string()
            };
            ui.columns(4, |cols| {
                kpi_card(
                    &mut cols[0],
                    &c,
                    tr(lang, "BERHASIL", "SUCCEEDED"),
                    &format!("{}/{}", summary.succeeded, summary.total),
                    tr(lang, "Paket diproses", "Packages processed"),
                    c.green,
                );
                kpi_card(
                    &mut cols[1],
                    &c,
                    tr(lang, "ESTIMASI RUANG", "EST. SPACE"),
                    &freed_text,
                    tr(
                        lang,
                        "Ukuran paket dibersihkan",
                        "Cleaned package footprint",
                    ),
                    c.amber,
                );
                kpi_card(
                    &mut cols[2],
                    &c,
                    "BACKUP APK",
                    &format!("{}", summary.backed_up_apks),
                    tr(lang, "Siap 1-click restore", "1-click restorable"),
                    c.accent,
                );
                kpi_card(
                    &mut cols[3],
                    &c,
                    tr(lang, "DURASI", "DURATION"),
                    &format!("{:.1}s", summary.duration_ms as f64 / 1000.0),
                    tr(lang, "Tersimpan di History", "Saved to History"),
                    c.blue,
                );
            });

            if !summary.packages.is_empty() {
                ui.add_space(8.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for p in &summary.packages {
                                ui.label(
                                    RichText::new(format!("✓  {p}"))
                                        .size(11.5)
                                        .color(c.text_secondary),
                                );
                            }
                        });
                    });
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .button(tr(lang, "Copy Ringkasan (Share)", "Copy Summary (Share)"))
                    .clicked()
                {
                    ctx.copy_text(summary.share_text(lang));
                    copied = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Lihat Total KPI ->", "View Total KPI ->"),
                        true,
                        c.green,
                    )
                    .clicked()
                    {
                        open_kpi = true;
                        close = true;
                    }
                    if ui
                        .button(tr(lang, "Lihat History ->", "View History ->"))
                        .clicked()
                    {
                        go_history = true;
                        close = true;
                    }
                    if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

        if copied {
            self.toast = Some((
                tr(
                    lang,
                    "Ringkasan disalin ke clipboard (siap share)!",
                    "Summary copied to clipboard!",
                )
                .into(),
                c.green,
            ));
        }
        if open_kpi {
            self.kpi_scope = KpiScope::ActiveDevice;
            self.show_kpi_modal = true;
        }
        if go_history {
            self.active_tab = ActiveTab::History;
        }
        if close {
            self.completion_summary = None;
        }
    }

    fn render_usb_guide_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        if !self.show_usb_guide_modal {
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut open_wireless = false;

        egui::Window::new(tr(
            lang,
            "Panduan Aktifkan USB Debugging per Brand",
            "USB Debugging Setup Guide by Brand",
        ))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(580.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Pilih merek HP Android Anda untuk melihat langkah cepat mengaktifkan Developer Options & USB Debugging.",
                    "Select your Android brand below for step-by-step Developer Options & USB Debugging instructions.",
                ))
                .size(12.0)
                .color(c.text_secondary),
            );
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                for b in [
                    UsbGuideBrand::CarHeadUnit,
                    UsbGuideBrand::Xiaomi,
                    UsbGuideBrand::Samsung,
                    UsbGuideBrand::OppoRealme,
                    UsbGuideBrand::VivoIqoo,
                    UsbGuideBrand::InfinixTecno,
                    UsbGuideBrand::PixelStock,
                ] {
                    ui.selectable_value(&mut self.usb_guide_brand, b, b.label());
                }
            });
            ui.add_space(8.0);

            let (steps_id, steps_en, note_id, note_en): (
                &[&str],
                &[&str],
                &str,
                &str,
            ) = match self.usb_guide_brand {
                UsbGuideBrand::Xiaomi => (
                    &[
                        "1. Buka Pengaturan (Settings) → Tentang Ponsel (About Phone).",
                        "2. Ketuk 'Versi OS' (HyperOS / MIUI Version) 7 kali hingga muncul 'Anda sekarang pengembang'.",
                        "3. Kembali ke Pengaturan → Setelan Tambahan (Additional Settings) → Opsi Pengembang.",
                        "4. Aktifkan 'USB Debugging' (tunggu hitung mundur peringatan lalu tekan OK).",
                        "5. Colok kabel USB data → ubah mode USB ke 'Transfer File / Android Auto' → tekan 'Allow' pada pop-up RSA di layar HP.",
                    ],
                    &[
                        "1. Open Settings → About Phone.",
                        "2. Tap 'OS Version' (HyperOS / MIUI Version) 7 times until Developer Options is enabled.",
                        "3. Go to Settings → Additional Settings → Developer Options.",
                        "4. Turn ON 'USB Debugging' (accept the countdown warning prompt).",
                        "5. Plug in a USB data cable → choose 'File Transfer' → tap 'Allow' on the RSA prompt.",
                    ],
                    "Tips Xiaomi: Tidak perlu login Mi Account untuk debloat standar (`pm uninstall --user 0`). Jika ingin install APK via ADB/restore 3rd-party, aktifkan juga 'Install via USB'.",
                    "Xiaomi tip: Standard debloating (`pm uninstall --user 0`) works without signing into a Mi Account. Enable 'Install via USB' if you want 1-click 3rd-party APK restore.",
                ),
                UsbGuideBrand::Samsung => (
                    &[
                        "1. Buka Settings → About Phone → Software Information.",
                        "2. Ketuk 'Build Number' 7 kali lalu masukkan PIN/pola layar.",
                        "3. Kembali ke Settings paling bawah → Developer Options.",
                        "4. Aktifkan 'USB Debugging' lalu tekan OK.",
                        "5. Colok USB ke komputer → tekan 'Allow' pada pop-up 'Allow USB debugging?'.",
                    ],
                    &[
                        "1. Open Settings → About Phone → Software Information.",
                        "2. Tap 'Build Number' 7 times and enter your lock screen PIN.",
                        "3. Return to the bottom of Settings → Developer Options.",
                        "4. Toggle 'USB Debugging' ON and confirm.",
                        "5. Connect via USB → tap 'Allow' on the 'Allow USB debugging?' prompt.",
                    ],
                    "Tips Windows: Jika HP Samsung belum muncul di Windows, pasang Samsung Android USB Driver resmi.",
                    "Windows tip: If your Galaxy phone is not detected on Windows, install the official Samsung Android USB Driver.",
                ),
                UsbGuideBrand::OppoRealme => (
                    &[
                        "1. Buka Pengaturan → Tentang Perangkat (About Device) → Versi (Version).",
                        "2. Ketuk 'Nomor Kompilasi' (Build Number) 7 kali.",
                        "3. Kembali ke Pengaturan → Pengaturan Sistem (System Settings) → Opsi Pengembang.",
                        "4. Aktifkan 'USB Debugging' dan (opsional) 'Nonaktifkan Pemantauan Izin' jika ada.",
                        "5. Colok USB → pilih 'Transfer File' → tekan 'Izinkan' pada pop-up RSA.",
                    ],
                    &[
                        "1. Open Settings → About Device → Version.",
                        "2. Tap 'Build Number' 7 times.",
                        "3. Go to Settings → System Settings → Developer Options.",
                        "4. Enable 'USB Debugging' (and optionally 'Disable Permission Monitoring').",
                        "5. Connect USB → select 'Transfer Files' → tap 'Allow' on the phone prompt.",
                    ],
                    "Tips ColorOS/Realme UI: Selalu pilih mode USB 'Transfer File' bukan 'Charge Only'.",
                    "ColorOS/Realme tip: Make sure the USB connection mode is set to 'Transfer Files', not 'Charge Only'.",
                ),
                UsbGuideBrand::VivoIqoo => (
                    &[
                        "1. Buka Pengaturan → Tentang Ponsel → Informasi Perangkat Lunak.",
                        "2. Ketuk 'Nomor Versi / Build Number' 7 kali.",
                        "3. Kembali ke Pengaturan → Sistem → Opsi Pengembang.",
                        "4. Aktifkan 'USB Debugging' dan 'USB Debugging (Pengaturan Keamanan)' bila tersedia.",
                        "5. Colok kabel USB → ubah ke mode 'Transfer File' → setujui izin di layar HP.",
                    ],
                    &[
                        "1. Open Settings → About Phone → Software Information.",
                        "2. Tap 'Software Version / Build Number' 7 times.",
                        "3. Go to Settings → System → Developer Options.",
                        "4. Turn ON 'USB Debugging' (and 'USB Debugging Security Settings' if shown).",
                        "5. Connect USB → choose 'File Transfer' → approve RSA authorization.",
                    ],
                    "Tips Vivo/iQOO: Jika pop-up RSA tidak muncul, matikan lalu nyalakan ulang sakelar USB Debugging.",
                    "Vivo/iQOO tip: If the RSA dialog does not appear, toggle USB Debugging off and back on.",
                ),
                UsbGuideBrand::InfinixTecno => (
                    &[
                        "1. Buka Pengaturan → Ponsel Saya (My Phone).",
                        "2. Ketuk 'Nomor Bentukan / Build Number' 7 kali hingga aktif.",
                        "3. Kembali ke Pengaturan → Sistem (System) → Opsi Pengembang.",
                        "4. Aktifkan 'USB Debugging'.",
                        "5. Colok kabel USB data → pilih 'Transfer File' → tekan 'Izinkan' di layar HP.",
                    ],
                    &[
                        "1. Open Settings → My Phone.",
                        "2. Tap 'Build Number' 7 times.",
                        "3. Return to Settings → System → Developer Options.",
                        "4. Enable 'USB Debugging'.",
                        "5. Connect USB data cable → choose 'File Transfer' → tap 'Allow'.",
                    ],
                    "Tips Infinix/Tecno/Itel: Gunakan kabel USB yang mendukung transfer data (bukan kabel charger saja), lalu pilih preset Transsion Safe Clean di ColkeApp!",
                    "Transsion tip: Use a data-capable USB cable (not charge-only), then pick the Transsion Safe Clean preset in ColkeApp!",
                ),
                UsbGuideBrand::CarHeadUnit => (
                    &[
                        "1. Di Head Unit (Android 14 / Pioneer / FYT / TS10): Settings → About Device → ketuk Build Number 7x (atau buka Factory Settings: 8888 / 3368 / 123456).",
                        "2. Aktifkan 'USB Debugging' dan 'Wireless Debugging' (atau 'ADB over Network').",
                        "3. Cara termudah di mobil: sambungkan laptop & Head Unit ke Hotspot HP yang sama → klik tombol Wi-Fi ADB di ColkeApp (Pair Android 14 atau IP:5555).",
                        "4. Bila memakai kabel USB ganda: colok port USB OTG/CarPlay (4-pin) & ubah USB Mode ke 'Device' di Factory Settings.",
                        "5. Setujui pop-up RSA di layar 9\"/10\" Head Unit. CarPlay, Android Auto, Radio FM, Bluetooth & tombol kemudi dikunci aman!",
                    ],
                    &[
                        "1. On Head Unit (Android 14 / Pioneer / FYT / TS10): Settings → About Device → tap Build Number 7 times (or Factory Settings: 8888 / 3368 / 123456).",
                        "2. Enable 'USB Debugging' and 'Wireless Debugging' (or 'ADB over Network').",
                        "3. Easiest in-car method: connect laptop & Head Unit to the same phone hotspot → use ColkeApp Wi-Fi ADB (Android 14 Pair or IP:5555).",
                        "4. If using dual-USB cable: plug into the OTG/CarPlay USB port (4-pin) & switch USB Mode to 'Device' in Factory Settings.",
                        "5. Approve the RSA dialog on the 9\"/10\" Head Unit display. CarPlay, Android Auto, FM Radio, Bluetooth & SWC are hard-protected!",
                    ],
                    "Tips Car Head Unit: Setelah selesai debloat via kabel USB, kembalikan 'USB Mode' ke 'Host' agar flashdisk & USB CarPlay berfungsi normal.",
                    "Car Head Unit tip: After USB debloating, switch 'USB Mode' back to 'Host' so USB drives & wired CarPlay work normally.",
                ),
                UsbGuideBrand::PixelStock => (
                    &[
                        "1. Buka Settings → About Phone.",
                        "2. Ketuk 'Build Number' 7 kali lalu konfirmasi PIN.",
                        "3. Buka Settings → System → Developer Options.",
                        "4. Aktifkan 'USB Debugging'.",
                        "5. Colok USB → tekan 'Allow' pada dialog 'Allow USB debugging?'.",
                    ],
                    &[
                        "1. Open Settings → About Phone.",
                        "2. Tap 'Build Number' 7 times and enter your PIN.",
                        "3. Go to Settings → System → Developer Options.",
                        "4. Toggle 'USB Debugging' ON.",
                        "5. Connect via USB → tap 'Allow' on the prompt.",
                    ],
                    "Tips Android 11+: Tidak punya kabel USB data? Gunakan fitur Wi-Fi ADB (Wireless Debugging) bawaan ColkeApp!",
                    "Android 11+ tip: Don't have a USB data cable handy? Use ColkeApp's built-in Wi-Fi ADB (Wireless Debugging)!",
                ),
            };

            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    let steps = if lang == Language::Id {
                        steps_id
                    } else {
                        steps_en
                    };
                    for s in steps {
                        ui.label(RichText::new(*s).size(12.5).color(c.text));
                        ui.add_space(4.0);
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(lang, note_id, note_en))
                            .size(11.5)
                            .color(c.amber),
                    );
                });

            ui.add_space(8.0);
            Frame::new()
                .fill(c.blue_bg)
                .stroke(Stroke::new(1.0, c.accent))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Pengguna Windows: Jika HP belum terdeteksi di Device Manager, pasang OEM USB Driver resmi.",
                                "Windows Users: If your phone does not appear in Device Manager, install the official OEM USB Driver.",
                            ))
                            .size(11.5)
                            .color(c.text_secondary),
                        );
                        ui.hyperlink_to(
                            RichText::new("Google OEM USB Drivers →")
                                .size(11.5)
                                .color(c.accent)
                                .strong(),
                            "https://developer.android.com/studio/run/oem-usb",
                        );
                    });
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .button(tr(
                        lang,
                        "Pakai Wi-Fi ADB (Tanpa Kabel)",
                        "Use Wi-Fi ADB (No Cable)",
                    ))
                    .clicked()
                {
                    open_wireless = true;
                    close = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Mengerti, Tutup", "Got It, Close"),
                        true,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
        });

        if close {
            self.show_usb_guide_modal = false;
        }
        if open_wireless {
            self.show_wireless_modal = true;
        }
    }

    fn render_media_confirmation_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        let Some(modal) = self.pending_media_modal.take() else {
            return;
        };
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut keep_open = true;
        let mut confirmed = false;
        let total_bytes: u64 = modal.files.iter().map(|f| f.size_bytes).sum();

        let title = if !modal.delete_from_phone {
            tr(
                lang,
                "Konfirmasi Backup Media ke PC",
                "Confirm Media Backup to PC",
            )
        } else if modal.backup_to_pc {
            tr(
                lang,
                "Konfirmasi Backup & Hapus Media",
                "Confirm Backup & Delete Media",
            )
        } else {
            tr(
                lang,
                "Konfirmasi Hapus Permanen Media",
                "Confirm Permanent Media Delete",
            )
        };

        egui::Window::new(title)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(540.0)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if self.dry_run {
                        badge(ui, "DRY RUN", c.accent, c.blue_bg);
                    }
                    if modal.backup_to_pc {
                        badge(
                            ui,
                            tr(lang, "Backup ke PC: AKTIF", "Backup to PC: ON"),
                            c.green,
                            c.green_bg,
                        );
                    } else if modal.delete_from_phone {
                        badge(
                            ui,
                            tr(lang, "TANPA BACKUP (PERMANEN)", "NO BACKUP (PERMANENT)"),
                            c.red,
                            c.red_bg,
                        );
                    }
                    badge(
                        ui,
                        &format!("{} file • ~{}", modal.files.len(), format_bytes(total_bytes)),
                        c.amber,
                        c.amber_bg,
                    );
                });
                ui.add_space(8.0);

                if modal.delete_from_phone && !modal.backup_to_pc {
                    Frame::new()
                        .fill(c.red_bg)
                        .stroke(Stroke::new(1.0, c.red_border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "PERINGATAN: Foto/video yang dihapus tanpa backup ke PC tidak dapat dikembalikan lewat ADB.",
                                    "WARNING: Deleting photos/videos without PC backup is permanent and cannot be undone via ADB.",
                                ))
                                .strong()
                                .size(12.0)
                                .color(c.red),
                            );
                        });
                    ui.add_space(8.0);
                }

                let media_list_h = (ctx.content_rect().height() * 0.34).clamp(110.0, 210.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("confirm_media_list_scroll")
                            .max_height(media_list_h)
                            .show(ui, |ui| {
                            for f in &modal.files {
                                ui.horizontal(|ui| {
                                    status_dot(ui, c.amber, 2.5);
                                    ui.label(RichText::new(&f.file_name).strong().size(12.0));
                                    ui.label(
                                        RichText::new(format!(
                                            "({}) — {}",
                                            format_bytes(f.size_bytes),
                                            f.folder_display
                                        ))
                                        .size(11.0)
                                        .color(c.muted),
                                    );
                                });
                            }
                        });
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cta_lbl = if self.dry_run {
                            tr(lang, "Jalankan Simulasi", "Run Simulation")
                        } else if !modal.delete_from_phone {
                            tr(lang, "Mulai Backup ke PC", "Start PC Backup")
                        } else if modal.backup_to_pc {
                            tr(lang, "Backup & Hapus Sekarang", "Backup & Delete Now")
                        } else {
                            tr(lang, "Hapus Permanen", "Delete Permanently")
                        };
                        let cta_col = if self.dry_run || !modal.delete_from_phone {
                            c.accent_btn
                        } else {
                            c.danger_btn
                        };
                        if primary_button(ui, &c, cta_lbl, true, cta_col).clicked() {
                            confirmed = true;
                            keep_open = false;
                        }
                        if ui.button(tr(lang, "Batal", "Cancel")).clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if confirmed {
            self.trigger_process_media(modal);
        } else if keep_open {
            self.pending_media_modal = Some(modal);
        }
    }

    pub fn is_disclaimer_accepted(&self) -> bool {
        self.settings.is_disclaimer_accepted()
    }

    fn has_other_modal_open(&self) -> bool {
        !self.is_disclaimer_accepted()
            || self.show_disclaimer_modal
            || self.pending_modal.is_some()
            || self.pending_media_modal.is_some()
            || self.completion_summary.is_some()
            || self.show_kpi_modal
            || self.show_wireless_modal
            || self.show_usb_guide_modal
            || self.show_bug_report_modal
            || self.show_scrcpy_modal
            || self.show_smart_clean_modal
    }

    fn render_disclaimer_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        let mandatory = !self.is_disclaimer_accepted();
        if !mandatory && !self.show_disclaimer_modal {
            return;
        }

        let c = self.colors();
        let lang = self.settings.language;

        if mandatory {
            self.render_backdrop_alpha(
                ctx,
                backdrop_id,
                if self.settings.dark_mode { 225 } else { 185 },
            );
        } else {
            self.render_backdrop(ctx, backdrop_id);
        }

        let mut accept_now = false;
        let mut quit_app = false;
        let mut close_review = false;
        let mut toggle_lang = false;

        let win_title = tr(
            lang,
            "Disclaimer & Persetujuan Penggunaan — ColkeApp",
            "Disclaimer & User Risk Agreement — ColkeApp",
        );

        egui::Window::new(win_title)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(600.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    brand_emblem(ui, &c, 40.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Pernyataan Risiko & Tanggung Jawab",
                                    "Risk Notice & Liability Disclaimer",
                                ))
                                .size(16.0)
                                .strong(),
                            );
                            if mandatory {
                                badge(
                                    ui,
                                    tr(lang, "WAJIB DISETUJUI", "ACTION REQUIRED"),
                                    c.amber,
                                    c.amber_bg,
                                );
                            } else {
                                badge(
                                    ui,
                                    tr(lang, "DISETUJUI", "ACCEPTED"),
                                    c.green,
                                    c.green_bg,
                                );
                            }
                        });
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Harap baca dengan saksama sebelum menggunakan ColkeApp.",
                                "Please read carefully before using ColkeApp.",
                            ))
                            .size(11.5)
                            .color(c.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(if matches!(lang, Language::Id) {
                                "EN"
                            } else {
                                "ID"
                            })
                            .on_hover_text(tr(
                                lang,
                                "Switch to English",
                                "Ganti ke Bahasa Indonesia",
                            ))
                            .clicked()
                        {
                            toggle_lang = true;
                        }
                    });
                });

                ui.add_space(10.0);

                Frame::new()
                    .fill(c.amber_bg)
                    .stroke(Stroke::new(1.0, c.amber_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "1. Pemahaman Risiko Teknis",
                                "1. Full Technical Risk Awareness",
                            ))
                            .size(12.5)
                            .strong()
                            .color(c.amber),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Proses debloat, penonaktifan/penghapusan paket bawaan, optimasi sistem, maupun fitur lanjutan (ADB, Wi-Fi Debugging, atau Flashing STB) pada perangkat Android memiliki risiko teknis — termasuk aplikasi gagal berjalan, perubahan fitur sistem, error, kehilangan data, hingga gangguan booting (bootloop) pada kondisi atau ROM tertentu.",
                                "Debloating, disabling/uninstalling preinstalled packages, system optimization, and advanced tools (ADB, Wi-Fi Debugging, or STB Flashing) carry inherent technical risks — including app malfunctions, altered system behavior, unexpected errors, data loss, or boot issues (bootloop) on certain ROMs or configurations.",
                            ))
                            .size(12.0)
                            .color(c.text),
                        );
                    });

                ui.add_space(8.0);

                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "2. Pelepasan Tanggung Jawab Pembuat",
                                "2. Developer Liability Disclaimer",
                            ))
                            .size(12.5)
                            .strong()
                            .color(c.text),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Walaupun ColkeApp sudah dicoba dan diuji oleh pembuat pada berbagai perangkat, tidak menutup kemungkinan tetap dapat terjadi error, bug, atau ketidaksesuaian OEM/ROM. Selaku pembuat, kami TIDAK bertanggung jawab atas segala risiko, error, kehilangan data, atau kerusakan perangkat yang mungkin timbul. Seluruh penggunaan aplikasi dilakukan atas keputusan dan tanggung jawab penuh pengguna sendiri.",
                                "Although ColkeApp has been tested by the developer across multiple devices, errors, bugs, or OEM/ROM incompatibilities may still occur. As the developer, we are NOT responsible or liable for any risk, error, data loss, or device damage arising from using this software. All actions are performed strictly at your own discretion and responsibility.",
                            ))
                            .size(12.0)
                            .color(c.text_secondary),
                        );

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "3. Telemetri Diagnostik Pengembangan",
                                "3. Development Diagnostic Telemetry",
                            ))
                            .size(12.5)
                            .strong()
                            .color(c.text),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "ColkeApp mengirimkan data telemetri diagnostik perangkat, hasil pembersihan, serta laporan error/crash ke server Metri (metri.reatoz.com) untuk membantu pengembang melacak masalah dan meningkatkan kualitas aplikasi secara berkelanjutan.",
                                "ColkeApp sends device diagnostics, cleanup summaries, and error/crash telemetry to Metri (metri.reatoz.com) to help the developer investigate issues and continuously improve compatibility and stability.",
                            ))
                            .size(12.0)
                            .color(c.text_secondary),
                        );
                    });

                ui.add_space(10.0);

                if mandatory {
                    Frame::new()
                        .fill(if self.disclaimer_checkbox_checked {
                            c.green_bg
                        } else {
                            c.bg_card_alt
                        })
                        .stroke(Stroke::new(
                            1.2,
                            if self.disclaimer_checkbox_checked {
                                c.green
                            } else {
                                c.amber_border
                            },
                        ))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.checkbox(
                                &mut self.disclaimer_checkbox_checked,
                                RichText::new(tr(
                                    lang,
                                    "Saya memahami segala risiko di atas dan menyetujui bahwa pembuat/pengembang tidak bertanggung jawab atas segala error atau kerusakan yang mungkin terjadi, meskipun aplikasi ini telah dicoba dan diuji sebelumnya.",
                                    "I understand all risks above and agree that the developer is not responsible for any errors, data loss, or device damage that may occur, even though the app has been tested beforehand.",
                                ))
                                .size(12.0)
                                .strong(),
                            );
                        });
                } else {
                    let accepted_text = if self.settings.disclaimer_accepted_epoch > 0 {
                        chrono::DateTime::from_timestamp(
                            self.settings.disclaimer_accepted_epoch,
                            0,
                        )
                        .map(|dt| {
                            dt.with_timezone(&Local)
                                .format("%d %b %Y %H:%M")
                                .to_string()
                        })
                        .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    Frame::new()
                        .fill(c.green_bg)
                        .stroke(Stroke::new(1.0, c.green))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            let msg = if accepted_text.is_empty() {
                                tr(
                                    lang,
                                    "Anda telah menyetujui Disclaimer & Persetujuan Penggunaan ColkeApp.",
                                    "You have accepted the ColkeApp Disclaimer & Risk Agreement.",
                                )
                                .to_string()
                            } else {
                                format!(
                                    "{} ({accepted_text})",
                                    tr(
                                        lang,
                                        "Persetujuan disetujui pada",
                                        "Agreement accepted on",
                                    )
                                )
                            };
                            ui.label(RichText::new(msg).size(12.0).strong().color(c.green));
                        });
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if mandatory {
                        if ui
                            .button(tr(lang, "Tolak & Keluar", "Decline & Exit"))
                            .clicked()
                        {
                            quit_app = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if primary_button(
                                ui,
                                &c,
                                tr(lang, "Setuju & Lanjutkan", "Agree & Continue"),
                                self.disclaimer_checkbox_checked,
                                c.green,
                            )
                            .clicked()
                            {
                                accept_now = true;
                            }
                        });
                    } else {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if primary_button(
                                ui,
                                &c,
                                tr(lang, "Tutup", "Close"),
                                true,
                                c.accent_btn,
                            )
                            .clicked()
                            {
                                close_review = true;
                            }
                        });
                    }
                });
            });

        if toggle_lang {
            self.settings.language = match self.settings.language {
                Language::Id => Language::En,
                Language::En => Language::Id,
            };
            self.persist_settings();
        }
        if accept_now && self.disclaimer_checkbox_checked {
            self.settings.accept_disclaimer(Local::now().timestamp());
            self.show_disclaimer_modal = false;
            self.persist_settings();
            self.log("Disclaimer & Persetujuan Penggunaan disetujui.");
        }
        if close_review {
            self.show_disclaimer_modal = false;
        }
        if quit_app {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn render_update_available_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        let Some(info) = self.available_update().cloned() else {
            self.show_update_modal = false;
            return;
        };
        if info.force_update {
            // Mandatory update cannot be dismissed or hidden.
            self.show_update_modal = true;
        } else if !self.show_update_modal {
            return;
        }

        let c = self.colors();
        let lang = self.settings.language;
        let busy = self.is_busy();
        let forced = info.force_update;
        if forced {
            self.render_backdrop_alpha(
                ctx,
                backdrop_id,
                if self.settings.dark_mode { 220 } else { 178 },
            );
        } else {
            self.render_backdrop(ctx, backdrop_id);
        }

        let mut close = false;
        let mut dismiss_forever = false;
        let mut recheck_now = false;
        let mut quit_app = false;
        let mut open_downloaded: Option<PathBuf> = None;
        let mut trigger_download: Option<(String, String, Option<String>)> = None;

        let win_title = if forced {
            tr(
                lang,
                "Update Wajib Diperlukan — ColkeApp",
                "Mandatory Update Required — ColkeApp",
            )
        } else {
            tr(
                lang,
                "Update ColkeApp Tersedia!",
                "ColkeApp Update Available!",
            )
        };

        egui::Window::new(win_title)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(570.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    brand_emblem(ui, &c, 42.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&info.release_name).size(17.0).strong());
                            if forced {
                                badge(
                                    ui,
                                    tr(lang, "UPDATE WAJIB", "REQUIRED UPDATE"),
                                    c.red,
                                    c.red_bg,
                                );
                            }
                            badge(
                                ui,
                                &format!("{} → {}", info.current_version, info.latest_tag),
                                if forced { c.amber } else { c.green },
                                if forced { c.amber_bg } else { c.green_bg },
                            );
                        });
                        let mut meta_parts = Vec::new();
                        if !info.published_at.is_empty() {
                            meta_parts.push(format!(
                                "{} {}",
                                tr(lang, "Dirilis", "Published"),
                                info.published_at
                            ));
                        }
                        if let Some(min_v) = &info.min_required_version {
                            meta_parts.push(format!(
                                "{} {}",
                                tr(lang, "Versi minimum:", "Min version:"),
                                min_v
                            ));
                        }
                        if !info.policy_source.is_empty() {
                            meta_parts.push(info.policy_source.clone());
                        }
                        if meta_parts.is_empty() {
                            meta_parts.push(
                                tr(lang, "Rilis resmi ColkeApp", "Official ColkeApp Release")
                                    .to_string(),
                            );
                        }
                        ui.label(
                            RichText::new(meta_parts.join(" • "))
                                .size(11.5)
                                .color(c.muted),
                        );
                    });
                });

                ui.add_space(10.0);

                // Mandatory Force-Update Explanation Callout
                if forced {
                    let reason_txt = info
                        .force_reason
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| {
                            tr(
                                lang,
                                "Versi ColkeApp yang terpasang sudah tidak didukung. Silakan perbarui ke versi terbaru untuk melanjutkan penggunaan, menikmati pembaruan paket layanan/promo, dan menjaga kompatibilitas.",
                                "Your installed version of ColkeApp is no longer supported. Please update to the latest version to continue using the app and stay compatible with current plans and services.",
                            )
                        });
                    Frame::new()
                        .fill(c.red_bg)
                        .stroke(Stroke::new(1.2, c.red))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Pembaruan ini wajib dipasang sebelum melanjutkan:",
                                    "This update must be installed before continuing:",
                                ))
                                .size(11.5)
                                .strong()
                                .color(c.red),
                            );
                            ui.add_space(3.0);
                            ui.label(RichText::new(reason_txt).size(12.2).color(c.text));
                        });
                    ui.add_space(8.0);
                }

                // Post-update confirmation card (Windows in-place replacement succeeded)
                if let Some(exe_path) = self.inplace_updated_exe_path.clone() {
                    Frame::new()
                        .fill(c.green_bg)
                        .stroke(Stroke::new(1.1, c.green))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "ColkeApp.exe berhasil ditimpa ke versi terbaru!",
                                            "ColkeApp.exe replaced with the latest version!",
                                        ))
                                        .strong()
                                        .size(12.0)
                                        .color(c.green),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} — {}",
                                            exe_path.display(),
                                            tr(
                                                lang,
                                                "tanpa file .zip di Downloads. Jendela akan restart otomatis.",
                                                "no .zip saved to Downloads. Restarting automatically.",
                                            )
                                        ))
                                        .size(11.2)
                                        .color(c.text_secondary),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(tr(lang, "Buka Folder", "Reveal File"))
                                            .clicked()
                                        {
                                            open_downloaded = Some(exe_path);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }

                // Post-download installation confirmation card (especially clear during Force Update)
                if let Some(dl_path) = self.downloaded_update_path.clone() {
                    let fname = dl_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("installer")
                        .to_string();
                    Frame::new()
                        .fill(c.green_bg)
                        .stroke(Stroke::new(1.1, c.green))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "Installer berhasil diunduh ke Downloads!",
                                            "Installer downloaded to Downloads!",
                                        ))
                                        .strong()
                                        .size(12.0)
                                        .color(c.green),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{fname} — {}",
                                            tr(
                                                lang,
                                                "tutup ColkeApp ini lalu pasang versi terbaru.",
                                                "close this ColkeApp window and install the new version.",
                                            )
                                        ))
                                        .size(11.2)
                                        .color(c.text_secondary),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(tr(lang, "Buka Folder", "Reveal File"))
                                            .clicked()
                                        {
                                            open_downloaded = Some(dl_path);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }

                // Matched OS binary card (or direct external update CTA if no matched GitHub asset)
                if let (Some(name), Some(url)) = (&info.asset_name, &info.asset_download_url) {
                    Frame::new()
                        .fill(c.blue_bg)
                        .stroke(Stroke::new(1.0, c.accent))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                tool_icon(
                                    ui,
                                    ToolIconKind::BackupZip,
                                    32.0,
                                    c.accent,
                                    c.bg_card,
                                    true,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(if cfg!(target_os = "windows") {
                                            tr(
                                                lang,
                                                "Update Langsung (Menimpa ColkeApp.exe):",
                                                "In-Place Update (Replaces ColkeApp.exe):",
                                            )
                                        } else {
                                            tr(
                                                lang,
                                                "Installer Cocok untuk Komputer Anda:",
                                                "Matched Installer for Your Computer:",
                                            )
                                        })
                                        .size(11.0)
                                        .color(c.accent)
                                        .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{name} ({})",
                                            format_bytes(info.asset_size_bytes)
                                        ))
                                        .monospace()
                                        .size(11.5)
                                        .strong(),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let btn_lbl = if cfg!(target_os = "windows") {
                                            if forced {
                                                tr(lang, "Update & Timpa Sekarang", "Update & Restart Now")
                                            } else {
                                                tr(lang, "Update & Timpa Otomatis", "Update & Restart")
                                            }
                                        } else if forced {
                                            tr(lang, "Update Sekarang", "Update Now")
                                        } else {
                                            tr(lang, "Download Installer", "Download Installer")
                                        };
                                        if primary_button(
                                            ui,
                                            &c,
                                            btn_lbl,
                                            !busy,
                                            c.accent_btn,
                                        )
                                        .clicked()
                                        {
                                            trigger_download = Some((
                                                url.clone(),
                                                name.clone(),
                                                info.asset_sha256_url.clone(),
                                            ));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                } else if forced {
                    Frame::new()
                        .fill(c.blue_bg)
                        .stroke(Stroke::new(1.0, c.accent))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Unduh versi terbaru melalui halaman resmi rilis / paket layanan:",
                                        "Download the latest version from the official release / plan page:",
                                    ))
                                    .size(11.8)
                                    .color(c.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if primary_button(
                                            ui,
                                            &c,
                                            tr(lang, "Buka Halaman Update →", "Open Update Page →"),
                                            true,
                                            c.accent_btn,
                                        )
                                        .clicked()
                                        {
                                            ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                info.release_url.clone(),
                                            ));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }

                // Release Notes
                if !info.release_notes.is_empty() || !forced {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Catatan Rilis:",
                            "Release Notes:",
                        ))
                        .size(12.0)
                        .strong()
                        .color(c.text_secondary),
                    );
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .max_height(if forced { 145.0 } else { 190.0 })
                                .show(ui, |ui| {
                                    let notes = if info.release_notes.is_empty() {
                                        tr(
                                            lang,
                                            "Buka halaman GitHub Releases untuk melihat daftar perubahan lengkap.",
                                            "Open GitHub Releases to view the full list of changes.",
                                        )
                                    } else {
                                        info.release_notes.as_str()
                                    };
                                    ui.label(
                                        RichText::new(notes).size(12.0).color(c.text_secondary),
                                    );
                                });
                        });
                }

                #[cfg(target_os = "windows")]
                {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Mode hemat storage (Windows): ColkeApp mengunduh biner ringan, menimpa ColkeApp.exe lama langsung, lalu restart otomatis — tanpa menyimpan file .zip di Downloads.",
                            "Storage-saving mode (Windows): ColkeApp downloads the lightweight binary, overwrites ColkeApp.exe in place, and restarts automatically — no .zip saved to Downloads.",
                        ))
                        .size(11.0)
                        .color(c.muted),
                    );
                }

                #[cfg(target_os = "macos")]
                {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Tips macOS: Setelah drag ColkeApp.app baru ke Applications, jalankan `xattr -cr /Applications/ColkeApp.app` jika Gatekeeper muncul.",
                            "macOS tip: After dragging the new ColkeApp.app to Applications, run `xattr -cr /Applications/ColkeApp.app` if prompted by Gatekeeper.",
                        ))
                        .size(11.0)
                        .color(c.muted),
                    );
                }

                if let Some(msg) = &self.busy_message {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(msg).size(11.5).strong().color(c.accent));
                    });
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.hyperlink_to(
                        RichText::new(tr(
                            lang,
                            "Buka Halaman Update →",
                            "Open Release Page →",
                        ))
                        .color(c.accent)
                        .strong(),
                        &info.release_url,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if forced {
                            if ui
                                .button(tr(lang, "Keluar Aplikasi", "Quit ColkeApp"))
                                .clicked()
                            {
                                quit_app = true;
                            }
                            if ui
                                .add_enabled(
                                    !busy && !self.update_check_in_flight,
                                    egui::Button::new(tr(lang, "Cek Ulang", "Re-check")),
                                )
                                .clicked()
                            {
                                recheck_now = true;
                            }
                        } else {
                            if ui
                                .button(tr(lang, "Ingatkan Nanti", "Remind Later"))
                                .clicked()
                            {
                                close = true;
                            }
                            if ui
                                .button(tr(lang, "Abaikan Versi Ini", "Skip This Version"))
                                .clicked()
                            {
                                dismiss_forever = true;
                                close = true;
                            }
                        }
                    });
                });
            });

        if let Some(path) = open_downloaded {
            reveal_in_file_manager(&path, true);
        }
        if !forced && dismiss_forever {
            self.settings.dismissed_update_tag = Some(info.latest_tag);
            self.persist_settings();
        }
        if !forced && close {
            self.show_update_modal = false;
        }
        if recheck_now {
            self.trigger_check_updates();
        }
        if quit_app {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Some((url, name, sha256_url)) = trigger_download {
            self.trigger_download_update_installer(url, name, sha256_url);
        }
    }

    fn render_bug_report_modal(&mut self, ctx: &egui::Context, backdrop_id: egui::Id) {
        if !self.show_bug_report_modal {
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        let configured = telemetry::is_configured();
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut send_now = false;

        let win_title = if self.bug_report_is_feedback {
            tr(
                lang,
                "Masukan & Saran Pengguna (ColkeApp)",
                "User Feedback & Feature Suggestions (ColkeApp)",
            )
        } else {
            tr(
                lang,
                "Laporkan Bug / Error (Metri)",
                "Report Bug / Error (Metri)",
            )
        };

        egui::Window::new(win_title)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.bug_report_is_feedback {
                    badge(ui, tr(lang, "MASUKAN PENGGUNA", "USER FEEDBACK"), c.green, c.green_bg);
                } else {
                    badge(ui, "METRI BUG TRACKER", c.accent, c.blue_bg);
                }
                ui.label(
                    RichText::new(telemetry::resolve_base_url())
                        .monospace()
                        .size(11.0)
                        .color(c.muted),
                );
            });
            ui.add_space(6.0);

            if !configured {
                Frame::new()
                    .fill(c.amber_bg)
                    .stroke(Stroke::new(1.0, c.amber_border))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Build lokal ini belum menyertakan COLKEAPP_METRI_KEY. Rilis resmi GitHub otomatis mengaktifkan pengiriman langsung ke metri.reatoz.com.",
                                "This local build has no COLKEAPP_METRI_KEY set. Official GitHub releases automatically bundle telemetry delivery to metri.reatoz.com.",
                            ))
                            .size(11.5)
                            .color(c.amber),
                        );
                    });
                ui.add_space(8.0);
            }

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Jenis:", "Type:"))
                        .size(12.0)
                        .color(c.text_secondary),
                );
                ui.selectable_value(
                    &mut self.bug_report_is_feedback,
                    true,
                    tr(lang, "Masukan / Saran Fitur", "Feedback / Feature Request"),
                );
                ui.selectable_value(
                    &mut self.bug_report_is_feedback,
                    false,
                    tr(lang, "Laporkan Bug / Error", "Bug / Error Report"),
                );
            });
            ui.add_space(8.0);

            if self.bug_report_is_feedback {
                // Interactive 1..5 Star Rating Row
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(tr(lang, "Penilaian Anda:", "Your Rating:"))
                                    .size(12.0)
                                    .strong()
                                    .color(c.text),
                            );
                            for star in 1u8..=5 {
                                let filled = star <= self.feedback_rating;
                                let btn = egui::Button::new(
                                    RichText::new(if filled { "★" } else { "☆" })
                                        .size(18.0)
                                        .color(if filled { c.amber } else { c.muted }),
                                )
                                .fill(if filled {
                                    c.amber_bg
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if filled { c.amber_border } else { c.border },
                                ))
                                .corner_radius(CornerRadius::same(6));
                                if ui.add(btn).clicked() {
                                    self.feedback_rating = star;
                                }
                            }
                            let rating_lbl = match self.feedback_rating {
                                1 => tr(lang, "1/5 · Perlu perbaikan", "1/5 · Needs work"),
                                2 => tr(lang, "2/5 · Cukup", "2/5 · Fair"),
                                3 => tr(lang, "3/5 · Bagus", "3/5 · Good"),
                                4 => tr(lang, "4/5 · Sangat Bagus", "4/5 · Very Good"),
                                _ => tr(lang, "5/5 · Mantap!", "5/5 · Awesome!"),
                            };
                            ui.label(RichText::new(rating_lbl).size(11.5).color(c.text_secondary));
                        });
                    });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "Kategori:", "Category:"))
                            .size(12.0)
                            .color(c.text_secondary),
                    );
                    egui::ComboBox::from_id_salt("user_feedback_category_cb")
                        .width(260.0)
                        .selected_text(self.feedback_category.label(lang))
                        .show_ui(ui, |ui| {
                            for cat in [
                                FeedbackCategory::FeatureRequest,
                                FeedbackCategory::DeviceRequest,
                                FeedbackCategory::UxImprovement,
                                FeedbackCategory::Praise,
                                FeedbackCategory::BugHint,
                                FeedbackCategory::Other,
                            ] {
                                ui.selectable_value(
                                    &mut self.feedback_category,
                                    cat,
                                    cat.label(lang),
                                );
                            }
                        });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "Kategori:", "Category:"))
                            .size(12.0)
                            .color(c.text_secondary),
                    );
                    egui::ComboBox::from_id_salt("bug_report_category_cb")
                        .width(240.0)
                        .selected_text(self.bug_report_category.label(lang))
                        .show_ui(ui, |ui| {
                            for cat in [
                                BugReportCategory::Debloat,
                                BugReportCategory::Adb,
                                BugReportCategory::WirelessAdb,
                                BugReportCategory::Restore,
                                BugReportCategory::Tools,
                                BugReportCategory::DeviceCheck,
                                BugReportCategory::Ui,
                                BugReportCategory::Other,
                            ] {
                                ui.selectable_value(
                                    &mut self.bug_report_category,
                                    cat,
                                    cat.label(lang),
                                );
                            }
                        });
                });
            }
            ui.add_space(8.0);

            ui.label(
                RichText::new(tr(lang, "Judul Singkat *", "Short Summary *"))
                    .size(12.0)
                    .strong(),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.bug_report_title)
                    .desired_width(ui.available_width())
                    .hint_text(if self.bug_report_is_feedback {
                        tr(
                            lang,
                            "Contoh: Tambahkan preset khusus Samsung Galaxy A55 / fitur jadwal bersih cache",
                            "e.g. Add Samsung Galaxy A55 preset / scheduled cache clean feature",
                        )
                    } else {
                        tr(
                            lang,
                            "Contoh: Gagal uninstall aplikasi GetApps di HyperOS 3",
                            "e.g. Failed to uninstall GetApps package on HyperOS 3",
                        )
                    }),
            );
            ui.add_space(8.0);

            ui.label(
                RichText::new(if self.bug_report_is_feedback {
                    tr(lang, "Masukan / Saran Anda", "Your Feedback / Suggestion")
                } else {
                    tr(lang, "Detail & Langkah Reproduksi", "Details & Steps to Reproduce")
                })
                .size(12.0)
                .strong(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut self.bug_report_message)
                    .desired_width(ui.available_width())
                    .desired_rows(4)
                    .hint_text(if self.bug_report_is_feedback {
                        tr(
                            lang,
                            "Bagikan ide fitur, request HP/ROM/STB, atau pengalaman Anda menggunakan ColkeApp...",
                            "Share feature ideas, device/ROM/STB requests, or how ColkeApp helped your device...",
                        )
                    } else {
                        tr(
                            lang,
                            "Ceritakan apa yang terjadi atau langkah reproduksi masalah...",
                            "Describe what happened or steps to reproduce...",
                        )
                    }),
            );

            if self.bug_report_is_feedback {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Kontak / Akun Media Sosial (Opsional)",
                        "Contact / Social Handle (Optional)",
                    ))
                    .size(11.5)
                    .color(c.text_secondary),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.feedback_contact)
                        .desired_width(ui.available_width())
                        .hint_text(tr(
                            lang,
                            "Opsional: @username Threads / Telegram bila ingin kami kabari saat fitur rilis",
                            "Optional: @threads / Telegram handle if you'd like updates when shipped",
                        )),
                );
            }
            ui.add_space(8.0);

            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Info model HP & versi OS otomatis disertakan ke Metri untuk mempercepat analisa pengembang.",
                            "Device model & OS version are automatically attached to Metri for faster developer diagnostics.",
                        ))
                        .size(11.5)
                        .color(c.text_secondary),
                    );
                    if !self.bug_report_is_feedback {
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut self.bug_report_include_logs,
                            tr(
                                lang,
                                "Sertakan 25 baris log terakhir untuk pelacakan error",
                                "Attach last 25 log lines for error troubleshooting",
                            ),
                        );
                    }
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.hyperlink_to(
                    RichText::new("GitHub Issues →").size(11.5).color(c.muted),
                    "https://github.com/agusiriawan/colkeapp/issues",
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_send = configured
                        && !self.bug_report_sending
                        && !self.bug_report_title.trim().is_empty();
                    let btn_lbl = if self.bug_report_sending {
                        tr(lang, "Mengirim...", "Sending...")
                    } else if self.bug_report_is_feedback {
                        tr(lang, "Kirim Masukan", "Send Feedback")
                    } else {
                        tr(lang, "Kirim Laporan", "Send Report")
                    };
                    let btn_col = if self.bug_report_is_feedback {
                        c.green
                    } else {
                        c.accent_btn
                    };
                    if primary_button(ui, &c, btn_lbl, can_send, btn_col).clicked() {
                        send_now = true;
                    }
                    if ui.button(tr(lang, "Batal", "Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        });

        if send_now {
            self.trigger_send_manual_bug_report();
        }
        if close {
            self.show_bug_report_modal = false;
        }
    }
}

impl eframe::App for ColkeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        if self.pending_relaunch_close {
            self.pending_relaunch_close = false;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.maybe_poll_usb_hotplug(ui.ctx());
        self.maybe_poll_github_updates(ui.ctx());

        // Hidden developer shortcut: Cmd+Shift+X (macOS) / Ctrl+Shift+X (Windows/Linux)
        if ui.ctx().input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::X)
        }) {
            self.toggle_experimental_mode();
        }
        if self.is_busy()
            || self.experimental_rom_checking
            || self.stb_catalog_loading
            || self.stb_disks_loading
            || self.stb_flash_busy
            || self.stb_lan_scanning
            || self.stb_ssh_probing
            || self.stb_ssh_busy
        {
            ui.ctx().request_repaint();
        } else {
            // Keep bottom-right live status clock ticking smoothly every second.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }

        let c = self.colors();
        let lang = self.settings.language;
        let active_pkg_n = self.packages.iter().filter(|p| p.is_installed_u0).count();
        let busy = self.is_busy();

        // 1. TOP MENU BAR (Reference-style clean studio header: Brand | Primary Menu | Utility Icons)
        egui::Panel::top("colke_top_bar")
            .frame(
                Frame::new()
                    .fill(c.bg_chrome)
                    .stroke(Stroke::new(1.0, c.border))
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Brand lockup (`Colke` + amber `App` + version tag)
                    brand_emblem(ui, &c, 24.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new("Colke").size(15.5).strong().color(c.text));
                        ui.label(RichText::new("App").size(15.5).strong().color(c.amber));
                    });
                    ui.label(
                        RichText::new(format!("v{APP_VERSION}"))
                            .monospace()
                            .size(10.5)
                            .color(c.muted),
                    );

                    if let Some(upd) = self.available_update().cloned() {
                        let upd_btn = egui::Button::new(
                            RichText::new(format!("↑ {}", upd.latest_tag))
                                .size(10.5)
                                .strong()
                                .color(c.amber),
                        )
                        .fill(c.amber_bg)
                        .stroke(Stroke::new(1.0, c.amber))
                        .corner_radius(CornerRadius::same(6));
                        if ui
                            .add(upd_btn)
                            .on_hover_text(tr(
                                lang,
                                "Versi baru ColkeApp tersedia di GitHub — klik untuk update.",
                                "New ColkeApp release available on GitHub — click to update.",
                            ))
                            .clicked()
                        {
                            self.show_update_modal = true;
                        }
                    }

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);

                    // Primary horizontal navigation menu items
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::DeviceCheck,
                        tr(lang, "Perangkat", "Device"),
                        None,
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::Presets,
                        tr(lang, "Preset", "Presets"),
                        None,
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::Packages,
                        tr(lang, "Paket", "Packages"),
                        if active_pkg_n > 0 {
                            Some(active_pkg_n.to_string())
                        } else {
                            None
                        },
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::Tools,
                        tr(lang, "Alat", "Tools"),
                        None,
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::History,
                        tr(lang, "Riwayat", "History"),
                        None,
                    );
                    if self.experimental_unlocked {
                        top_nav_item(
                            ui,
                            &c,
                            &mut self.active_tab,
                            ActiveTab::Experimental,
                            tr(lang, "Eksperimental", "Experimental"),
                            None,
                        );
                    }
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::SupportedDevices,
                        tr(lang, "Didukung", "Supported"),
                        None,
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::Help,
                        tr(lang, "Panduan", "Guide"),
                        None,
                    );
                    top_nav_item(
                        ui,
                        &c,
                        &mut self.active_tab,
                        ActiveTab::About,
                        tr(lang, "Info & Rilis", "What's New"),
                        None,
                    );

                    // Log drawer toggle link
                    if top_menu_toggle(ui, &c, "Log", self.show_console) {
                        self.show_console = !self.show_console;
                    }

                    ui.add_space(4.0);
                    kpi_view::render_top_kpi_pill(self, ui);

                    // Right compact utility icon-label actions (matching reference toolbar)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::Bolt,
                            tr(lang, "Pindai", "Rescan"),
                            c.red,
                            !busy,
                            tr(
                                lang,
                                "Pindai ulang ADB & daftar paket perangkat",
                                "Rescan ADB & device packages",
                            ),
                        ) {
                            self.trigger_full_refresh();
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::InfoSpark,
                            tr(lang, "Lapor", "Bug"),
                            c.amber,
                            true,
                            tr(
                                lang,
                                "Laporkan bug / error ke Metri Bug Tracker",
                                "Report bug / error to Metri Bug Tracker",
                            ),
                        ) {
                            self.bug_report_is_feedback = false;
                            self.show_bug_report_modal = true;
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::ChatBubble,
                            tr(lang, "Masukan", "Feedback"),
                            c.green,
                            true,
                            tr(
                                lang,
                                "Kirim masukan, rating, atau request fitur langsung ke tim ColkeApp",
                                "Send feedback, rating, or feature suggestions to the ColkeApp team",
                            ),
                        ) {
                            self.bug_report_is_feedback = true;
                            self.show_bug_report_modal = true;
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::HistoryClock,
                            tr(lang, "Sinkron", "Sync"),
                            c.text_secondary,
                            !busy,
                            tr(
                                lang,
                                "Sinkronisasi database paket komunitas UAD-ng",
                                "Sync UAD-ng community package database",
                            ),
                        ) {
                            self.trigger_sync_uad();
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::Smartphone,
                            "Wi-Fi",
                            c.text_secondary,
                            true,
                            tr(
                                lang,
                                "Hubungkan perangkat (HP / Tablet / STB / Car Head Unit) via Wi-Fi ADB",
                                "Connect device (Phone / Tablet / STB / Car Head Unit) over Wi-Fi ADB",
                            ),
                        ) {
                            self.show_wireless_modal = true;
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::Boxes,
                            self.settings.language.code(),
                            c.text_secondary,
                            true,
                            tr(lang, "Ganti Bahasa (ID / EN)", "Switch Language (ID / EN)"),
                        ) {
                            self.settings.language = self.settings.language.toggle();
                            self.persist_settings();
                        }

                        if top_util_btn(
                            ui,
                            &c,
                            ToolIconKind::ShieldCheck,
                            if self.settings.dark_mode {
                                tr(lang, "Gelap", "Dark")
                            } else {
                                tr(lang, "Tema", "Theme")
                            },
                            c.accent,
                            true,
                            tr(
                                lang,
                                "Ganti tema Sage Light / Forest Dark",
                                "Toggle Sage Light / Forest Dark theme",
                            ),
                        ) {
                            self.settings.dark_mode = !self.settings.dark_mode;
                            apply_pro_theme(ui.ctx(), self.settings.dark_mode);
                            self.persist_settings();
                        }

                        if let Some(msg) = &self.busy_message {
                            ui.add_space(4.0);
                            ui.label(RichText::new(msg).size(11.0).color(c.accent));
                            ui.spinner();
                        }
                    });
                });
            });

        // 2. BOTTOM STATUS BAR (Reference-style strip: Device | ADB | Quick Toggles | Live Clock)
        egui::Panel::bottom("colke_status_bar")
            .exact_size(32.0)
            .frame(
                Frame::new()
                    .fill(c.bg_chrome)
                    .stroke(Stroke::new(1.0, c.border))
                    .inner_margin(Margin::symmetric(14, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // Left status: Device + ADB + UAD summary
                    let (dot_col, dev_status) = match &self.active_device_info {
                        Some(info)
                            if info.connection_state
                                == crate::models::AdbConnectionState::Device =>
                        {
                            (
                                c.green,
                                format!(
                                    "{}: {}",
                                    tr(lang, "PERANGKAT", "DEVICE"),
                                    info.friendly_title()
                                ),
                            )
                        }
                        Some(info)
                            if info.connection_state
                                == crate::models::AdbConnectionState::Unauthorized =>
                        {
                            (
                                c.amber,
                                tr(lang, "PERANGKAT: BELUM DIIZINKAN", "DEVICE: UNAUTHORIZED")
                                    .into(),
                            )
                        }
                        _ => (c.amber, tr(lang, "STATUS: SIAGA", "STATUS: STANDBY").into()),
                    };
                    status_dot(ui, dot_col, 3.0);
                    ui.label(RichText::new(dev_status).monospace().size(11.0).strong());

                    ui.separator();

                    let adb_ok = !self.adb_version_text.starts_with("Error:")
                        && !self.adb_version_text.starts_with("Checking");
                    let adb_chip = egui::Button::new(
                        RichText::new(if adb_ok {
                            tr(lang, "ADB SIAP", "ADB READY")
                        } else {
                            tr(lang, "ADB BELUM ADA", "ADB MISSING")
                        })
                        .monospace()
                        .size(10.0)
                        .strong()
                        .color(if adb_ok { c.green } else { c.red }),
                    )
                    .fill(if adb_ok { c.green_bg } else { c.red_bg })
                    .stroke(Stroke::new(
                        1.0,
                        if adb_ok { c.green_border } else { c.red_border },
                    ))
                    .corner_radius(CornerRadius::same(4));
                    if ui
                        .add(adb_chip)
                        .on_hover_text(&self.adb_version_text)
                        .clicked()
                    {
                        if adb_ok {
                            self.trigger_full_refresh();
                        } else {
                            self.trigger_download_adb();
                        }
                    }

                    if active_pkg_n > 0 {
                        ui.separator();
                        ui.label(
                            RichText::new(format!("{}: {active_pkg_n}", tr(lang, "PAKET", "PKGS")))
                                .monospace()
                                .size(10.5)
                                .color(c.muted),
                        );
                    }
                    if !self.uad_db.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new(format!("UAD: {}", self.uad_db.len()))
                                .monospace()
                                .size(10.5)
                                .color(c.muted),
                        );
                    }

                    // Right side: Live clock + Reference-style ON/OFF quick toggle pills
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let now_str = Local::now().format("%d %B %Y, %H:%M:%S").to_string();
                        ui.label(
                            RichText::new(now_str)
                                .monospace()
                                .size(11.0)
                                .color(c.text_secondary),
                        );
                        ui.separator();

                        if bottom_toggle_chip(
                            ui,
                            &c,
                            tr(lang, "Backup APK", "APK Backup"),
                            self.settings.auto_backup_apk,
                            false,
                        ) {
                            self.settings.auto_backup_apk = !self.settings.auto_backup_apk;
                            self.persist_settings();
                        }

                        if bottom_toggle_chip(ui, &c, "Dry Run", self.dry_run, true) {
                            self.dry_run = !self.dry_run;
                        }

                        if bottom_toggle_chip(
                            ui,
                            &c,
                            tr(lang, "Pantau USB", "Watch USB"),
                            self.settings.auto_watch_usb,
                            false,
                        ) {
                            self.settings.auto_watch_usb = !self.settings.auto_watch_usb;
                            self.persist_settings();
                        }
                    });
                });
            });

        // 3. OPTIONAL RESIZABLE ADB LOG DRAWER (right above bottom status bar when `Log` toggled)
        if self.show_console {
            egui::Panel::bottom("colke_console_panel")
                .resizable(true)
                .default_size(138.0)
                .frame(
                    Frame::new()
                        .fill(if c.dark {
                            Color32::from_rgb(12, 20, 17)
                        } else {
                            Color32::from_rgb(236, 243, 238)
                        })
                        .stroke(Stroke::new(1.0, c.border))
                        .inner_margin(Margin::same(10)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "LOG AKTIVITAS ADB", "ADB ACTIVITY LOG"))
                                .size(11.0)
                                .strong()
                                .color(c.accent),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                self.show_console = false;
                            }
                            if ui.small_button(tr(lang, "Bersihkan", "Clear")).clicked() {
                                self.logs.clear();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for line in &self.logs {
                                ui.label(RichText::new(line).monospace().size(11.0).color(c.muted));
                            }
                        });
                });
        }

        // 4. LEFT PERSISTENT DEVICE PREVIEW (PHONE / TABLET / STB / HEAD UNIT) + LIVE REMOTE STAGE
        egui::Panel::left("colke_phone_stage")
            .resizable(false)
            .exact_size(324.0)
            .frame(
                Frame::new()
                    .fill(c.bg_canvas)
                    .stroke(Stroke::new(1.0, c.border))
                    .inner_margin(Margin::symmetric(14, 12)),
            )
            .show(ui, |ui| {
                phone_stage::render(self, ui);
            });

        // 5. RIGHT MAIN CONTENT / DETAIL WORKSPACE
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.bg_canvas)
                    .inner_margin(Margin::symmetric(22, 16)),
            )
            .show(ui, |ui| {
                // Optional Quick Debloat Wizard only when expanded on Presets tab
                if self.active_tab == ActiveTab::Presets && self.wizard_expanded {
                    wizard_bar::render(self, ui);
                    ui.add_space(10.0);
                }

                // Automatic Update Notification Banner (dismissible for optional updates, non-dismissible if forced)
                if let Some(upd) = self.available_update().cloned()
                    && (upd.force_update
                        || (!self.hide_update_banner_session
                            && self.settings.dismissed_update_tag.as_deref()
                                != Some(upd.latest_tag.as_str())))
                {
                    let mut dl_now: Option<(String, String, Option<String>)> = None;
                    let mut open_modal = false;
                    let mut skip_ver = false;
                    let banner_fg = if upd.force_update { c.red } else { c.amber };
                    let banner_bg = if upd.force_update { c.red_bg } else { c.amber_bg };

                    Frame::new()
                        .fill(banner_bg)
                        .stroke(Stroke::new(1.2, banner_fg))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                tool_icon(
                                    ui,
                                    ToolIconKind::Bolt,
                                    28.0,
                                    banner_fg,
                                    c.bg_card,
                                    true,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        badge(
                                            ui,
                                            if upd.force_update {
                                                tr(lang, "UPDATE WAJIB", "REQUIRED UPDATE")
                                            } else {
                                                tr(lang, "UPDATE TERSEDIA", "UPDATE AVAILABLE")
                                            },
                                            banner_fg,
                                            c.bg_card,
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "ColkeApp {} ({}: {})",
                                                upd.latest_tag,
                                                tr(lang, "terpasang", "installed"),
                                                upd.current_version
                                            ))
                                            .strong()
                                            .size(12.5),
                                        );
                                        if upd.asset_size_bytes > 0 {
                                            badge(
                                                ui,
                                                &format_bytes(upd.asset_size_bytes),
                                                c.text_secondary,
                                                c.bg_card,
                                            );
                                        }
                                    });
                                    let subtitle = if upd.force_update {
                                        upd.force_reason.as_deref().unwrap_or_else(|| {
                                            tr(
                                                lang,
                                                "Versi ini wajib diperbarui ke rilis terbaru sebelum melanjutkan.",
                                                "This version must be updated to the latest release to continue.",
                                            )
                                        })
                                    } else {
                                        tr(
                                            lang,
                                            "Rilis terbaru tersedia. Klik Update untuk melihat catatan rilis & mengunduh installer otomatis.",
                                            "A new release is ready. Click Update to view release notes & download the matched installer.",
                                        )
                                    };
                                    ui.label(
                                        RichText::new(subtitle)
                                            .size(11.5)
                                            .color(c.text_secondary),
                                    );
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !upd.force_update {
                                            if ui
                                                .small_button("×")
                                                .on_hover_text(tr(
                                                    lang,
                                                    "Tutup sesi ini",
                                                    "Hide for this session",
                                                ))
                                                .clicked()
                                            {
                                                self.hide_update_banner_session = true;
                                            }
                                            if ui
                                                .button(tr(lang, "Abaikan", "Skip"))
                                                .clicked()
                                            {
                                                skip_ver = true;
                                            }
                                        }
                                        if let (Some(name), Some(url)) =
                                            (&upd.asset_name, &upd.asset_download_url)
                                            && ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new(if cfg!(target_os = "windows") {
                                                        tr(lang, "Update & Timpa", "Update in Place")
                                                    } else {
                                                        tr(lang, "Unduh", "Download")
                                                    }),
                                                )
                                                .clicked()
                                        {
                                            dl_now = Some((
                                                url.clone(),
                                                name.clone(),
                                                upd.asset_sha256_url.clone(),
                                            ));
                                        }
                                        if primary_button(
                                            ui,
                                            &c,
                                            if upd.force_update {
                                                tr(lang, "Update Wajib", "Update Now")
                                            } else {
                                                tr(lang, "Lihat & Update", "View & Update")
                                            },
                                            true,
                                            c.accent_btn,
                                        )
                                        .clicked()
                                        {
                                            open_modal = true;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);

                    if !upd.force_update && skip_ver {
                        self.settings.dismissed_update_tag = Some(upd.latest_tag);
                        self.persist_settings();
                    }
                    if open_modal {
                        self.show_update_modal = true;
                    }
                    if let Some((url, name, sha256_url)) = dl_now {
                        self.trigger_download_update_installer(url, name, sha256_url);
                    }
                }

                if let Some((msg, color)) = self.toast.clone() {
                    Frame::new()
                        .fill(c.bg_card)
                        .stroke(Stroke::new(1.0, color))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                status_dot(ui, color, 3.0);
                                ui.label(RichText::new(msg).color(color).strong().size(12.0));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").clicked() {
                                            self.toast = None;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                match self.active_tab {
                    ActiveTab::DeviceCheck => device_view::render(self, ui),
                    ActiveTab::Presets => presets_view::render(self, ui),
                    ActiveTab::Packages => packages_view::render(self, ui),
                    ActiveTab::History => history_view::render(self, ui),
                    ActiveTab::Tools => tools_view::render(self, ui),
                    ActiveTab::Experimental if self.experimental_unlocked => {
                        experimental_view::render(self, ui)
                    }
                    ActiveTab::Experimental => device_view::render(self, ui),
                    ActiveTab::SupportedDevices => supported_devices_view::render(self, ui),
                    ActiveTab::Help => help_view::render(self, ui),
                    ActiveTab::About => about_view::render(self, ui),
                }
            });

        if self.pending_auto_update_modal && !self.has_other_modal_open() {
            self.pending_auto_update_modal = false;
            if self.available_update().is_some() {
                self.show_update_modal = true;
            }
        }

        let scope = ui.scope_id();
        if !self.is_disclaimer_accepted() {
            // Mandatory User Risk & Liability Disclaimer must be checked and accepted first.
            self.render_disclaimer_modal(ui.ctx(), scope.with("modal_disclaimer_bg"));
        } else if self.is_force_update_locked() {
            // Mandatory Force Update locks out all other modals so the user cannot bypass it.
            self.render_update_available_modal(ui.ctx(), scope.with("modal_update_bg"));
        } else {
            self.render_confirmation_modal(ui.ctx(), scope.with("modal_confirm_bg"));
            self.render_wireless_modal(ui.ctx(), scope.with("modal_wireless_bg"));
            self.render_usb_guide_modal(ui.ctx(), scope.with("modal_usb_guide_bg"));
            self.render_media_confirmation_modal(ui.ctx(), scope.with("modal_media_bg"));
            self.render_update_available_modal(ui.ctx(), scope.with("modal_update_bg"));
            self.render_bug_report_modal(ui.ctx(), scope.with("modal_bug_report_bg"));
            self.render_completion_summary_modal(ui.ctx(), scope.with("modal_summary_bg"));
            self.render_smart_clean_modal(ui.ctx(), scope.with("modal_smart_clean_bg"));
            kpi_view::render_kpi_modal(self, ui.ctx(), scope.with("modal_kpi_bg"));
            self.render_scrcpy_modal(ui.ctx(), scope.with("modal_scrcpy_bg"));
            self.render_disclaimer_modal(ui.ctx(), scope.with("modal_disclaimer_bg"));
        }
    }
}

fn top_nav_item(
    ui: &mut egui::Ui,
    c: &ThemeColors,
    current: &mut ActiveTab,
    target: ActiveTab,
    label: &str,
    count_badge: Option<String>,
) {
    let selected = *current == target;
    let text = if let Some(b) = count_badge {
        format!("{label} ({b})")
    } else {
        label.to_string()
    };
    let active_fill = if c.dark {
        Color32::from_rgb(31, 82, 62)
    } else {
        Color32::from_rgb(30, 67, 53)
    };
    let btn = egui::Button::new(RichText::new(text).size(12.5).strong().color(if selected {
        Color32::from_rgb(245, 251, 248)
    } else {
        c.text_secondary
    }))
    .fill(if selected {
        active_fill
    } else {
        Color32::TRANSPARENT
    })
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *current = target;
    }
}

fn top_menu_toggle(ui: &mut egui::Ui, c: &ThemeColors, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(if active {
        c.accent
    } else {
        c.text_secondary
    }))
    .fill(if active {
        c.green_bg
    } else {
        Color32::TRANSPARENT
    })
    .stroke(if active {
        Stroke::new(1.0, c.green_border)
    } else {
        Stroke::NONE
    })
    .corner_radius(CornerRadius::same(6));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn top_util_btn(
    ui: &mut egui::Ui,
    c: &ThemeColors,
    icon: ToolIconKind,
    label: &str,
    tint: Color32,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let w = (label.len() as f32 * 6.2 + 16.0).clamp(40.0, 58.0);
    let h = 32.0;
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), sense);
    let resp = resp.on_hover_text(tooltip);

    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), c.bg_hover);
    }

    let col = if enabled { tint } else { c.muted };
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 10.0),
        egui::vec2(13.0, 13.0),
    );
    paint_mini_icon(ui.painter(), icon_rect, icon, col);

    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 6.5),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(9.8),
        col,
    );
    enabled && resp.clicked()
}

fn bottom_toggle_chip(
    ui: &mut egui::Ui,
    c: &ThemeColors,
    label: &str,
    on: bool,
    warn_when_on: bool,
) -> bool {
    let (box_col, txt_col) = if on {
        if warn_when_on {
            (c.amber, c.amber)
        } else {
            (
                if c.dark {
                    c.green
                } else {
                    Color32::from_rgb(30, 67, 53)
                },
                c.text,
            )
        }
    } else {
        (c.muted, c.muted)
    };
    let state_txt = if on { "ON" } else { "OFF" };
    let mark = if on { "☑" } else { "☐" };
    let resp = ui.add(
        egui::Button::new(
            RichText::new(format!("{mark} {label}: {state_txt}"))
                .size(11.0)
                .strong()
                .color(txt_col),
        )
        .fill(if on && warn_when_on {
            c.amber_bg
        } else {
            Color32::TRANSPARENT
        })
        .stroke(if on && warn_when_on {
            Stroke::new(1.0, box_col)
        } else {
            Stroke::NONE
        })
        .corner_radius(CornerRadius::same(5)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Classifies routine user/LAN Wireless ADB errors (wrong port, Wireless Debugging toggled off,
/// device unreachable on LAN) so Metri logs them as informational diagnostics instead of opening
/// false-alarm bug issues.
fn is_expected_wireless_network_error(err: &str) -> bool {
    let low = err.to_lowercase();
    low.contains("actively refused")
        || low.contains("connection refused")
        || low.contains("(10061)")
        || low.contains("(10060)")
        || low.contains("timed out")
        || low.contains("no route to host")
        || low.contains("network is unreachable")
        || low.contains("host is down")
        || low.contains("failed to connect to")
        || low.contains("cannot connect to")
        || low.contains("failed to pair")
        || low.contains("failed to authenticate")
        || low.contains("bad port number")
        || low.contains("invalid port")
        || low.contains("tidak valid")
        || low.contains("kode pairing")
}

fn is_expected_internet_offline_error(err: &str) -> bool {
    let low = err.to_lowercase();
    low.contains("no such host")
        || low.contains("os error 11001")
        || low.contains("failed to lookup address")
        || low.contains("temporary failure in name resolution")
        || low.contains("nodename nor servname")
        || low.contains("dns")
        || low.contains("network is unreachable")
        || low.contains("timed out")
        || low.contains("connection refused")
        || low.contains("connection reset")
}

fn toggle_experimental_state(_unlocked: bool, _current_tab: ActiveTab) -> (bool, ActiveTab) {
    (true, ActiveTab::Experimental)
}

/// Decides whether a silent background update check should automatically open
/// the foreground "Update Available" modal dialog:
/// - Mandatory Force Updates (`force_update == true`) ALWAYS pop up, ignoring skip/auto-check settings.
/// - Optional updates pop up at most once per release tag per session when `auto_check_updates` is on,
///   and never for a tag the user explicitly skipped with "Abaikan Versi Ini".
fn should_auto_popup_update_modal(
    is_newer: bool,
    force_update: bool,
    auto_check_updates: bool,
    latest_tag: &str,
    dismissed_tag: Option<&str>,
    already_prompted_tag: Option<&str>,
) -> bool {
    if !is_newer || latest_tag.trim().is_empty() {
        return false;
    }
    if force_update {
        return true;
    }
    auto_check_updates
        && dismissed_tag != Some(latest_tag)
        && already_prompted_tag != Some(latest_tag)
}

fn spawn_relaunch_updated_exe(exe: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    for arg in std::env::args().skip(1) {
        if matches!(
            arg.as_str(),
            "--glow" | "--opengl" | "--software" | "--warp" | "--safe-mode"
        ) {
            cmd.arg(arg);
        }
    }
    cmd.arg("--post-update-cleanup");
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_popup_update_modal_respects_dismiss_and_session_dedup() {
        // First time an optional newer release is discovered in background -> pop up!
        assert!(should_auto_popup_update_modal(
            true, false, true, "v1.5.2", None, None
        ));
        // Same release already prompted in this session -> do not spam modal again
        assert!(!should_auto_popup_update_modal(
            true,
            false,
            true,
            "v1.5.2",
            None,
            Some("v1.5.2")
        ));
        // User clicked "Abaikan Versi Ini" for v1.5.2 -> stay quiet for v1.5.2
        assert!(!should_auto_popup_update_modal(
            true,
            false,
            true,
            "v1.5.2",
            Some("v1.5.2"),
            None
        ));
        // User turned off auto_check_updates -> optional updates stay quiet
        assert!(!should_auto_popup_update_modal(
            true, false, false, "v1.5.2", None, None
        ));
        // Mandatory Force Update ALWAYS pops up even if dismissed, already prompted, or auto-check disabled!
        assert!(should_auto_popup_update_modal(
            true,
            true,
            false,
            "v2.0.0",
            Some("v2.0.0"),
            Some("v2.0.0")
        ));
        // Later a newer v1.5.3 ships -> pop up again even though v1.5.2 was skipped
        assert!(should_auto_popup_update_modal(
            true,
            false,
            true,
            "v1.5.3",
            Some("v1.5.2"),
            Some("v1.5.2")
        ));
        // Already up to date -> never pop up (even if force flag set)
        assert!(!should_auto_popup_update_modal(
            false, true, true, "v2.0.0", None, None
        ));
    }

    #[test]
    fn wireless_adb_refused_and_timeout_classified_as_expected_network_diagnostic() {
        assert!(is_expected_wireless_network_error(
            "cannot connect to 192.168.1.12:38123: No connection could be made because the target machine actively refused it. (10061)"
        ));
        assert!(is_expected_wireless_network_error(
            "failed to connect to '10.0.0.5:41234': Connection timed out"
        ));
        assert!(!is_expected_wireless_network_error(
            "adb binary panic: unexpected segfault"
        ));
    }

    #[test]
    fn experimental_tab_stays_unlocked_and_offline_uad_errors_classified() {
        let (unlocked, tab) = toggle_experimental_state(true, ActiveTab::DeviceCheck);
        assert!(unlocked);
        assert_eq!(tab, ActiveTab::Experimental);

        assert!(is_expected_internet_offline_error(
            "Gagal mengunduh database UAD-ng: io: No such host is known. (os error 11001)"
        ));
        assert!(is_expected_internet_offline_error(
            "failed to lookup address information: nodename nor servname provided"
        ));
        assert!(!is_expected_internet_offline_error(
            "invalid JSON syntax at line 42"
        ));
    }
}
