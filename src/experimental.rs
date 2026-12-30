use crate::adb::AdbClient;
use crate::i18n::{Language, tr};
use crate::models::OsFlavor;
use crate::network::init_tls;
use crate::telemetry;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

/// Parsed GKI (Generic Kernel Image) classification derived from `uname -r` / `/proc/version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GkiStatus {
    Gki2 { android_tag: String },
    Gki1 { android_tag: String },
    NonGki,
}

impl GkiStatus {
    pub fn badge_label(&self) -> String {
        match self {
            Self::Gki2 { android_tag } => format!("GKI 2.0 ({android_tag})"),
            Self::Gki1 { android_tag } => format!("GKI 1.0 ({android_tag})"),
            Self::NonGki => "Non-GKI / OEM".to_string(),
        }
    }

    pub fn is_gki2(&self) -> bool {
        matches!(self, Self::Gki2 { .. })
    }

    pub fn api_tag(&self) -> &'static str {
        match self {
            Self::Gki2 { .. } => "2",
            Self::Gki1 { .. } => "1",
            Self::NonGki => "0",
        }
    }
}

/// Complete read-only hardware, kernel, Treble/GSI, and bootloader profile read locally via ADB.
#[derive(Debug, Clone)]
pub struct ExperimentalDeviceProfile {
    pub brand: String,
    pub model: String,
    pub codename: String,
    pub os_flavor: OsFlavor,
    pub os_display: String,

    // 1. System-on-Chip (SoC)
    pub soc_marketing_name: String,
    pub soc_model: String,
    pub board_platform: String,
    pub hardware_name: String,
    pub cpu_abi: String,
    pub cpu_abilist: String,
    pub cpu_cores: u32,

    // 2. Kernel Version & GKI
    pub kernel_release: String,
    pub kernel_short: String,
    pub kernel_full: String,
    pub kernel_compiler: String,
    pub gki_status: GkiStatus,

    // 3. Android Version, Treble & Partitions
    pub android_version: String,
    pub sdk_int: u32,
    pub security_patch: String,
    pub first_api_level: u32,
    pub treble_enabled: bool,
    pub vndk_version: String,
    pub ab_update: bool,
    pub active_slot: String,
    pub dynamic_partitions: bool,
    pub crypto_state: String,
    pub verified_boot_state: String,
    pub flash_locked: Option<bool>,
    pub oem_unlock_supported: bool,
    pub gsi_target_flavor: String,
}

impl ExperimentalDeviceProfile {
    pub fn is_bootloader_unlocked(&self) -> bool {
        self.verified_boot_state.eq_ignore_ascii_case("orange")
            || self.verified_boot_state.eq_ignore_ascii_case("yellow")
            || self.flash_locked == Some(false)
    }

    pub fn bootloader_label(&self, lang: Language) -> &'static str {
        if self.is_bootloader_unlocked() {
            tr(lang, "TERBUKA (UNLOCKED)", "UNLOCKED")
        } else if self.verified_boot_state.eq_ignore_ascii_case("green")
            || self.flash_locked == Some(true)
        {
            tr(lang, "TERKUNCI (LOCKED)", "LOCKED")
        } else {
            tr(lang, "TIDAK DIKETAHUI", "UNKNOWN")
        }
    }

    pub fn partition_summary(&self) -> String {
        let mut parts = Vec::new();
        if self.ab_update {
            if self.active_slot.is_empty() {
                parts.push("A/B Seamless".to_string());
            } else {
                parts.push(format!("A/B Seamless (Slot {})", self.active_slot));
            }
        } else {
            parts.push("A-Only".to_string());
        }
        if self.dynamic_partitions {
            parts.push("Dynamic Super".to_string());
        }
        parts.join(" • ")
    }

    pub fn markdown_summary(&self, report: Option<&CustomRomReport>) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "# ColkeApp Experimental — Hardware & Custom ROM Spec\n\n\
             - **Device:** {} {} (`{}`)\n\
             - **SoC (System-on-Chip):** {} (`{}` / platform `{}`)\n\
             - **CPU Architecture:** {} ({} cores)\n\
             - **Kernel Version:** `{}` ({})\n\
             - **Android Version:** Android {} (API {}, First API {})\n\
             - **ROM / Patch:** {} • Security Patch `{}`\n\
             - **Project Treble / GSI:** {} (VNDK `{}` • Target `{}`)\n\
             - **Partitions:** {}\n\
             - **Bootloader:** {} (`verifiedbootstate={}`)\n",
            self.brand,
            self.model,
            self.codename,
            self.soc_marketing_name,
            if self.soc_model.is_empty() {
                "-"
            } else {
                &self.soc_model
            },
            if self.board_platform.is_empty() {
                "-"
            } else {
                &self.board_platform
            },
            self.cpu_abi,
            self.cpu_cores,
            self.kernel_release,
            self.gki_status.badge_label(),
            self.android_version,
            self.sdk_int,
            self.first_api_level,
            self.os_display,
            if self.security_patch.is_empty() {
                "-"
            } else {
                &self.security_patch
            },
            if self.treble_enabled {
                "Supported"
            } else {
                "No"
            },
            if self.vndk_version.is_empty() {
                "-"
            } else {
                &self.vndk_version
            },
            self.gsi_target_flavor,
            self.partition_summary(),
            if self.is_bootloader_unlocked() {
                "Unlocked"
            } else {
                "Locked"
            },
            self.verified_boot_state,
        ));
        if let Some(rep) = report
            && !rep.entries.is_empty()
        {
            out.push_str("\n## Published Custom ROM & Recovery Repos (via Metri)\n\n");
            for item in &rep.entries {
                out.push_str(&format!(
                    "- **{}** [{}]{}: {} ({})\n",
                    item.distro_name,
                    item.status.short_tag(),
                    if item.is_verified { " [VERIFIED]" } else { "" },
                    item.summary,
                    item.primary_url
                ));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomCategory {
    CustomRom,
    PrivacyOs,
    Recovery,
    TrebleGsi,
    Kernel,
}

impl RomCategory {
    pub fn from_api(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "privacy_os" => Self::PrivacyOs,
            "recovery" => Self::Recovery,
            "treble_gsi" => Self::TrebleGsi,
            "kernel" => Self::Kernel,
            _ => Self::CustomRom,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::CustomRom => "Custom ROM",
            Self::PrivacyOs => tr(lang, "Privacy OS", "Privacy OS"),
            Self::Recovery => "Custom Recovery",
            Self::TrebleGsi => "Treble GSI",
            Self::Kernel => "Kernel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RomSupportStatus {
    Official,
    GsiCompatible,
    Unofficial,
    Unmaintained,
    Broken,
}

impl RomSupportStatus {
    pub fn from_api(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "official" => Self::Official,
            "gsi_compatible" => Self::GsiCompatible,
            "unofficial" => Self::Unofficial,
            "unmaintained" => Self::Unmaintained,
            "broken" => Self::Broken,
            _ => Self::Official,
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Official => "OFFICIAL",
            Self::GsiCompatible => "GSI READY",
            Self::Unofficial => "UNOFFICIAL",
            Self::Unmaintained => "ARCHIVE",
            Self::Broken => "BROKEN",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RomRepoMatch {
    pub distro_name: String,
    pub category: RomCategory,
    pub status: RomSupportStatus,
    pub repo_health: String,
    pub latest_version: String,
    pub android_version: String,
    pub min_kernel: String,
    pub maintainer: String,
    pub build_date: String,
    pub summary: String,
    pub admin_notes: String,
    pub known_issues: String,
    pub is_verified: bool,
    pub is_recommended: bool,
    pub primary_url: String,
    pub primary_label: String,
    pub repo_url: Option<String>,
    pub forum_url: Option<String>,
    pub install_guide_url: Option<String>,
    pub device_repos: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CustomRomReport {
    pub codename: String,
    pub brand: String,
    pub model: String,
    pub checked_at: String,
    pub source_label: String,
    pub last_global_sync_at: String,
    pub online_repos: usize,
    pub total_repos: usize,
    pub oem_unlock_guidance: String,
    pub error_message: Option<String>,
    pub entries: Vec<RomRepoMatch>,
    pub github_trees_url: String,
    pub xda_search_url: String,
    pub postmarket_url: String,
}

impl CustomRomReport {
    pub fn official_rom_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| {
                matches!(e.category, RomCategory::CustomRom | RomCategory::PrivacyOs)
                    && matches!(
                        e.status,
                        RomSupportStatus::Official | RomSupportStatus::Unofficial
                    )
            })
            .count()
    }

    pub fn archive_rom_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| {
                matches!(e.category, RomCategory::CustomRom | RomCategory::PrivacyOs)
                    && e.status == RomSupportStatus::Unmaintained
            })
            .count()
    }

    pub fn official_recovery_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| {
                e.category == RomCategory::Recovery
                    && matches!(
                        e.status,
                        RomSupportStatus::Official | RomSupportStatus::Unofficial
                    )
            })
            .count()
    }

    pub fn verified_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_verified).count()
    }
}

/// Runs a single fast read-only ADB shell batch to read SoC, Kernel, Android, Treble, and Bootloader props.
pub fn probe_device_hardware(
    adb: &AdbClient,
    serial: &str,
    fallback_os_flavor: OsFlavor,
    fallback_os_display: &str,
) -> Result<ExperimentalDeviceProfile, String> {
    let script = "\
echo \"PROP_BRAND=$(getprop ro.product.brand)\"; \
echo \"PROP_MARKET=$(getprop ro.product.marketname)\"; \
echo \"PROP_MODEL=$(getprop ro.product.model)\"; \
echo \"PROP_DEVICE=$(getprop ro.product.device)\"; \
echo \"PROP_VDEVICE=$(getprop ro.product.vendor.device)\"; \
echo \"PROP_SOC_MFG=$(getprop ro.soc.manufacturer)\"; \
echo \"PROP_SOC_MODEL=$(getprop ro.soc.model)\"; \
echo \"PROP_PLATFORM=$(getprop ro.board.platform)\"; \
echo \"PROP_HARDWARE=$(getprop ro.hardware)\"; \
echo \"PROP_CHIPNAME=$(getprop ro.hardware.chipname)\"; \
echo \"PROP_ABI=$(getprop ro.product.cpu.abi)\"; \
echo \"PROP_ABILIST=$(getprop ro.product.cpu.abilist)\"; \
echo \"PROP_ANDROID=$(getprop ro.build.version.release)\"; \
echo \"PROP_SDK=$(getprop ro.build.version.sdk)\"; \
echo \"PROP_PATCH=$(getprop ro.build.version.security_patch)\"; \
echo \"PROP_FIRST_API=$(getprop ro.product.first_api_level)\"; \
echo \"PROP_BOARD_API=$(getprop ro.board.api_level)\"; \
echo \"PROP_TREBLE=$(getprop ro.treble.enabled)\"; \
echo \"PROP_VNDK=$(getprop ro.vndk.version)\"; \
echo \"PROP_AB=$(getprop ro.build.ab_update)\"; \
echo \"PROP_SLOT=$(getprop ro.boot.slot_suffix)\"; \
echo \"PROP_DYNAMIC=$(getprop ro.boot.dynamic_partitions)\"; \
echo \"PROP_CRYPTO=$(getprop ro.crypto.state)\"; \
echo \"PROP_VBOOT=$(getprop ro.boot.verifiedbootstate)\"; \
echo \"PROP_LOCKED=$(getprop ro.boot.flash.locked)\"; \
echo \"PROP_OEM_SUP=$(getprop ro.oem_unlock_supported)\"; \
echo \"PROP_UNAME_R=$(uname -r)\"; \
echo \"PROP_NPROC=$(nproc --all 2>/dev/null || nproc 2>/dev/null || grep -c ^processor /proc/cpuinfo 2>/dev/null)\"; \
echo \"PROP_PROC_VER=$(head -n 1 /proc/version 2>/dev/null)\"; \
echo \"PROP_CPU_HW=$(grep -m1 -i '^Hardware' /proc/cpuinfo 2>/dev/null | cut -d: -f2-)\"";

    let raw = adb.shell(serial, &[script])?;
    Ok(parse_hardware_probe_output(
        &raw,
        fallback_os_flavor,
        fallback_os_display,
    ))
}

pub fn parse_hardware_probe_output(
    raw: &str,
    os_flavor: OsFlavor,
    os_display: &str,
) -> ExperimentalDeviceProfile {
    let mut kv: HashMap<&str, String> = HashMap::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim(), v.trim().to_string());
        }
    }
    let get = |k: &str| kv.get(k).cloned().unwrap_or_default();

    let brand = get("PROP_BRAND");
    let model = {
        let m = get("PROP_MARKET");
        if !m.is_empty() { m } else { get("PROP_MODEL") }
    };
    let codename = {
        let d = get("PROP_DEVICE");
        if !d.is_empty() {
            d
        } else {
            get("PROP_VDEVICE")
        }
    };

    let soc_manufacturer = get("PROP_SOC_MFG");
    let soc_model = get("PROP_SOC_MODEL");
    let board_platform = get("PROP_PLATFORM");
    let hardware_name = {
        let chip = get("PROP_CHIPNAME");
        let cpu_hw = get("PROP_CPU_HW");
        let hw = get("PROP_HARDWARE");
        if !chip.is_empty() {
            chip
        } else if !cpu_hw.is_empty() {
            cpu_hw
        } else {
            hw
        }
    };

    let soc_marketing_name = lookup_soc_marketing_name(
        &soc_manufacturer,
        &soc_model,
        &board_platform,
        &hardware_name,
    );

    let cpu_abi = {
        let a = get("PROP_ABI");
        if a.is_empty() { "arm64-v8a".into() } else { a }
    };
    let cpu_abilist = get("PROP_ABILIST");
    let cpu_cores = get("PROP_NPROC").parse::<u32>().unwrap_or(8);

    let kernel_release = get("PROP_UNAME_R");
    let proc_ver = get("PROP_PROC_VER");
    let (kernel_short, gki_status, kernel_compiler) = parse_kernel_info(&kernel_release, &proc_ver);

    let android_version = get("PROP_ANDROID");
    let sdk_int = get("PROP_SDK").parse::<u32>().unwrap_or(0);
    let security_patch = get("PROP_PATCH");
    let first_api_level = get("PROP_FIRST_API")
        .parse::<u32>()
        .or_else(|_| get("PROP_BOARD_API").parse::<u32>())
        .unwrap_or(sdk_int);

    let treble_enabled = get("PROP_TREBLE").eq_ignore_ascii_case("true") || sdk_int >= 27;
    let vndk_version = get("PROP_VNDK");
    let ab_update = get("PROP_AB").eq_ignore_ascii_case("true") || !get("PROP_SLOT").is_empty();
    let active_slot = get("PROP_SLOT");
    let dynamic_partitions =
        get("PROP_DYNAMIC").eq_ignore_ascii_case("true") || first_api_level >= 29;
    let crypto_state = get("PROP_CRYPTO");
    let verified_boot_state = get("PROP_VBOOT");
    let flash_locked = match get("PROP_LOCKED").as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    let oem_unlock_supported = get("PROP_OEM_SUP") == "1";

    let gsi_target_flavor = recommend_gsi_flavor(&cpu_abi, ab_update, treble_enabled);

    ExperimentalDeviceProfile {
        brand,
        model,
        codename,
        os_flavor,
        os_display: os_display.to_string(),
        soc_marketing_name,
        soc_model,
        board_platform,
        hardware_name,
        cpu_abi,
        cpu_abilist,
        cpu_cores,
        kernel_release: if kernel_release.is_empty() {
            "—".into()
        } else {
            kernel_release
        },
        kernel_short,
        kernel_full: proc_ver,
        kernel_compiler,
        gki_status,
        android_version: if android_version.is_empty() {
            "—".into()
        } else {
            android_version
        },
        sdk_int,
        security_patch,
        first_api_level,
        treble_enabled,
        vndk_version,
        ab_update,
        active_slot,
        dynamic_partitions,
        crypto_state,
        verified_boot_state,
        flash_locked,
        oem_unlock_supported,
        gsi_target_flavor,
    }
}

/// Maps raw Android SoC identifiers (`ro.soc.model`, `ro.board.platform`, `ro.hardware`) to
/// recognizable marketing SoC names used by Custom ROM trees and device forums.
pub fn lookup_soc_marketing_name(
    manufacturer: &str,
    soc_model: &str,
    board_platform: &str,
    hardware: &str,
) -> String {
    let combined = format!(
        "{} {} {} {}",
        manufacturer.to_lowercase(),
        soc_model.to_lowercase(),
        board_platform.to_lowercase(),
        hardware.to_lowercase()
    );
    let tokens: Vec<&str> = combined
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    const SOC_TABLE: &[(&str, &str)] = &[
        // Qualcomm Snapdragon Flagship & Upper-Mid
        ("sm8750", "Qualcomm Snapdragon 8 Elite"),
        ("sun", "Qualcomm Snapdragon 8 Elite"),
        ("sm8650", "Qualcomm Snapdragon 8 Gen 3"),
        ("pineapple", "Qualcomm Snapdragon 8 Gen 3"),
        ("sm8635", "Qualcomm Snapdragon 8s Gen 3"),
        ("sm8550", "Qualcomm Snapdragon 8 Gen 2"),
        ("kalama", "Qualcomm Snapdragon 8 Gen 2"),
        ("sm8475", "Qualcomm Snapdragon 8+ Gen 1"),
        ("sm8450", "Qualcomm Snapdragon 8 Gen 1"),
        ("taro", "Qualcomm Snapdragon 8 Gen 1"),
        ("sm8350", "Qualcomm Snapdragon 888 / 888+"),
        ("lahaina", "Qualcomm Snapdragon 888"),
        ("sm8250", "Qualcomm Snapdragon 865 / 870"),
        ("kona", "Qualcomm Snapdragon 865 / 870"),
        ("sm8150", "Qualcomm Snapdragon 855"),
        ("sm7675", "Qualcomm Snapdragon 7+ Gen 3"),
        ("sm7550", "Qualcomm Snapdragon 7 Gen 3"),
        ("sm7475", "Qualcomm Snapdragon 7+ Gen 2"),
        ("sm7435", "Qualcomm Snapdragon 7s Gen 2"),
        ("parrot", "Qualcomm Snapdragon 7s Gen 2 / 6 Gen 1"),
        ("sm7325", "Qualcomm Snapdragon 778G / 778G+"),
        ("sm7150", "Qualcomm Snapdragon 730 / 732G"),
        ("sm7125", "Qualcomm Snapdragon 720G"),
        ("sm6450", "Qualcomm Snapdragon 6 Gen 1"),
        ("sm6375", "Qualcomm Snapdragon 695 / 6s Gen 3"),
        ("holi", "Qualcomm Snapdragon 480 / 695"),
        ("sm6225", "Qualcomm Snapdragon 680 / 685"),
        ("bengal", "Qualcomm Snapdragon 662 / 680"),
        ("sm6115", "Qualcomm Snapdragon 662"),
        ("sm4375", "Qualcomm Snapdragon 4 Gen 1"),
        ("sm4450", "Qualcomm Snapdragon 4 Gen 2"),
        ("sdm660", "Qualcomm Snapdragon 660"),
        ("sdm636", "Qualcomm Snapdragon 636"),
        ("sdm845", "Qualcomm Snapdragon 845"),
        // MediaTek Dimensity & Helio
        ("mt6991", "MediaTek Dimensity 9400"),
        ("mt6989", "MediaTek Dimensity 9300 / 9300+"),
        ("mt6985", "MediaTek Dimensity 9200 / 9200+"),
        ("mt6983", "MediaTek Dimensity 9000 / 9000+"),
        ("mt6897", "MediaTek Dimensity 8300-Ultra"),
        ("mt6896", "MediaTek Dimensity 8200-Ultra"),
        ("mt6895", "MediaTek Dimensity 8100 / 8200"),
        ("mt6893", "MediaTek Dimensity 1200 / 1300"),
        ("mt6886", "MediaTek Dimensity 7200"),
        ("mt6878", "MediaTek Dimensity 7300"),
        ("mt6877", "MediaTek Dimensity 900 / 1080 / 7050"),
        ("mt6855", "MediaTek Dimensity 930 / 7020"),
        ("mt6835", "MediaTek Dimensity 6100+ / 6300"),
        ("mt6833", "MediaTek Dimensity 700 / 810 / 6020"),
        ("mt6789", "MediaTek Helio G99 / G100"),
        ("mt6785", "MediaTek Helio G90T / G95"),
        ("mt6781", "MediaTek Helio G96"),
        ("mt6769", "MediaTek Helio G80 / G85 / G88"),
        ("mt6768", "MediaTek Helio G85 / P65"),
        ("mt6765", "MediaTek Helio P35 / G35 / G37"),
        // Samsung Exynos
        ("s5e9945", "Samsung Exynos 2400"),
        ("s5e9925", "Samsung Exynos 2200"),
        ("s5e8845", "Samsung Exynos 1480"),
        ("s5e8835", "Samsung Exynos 1380"),
        ("s5e8825", "Samsung Exynos 1280"),
        ("exynos850", "Samsung Exynos 850"),
        ("exynos9611", "Samsung Exynos 9611"),
        ("exynos9820", "Samsung Exynos 9820"),
        ("exynos990", "Samsung Exynos 990"),
        ("exynos2100", "Samsung Exynos 2100"),
        // Google Tensor
        ("zuma pro", "Google Tensor G4"),
        ("zumapro", "Google Tensor G4"),
        ("zuma", "Google Tensor G3"),
        ("gs201", "Google Tensor G2"),
        ("gs101", "Google Tensor (G1)"),
        // Unisoc
        ("ums9230", "Unisoc Tiger T606 / T616"),
        ("t606", "Unisoc Tiger T606"),
        ("t612", "Unisoc Tiger T612"),
        ("t616", "Unisoc Tiger T616"),
        ("t618", "Unisoc Tiger T618"),
        ("t820", "Unisoc T820 5G"),
        ("sc9863", "Unisoc SC9863A"),
    ];

    for (needle, pretty) in SOC_TABLE {
        let matched = if needle.contains(' ') {
            combined.contains(needle)
        } else if needle.len() >= 5 {
            tokens
                .iter()
                .any(|t| *t == *needle || t.starts_with(needle))
        } else {
            tokens.contains(needle)
        };
        if matched {
            return (*pretty).to_string();
        }
    }

    let mfg = match manufacturer.trim().to_uppercase().as_str() {
        "QTI" | "QUALCOMM" => "Qualcomm",
        "MEDIATEK" | "MTK" => "MediaTek",
        "SAMSUNG" | "SLSI" => "Samsung",
        "GOOGLE" => "Google",
        "UNISOC" | "SPREADTRUM" => "Unisoc",
        other => {
            if other.is_empty() {
                ""
            } else {
                manufacturer.trim()
            }
        }
    };

    let code = if !soc_model.trim().is_empty() {
        soc_model.trim()
    } else if !board_platform.trim().is_empty() {
        board_platform.trim()
    } else if !hardware.trim().is_empty() {
        hardware.trim()
    } else {
        "Unknown SoC"
    };

    if mfg.is_empty() || code.to_lowercase().contains(&mfg.to_lowercase()) {
        code.to_string()
    } else {
        format!("{mfg} {code}")
    }
}

/// Extracts short kernel release (e.g. `5.15.149`), GKI 2.0/1.0 tag, and compiler info.
pub fn parse_kernel_info(uname_r: &str, proc_version: &str) -> (String, GkiStatus, String) {
    let trimmed = uname_r.trim();
    let short = trimmed
        .split(['-', '+'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("—")
        .to_string();

    let low = format!("{} {}", trimmed.to_lowercase(), proc_version.to_lowercase());
    let gki = if let Some(idx) = low.find("android") {
        let rest = &low[idx..];
        let tag: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let ver_num = tag
            .strip_prefix("android")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        if ver_num >= 12 {
            GkiStatus::Gki2 {
                android_tag: format!("{tag}-{short}"),
            }
        } else if ver_num == 11 {
            GkiStatus::Gki1 {
                android_tag: format!("{tag}-{short}"),
            }
        } else {
            GkiStatus::NonGki
        }
    } else {
        GkiStatus::NonGki
    };

    let compiler = if let Some(idx) = proc_version.find("clang version ") {
        let tail = &proc_version[idx..];
        tail.split(['(', ')', ','])
            .next()
            .unwrap_or("Clang")
            .trim()
            .to_string()
    } else if let Some(idx) = proc_version.find("gcc version ") {
        let tail = &proc_version[idx..];
        tail.split(['(', ')', ','])
            .next()
            .unwrap_or("GCC")
            .trim()
            .to_string()
    } else {
        String::new()
    };

    (short, gki, compiler)
}

pub fn recommend_gsi_flavor(cpu_abi: &str, ab_update: bool, treble_enabled: bool) -> String {
    if !treble_enabled {
        return "Not Treble Supported".to_string();
    }
    let arch = if cpu_abi.contains("arm64") {
        "arm64"
    } else if cpu_abi.contains("x86_64") {
        "x86_64"
    } else if cpu_abi.contains("armeabi") {
        "arm32_binder64"
    } else {
        cpu_abi
    };
    let slot = if ab_update {
        "ab (bvN / bgN)"
    } else {
        "a-only"
    };
    format!("{arch}-{slot}")
}

/// Honest OEM bootloader unlock policy note so users understand real-world prerequisites before attempting Custom ROMs.
pub fn oem_bootloader_guidance(flavor: OsFlavor, lang: Language) -> &'static str {
    match flavor {
        OsFlavor::StockAndroid | OsFlavor::Nothing => tr(
            lang,
            "Ramah Custom ROM: mendukung `fastboot flashing unlock` resmi langsung lewat Opsi Pengembang (OEM Unlocking).",
            "Custom-ROM friendly: supports official `fastboot flashing unlock` directly via Developer Options (OEM Unlocking).",
        ),
        OsFlavor::Motorola => tr(
            lang,
            "Mendukung unlock resmi lewat portal Motorola Bootloader Unlock (kode unlock via email, garansi dapat gugur).",
            "Supports official unlock via Motorola Bootloader Unlock portal (email unlock key; voids warranty).",
        ),
        OsFlavor::HyperOS | OsFlavor::Miui => tr(
            lang,
            "Xiaomi / HyperOS membutuhkan izin unlock resmi lewat aplikasi Mi Community + Mi Unlock Tool (antrean/syarat akun berlaku).",
            "Xiaomi / HyperOS requires official unlock permission via the Mi Community app + Mi Unlock Tool (account wait/quota applies).",
        ),
        OsFlavor::OneUi => tr(
            lang,
            "Samsung Exynos/Global umumnya bisa OEM Unlock via Download Mode (memicu Knox e-fuse permanen 0x1); varian US/Canada Snapdragon biasanya terkunci permanen.",
            "Global/Exynos Samsung models typically allow OEM Unlock in Download Mode (permanently trips Knox 0x1); US/Canada Snapdragon models are usually locked.",
        ),
        OsFlavor::ColorOs => tr(
            lang,
            "OnePlus umumnya mendukung fastboot unlock resmi; sebagian besar OPPO & Realme membatasi unlock bootloader (butuh Deep Testing App khusus model tertentu).",
            "OnePlus usually allows official fastboot unlock; most OPPO & Realme units restrict unlocking (requires model-specific Deep Testing app).",
        ),
        OsFlavor::FuntouchOs => tr(
            lang,
            "Vivo / iQOO umumnya mengunci bootloader secara ketat dan jarang memiliki dukungan Custom ROM resmi.",
            "Vivo / iQOO generally locks bootloaders tightly and rarely has official Custom ROM support.",
        ),
        OsFlavor::Transsion => tr(
            lang,
            "Infinix / Tecno / Itel (MediaTek/Unisoc) umumnya tidak memiliki Custom ROM resmi, namun banyak perangkat Treble yang bisa menjalankan GSI jika bootloader bisa dibuka.",
            "Infinix / Tecno / Itel rarely have official device-specific Custom ROMs, though Treble-enabled devices may boot GSIs if unlockable.",
        ),
        OsFlavor::CarHeadUnit => tr(
            lang,
            "Car Head Unit Android (Pioneer / FYT / TS10 / UIS7862) memakai firmware MCU/CANBUS khusus mobil — hindari flash ROM generik karena bisa mematikan audio amplifier, radio FM, kontrol setir, dan kamera mundur.",
            "Android Car Head Units (Pioneer / FYT / TS10 / UIS7862) rely on vehicle-specific MCU/CANBUS firmware — avoid generic ROMs as they can break audio amplifier, FM radio, steering wheel controls, and reverse camera.",
        ),
        OsFlavor::Other => tr(
            lang,
            "Cek kebijakan unlock bootloader pabrikan dan selalu backup penuh data sebelum membuka bootloader (unlock akan menghapus seluruh data / factory reset).",
            "Verify your vendor's bootloader unlock policy and back up all data first (unlocking wipes user data).",
        ),
    }
}

/// Fetches published Custom ROM, Privacy OS, Recovery, and Treble GSI support exclusively from
/// Metri's dedicated Android Publish API (`/api/v1/android/devices/{codename}`).
///
/// ColkeApp never contacts third-party ROM servers directly — Metri's backend worker syncs,
/// validates, and publishes entries curated by the admin.
pub fn check_custom_rom_repos(
    raw_codename: &str,
    brand: &str,
    model: &str,
    profile: Option<&ExperimentalDeviceProfile>,
) -> CustomRomReport {
    let codename = raw_codename.trim().to_lowercase();
    let checked_at = chrono::Local::now().format("%H:%M:%S").to_string();
    let base_url = telemetry::resolve_base_url();

    let (gh_fallback, xda_fallback, pm_fallback) = default_discovery_links(&codename, brand, model);

    let Some(client_key) = telemetry::resolve_ingest_key() else {
        return CustomRomReport {
            codename,
            brand: brand.to_string(),
            model: model.to_string(),
            checked_at,
            source_label: format!("Metri Publish ({base_url})"),
            last_global_sync_at: String::new(),
            online_repos: 0,
            total_repos: 0,
            oem_unlock_guidance: String::new(),
            error_message: Some(
                "Build lokal ini belum menyertakan key klien ColkeApp (COLKEAPP_METRI_KEY). Gunakan rilis resmi ColkeApp atau set env.telemetry untuk membaca katalog Publish Metri.".into(),
            ),
            entries: Vec::new(),
            github_trees_url: gh_fallback,
            xda_search_url: xda_fallback,
            postmarket_url: pm_fallback,
        };
    };

    let url = build_metri_android_device_url(&base_url, &codename, brand, model, profile);

    init_tls();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();

    let call_res = agent
        .get(&url)
        .header("X-Metri-Key", &client_key)
        .header("Accept", "application/json")
        .header("User-Agent", "ColkeApp-Experimental/1.6")
        .call();

    match call_res {
        Ok(mut resp) => {
            let status = resp.status().as_u16();
            let body = resp
                .body_mut()
                .with_config()
                .limit(2 * 1024 * 1024)
                .read_to_string()
                .unwrap_or_default();

            if status != 200 {
                let api_err = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(|m| m.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| format!("HTTP {status}"));
                return CustomRomReport {
                    codename,
                    brand: brand.to_string(),
                    model: model.to_string(),
                    checked_at,
                    source_label: format!("Metri Publish ({base_url})"),
                    last_global_sync_at: String::new(),
                    online_repos: 0,
                    total_repos: 0,
                    oem_unlock_guidance: String::new(),
                    error_message: Some(format!("Gagal membaca katalog Publish Metri: {api_err}")),
                    entries: Vec::new(),
                    github_trees_url: gh_fallback,
                    xda_search_url: xda_fallback,
                    postmarket_url: pm_fallback,
                };
            }

            match serde_json::from_str::<Value>(&body) {
                Ok(v) => parse_metri_android_device_json(
                    &codename,
                    brand,
                    model,
                    &base_url,
                    &checked_at,
                    &v,
                ),
                Err(e) => CustomRomReport {
                    codename,
                    brand: brand.to_string(),
                    model: model.to_string(),
                    checked_at,
                    source_label: format!("Metri Publish ({base_url})"),
                    last_global_sync_at: String::new(),
                    online_repos: 0,
                    total_repos: 0,
                    oem_unlock_guidance: String::new(),
                    error_message: Some(format!("Respons JSON Metri tidak valid: {e}")),
                    entries: Vec::new(),
                    github_trees_url: gh_fallback,
                    xda_search_url: xda_fallback,
                    postmarket_url: pm_fallback,
                },
            }
        }
        Err(e) => CustomRomReport {
            codename,
            brand: brand.to_string(),
            model: model.to_string(),
            checked_at,
            source_label: format!("Metri Publish ({base_url})"),
            last_global_sync_at: String::new(),
            online_repos: 0,
            total_repos: 0,
            oem_unlock_guidance: String::new(),
            error_message: Some(format!(
                "Tidak dapat terhubung ke server Metri ({base_url}): {e}"
            )),
            entries: Vec::new(),
            github_trees_url: gh_fallback,
            xda_search_url: xda_fallback,
            postmarket_url: pm_fallback,
        },
    }
}

pub fn build_metri_android_device_url(
    base_url: &str,
    codename: &str,
    brand: &str,
    model: &str,
    profile: Option<&ExperimentalDeviceProfile>,
) -> String {
    let base = base_url.trim_end_matches('/');
    let mut params: Vec<(&str, String)> = Vec::new();
    if !brand.trim().is_empty() {
        params.push(("brand", brand.trim().to_string()));
    }
    if !model.trim().is_empty() {
        params.push(("model", model.trim().to_string()));
    }
    if let Some(p) = profile {
        if !p.soc_model.trim().is_empty() {
            params.push(("soc", p.soc_model.trim().to_string()));
        }
        if !p.kernel_short.trim().is_empty() && p.kernel_short != "—" {
            params.push(("kernel", p.kernel_short.trim().to_string()));
        }
        params.push(("gki", p.gki_status.api_tag().to_string()));
        if !p.android_version.trim().is_empty() && p.android_version != "—" {
            params.push(("android", p.android_version.trim().to_string()));
        }
        params.push(("treble", if p.treble_enabled { "1" } else { "0" }.into()));
        params.push(("ab", if p.ab_update { "1" } else { "0" }.into()));
        if !p.cpu_abi.trim().is_empty() {
            params.push(("abi", p.cpu_abi.trim().to_string()));
        }
    }
    let encoded_code = url_encode_component(codename);
    if params.is_empty() {
        format!("{base}/api/v1/android/devices/{encoded_code}")
    } else {
        let qs = params
            .into_iter()
            .map(|(k, v)| format!("{k}={}", url_encode_component(&v)))
            .collect::<Vec<_>>()
            .join("&");
        format!("{base}/api/v1/android/devices/{encoded_code}?{qs}")
    }
}

pub fn parse_metri_android_device_json(
    codename: &str,
    fallback_brand: &str,
    fallback_model: &str,
    base_url: &str,
    checked_at: &str,
    v: &Value,
) -> CustomRomReport {
    let dev = v.get("device");
    let brand = dev
        .and_then(|d| d.get("brand"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_brand)
        .to_string();
    let model = dev
        .and_then(|d| d.get("name"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_model)
        .to_string();
    let oem_guidance = dev
        .and_then(|d| d.get("oem_unlock_guidance"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let meta = v.get("catalog_meta");
    let last_global_sync_at = meta
        .and_then(|m| m.get("last_global_sync_at"))
        .and_then(|x| x.as_str())
        .map(shorten_iso_ts)
        .unwrap_or_default();
    let online_repos = meta
        .and_then(|m| m.get("online_repos"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;
    let total_repos = meta
        .and_then(|m| m.get("total_repos"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;

    let (gh_fb, xda_fb, pm_fb) = default_discovery_links(codename, &brand, &model);
    let disc = v.get("discovery_links");
    let github_trees_url = disc
        .and_then(|d| d.get("github_trees_url"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(gh_fb);
    let xda_search_url = disc
        .and_then(|d| d.get("xda_search_url"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(xda_fb);
    let postmarket_url = disc
        .and_then(|d| d.get("postmarket_url"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(pm_fb);

    let mut entries = Vec::new();
    if let Some(arr) = v.get("entries").and_then(|e| e.as_array()) {
        for item in arr {
            let s = |k: &str| {
                item.get(k)
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let opt_s = |k: &str| {
                let val = s(k);
                if val.is_empty() { None } else { Some(val) }
            };
            let cat = RomCategory::from_api(&s("category"));
            let status = RomSupportStatus::from_api(&s("support_status"));
            let primary_url = {
                let dl = s("download_url");
                if !dl.is_empty() {
                    dl
                } else {
                    s("source_repo_url")
                }
            };
            let primary_label = match cat {
                RomCategory::TrebleGsi => "Download GSI".into(),
                RomCategory::Recovery => "Download Recovery".into(),
                _ => "Download".into(),
            };
            let device_repos: Vec<String> = item
                .get("device_repos")
                .and_then(|r| r.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();

            entries.push(RomRepoMatch {
                distro_name: s("rom_name"),
                category: cat,
                status,
                repo_health: s("repo_health"),
                latest_version: s("latest_version"),
                android_version: s("android_version"),
                min_kernel: s("min_kernel"),
                maintainer: s("maintainer"),
                build_date: s("build_date"),
                summary: s("summary"),
                admin_notes: s("admin_notes"),
                known_issues: s("known_issues"),
                is_verified: item
                    .get("is_verified")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                is_recommended: item
                    .get("is_recommended")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                primary_url,
                primary_label,
                repo_url: opt_s("source_repo_url"),
                forum_url: opt_s("forum_url"),
                install_guide_url: opt_s("install_guide_url"),
                device_repos,
            });
        }
    }

    CustomRomReport {
        codename: codename.to_string(),
        brand,
        model,
        checked_at: checked_at.to_string(),
        source_label: format!("Metri Publish ({base_url})"),
        last_global_sync_at,
        online_repos,
        total_repos,
        oem_unlock_guidance: oem_guidance,
        error_message: None,
        entries,
        github_trees_url,
        xda_search_url,
        postmarket_url,
    }
}

fn default_discovery_links(codename: &str, brand: &str, model: &str) -> (String, String, String) {
    let brand_slug = brand.trim().to_lowercase().replace(' ', "+");
    let query_full = format!("{} {} {}", brand.trim(), model.trim(), codename)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("+");
    let gh = if brand_slug.is_empty() {
        format!("https://github.com/search?q=android_device+{codename}&type=repositories")
    } else {
        format!(
            "https://github.com/search?q=android_device_{brand_slug}_{codename}+OR+device_{codename}&type=repositories"
        )
    };
    let xda = format!("https://xdaforums.com/search/?q={query_full}+custom+rom");
    let pm = format!("https://wiki.postmarketos.org/index.php?search={codename}");
    (gh, xda, pm)
}

fn shorten_iso_ts(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 16 {
        t[..16].replace('T', " ") + " UTC"
    } else {
        t.to_string()
    }
}

fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_popular_socs_and_parses_gki_kernels() {
        assert_eq!(
            lookup_soc_marketing_name("Mediatek", "MT6896Z/CZA", "mt6895", "mt6895"),
            "MediaTek Dimensity 8200-Ultra"
        );
        assert_eq!(
            lookup_soc_marketing_name("QTI", "SM6375", "holi", "qcom"),
            "Qualcomm Snapdragon 695 / 6s Gen 3"
        );
        assert_eq!(
            lookup_soc_marketing_name("QTI", "SM7435", "parrot", "qcom"),
            "Qualcomm Snapdragon 7s Gen 2"
        );
        assert_eq!(
            lookup_soc_marketing_name("Samsung", "s5e8835", "s5e8835", "exynos"),
            "Samsung Exynos 1380"
        );

        let (short, gki, compiler) = parse_kernel_info(
            "5.10.246-android12-9-00012-g730d06ec05ff",
            "Linux version 5.10.246-android12-9 (build@host) (Android clang version 12.0.5 (https://android.googlesource.com/toolchain)) #1 SMP",
        );
        assert_eq!(short, "5.10.246");
        assert!(gki.is_gki2());
        assert_eq!(gki.badge_label(), "GKI 2.0 (android12-5.10.246)");
        assert_eq!(compiler, "clang version 12.0.5");

        let (old_short, old_gki, _) = parse_kernel_info("4.14.186-perf+", "");
        assert_eq!(old_short, "4.14.186");
        assert_eq!(old_gki, GkiStatus::NonGki);
    }

    #[test]
    fn parses_hardware_probe_and_metri_publish_api_payload() {
        let sample = "\
PROP_BRAND=Redmi
PROP_MARKET=Redmi Pad Pro
PROP_MODEL=2405CRPFDG
PROP_DEVICE=dizi
PROP_SOC_MFG=QTI
PROP_SOC_MODEL=SM7435
PROP_PLATFORM=parrot
PROP_HARDWARE=qcom
PROP_ABI=arm64-v8a
PROP_ABILIST=arm64-v8a,armeabi-v7a,armeabi
PROP_ANDROID=16
PROP_SDK=36
PROP_PATCH=2026-10-01
PROP_FIRST_API=34
PROP_TREBLE=true
PROP_VNDK=32
PROP_AB=true
PROP_SLOT=_a
PROP_DYNAMIC=true
PROP_CRYPTO=encrypted
PROP_VBOOT=green
PROP_LOCKED=1
PROP_UNAME_R=5.10.246-android12-9-g12345
PROP_NPROC=8
PROP_PROC_VER=Linux version 5.10.246-android12-9 (clang version 12.0.5 (https://llvm))
";
        let prof = parse_hardware_probe_output(sample, OsFlavor::HyperOS, "HyperOS 2");
        assert_eq!(prof.codename, "dizi");
        assert_eq!(prof.model, "Redmi Pad Pro");
        assert_eq!(prof.soc_marketing_name, "Qualcomm Snapdragon 7s Gen 2");
        assert_eq!(prof.kernel_short, "5.10.246");
        assert!(prof.gki_status.is_gki2());
        assert_eq!(prof.gsi_target_flavor, "arm64-ab (bvN / bgN)");

        let url = build_metri_android_device_url(
            "https://metri.reatoz.com",
            "dizi",
            "Redmi",
            "Redmi Pad Pro",
            Some(&prof),
        );
        assert!(url.starts_with("https://metri.reatoz.com/api/v1/android/devices/dizi?"));
        assert!(url.contains("soc=SM7435"));
        assert!(url.contains("treble=1"));

        let metri_json: Value = serde_json::from_str(
            r#"{
              "codename": "fogos",
              "device": { "brand": "Motorola", "name": "moto g45 5G", "oem_unlock_guidance": "Portal resmi Motorola" },
              "catalog_meta": { "source": "metri", "last_global_sync_at": "2026-12-30T03:00:00Z", "online_repos": 14, "total_repos": 16 },
              "entries": [
                {
                  "rom_name": "LineageOS",
                  "category": "custom_rom",
                  "support_status": "official",
                  "repo_health": "online",
                  "latest_version": "LineageOS 24.0",
                  "android_version": "16",
                  "maintainer": "LineageOS Official",
                  "download_url": "https://download.lineageos.org/devices/fogos",
                  "source_repo_url": "https://github.com/LineageOS",
                  "install_guide_url": "https://wiki.lineageos.org/devices/fogos/install/",
                  "device_repos": ["android_device_motorola_fogos"],
                  "summary": "Build resmi LineageOS 24.0",
                  "admin_notes": "Stabil untuk harian",
                  "known_issues": "Tidak ada",
                  "is_verified": true,
                  "is_recommended": true
                }
              ]
            }"#,
        )
        .unwrap();
        let rep = parse_metri_android_device_json(
            "fogos",
            "Motorola",
            "moto g45 5G",
            "https://metri.reatoz.com",
            "04:20:00",
            &metri_json,
        );
        assert_eq!(rep.entries.len(), 1);
        assert_eq!(rep.online_repos, 14);
        assert_eq!(rep.verified_count(), 1);
        assert!(rep.entries[0].is_verified);
        assert_eq!(rep.entries[0].admin_notes, "Stabil untuk harian");
    }
}
