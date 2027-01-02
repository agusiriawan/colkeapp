use crate::adb::AdbClient;
#[cfg(target_os = "windows")]
use crate::adb::background_command;
use crate::history::history_dir;
use crate::network::init_tls;
use crate::telemetry;
use chrono::Local;
use flate2::read::GzDecoder;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::time::{Duration, Instant};

/// Curated Set-Top Box (STB) Armbian Server profile served by Metri Publish (`/api/v1/android/stb`)
/// or built-in offline fallback presets (HG680-P, B860H, B860H-V5, HG680-FJ, X96 Mini, etc.).
#[derive(Debug, Clone)]
pub struct StbDeviceProfile {
    pub codename: String,
    pub aliases: Vec<String>,
    pub brand: String,
    pub device_name: String,
    pub soc: String,
    pub platform: String,
    pub os_family: String,
    pub rom_slug: String,

    pub distro_label: String,
    pub latest_version: String,
    pub build_date: String,

    pub armbian_install_id: String,
    pub dtb_file: String,
    pub dtb_path: String,
    pub uboot_overload: String,
    pub boot_conf: String,
    pub specs: String,

    pub download_url: String,
    pub image_filename: String,
    pub image_size_bytes: u64,
    pub default_ssh_user: String,
    pub default_ssh_pass: String,

    pub summary: String,
    pub admin_notes: String,
    pub known_issues: String,
    pub is_verified: bool,
    pub is_recommended: bool,
    pub from_metri: bool,
}

impl StbDeviceProfile {
    pub fn selection_key(&self) -> String {
        format!("{}::{}", self.codename, self.rom_slug)
    }

    pub fn is_openwrt(&self) -> bool {
        self.os_family.eq_ignore_ascii_case("openwrt")
            || self.rom_slug.to_lowercase().contains("wrt")
            || self.distro_label.to_lowercase().contains("wrt")
    }

    pub fn matches_os_filter(&self, filter: &str) -> bool {
        let f = filter.trim().to_lowercase();
        if f.is_empty() {
            return true;
        }
        let hay =
            format!("{} {} {}", self.rom_slug, self.distro_label, self.os_family).to_lowercase();
        match f.as_str() {
            "openwrt" => hay.contains("openwrt") && !hay.contains("immortalwrt"),
            "bookworm" => hay.contains("bookworm") && !hay.contains("casaos"),
            "casaos" => hay.contains("casaos"),
            _ => hay.contains(&f),
        }
    }

    pub fn display_title(&self) -> String {
        if self.device_name.is_empty() {
            self.codename.clone()
        } else {
            self.device_name.clone()
        }
    }

    pub fn matches_query(&self, q: &str) -> bool {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.codename.to_lowercase().contains(&q)
            || self.device_name.to_lowercase().contains(&q)
            || self.brand.to_lowercase().contains(&q)
            || self.soc.to_lowercase().contains(&q)
            || self.dtb_file.to_lowercase().contains(&q)
            || self.distro_label.to_lowercase().contains(&q)
            || self.aliases.iter().any(|a| a.to_lowercase().contains(&q))
    }
}

/// One-click Home Server stack preset served by Metri (`/api/v1/android/stb`) for Phase 2 SSH setup.
#[derive(Debug, Clone)]
pub struct StbServerStack {
    pub id: String,
    pub name: String,
    pub badge: String,
    pub category: String,
    pub port: u16,
    pub description: String,
    pub install_cmd: String,
    pub min_ram_mb: u32,
    pub dashboard_url: String,
}

impl StbServerStack {
    pub fn resolved_dashboard_url(&self, ip: &str) -> Option<String> {
        let tmpl = self.dashboard_url.trim();
        let ip = ip.trim();
        if tmpl.is_empty() || ip.is_empty() {
            return None;
        }
        Some(tmpl.replace("{ip}", ip))
    }
}

/// Complete response from Metri `/api/v1/android/stb` (with safe offline fallback presets if needed).
#[derive(Debug, Clone)]
pub struct StbCatalogResponse {
    pub source: String,
    pub published_stb_count: usize,
    pub online_repos: usize,
    pub total_repos: usize,
    pub devices: Vec<StbDeviceProfile>,
    pub server_stacks: Vec<StbServerStack>,
    pub using_fallback_presets: bool,
    pub notice: Option<String>,
}

/// Strictly validated removable SD Card / USB Flashdisk target (never internal OS disks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovableDisk {
    pub device_path: String,
    pub raw_write_path: String,
    pub confirm_token: String,
    pub name: String,
    pub size_bytes: u64,
    pub bus_protocol: String,
    pub mount_points: Vec<String>,
}

impl RemovableDisk {
    pub fn label(&self) -> String {
        let gb = self.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        format!(
            "{} — {} ({:.1} GB • {})",
            self.device_path, self.name, gb, self.bus_protocol
        )
    }
}

/// Live progress update emitted during STB image download, decompression, writing, or patching.
#[derive(Debug, Clone)]
pub struct StbFlashProgress {
    pub stage: String,
    pub percent: f32,
    pub detail: String,
}

/// Summary report returned after completing a real removable-disk flash or Dry-Run simulation.
#[derive(Debug, Clone)]
pub struct StbFlashReport {
    pub dry_run: bool,
    pub target_desc: String,
    pub image_bytes_written: u64,
    pub image_sha256: String,
    pub boot_mount_path: Option<PathBuf>,
    pub dtb_patched: Option<String>,
    pub uboot_patched: Option<String>,
    pub helper_script_written: bool,
    pub ejected: bool,
    pub notes: Vec<String>,
}

/// Result of patching an Armbian BOOT partition (FAT32) for a specific STB profile.
#[derive(Debug, Clone)]
pub struct BootPatchSummary {
    pub boot_conf_updated: Option<String>,
    pub dtb_applied: Option<String>,
    pub uboot_copied_from: Option<String>,
    pub manifest_written: bool,
    pub helper_script_written: bool,
    pub notes: Vec<String>,
}

/// Hint parsed from an ADB-connected Android STB box (via USB or LAN TCP/IP).
#[derive(Debug, Clone)]
pub struct AdbStbHint {
    pub is_likely_amlogic_stb: bool,
    pub suggested_codename: Option<String>,
    pub summary: String,
}

pub fn stb_images_cache_dir() -> PathBuf {
    history_dir().join("stb_images")
}

/// Fetches curated & published STB Armbian profiles + server stack presets from Metri Publish Hub
/// (`GET {METRI_URL}/api/v1/android/stb`) using ColkeApp's existing `X-Metri-Key`.
pub fn fetch_metri_stb_catalog() -> Result<StbCatalogResponse, String> {
    init_tls();
    let base_url = telemetry::resolve_base_url();
    let Some(api_key) = telemetry::resolve_ingest_key() else {
        return Ok(fallback_stb_catalog(Some(
            "Kunci klien Metri belum dikonfigurasi pada build ini — menggunakan profil STB bawaan (offline fallback)."
                .to_string(),
        )));
    };

    let url = format!("{}/api/v1/android/stb", base_url.trim_end_matches('/'));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(14)))
        .build()
        .into();

    let resp = agent
        .get(&url)
        .header("User-Agent", "ColkeApp-STB-Studio/1.0")
        .header("Accept", "application/json")
        .header("X-Metri-Key", &api_key)
        .call();

    let mut resp = match resp {
        Ok(r) => r,
        Err(e) => {
            return Ok(fallback_stb_catalog(Some(format!(
                "Metri Publish Hub tidak terjangkau saat ini ({e}) — menampilkan profil STB bawaan untuk mode offline/uji lokal."
            ))));
        }
    };

    let body = resp
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca respons Metri STB API: {e}"))?;

    parse_metri_stb_catalog_json(&body)
}

pub fn parse_metri_stb_catalog_json(raw: &str) -> Result<StbCatalogResponse, String> {
    let v: Value =
        serde_json::from_str(raw).map_err(|e| format!("Format JSON Metri STB tidak valid: {e}"))?;

    let meta = v.get("catalog_meta").unwrap_or(&Value::Null);
    let published_stb_count = meta
        .get("published_stb_count")
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;
    let online_repos = meta
        .get("online_repos")
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;
    let total_repos = meta
        .get("total_repos")
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;

    let mut devices = Vec::new();
    if let Some(arr) = v.get("devices").and_then(|x| x.as_array()) {
        for item in arr {
            devices.push(parse_stb_device_json(item));
        }
    }

    let mut server_stacks = Vec::new();
    if let Some(arr) = v.get("server_stacks").and_then(|x| x.as_array()) {
        for item in arr {
            server_stacks.push(StbServerStack {
                id: json_str(item, "id"),
                name: json_str(item, "name"),
                badge: json_str(item, "badge"),
                category: non_empty_or(json_str(item, "category"), "cloud_nas"),
                port: item.get("port").and_then(|x| x.as_u64()).unwrap_or(0) as u16,
                description: json_str(item, "description"),
                install_cmd: json_str(item, "install_cmd"),
                min_ram_mb: item
                    .get("min_ram_mb")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(512) as u32,
                dashboard_url: json_str(item, "dashboard_url"),
            });
        }
    }
    if server_stacks.is_empty() {
        server_stacks = builtin_fallback_server_stacks();
    }

    let using_fallback_presets = devices.is_empty();
    let notice = if using_fallback_presets {
        devices = builtin_fallback_stb_profiles();
        Some(
            "Terhubung ke Metri Publish Hub (/api/v1/android/stb), namun belum ada profil STB yang dipublikasikan oleh admin. Klik Sync di Metri (/backend/android/repos) lalu Publish HG680-P/B860H di /backend/android/publish — sementara ini profil preset bawaan aktif untuk persiapan & uji lokal."
                .to_string(),
        )
    } else {
        None
    };

    Ok(StbCatalogResponse {
        source: json_str(&v, "source"),
        published_stb_count,
        online_repos,
        total_repos,
        devices,
        server_stacks,
        using_fallback_presets,
        notice,
    })
}

fn parse_stb_device_json(item: &Value) -> StbDeviceProfile {
    let md = item.get("metadata").unwrap_or(&Value::Null);
    let aliases = item
        .get("codename_aliases")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let platform = non_empty_or(json_str(md, "platform"), "amlogic");
    let dtb_file = json_str(md, "dtb_file");
    let dtb_path = non_empty_or(
        json_str(md, "dtb_path"),
        if dtb_file.is_empty() {
            String::new()
        } else {
            format!("/dtb/{platform}/{dtb_file}")
        },
    );

    let rom_slug = non_empty_or(json_str(item, "rom_slug"), "armbian-ophub-bookworm");
    let os_family = non_empty_or(
        json_str(md, "os_family"),
        if rom_slug.contains("wrt") {
            "openwrt"
        } else {
            "armbian"
        },
    );

    StbDeviceProfile {
        codename: json_str(item, "codename"),
        aliases,
        brand: json_str(item, "brand"),
        device_name: json_str(item, "device_name"),
        soc: non_empty_or(json_str(md, "soc"), json_str(item, "soc_hint")),
        platform,
        os_family,
        rom_slug,
        distro_label: non_empty_or(
            json_str(md, "distro_label"),
            json_str(item, "android_version"),
        ),
        latest_version: json_str(item, "latest_version"),
        build_date: json_str(item, "build_date"),
        armbian_install_id: json_str(md, "armbian_install_id"),
        dtb_file,
        dtb_path,
        uboot_overload: json_str(md, "uboot_overload"),
        boot_conf: non_empty_or(json_str(md, "boot_conf"), "uEnv.txt"),
        specs: json_str(md, "specs"),
        download_url: json_str(item, "download_url"),
        image_filename: json_str(md, "image_filename"),
        image_size_bytes: md
            .get("image_size_bytes")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
        default_ssh_user: non_empty_or(json_str(md, "default_ssh_user"), "root"),
        default_ssh_pass: non_empty_or(json_str(md, "default_ssh_pass"), "1234"),
        summary: json_str(item, "summary"),
        admin_notes: json_str(item, "admin_notes"),
        known_issues: json_str(item, "known_issues"),
        is_verified: item
            .get("is_verified")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        is_recommended: item
            .get("is_recommended")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        from_metri: true,
    }
}

pub fn fallback_stb_catalog(notice: Option<String>) -> StbCatalogResponse {
    StbCatalogResponse {
        source: "builtin-fallback".to_string(),
        published_stb_count: 0,
        online_repos: 0,
        total_repos: 0,
        devices: builtin_fallback_stb_profiles(),
        server_stacks: builtin_fallback_server_stacks(),
        using_fallback_presets: true,
        notice,
    }
}

/// Built-in official Ophub STB profiles (multi-OS: Debian 12 Bookworm, Debian 13 Trixie,
/// Ubuntu 24.04 Noble, OpenWrt Official, ImmortalWrt) used as fallback before the Metri
/// admin publishes STB entries, or when flashing a local `.img.gz` offline.
pub fn builtin_fallback_stb_profiles() -> Vec<StbDeviceProfile> {
    vec![
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into(), "btv-9".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Debian 12 (Bookworm LTS) paling stabil untuk HG680-P — mendukung Cockpit, OpenMediaVault 7, Dockge, 1Panel & CasaOS.".into(),
            admin_notes: "Kombinasi paling hemat untuk eMMC 8GB: Armbian Bookworm + Cockpit + Dockge (~70MB RAM).".into(),
            known_issues: "Wi-Fi internal beberapa batch HG680-P tidak aktif di kernel mainline; sangat disarankan kabel LAN RJ45.".into(),
            is_verified: true,
            is_recommended: true,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-trixie".into(),
            distro_label: "Debian 13 (Trixie)".into(),
            latest_version: "Armbian Trixie Server · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x_trixie_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Debian 13 (Trixie) lebih segar & modern untuk HG680-P — cocok untuk Cockpit, Dockge, dan Docker terbaru.".into(),
            admin_notes: String::new(),
            known_issues: "Untuk OpenMediaVault 7 disarankan tetap memilih Debian 12 (Bookworm).".into(),
            is_verified: true,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-noble".into(),
            distro_label: "Ubuntu 24.04 (Noble)".into(),
            latest_version: "Armbian Noble LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x_noble_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Ubuntu 24.04 LTS (Noble) ARM64 Server untuk HG680-P — kompatibel penuh dengan CasaOS, 1Panel, dan Docker.".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into(), "casaos".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "casaos".into(),
            rom_slug: "armbian-casaos".into(),
            distro_label: "CasaOS (Armbian Debian 12)".into(),
            latest_version: "CasaOS · Armbian Bookworm LTS (Kernel 6.12.x)".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • Personal Cloud + Docker".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Paket Personal Cloud CasaOS berbasis Armbian Debian 12 LTS untuk HG680-P — otomatis menyertakan skrip & preset instalasi CasaOS 1-klik.".into(),
            admin_notes: "Disarankan install Armbian ke eMMC dulu (ID 105) lalu jalankan 1-Klik CasaOS di Step 4.".into(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: true,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into(), "openwrt".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "openwrt".into(),
            rom_slug: "openwrt-ophub-official".into(),
            distro_label: "OpenWrt Official".into(),
            latest_version: "OpenWrt Main (~340MB Ultra Light)".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • ~60MB RAM Idle".into(),
            download_url: String::new(),
            image_filename: "openwrt_official_amlogic_s905x_k6.12.*_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "password".into(),
            summary: "OS Router & Server ultra-ringan (~340MB, ~60MB RAM) untuk ubah HG680-P jadi Router, AdGuard DNS, Tailscale VPN & NAS ringan (LuCI http://192.168.1.1).".into(),
            admin_notes: "Default login LuCI/SSH OpenWrt Ophub: root / password pada 192.168.1.1.".into(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680p".into(),
            aliases: vec!["hg680-p".into(), "s905x".into(), "p212".into(), "immortalwrt".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-P / HG680P (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "openwrt".into(),
            rom_slug: "immortalwrt-ophub".into(),
            distro_label: "ImmortalWrt".into(),
            latest_version: "ImmortalWrt Master (~358MB Ultra Light)".into(),
            build_date: String::new(),
            armbian_install_id: "105".into(),
            dtb_file: "meson-gxl-s905x-p212.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-p212.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • LuCI Lengkap".into(),
            download_url: String::new(),
            image_filename: "openwrt_immortalwrt_amlogic_s905x_k6.12.*_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "password".into(),
            summary: "ImmortalWrt ultra-ringan dengan paket jaringan LuCI lengkap — favorit komunitas STB Indonesia untuk router/gateway/VPN.".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: false,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "b860h".into(),
            aliases: vec!["zte-b860h".into(), "b860h-v1".into(), "b860h-v2".into(), "s905x-b860h".into()],
            brand: "ZTE / Amlogic".into(),
            device_name: "ZTE B860H v1/v2 (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "106".into(),
            dtb_file: "meson-gxl-s905x-b860h.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-b860h.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x-b860h_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Profil ZTE B860H v1/v2 (Amlogic S905X) — DTB b860h + u-boot-p212.bin, armbian-install ID 106.".into(),
            admin_notes: "Jika revisi board B860H tertentu terkendala LAN, fallback DTB `meson-gxl-s905x-p212.dtb` sering berhasil.".into(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: true,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "b860h".into(),
            aliases: vec!["zte-b860h".into(), "s905x-b860h".into(), "casaos".into()],
            brand: "ZTE / Amlogic".into(),
            device_name: "ZTE B860H v1/v2 (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "casaos".into(),
            rom_slug: "armbian-casaos".into(),
            distro_label: "CasaOS (Armbian Debian 12)".into(),
            latest_version: "CasaOS · Armbian Bookworm LTS (Kernel 6.12.x)".into(),
            build_date: String::new(),
            armbian_install_id: "106".into(),
            dtb_file: "meson-gxl-s905x-b860h.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-b860h.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • Personal Cloud + Docker".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x-b860h_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Paket Personal Cloud CasaOS berbasis Armbian Debian 12 LTS untuk ZTE B860H v1/v2 (ID 106).".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "b860h".into(),
            aliases: vec!["zte-b860h".into(), "s905x-b860h".into(), "openwrt".into()],
            brand: "ZTE / Amlogic".into(),
            device_name: "ZTE B860H v1/v2 (S905X)".into(),
            soc: "S905X".into(),
            platform: "amlogic".into(),
            os_family: "openwrt".into(),
            rom_slug: "openwrt-ophub-official".into(),
            distro_label: "OpenWrt Official".into(),
            latest_version: "OpenWrt Main (~340MB Ultra Light)".into(),
            build_date: String::new(),
            armbian_install_id: "106".into(),
            dtb_file: "meson-gxl-s905x-b860h.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905x-b860h.dtb".into(),
            uboot_overload: "u-boot-p212.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • ~60MB RAM Idle".into(),
            download_url: String::new(),
            image_filename: "openwrt_official_amlogic_s905x-b860h_k6.12.*_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "password".into(),
            summary: "OpenWrt Official ultra-ringan untuk ZTE B860H v1/v2 — hemat eMMC 8GB & RAM 2GB.".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: false,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "b860h-v5".into(),
            aliases: vec!["zte-b860h-v5".into(), "s905x2-b860h-v5".into()],
            brand: "ZTE / Amlogic".into(),
            device_name: "ZTE B860H v5 (S905X2)".into(),
            soc: "S905X2".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "309".into(),
            dtb_file: "meson-g12a-b860h-v5.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-g12a-b860h-v5.dtb".into(),
            uboot_overload: "u-boot-x96max.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • USB 3.0 • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x2-b860h-v5_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Profil ZTE B860H v5 (Amlogic S905X2 G12A) dengan USB 3.0 — armbian-install ID 309.".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: true,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "hg680-fj".into(),
            aliases: vec!["hg680fj".into(), "s905x2-hg680fj".into()],
            brand: "FiberHome / Amlogic".into(),
            device_name: "FiberHome HG680-FJ (S905X2)".into(),
            soc: "S905X2".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "308".into(),
            dtb_file: "meson-g12a-hg680-fj.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-g12a-hg680-fj.dtb".into(),
            uboot_overload: "u-boot-x96max.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 8GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x2-hg680fj_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Profil FiberHome HG680-FJ (Amlogic S905X2 G12A) — armbian-install ID 308.".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: false,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "x96-mini".into(),
            aliases: vec!["s905w-x96-mini".into(), "x96mini".into()],
            brand: "Enybox / Amlogic".into(),
            device_name: "X96 Mini (S905W)".into(),
            soc: "S905W".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "113".into(),
            dtb_file: "meson-gxl-s905w-x96-mini.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-gxl-s905w-x96-mini.dtb".into(),
            uboot_overload: "u-boot-s905x-s912.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "2GB RAM / 16GB eMMC • 100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905w_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Profil X96 Mini (Amlogic S905W) — memakai image dasar s905w + Auto-DTB x96-mini (ID 113).".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: false,
            is_recommended: false,
            from_metri: false,
        },
        StbDeviceProfile {
            codename: "x96-max-plus".into(),
            aliases: vec!["x96max+".into(), "s905x3".into()],
            brand: "Enybox / Amlogic".into(),
            device_name: "X96 Max+ (S905X3)".into(),
            soc: "S905X3".into(),
            platform: "amlogic".into(),
            os_family: "armbian".into(),
            rom_slug: "armbian-ophub-bookworm".into(),
            distro_label: "Debian 12 (Bookworm)".into(),
            latest_version: "Armbian Bookworm LTS · Kernel 6.12.x".into(),
            build_date: String::new(),
            armbian_install_id: "501".into(),
            dtb_file: "meson-sm1-x96-max-plus-100m.dtb".into(),
            dtb_path: "/dtb/amlogic/meson-sm1-x96-max-plus-100m.dtb".into(),
            uboot_overload: "u-boot-x96maxplus.bin".into(),
            boot_conf: "uEnv.txt".into(),
            specs: "4GB RAM / 32GB eMMC • Gigabit/100Mb LAN".into(),
            download_url: String::new(),
            image_filename: "Armbian_*_amlogic_s905x3_bookworm_*_server_*.img.gz".into(),
            image_size_bytes: 0,
            default_ssh_user: "root".into(),
            default_ssh_pass: "1234".into(),
            summary: "Profil X96 Max+ (Amlogic S905X3 4GB RAM) — sangat lega untuk CasaOS, OMV, 1Panel & banyak container Docker (ID 501).".into(),
            admin_notes: String::new(),
            known_issues: String::new(),
            is_verified: false,
            is_recommended: false,
            from_metri: false,
        },
    ]
}

pub fn builtin_fallback_server_stacks() -> Vec<StbServerStack> {
    vec![
        StbServerStack {
            id: "cockpit".into(),
            name: "Cockpit (Debian Native)".into(),
            badge: "ULTRA LIGHT".into(),
            category: "lightweight".into(),
            port: 9090,
            description: "Panel resmi Debian (~30MB RAM, ~40MB disk, 0% CPU saat idle). Paling hemat untuk STB RAM 2GB / eMMC 8GB — monitor suhu, disk, systemd & web terminal.".into(),
            install_cmd: "apt-get update && apt-get install -y --no-install-recommends cockpit && systemctl enable --now cockpit.socket".into(),
            min_ram_mb: 256,
            dashboard_url: "https://{ip}:9090".into(),
        },
        StbServerStack {
            id: "dockge".into(),
            name: "Dockge Compose Manager".into(),
            badge: "LIGHTWEIGHT".into(),
            category: "lightweight".into(),
            port: 5001,
            description: "Manajer Docker Compose super hemat (~30MB RAM). Pasangan terbaik bersama Cockpit sebagai pengganti CasaOS yang ringan di eMMC 8GB.".into(),
            install_cmd: "mkdir -p /opt/stacks /opt/dockge && cd /opt/dockge && curl -fsSL https://raw.githubusercontent.com/louislam/dockge/master/compose.yaml -o compose.yaml && docker compose up -d".into(),
            min_ram_mb: 512,
            dashboard_url: "http://{ip}:5001".into(),
        },
        StbServerStack {
            id: "casaos".into(),
            name: "CasaOS Personal Cloud".into(),
            badge: "POPULAR CLOUD".into(),
            category: "cloud_nas".into(),
            port: 80,
            description: "Dashboard Home Server berbasis Docker dengan App Store 1-klik, File Manager & Media Server — sangat ramah pemula di HG680-P & B860H.".into(),
            install_cmd: "curl -fsSL https://get.casaos.io | sudo bash".into(),
            min_ram_mb: 1024,
            dashboard_url: "http://{ip}".into(),
        },
        StbServerStack {
            id: "omv".into(),
            name: "OpenMediaVault 7 (OMV)".into(),
            badge: "DEBIAN NAS".into(),
            category: "cloud_nas".into(),
            port: 80,
            description: "Panel NAS murni berbasis Debian Bookworm (~140MB RAM) untuk File Sharing SMB/NFS, HDD USB eksternal, SMART health & Docker via omv-extras.".into(),
            install_cmd: "wget -O - https://github.com/OpenMediaVault-Plugin-Developers/installScript/raw/master/install | sudo bash".into(),
            min_ram_mb: 1024,
            dashboard_url: "http://{ip}".into(),
        },
        StbServerStack {
            id: "1panel".into(),
            name: "1Panel Linux Server".into(),
            badge: "SERVER PANEL".into(),
            category: "cloud_nas".into(),
            port: 8090,
            description: "Panel server modern berbasis Go (App Store Docker, File Manager, Terminal, Firewall, Cron) — sangat populer di komunitas STB Armbian.".into(),
            install_cmd: "curl -sSL https://resource.fit2cloud.com/1panel/package/quick_start.sh -o /tmp/1panel.sh && sudo bash /tmp/1panel.sh".into(),
            min_ram_mb: 1024,
            dashboard_url: "http://{ip}:8090".into(),
        },
        StbServerStack {
            id: "docker".into(),
            name: "Docker + eMMC Log Guard".into(),
            badge: "CORE".into(),
            category: "docker_net".into(),
            port: 0,
            description: "Runtime Docker + Compose resmi + otomatis set rotasi log 10MB di /etc/docker/daemon.json agar eMMC 8GB tidak penuh diam-diam.".into(),
            install_cmd: "curl -fsSL https://get.docker.com | sudo sh && mkdir -p /etc/docker && printf '{\"log-driver\":\"json-file\",\"log-opts\":{\"max-size\":\"10m\",\"max-file\":\"3\"}}\\n' > /etc/docker/daemon.json && systemctl restart docker".into(),
            min_ram_mb: 512,
            dashboard_url: String::new(),
        },
        StbServerStack {
            id: "portainer".into(),
            name: "Portainer CE".into(),
            badge: "DOCKER UI".into(),
            category: "docker_net".into(),
            port: 9443,
            description: "Antarmuka web standar untuk mengelola container, volume, dan App Templates Docker di STB.".into(),
            install_cmd: "docker volume create portainer_data && docker run -d -p 9000:9000 -p 9443:9443 --name portainer --restart=always -v /var/run/docker.sock:/var/run/docker.sock -v portainer_data:/data portainer/portainer-ce:latest".into(),
            min_ram_mb: 512,
            dashboard_url: "https://{ip}:9443".into(),
        },
        StbServerStack {
            id: "adguard".into(),
            name: "AdGuard Home DNS".into(),
            badge: "NETWORK".into(),
            category: "docker_net".into(),
            port: 3000,
            description: "Blokir iklan & tracker tingkat DNS super ringan untuk seluruh jaringan Wi-Fi rumah.".into(),
            install_cmd: "curl -s -S -L https://raw.githubusercontent.com/AdguardTeam/AdGuardHome/master/scripts/install.sh | sudo sh -s -- -v".into(),
            min_ram_mb: 256,
            dashboard_url: "http://{ip}:3000".into(),
        },
        StbServerStack {
            id: "tailscale".into(),
            name: "Tailscale Mesh VPN".into(),
            badge: "REMOTE ACCESS".into(),
            category: "docker_net".into(),
            port: 0,
            description: "Akses STB Home Server (Cockpit / OMV / CasaOS) dari luar rumah secara aman tanpa port forwarding.".into(),
            install_cmd: "curl -fsSL https://tailscale.com/install.sh | sudo sh".into(),
            min_ram_mb: 256,
            dashboard_url: String::new(),
        },
    ]
}

// ============================================================================
// Safe Cross-Platform Removable Disk Detection (SD Card / USB ONLY)
// ============================================================================

/// Lists strictly external/removable physical disks (MicroSD / USB Flashdisk).
/// Internal system/boot disks are ALWAYS excluded as a hard safety invariant.
pub fn list_removable_disks() -> Result<Vec<RemovableDisk>, String> {
    #[cfg(target_os = "macos")]
    {
        list_removable_disks_macos()
    }
    #[cfg(target_os = "linux")]
    {
        list_removable_disks_linux()
    }
    #[cfg(target_os = "windows")]
    {
        list_removable_disks_windows()
    }
}

#[cfg(target_os = "macos")]
fn list_removable_disks_macos() -> Result<Vec<RemovableDisk>, String> {
    let out = Command::new("diskutil")
        .args(["list", "-plist", "external", "physical"])
        .output()
        .map_err(|e| format!("Gagal menjalankan diskutil: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "diskutil gagal: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let xml = String::from_utf8_lossy(&out.stdout);
    let whole_disks = parse_macos_whole_disks_plist(&xml);
    let mut results = Vec::new();
    for disk_id in whole_disks {
        if disk_id == "disk0" {
            continue;
        }
        let dev_path = format!("/dev/{disk_id}");
        let info_out = match Command::new("diskutil")
            .args(["info", "-plist", &dev_path])
            .output()
        {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            _ => continue,
        };
        if let Some(disk) = parse_macos_disk_info_plist(&disk_id, &info_out)
            && is_safe_removable_disk(&disk)
        {
            results.push(disk);
        }
    }
    Ok(results)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_macos_whole_disks_plist(xml: &str) -> Vec<String> {
    let Some(start) = xml.find("<key>WholeDisks</key>") else {
        return Vec::new();
    };
    let rest = &xml[start..];
    let Some(arr_start) = rest.find("<array>") else {
        return Vec::new();
    };
    let arr_rest = &rest[arr_start..];
    let Some(arr_end) = arr_rest.find("</array>") else {
        return Vec::new();
    };
    let block = &arr_rest[..arr_end];
    let mut out = Vec::new();
    let mut cursor = block;
    while let Some(s) = cursor.find("<string>") {
        let after = &cursor[s + 8..];
        let Some(e) = after.find("</string>") else {
            break;
        };
        let val = after[..e].trim();
        if val
            .strip_prefix("disk")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        {
            out.push(val.to_string());
        }
        cursor = &after[e + 9..];
    }
    out
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_macos_disk_info_plist(disk_id: &str, xml: &str) -> Option<RemovableDisk> {
    let is_internal = plist_bool(xml, "Internal").unwrap_or(true);
    if is_internal {
        return None;
    }
    let is_removable = plist_bool(xml, "RemovableMediaOrExternalDevice")
        .or_else(|| plist_bool(xml, "RemovableMedia"))
        .unwrap_or(false);
    if !is_removable {
        return None;
    }
    let size_bytes = plist_int(xml, "TotalSize")
        .or_else(|| plist_int(xml, "Size"))
        .unwrap_or(0);
    if size_bytes == 0 {
        return None;
    }
    let name = plist_string(xml, "MediaName")
        .or_else(|| plist_string(xml, "IORegistryEntryName"))
        .unwrap_or_else(|| "External SD/USB Disk".to_string());
    let protocol = plist_string(xml, "BusProtocol").unwrap_or_else(|| "USB".to_string());
    let mount_point = plist_string(xml, "MountPoint").unwrap_or_default();
    let mut mount_points = Vec::new();
    if !mount_point.is_empty() {
        mount_points.push(mount_point);
    }

    Some(RemovableDisk {
        device_path: format!("/dev/{disk_id}"),
        raw_write_path: format!("/dev/r{disk_id}"),
        confirm_token: disk_id.to_string(),
        name,
        size_bytes,
        bus_protocol: protocol,
        mount_points,
    })
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_string(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let idx = xml.find(&needle)?;
    let rest = &xml[idx + needle.len()..];
    let s = rest.find("<string>")?;
    // Ensure we don't jump past another <key>
    if let Some(next_key) = rest.find("<key>")
        && next_key < s
    {
        return None;
    }
    let after = &rest[s + 8..];
    let e = after.find("</string>")?;
    let val = after[..e].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_int(xml: &str, key: &str) -> Option<u64> {
    let needle = format!("<key>{key}</key>");
    let idx = xml.find(&needle)?;
    let rest = &xml[idx + needle.len()..];
    let s = rest.find("<integer>")?;
    if let Some(next_key) = rest.find("<key>")
        && next_key < s
    {
        return None;
    }
    let after = &rest[s + 9..];
    let e = after.find("</integer>")?;
    after[..e].trim().parse::<u64>().ok()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_bool(xml: &str, key: &str) -> Option<bool> {
    let needle = format!("<key>{key}</key>");
    let idx = xml.find(&needle)?;
    let rest = &xml[idx + needle.len()..];
    let window = rest.split("<key>").next().unwrap_or(rest);
    if window.contains("<true/>") {
        Some(true)
    } else if window.contains("<false/>") {
        Some(false)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn list_removable_disks_linux() -> Result<Vec<RemovableDisk>, String> {
    let out = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,PATH,SIZE,MODEL,TRAN,RM,HOTPLUG,MOUNTPOINTS,TYPE",
        ])
        .output()
        .map_err(|e| format!("Gagal menjalankan lsblk: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "lsblk gagal: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_linux_lsblk_json(&String::from_utf8_lossy(&out.stdout))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_linux_lsblk_json(raw: &str) -> Result<Vec<RemovableDisk>, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("Parse lsblk JSON gagal: {e}"))?;
    let mut out = Vec::new();
    let Some(devs) = v.get("blockdevices").and_then(|x| x.as_array()) else {
        return Ok(out);
    };
    for d in devs {
        let dtype = json_str(d, "type");
        if dtype != "disk" {
            continue;
        }
        let rm = d.get("rm").and_then(|x| x.as_bool()).unwrap_or(false)
            || d.get("rm").and_then(|x| x.as_u64()) == Some(1);
        let hotplug = d.get("hotplug").and_then(|x| x.as_bool()).unwrap_or(false)
            || d.get("hotplug").and_then(|x| x.as_u64()) == Some(1);
        let tran = json_str(d, "tran").to_lowercase();
        if !rm && !hotplug && tran != "usb" && tran != "mmc" {
            continue;
        }
        let mut mounts = Vec::new();
        collect_lsblk_mounts(d, &mut mounts);
        let name_id = json_str(d, "name");
        let path = non_empty_or(json_str(d, "path"), format!("/dev/{name_id}"));
        let model = non_empty_or(json_str(d, "model"), "Removable USB/SD Disk");
        let size_bytes = d.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        if size_bytes == 0 {
            continue;
        }
        let disk = RemovableDisk {
            device_path: path.clone(),
            raw_write_path: path,
            confirm_token: name_id,
            name: model,
            size_bytes,
            bus_protocol: if tran.is_empty() {
                "USB/SD".to_string()
            } else {
                tran.to_uppercase()
            },
            mount_points: mounts,
        };
        if is_safe_removable_disk(&disk) {
            out.push(disk);
        }
    }
    Ok(out)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn collect_lsblk_mounts(node: &Value, out: &mut Vec<String>) {
    if let Some(arr) = node.get("mountpoints").and_then(|x| x.as_array()) {
        for m in arr {
            if let Some(s) = m.as_str()
                && !s.trim().is_empty()
            {
                out.push(s.trim().to_string());
            }
        }
    }
    if let Some(children) = node.get("children").and_then(|x| x.as_array()) {
        for ch in children {
            collect_lsblk_mounts(ch, out);
        }
    }
}

#[cfg(target_os = "windows")]
fn list_removable_disks_windows() -> Result<Vec<RemovableDisk>, String> {
    let script = "Get-Disk | Where-Object { ($_.BusType -eq 'USB' -or $_.BusType -eq 'SD') -and -not $_.IsSystem -and -not $_.IsBoot } | Select-Object Number,FriendlyName,Size,BusType | ConvertTo-Json -Compress";
    let out = background_command("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .output()
        .map_err(|e| format!("Gagal menjalankan PowerShell Get-Disk: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "PowerShell Get-Disk gagal: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_windows_get_disk_json(&String::from_utf8_lossy(&out.stdout))
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn parse_windows_get_disk_json(raw: &str) -> Result<Vec<RemovableDisk>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let v: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Parse Get-Disk JSON gagal: {e}"))?;
    let items: Vec<&Value> = match &v {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![&v],
        _ => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for item in items {
        let Some(num) = item.get("Number").and_then(|x| x.as_u64()) else {
            continue;
        };
        let size_bytes = item.get("Size").and_then(|x| x.as_u64()).unwrap_or(0);
        if size_bytes == 0 {
            continue;
        }
        let bus = non_empty_or(json_str(item, "BusType"), "USB");
        if !bus.eq_ignore_ascii_case("USB") && !bus.eq_ignore_ascii_case("SD") {
            continue;
        }
        let name = non_empty_or(json_str(item, "FriendlyName"), "Removable USB/SD");
        let path = format!(r"\\.\PhysicalDrive{num}");
        let disk = RemovableDisk {
            device_path: path.clone(),
            raw_write_path: path,
            confirm_token: format!("PhysicalDrive{num}"),
            name,
            size_bytes,
            bus_protocol: bus,
            mount_points: Vec::new(),
        };
        if is_safe_removable_disk(&disk) {
            out.push(disk);
        }
    }
    Ok(out)
}

/// Hard safety check ensuring internal OS/system disks can NEVER be targeted by raw writes.
pub fn is_safe_removable_disk(disk: &RemovableDisk) -> bool {
    let dev = disk.device_path.trim().to_lowercase();
    if dev.is_empty() || dev == "/dev/disk0" || dev == "/dev/rdisk0" || dev.contains("nvme0n1") {
        return false;
    }
    for mp in &disk.mount_points {
        let m = mp.trim();
        if m == "/"
            || m == "/boot"
            || m == "/boot/efi"
            || m == "/home"
            || m == "/System/Volumes/Data"
            || m.eq_ignore_ascii_case("C:\\")
            || m == "[SWAP]"
        {
            return false;
        }
    }
    // Sanity bound: reject huge >2TB external NAS/backup arrays by default to avoid tragedies!
    disk.size_bytes >= 512 * 1024 * 1024 && disk.size_bytes <= 2 * 1024 * 1024 * 1024 * 1024
}

// ============================================================================
// Image Download, Streaming Gzip Decompression & Pure-Rust SHA-256
// ============================================================================

/// Downloads an Armbian `.img.gz` image into ColkeApp's local `stb_images/` cache with live progress.
pub fn download_stb_image<F>(
    url: &str,
    filename: &str,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(StbFlashProgress),
{
    init_tls();
    let cache_dir = stb_images_cache_dir();
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Gagal membuat folder cache image STB: {e}"))?;

    let safe_name = sanitize_filename(filename);
    let final_path = cache_dir.join(&safe_name);
    if final_path.is_file()
        && fs::metadata(&final_path)
            .map(|m| m.len() > 32 * 1024 * 1024)
            .unwrap_or(false)
    {
        on_progress(StbFlashProgress {
            stage: "Cache Image".into(),
            percent: 1.0,
            detail: format!("Menggunakan image lokal yang sudah terunduh: {safe_name}"),
        });
        return Ok(final_path);
    }

    let part_path = cache_dir.join(format!("{safe_name}.part"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build()
        .into();

    let mut resp = agent
        .get(url)
        .header("User-Agent", "ColkeApp-STB-Studio/1.0")
        .call()
        .map_err(|e| format!("Gagal mengunduh image Armbian: {e}"))?;

    let total_bytes: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut reader = resp.body_mut().as_reader();
    let mut out = File::create(&part_path)
        .map_err(|e| format!("Gagal membuat file download {}: {e}", part_path.display()))?;

    let mut buf = vec![0u8; 256 * 1024];
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Koneksi download terputus: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Gagal menulis file download: {e}"))?;
        downloaded += n as u64;

        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = Instant::now();
            let elapsed = started.elapsed().as_secs_f64().max(0.1);
            let mbps = (downloaded as f64 / (1024.0 * 1024.0)) / elapsed;
            let pct = if total_bytes > 0 {
                (downloaded as f32 / total_bytes as f32).clamp(0.0, 0.99)
            } else {
                0.5
            };
            on_progress(StbFlashProgress {
                stage: "Mengunduh Image Armbian".into(),
                percent: pct,
                detail: format!(
                    "{:.1} MB / {:.1} MB ({:.1} MB/s)",
                    downloaded as f64 / (1024.0 * 1024.0),
                    total_bytes as f64 / (1024.0 * 1024.0),
                    mbps
                ),
            });
        }
    }
    out.flush()
        .map_err(|e| format!("Gagal flush download image: {e}"))?;
    drop(out);

    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Gagal finalisasi file image STB: {e}"))?;

    on_progress(StbFlashProgress {
        stage: "Download Selesai".into(),
        percent: 1.0,
        detail: format!("Tersimpan: {}", final_path.display()),
    });
    Ok(final_path)
}

/// Decompresses `.img.gz` / `.gz` into a raw `.img` file (or hashes an already raw `.img`)
/// while computing its SHA-256 digest.
pub fn prepare_raw_img_and_hash<F>(
    src_path: &Path,
    mut on_progress: F,
) -> Result<(PathBuf, u64, String), String>
where
    F: FnMut(StbFlashProgress),
{
    if !src_path.is_file() {
        return Err(format!(
            "File image tidak ditemukan: {}",
            src_path.display()
        ));
    }
    let name_low = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if name_low.ends_with(".img.xz") || name_low.ends_with(".xz") {
        return Err("Format .img.xz belum didukung untuk ekstraksi langsung; gunakan .img.gz (standar Ophub) atau ekstrak terlebih dahulu ke .img.".into());
    }

    let mut hasher = SimpleSha256::new();
    let mut buf = vec![0u8; 256 * 1024];

    if name_low.ends_with(".gz") {
        let out_name = src_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("armbian.img.gz")
            .trim_end_matches(".gz");
        let dest_dir = src_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(stb_images_cache_dir);
        let raw_path = dest_dir.join(out_name);

        let src_file = File::open(src_path)
            .map_err(|e| format!("Gagal membuka {}: {e}", src_path.display()))?;
        let mut decoder = GzDecoder::new(src_file);
        let mut out = File::create(&raw_path)
            .map_err(|e| format!("Gagal membuat file ekstrak {}: {e}", raw_path.display()))?;

        let mut total_written: u64 = 0;
        let mut last_emit = Instant::now();
        loop {
            let n = decoder
                .read(&mut buf)
                .map_err(|e| format!("Gagal mengekstrak gzip (.img.gz rusak?): {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .map_err(|e| format!("Gagal menulis raw .img: {e}"))?;
            hasher.update(&buf[..n]);
            total_written += n as u64;

            if last_emit.elapsed() >= Duration::from_millis(200) {
                last_emit = Instant::now();
                on_progress(StbFlashProgress {
                    stage: "Mengekstrak .img.gz".into(),
                    percent: 0.45,
                    detail: format!(
                        "{:.1} MB raw image diekstrak...",
                        total_written as f64 / (1024.0 * 1024.0)
                    ),
                });
            }
        }
        out.flush()
            .map_err(|e| format!("Gagal flush raw image: {e}"))?;
        Ok((raw_path, total_written, hasher.finalize_hex()))
    } else {
        let mut f = File::open(src_path)
            .map_err(|e| format!("Gagal membuka {}: {e}", src_path.display()))?;
        let total_size = f.metadata().map(|m| m.len()).unwrap_or(0);
        let mut total_read: u64 = 0;
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|e| format!("Gagal membaca raw image: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            total_read += n as u64;
        }
        on_progress(StbFlashProgress {
            stage: "Verifikasi Image".into(),
            percent: 0.35,
            detail: format!(
                "{:.1} MB raw image terverifikasi",
                total_size as f64 / (1024.0 * 1024.0)
            ),
        });
        Ok((src_path.to_path_buf(), total_read, hasher.finalize_hex()))
    }
}

// ============================================================================
// Auto-Patch Armbian BOOT Partition (`uEnv.txt` / `extlinux.conf` + `u-boot.ext`)
// ============================================================================

/// Automatically patches an Armbian FAT32 BOOT partition for a specific STB profile:
/// 1. Updates `FDT=` inside `uEnv.txt` (or `FDT ` inside `extlinux/extlinux.conf`) with the exact DTB path.
/// 2. Copies `u-boot-*.bin` (e.g. `u-boot-p212.bin`) to `u-boot.ext`.
/// 3. Writes `colkeapp_stb_manifest.txt` and optionally `colkeapp-install-casaos.sh`.
pub fn patch_armbian_boot_partition(
    boot_dir: &Path,
    profile: &StbDeviceProfile,
    write_casaos_helper: bool,
) -> Result<BootPatchSummary, String> {
    if !boot_dir.is_dir() {
        return Err(format!(
            "Direktori partisi BOOT tidak ditemukan: {}",
            boot_dir.display()
        ));
    }

    let mut summary = BootPatchSummary {
        boot_conf_updated: None,
        dtb_applied: None,
        uboot_copied_from: None,
        manifest_written: false,
        helper_script_written: false,
        notes: Vec::new(),
    };

    // 1. Patch uEnv.txt or extlinux/extlinux.conf
    if !profile.dtb_path.trim().is_empty() {
        let use_extlinux = profile.boot_conf.eq_ignore_ascii_case("extlinux.conf");
        let uenv_path = boot_dir.join("uEnv.txt");
        let extlinux_path = boot_dir.join("extlinux").join("extlinux.conf");

        if use_extlinux && extlinux_path.is_file() {
            let orig = fs::read_to_string(&extlinux_path)
                .map_err(|e| format!("Gagal membaca extlinux.conf: {e}"))?;
            let patched = patch_extlinux_fdt(&orig, &profile.dtb_path);
            fs::write(&extlinux_path, patched)
                .map_err(|e| format!("Gagal menulis extlinux.conf: {e}"))?;
            summary.boot_conf_updated = Some("extlinux/extlinux.conf".into());
            summary.dtb_applied = Some(profile.dtb_path.clone());
        } else if uenv_path.is_file() {
            let orig = fs::read_to_string(&uenv_path)
                .map_err(|e| format!("Gagal membaca uEnv.txt: {e}"))?;
            let patched = patch_uenv_fdt(&orig, &profile.dtb_path);
            fs::write(&uenv_path, patched).map_err(|e| format!("Gagal menulis uEnv.txt: {e}"))?;
            summary.boot_conf_updated = Some("uEnv.txt".into());
            summary.dtb_applied = Some(profile.dtb_path.clone());
        } else if extlinux_path.is_file() {
            let orig = fs::read_to_string(&extlinux_path)
                .map_err(|e| format!("Gagal membaca extlinux.conf: {e}"))?;
            let patched = patch_extlinux_fdt(&orig, &profile.dtb_path);
            fs::write(&extlinux_path, patched)
                .map_err(|e| format!("Gagal menulis extlinux.conf: {e}"))?;
            summary.boot_conf_updated = Some("extlinux/extlinux.conf".into());
            summary.dtb_applied = Some(profile.dtb_path.clone());
        } else {
            // Create a minimal safe uEnv.txt if image didn't ship one
            let content = format!(
                "LINUX=/zImage\nINITRD=/uInitrd\nFDT={}\nAPPEND=root=LABEL=ROOTFS rootflags=data=writeback rw console=ttyAML0,115200n8 console=tty0 no_console_suspend consoleblank=0 fsck.fix=yes fsck.repair=yes net.ifnames=0\n",
                profile.dtb_path
            );
            fs::write(&uenv_path, content).map_err(|e| format!("Gagal membuat uEnv.txt: {e}"))?;
            summary.boot_conf_updated = Some("uEnv.txt (baru)".into());
            summary.dtb_applied = Some(profile.dtb_path.clone());
        }
    }

    // 2. Copy u-boot-*.bin -> u-boot.ext
    if !profile.uboot_overload.trim().is_empty() {
        let candidates = [
            boot_dir.join(&profile.uboot_overload),
            boot_dir.join("u-boot").join(&profile.uboot_overload),
            boot_dir.join("uboot").join(&profile.uboot_overload),
        ];
        if let Some(src_uboot) = candidates.iter().find(|p| p.is_file()) {
            let dest = boot_dir.join("u-boot.ext");
            fs::copy(src_uboot, &dest).map_err(|e| {
                format!("Gagal menyalin {} ke u-boot.ext: {e}", src_uboot.display())
            })?;
            summary.uboot_copied_from = Some(profile.uboot_overload.clone());
        } else {
            summary.notes.push(format!(
                "Catatan: file {} tidak ditemukan di partisi BOOT (beberapa build Ophub modern sudah menyertakan u-boot.ext siap pakai).",
                profile.uboot_overload
            ));
        }
    }

    // 3. Write ColkeApp provisioning receipt
    let manifest = format!(
        "# ColkeApp STB Armbian Provisioning Manifest\n\
         generated_at={}\n\
         codename={}\n\
         device_name={}\n\
         soc={}\n\
         dtb_path={}\n\
         uboot_overload={}\n\
         armbian_install_id={}\n\
         default_ssh={}:{}\n",
        Local::now().to_rfc3339(),
        profile.codename,
        profile.device_name,
        profile.soc,
        profile.dtb_path,
        profile.uboot_overload,
        profile.armbian_install_id,
        profile.default_ssh_user,
        profile.default_ssh_pass
    );
    if fs::write(boot_dir.join("colkeapp_stb_manifest.txt"), manifest).is_ok() {
        summary.manifest_written = true;
    }

    // 4. Optional CasaOS + eMMC quick-helper script right on BOOT partition
    if write_casaos_helper {
        let script = format!(
            "#!/usr/bin/env bash\n\
             # ColkeApp STB Quick Helper ({})\n\
             # Jalankan setelah login SSH ke Armbian: sudo bash /boot/colkeapp-install-casaos.sh\n\
             set -euo pipefail\n\
             echo '=== ColkeApp STB Helper: {} (armbian-install ID: {}) ==='\n\
             apt-get update && apt-get install -y curl ca-certificates\n\
             curl -fsSL https://get.casaos.io | bash\n",
            profile.codename, profile.device_name, profile.armbian_install_id
        );
        if fs::write(boot_dir.join("colkeapp-install-casaos.sh"), script).is_ok() {
            summary.helper_script_written = true;
        }
    }

    Ok(summary)
}

/// Replaces or appends `FDT=<dtb_path>` inside `uEnv.txt` while preserving all other lines.
pub fn patch_uenv_fdt(content: &str, dtb_path: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("FDT=") || trimmed.starts_with("#FDT=") {
            if !found {
                lines.push(format!("FDT={dtb_path}"));
                found = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("FDT={dtb_path}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Replaces or inserts `FDT <dtb_path>` inside `extlinux/extlinux.conf`.
pub fn patch_extlinux_fdt(content: &str, dtb_path: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("FDT ") || trimmed.starts_with("fdt ") {
            if !found {
                lines.push(format!("  FDT {dtb_path}"));
                found = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("  FDT {dtb_path}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Runs a complete, non-destructive Dry-Run simulation in ColkeApp's local temp cache directory
/// to verify Auto-DTB (`uEnv.txt`), `u-boot.ext` copying, manifest, and CasaOS helper generation
/// without needing a physical MicroSD card or STB yet.
pub fn simulate_stb_flash_dry_run<F>(
    profile: &StbDeviceProfile,
    local_image_opt: Option<&Path>,
    write_casaos_helper: bool,
    mut on_progress: F,
) -> Result<StbFlashReport, String>
where
    F: FnMut(StbFlashProgress),
{
    on_progress(StbFlashProgress {
        stage: "Dry-Run Simulasi".into(),
        percent: 0.2,
        detail: format!(
            "Menyiapkan partisi BOOT simulasi untuk {}...",
            profile.codename
        ),
    });

    let sim_dir = stb_images_cache_dir()
        .join("dry_run_boot")
        .join(&profile.codename);
    let _ = fs::remove_dir_all(&sim_dir);
    fs::create_dir_all(sim_dir.join("dtb").join(&profile.platform))
        .map_err(|e| format!("Gagal membuat folder simulasi BOOT: {e}"))?;

    // Seed realistic Armbian Ophub BOOT files
    fs::write(
        sim_dir.join("uEnv.txt"),
        "LINUX=/zImage\nINITRD=/uInitrd\nFDT=/dtb/amlogic/meson-gxl-s905x-generic.dtb\nAPPEND=root=LABEL=ROOTFS rootflags=data=writeback rw console=ttyAML0,115200n8 console=tty0\n",
    )
    .map_err(|e| format!("Gagal membuat uEnv.txt simulasi: {e}"))?;

    if !profile.uboot_overload.is_empty() {
        fs::write(
            sim_dir.join(&profile.uboot_overload),
            b"COLKEAPP-SIMULATED-UBOOT-BINARY",
        )
        .map_err(|e| format!("Gagal membuat u-boot simulasi: {e}"))?;
    }

    let (_img_path, bytes_written, sha256) = if let Some(p) = local_image_opt
        && p.is_file()
    {
        prepare_raw_img_and_hash(p, &mut on_progress)?
    } else {
        (
            sim_dir.join("simulated_armbian.img"),
            0,
            "DRY-RUN-NO-RAW-WRITE".to_string(),
        )
    };

    on_progress(StbFlashProgress {
        stage: "Auto-Patch DTB & u-boot".into(),
        percent: 0.75,
        detail: format!(
            "Menerapkan {} & {}...",
            profile.dtb_file, profile.uboot_overload
        ),
    });

    let patch = patch_armbian_boot_partition(&sim_dir, profile, write_casaos_helper)?;
    let mut notes = patch.notes;
    notes.push(format!(
        "Dry-Run berhasil! Partisi BOOT simulasi bisa diperiksa di: {}",
        sim_dir.display()
    ));

    on_progress(StbFlashProgress {
        stage: "Simulasi Selesai".into(),
        percent: 1.0,
        detail: "uEnv.txt & u-boot.ext terverifikasi!".into(),
    });

    Ok(StbFlashReport {
        dry_run: true,
        target_desc: format!("SIMULASI DRY-RUN ({})", sim_dir.display()),
        image_bytes_written: bytes_written,
        image_sha256: sha256,
        boot_mount_path: Some(sim_dir),
        dtb_patched: patch.dtb_applied,
        uboot_patched: patch.uboot_copied_from,
        helper_script_written: patch.helper_script_written,
        ejected: false,
        notes,
    })
}

/// Performs a REAL safe raw flash of an Armbian `.img` / `.img.gz` onto a strictly validated
/// removable SD Card / USB Flashdisk, followed by automatic BOOT partition DTB + u-boot patching.
pub fn flash_stb_image_to_removable_disk<F>(
    image_src: &Path,
    disk: &RemovableDisk,
    profile: &StbDeviceProfile,
    write_casaos_helper: bool,
    mut on_progress: F,
) -> Result<StbFlashReport, String>
where
    F: FnMut(StbFlashProgress),
{
    if !is_safe_removable_disk(disk) {
        return Err(format!(
            "DIBLOKIR KEAMANAN: {} bukan disk removable SD/USB yang aman untuk diflash.",
            disk.device_path
        ));
    }

    // 1. Decompress .img.gz (if compressed) and calculate SHA-256
    let (raw_img_path, raw_bytes, sha256) = prepare_raw_img_and_hash(image_src, &mut on_progress)?;

    // 2. Unmount + raw write using OS-native privilege elevation
    on_progress(StbFlashProgress {
        stage: "Menulis Image ke SD/USB".into(),
        percent: 0.55,
        detail: format!(
            "Menulis {:.1} MB ke {} (setujui prompt Admin/Password OS)...",
            raw_bytes as f64 / (1024.0 * 1024.0),
            disk.device_path
        ),
    });

    write_raw_image_elevated(&raw_img_path, disk)?;

    // 3. Re-mount BOOT partition and Auto-Patch DTB + u-boot.ext
    on_progress(StbFlashProgress {
        stage: "Auto-Patch Partisi BOOT".into(),
        percent: 0.85,
        detail: format!("Mencari partisi BOOT pada {}...", disk.device_path),
    });

    let mut notes = Vec::new();
    let boot_mount = remount_and_find_boot_partition(disk);
    let (dtb_patched, uboot_patched, helper_written) = if let Some(ref boot_dir) = boot_mount {
        match patch_armbian_boot_partition(boot_dir, profile, write_casaos_helper) {
            Ok(p) => {
                notes.extend(p.notes);
                (p.dtb_applied, p.uboot_copied_from, p.helper_script_written)
            }
            Err(e) => {
                notes.push(format!(
                    "Image berhasil ditulis, namun auto-patch BOOT gagal ({e}). Anda bisa menyunting uEnv.txt secara manual di partisi BOOT."
                ));
                (None, None, false)
            }
        }
    } else {
        notes.push(
            "Image Armbian selesai ditulis. Partisi BOOT tidak otomatis ter-mount — cabut & colok ulang SD card bila ingin memeriksa uEnv.txt secara manual."
                .to_string(),
        );
        (None, None, false)
    };

    // 4. Safely eject the removable disk
    let ejected = eject_removable_disk(disk);
    if ejected {
        notes.push("SD Card / USB sudah di-eject dengan aman — siap dipasang ke STB!".into());
    }

    on_progress(StbFlashProgress {
        stage: "Flash Selesai".into(),
        percent: 1.0,
        detail: "SD Card / USB Armbian siap digunakan!".into(),
    });

    Ok(StbFlashReport {
        dry_run: false,
        target_desc: disk.label(),
        image_bytes_written: raw_bytes,
        image_sha256: sha256,
        boot_mount_path: boot_mount,
        dtb_patched,
        uboot_patched,
        helper_script_written: helper_written,
        ejected,
        notes,
    })
}

fn write_raw_image_elevated(raw_img: &Path, disk: &RemovableDisk) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let img_esc = shell_single_quote(&raw_img.to_string_lossy());
        let dev_esc = shell_single_quote(&disk.device_path);
        let rdev_esc = shell_single_quote(&disk.raw_write_path);
        let shell_cmd = format!(
            "diskutil unmountDisk {dev_esc} && dd if={img_esc} of={rdev_esc} bs=4m && sync"
        );
        let apple_script = format!(
            "do shell script \"{}\" with administrator privileges",
            shell_cmd.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &apple_script])
            .output()
            .map_err(|e| format!("Gagal memanggil osascript macOS: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Penulisan raw image dibatalkan atau gagal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let img_esc = shell_single_quote(&raw_img.to_string_lossy());
        let dev_esc = shell_single_quote(&disk.raw_write_path);
        let shell_cmd = format!(
            "for p in {dev_esc}*; do umount \"$p\" 2>/dev/null || true; done && dd if={img_esc} of={dev_esc} bs=4M conv=fsync status=none && sync && partprobe {dev_esc} 2>/dev/null || true"
        );
        let out = Command::new("pkexec")
            .args(["sh", "-c", &shell_cmd])
            .output()
            .map_err(|e| format!("Gagal memanggil pkexec Linux: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Penulisan raw image gagal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let img_s = raw_img.to_string_lossy().replace('\'', "''");
        let dev_s = disk.raw_write_path.replace('\'', "''");
        let disk_num = disk
            .confirm_token
            .trim_start_matches("PhysicalDrive")
            .parse::<u32>()
            .map_err(|_| "Nomor PhysicalDrive Windows tidak valid.".to_string())?;
        // Elevated PowerShell script that offlines partitions, writes raw sectors via .NET FileStream, then brings disk online
        let ps = format!(
            "$ErrorActionPreference='Stop'; \
             Get-Partition -DiskNumber {disk_num} -ErrorAction SilentlyContinue | Remove-PartitionAccessPath -ErrorAction SilentlyContinue; \
             $src=[System.IO.File]::OpenRead('{img_s}'); \
             $dst=[System.IO.File]::Open('{dev_s}',[System.IO.FileMode]::Open,[System.IO.FileAccess]::ReadWrite,[System.IO.FileShare]::ReadWrite); \
             try {{ $buf=New-Object byte[] (4MB); while(($n=$src.Read($buf,0,$buf.Length)) -gt 0){{ $dst.Write($buf,0,$n) }}; $dst.Flush() }} finally {{ $src.Close(); $dst.Close() }}; \
             Update-Disk -Number {disk_num}"
        );
        let out = background_command("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &format!(
                    "Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile','-Command',\"{}\"",
                    ps.replace('"', "\\\"")
                ),
            ])
            .output()
            .map_err(|e| format!("Gagal menjalankan PowerShell Administrator: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Penulisan disk Windows gagal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
}

fn remount_and_find_boot_partition(disk: &RemovableDisk) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("diskutil")
            .args(["mountDisk", &disk.device_path])
            .output();
        std::thread::sleep(Duration::from_millis(1600));
        // Inspect partitions on this disk for FAT32 BOOT volume
        for part_idx in 1..=3 {
            let slice = format!("{}s{}", disk.device_path, part_idx);
            if let Ok(o) = Command::new("diskutil")
                .args(["info", "-plist", &slice])
                .output()
                && o.status.success()
            {
                let xml = String::from_utf8_lossy(&o.stdout);
                if let Some(mp) = plist_string(&xml, "MountPoint") {
                    let p = PathBuf::from(&mp);
                    if p.join("uEnv.txt").is_file()
                        || p.join("extlinux").join("extlinux.conf").is_file()
                        || p.join("dtb").is_dir()
                    {
                        return Some(p);
                    }
                }
            }
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        std::thread::sleep(Duration::from_millis(1500));
        if let Ok(disks) = list_removable_disks_linux()
            && let Some(found) = disks
                .into_iter()
                .find(|d| d.device_path == disk.device_path)
        {
            for mp in found.mount_points {
                let p = PathBuf::from(&mp);
                if p.join("uEnv.txt").is_file()
                    || p.join("extlinux").join("extlinux.conf").is_file()
                    || p.join("dtb").is_dir()
                {
                    return Some(p);
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        std::thread::sleep(Duration::from_millis(2000));
        let disk_num = disk
            .confirm_token
            .trim_start_matches("PhysicalDrive")
            .parse::<u32>()
            .ok()?;
        let out = background_command("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &format!(
                    "(Get-Partition -DiskNumber {disk_num} | Where-Object DriveLetter).DriveLetter"
                ),
            ])
            .output()
            .ok()?;
        let letters = String::from_utf8_lossy(&out.stdout);
        for line in letters.lines() {
            let l = line.trim();
            if l.len() == 1 {
                let p = PathBuf::from(format!("{l}:\\"));
                if p.join("uEnv.txt").is_file()
                    || p.join("extlinux").join("extlinux.conf").is_file()
                    || p.join("dtb").is_dir()
                {
                    return Some(p);
                }
            }
        }
        None
    }
}

fn eject_removable_disk(disk: &RemovableDisk) -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("diskutil")
            .args(["eject", &disk.device_path])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("sync").output();
        Command::new("udisksctl")
            .args(["power-off", "-b", &disk.device_path])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = disk;
        false
    }
}

// ============================================================================
// ADB Multiboot Helper for Amlogic STB (USB or TCP/IP LAN)
// ============================================================================

/// Inspects a connected ADB device to detect whether it looks like an Amlogic STB
/// (e.g. HG680-P, B860H, X96 Mini) and suggests the matching STB codename.
pub fn detect_amlogic_adb_hints(adb: &AdbClient, serial: &str) -> AdbStbHint {
    let raw = adb
        .shell(
            serial,
            &["echo PLATFORM=$(getprop ro.board.platform); \
                 echo MODEL=$(getprop ro.product.model); \
                 echo DEVICE=$(getprop ro.product.device); \
                 echo HARDWARE=$(getprop ro.hardware); \
                 echo BOARD=$(getprop ro.product.board)"],
        )
        .unwrap_or_default();

    let mut platform = String::new();
    let mut model = String::new();
    let mut device = String::new();
    let mut hardware = String::new();
    let mut board = String::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let val = v.trim().to_string();
            match k.trim() {
                "PLATFORM" => platform = val,
                "MODEL" => model = val,
                "DEVICE" => device = val,
                "HARDWARE" => hardware = val,
                "BOARD" => board = val,
                _ => {}
            }
        }
    }

    classify_amlogic_adb_props(&platform, &model, &device, &hardware, &board)
}

pub fn classify_amlogic_adb_props(
    platform: &str,
    model: &str,
    device: &str,
    hardware: &str,
    board: &str,
) -> AdbStbHint {
    let hay = format!("{platform} {model} {device} {hardware} {board}").to_lowercase();
    let is_amlogic = hay.contains("amlogic")
        || hay.contains("meson")
        || hay.contains("gxl")
        || hay.contains("gxm")
        || hay.contains("g12a")
        || hay.contains("g12b")
        || hay.contains("sm1")
        || hay.contains("p212")
        || hay.contains("hg680")
        || hay.contains("b860h")
        || hay.contains("s905");

    let suggested = if hay.contains("hg680-fj") || hay.contains("hg680fj") {
        Some("hg680-fj".to_string())
    } else if hay.contains("hg680") || hay.contains("p212") {
        Some("hg680p".to_string())
    } else if hay.contains("b860h") && (hay.contains("v5") || hay.contains("g12a")) {
        Some("b860h-v5".to_string())
    } else if hay.contains("b860h") {
        Some("b860h".to_string())
    } else if hay.contains("x96") && (hay.contains("max") || hay.contains("sm1")) {
        Some("x96-max-plus".to_string())
    } else if hay.contains("x96") && hay.contains("mini") {
        Some("x96-mini".to_string())
    } else if hay.contains("gxl") {
        Some("hg680p".to_string())
    } else {
        None
    };

    let summary = if is_amlogic {
        format!(
            "Terdeteksi STB Amlogic: {} ({} / platform {}) — siap dipicu ke Multiboot SD/USB lewat `adb reboot update`.",
            if model.is_empty() { device } else { model },
            if device.is_empty() { "-" } else { device },
            if platform.is_empty() {
                hardware
            } else {
                platform
            }
        )
    } else {
        format!(
            "Perangkat ADB terhubung ({} / platform {}), bukan chipset Amlogic STB standar.",
            if model.is_empty() { device } else { model },
            if platform.is_empty() { "-" } else { platform }
        )
    };

    AdbStbHint {
        is_likely_amlogic_stb: is_amlogic,
        suggested_codename: suggested,
        summary,
    }
}

/// Sends `adb -s <serial> reboot update` to trigger Amlogic SD/USB Armbian multiboot
/// without needing a physical toothpick in the AV reset port.
pub fn adb_reboot_stb_multiboot(adb: &AdbClient, serial: &str) -> Result<String, String> {
    adb.run(&["-s", serial, "reboot", "update"])?;
    Ok(format!(
        "Perintah `adb -s {serial} reboot update` terkirim! Pastikan MicroSD/USB Armbian sudah terpasang — STB akan booting ke Armbian Linux dalam ~30–60 detik."
    ))
}

// ============================================================================
// Pure-Rust FIPS 180-4 SHA-256 & Helpers
// ============================================================================

struct SimpleSha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl SimpleSha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for (&k_val, &w_val) in Self::K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k_val)
                .wrapping_add(w_val);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn finalize_hex(mut self) -> String {
        let total = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf = [0u8; 64];
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&total.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = String::with_capacity(64);
        for word in self.h {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

fn json_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn non_empty_or(val: String, fallback: impl Into<String>) -> String {
    if val.trim().is_empty() {
        fallback.into()
    } else {
        val
    }
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("armbian-stb.img.gz");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "armbian-stb.img.gz".to_string()
    } else {
        clean
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

/// Helper for interactive native file picker (cross-platform) to pick a local `.img` / `.img.gz`.
pub fn pick_local_stb_image_file() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("osascript")
            .args([
                "-e",
                "POSIX path of (choose file with prompt \"Pilih file image Armbian STB (.img atau .img.gz)\")",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("zenity")
            .args([
                "--file-selection",
                "--title=Pilih Image Armbian STB (.img / .img.gz)",
                "--file-filter=Armbian Images (*.img *.img.gz)|*.img *.img.gz",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
    #[cfg(target_os = "windows")]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; $f=New-Object System.Windows.Forms.OpenFileDialog; $f.Filter='Armbian Images (*.img;*.img.gz)|*.img;*.img.gz|All Files (*.*)|*.*'; if($f.ShowDialog() -eq 'OK'){ Write-Output $f.FileName }";
        let out = background_command("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-STA",
                "-Command",
                ps,
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

#[allow(dead_code)]
fn _keep_io_import(_: io::Error) {}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    #[test]
    fn parses_metri_stb_catalog_and_metadata() {
        let sample = r#"{
            "source": "metri",
            "catalog_meta": {"published_stb_count": 1, "online_repos": 14, "total_repos": 16},
            "devices": [{
                "codename": "hg680p",
                "codename_aliases": ["hg680-p", "s905x", "p212"],
                "brand": "FiberHome / Amlogic",
                "device_name": "FiberHome HG680-P (S905X)",
                "soc_hint": "Amlogic S905X",
                "rom_slug": "armbian-ophub-bookworm",
                "rom_name": "Armbian Bookworm Server (Ophub STB)",
                "latest_version": "Armbian 27.02.0 · Kernel 6.12.122",
                "android_version": "Debian 12 (Bookworm)",
                "download_url": "https://example.invalid/hg680p.img.gz",
                "is_verified": true,
                "is_recommended": true,
                "metadata": {
                    "platform": "amlogic",
                    "family": "meson-gxl",
                    "soc": "S905X",
                    "armbian_install_id": "105",
                    "dtb_file": "meson-gxl-s905x-p212.dtb",
                    "dtb_path": "/dtb/amlogic/meson-gxl-s905x-p212.dtb",
                    "uboot_overload": "u-boot-p212.bin",
                    "boot_conf": "uEnv.txt",
                    "image_size_bytes": 877559199
                }
            }],
            "server_stacks": [{
                "id": "casaos",
                "name": "CasaOS Personal Cloud",
                "badge": "RECOMMENDED",
                "port": 80,
                "description": "Home cloud",
                "install_cmd": "curl -fsSL https://get.casaos.io | sudo bash",
                "min_ram_mb": 1024,
                "dashboard_url": "http://{ip}"
            }]
        }"#;

        let parsed = parse_metri_stb_catalog_json(sample).expect("parse stb catalog");
        assert!(!parsed.using_fallback_presets);
        assert_eq!(parsed.devices.len(), 1);
        let hg = &parsed.devices[0];
        assert_eq!(hg.codename, "hg680p");
        assert_eq!(hg.armbian_install_id, "105");
        assert_eq!(hg.dtb_path, "/dtb/amlogic/meson-gxl-s905x-p212.dtb");
        assert_eq!(hg.uboot_overload, "u-boot-p212.bin");
        assert!(hg.from_metri);
        assert_eq!(
            parsed.server_stacks[0]
                .resolved_dashboard_url("192.168.1.50")
                .as_deref(),
            Some("http://192.168.1.50")
        );
    }

    #[test]
    fn patches_uenv_and_copies_uboot_ext_in_boot_partition() {
        let tmp =
            std::env::temp_dir().join(format!("colkeapp_stb_boot_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("uEnv.txt"),
            "LINUX=/zImage\nFDT=/dtb/amlogic/old.dtb\nAPPEND=root=LABEL=ROOTFS rw\n",
        )
        .unwrap();
        fs::write(tmp.join("u-boot-p212.bin"), b"UBOOT-P212-DATA").unwrap();

        let hg = builtin_fallback_stb_profiles()
            .into_iter()
            .find(|d| d.codename == "hg680p")
            .unwrap();
        let res = patch_armbian_boot_partition(&tmp, &hg, true).expect("patch boot");
        assert_eq!(
            res.dtb_applied.as_deref(),
            Some("/dtb/amlogic/meson-gxl-s905x-p212.dtb")
        );
        assert_eq!(res.uboot_copied_from.as_deref(), Some("u-boot-p212.bin"));
        assert!(res.manifest_written);
        assert!(res.helper_script_written);

        let uenv = fs::read_to_string(tmp.join("uEnv.txt")).unwrap();
        assert!(uenv.contains("FDT=/dtb/amlogic/meson-gxl-s905x-p212.dtb"));
        assert!(uenv.contains("APPEND=root=LABEL=ROOTFS rw"));
        assert_eq!(
            fs::read(tmp.join("u-boot.ext")).unwrap(),
            b"UBOOT-P212-DATA"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_disk_plists_and_blocks_internal_system_disks() {
        let list_xml = r#"<plist><dict><key>WholeDisks</key><array><string>disk0</string><string>disk4</string></array></dict></plist>"#;
        assert_eq!(
            parse_macos_whole_disks_plist(list_xml),
            vec!["disk0", "disk4"]
        );

        let ext_info = r#"<plist><dict>
            <key>Internal</key><false/>
            <key>RemovableMediaOrExternalDevice</key><true/>
            <key>MediaName</key><string>SanDisk Ultra SD</string>
            <key>BusProtocol</key><string>USB</string>
            <key>TotalSize</key><integer>31914983424</integer>
        </dict></plist>"#;
        let d = parse_macos_disk_info_plist("disk4", ext_info).expect("external disk");
        assert_eq!(d.raw_write_path, "/dev/rdisk4");
        assert!(is_safe_removable_disk(&d));

        // Internal disk must be rejected
        let int_info =
            ext_info.replace("<key>Internal</key><false/>", "<key>Internal</key><true/>");
        assert!(parse_macos_disk_info_plist("disk0", &int_info).is_none());

        // Linux lsblk root mount must be rejected
        let lsblk = r#"{"blockdevices":[
            {"name":"sda","path":"/dev/sda","size":500107862016,"model":"Internal SSD","tran":"sata","rm":false,"hotplug":false,"type":"disk","mountpoints":["/"]},
            {"name":"sdb","path":"/dev/sdb","size":31914983424,"model":"SD Reader","tran":"usb","rm":true,"hotplug":true,"type":"disk","mountpoints":[null],"children":[{"mountpoints":["/media/boot"]}]}
        ]}"#;
        let linux_disks = parse_linux_lsblk_json(lsblk).unwrap();
        assert_eq!(linux_disks.len(), 1);
        assert_eq!(linux_disks[0].device_path, "/dev/sdb");

        // Windows single object Get-Disk JSON
        let win_json = r#"{"Number":2,"FriendlyName":"Generic USB SD Reader","Size":31914983424,"BusType":"USB"}"#;
        let win_disks = parse_windows_get_disk_json(win_json).unwrap();
        assert_eq!(win_disks.len(), 1);
        assert_eq!(win_disks[0].confirm_token, "PhysicalDrive2");
    }

    #[test]
    fn decompresses_gzip_img_and_computes_known_sha256() {
        let mut h = SimpleSha256::new();
        h.update(b"abc");
        assert_eq!(
            h.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let tmp = std::env::temp_dir().join(format!("colkeapp_gz_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let gz_path = tmp.join("sample.img.gz");
        {
            let f = File::create(&gz_path).unwrap();
            let mut enc = GzEncoder::new(f, Compression::fast());
            enc.write_all(b"ARMBIAN-RAW-PAYLOAD").unwrap();
            enc.finish().unwrap();
        }
        let (raw_path, len, hash) = prepare_raw_img_and_hash(&gz_path, |_| {}).unwrap();
        assert_eq!(len, 19);
        assert_eq!(fs::read(&raw_path).unwrap(), b"ARMBIAN-RAW-PAYLOAD");
        assert_eq!(hash.len(), 64);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classifies_amlogic_hg680p_and_b860h_adb_props() {
        let hg = classify_amlogic_adb_props("gxl", "HG680-P", "p212", "amlogic", "p212");
        assert!(hg.is_likely_amlogic_stb);
        assert_eq!(hg.suggested_codename.as_deref(), Some("hg680p"));

        let b5 = classify_amlogic_adb_props("g12a", "ZTE B860H V5", "b860h", "amlogic", "u212");
        assert!(b5.is_likely_amlogic_stb);
        assert_eq!(b5.suggested_codename.as_deref(), Some("b860h-v5"));
    }
}
