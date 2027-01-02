use crate::history::{apk_backups_dir, media_backups_dir, media_preview_dir};
use crate::models::{
    ActionResultRecord, AdbConnectionState, AdbDeviceSummary, CacheEntry, CacheScanReport,
    CheckItem, CheckLevel, CompatibilityStatus, DebloatAction, DeviceFormFactor, DeviceInfo,
    KnownPackageMeta, MediaCleanResult, MediaFileEntry, MediaKind, MemoryScanReport, OsFlavor,
    PackageEntry, RamInfo, RunningProcessInfo, StorageInfo, UserProfileInfo,
};
use crate::network::managed_adb_path;
use crate::presets::{
    detect_auto_game_or_bloat, lookup_package_meta, lookup_package_meta_with_uad,
};
use chrono::Local;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Windows process creation flag (`CREATE_NO_WINDOW`) that prevents console-subsystem
/// child binaries (`adb.exe`, `where.exe`, `powershell.exe`, `scrcpy.exe`, `ssh.exe`, `cmd.exe`)
/// from flashing a stray Console / Windows Terminal window when spawned from a pure-GUI
/// (`windows_subsystem = "windows"`) Windows 10/11 executable.
#[cfg(target_os = "windows")]
pub const WINDOWS_CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Creates a `Command` configured to run silently without flashing a Windows console/terminal window.
pub fn background_command<S: AsRef<OsStr>>(program: S) -> Command {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(WINDOWS_CREATE_NO_WINDOW);
    }
    cmd
}

/// Discovered Android Wireless Debugging endpoint reported by `adb mdns services`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsAdbService {
    pub name: String,
    pub service_type: String,
    pub addr: String,
    pub is_pairing: bool,
}

/// Options for sideloading `.apk`, `.apks`, or `.xapk` packages via ADB.
#[derive(Debug, Clone, Copy)]
pub struct ApkInstallOptions {
    pub replace: bool,
    pub grant_permissions: bool,
    pub allow_downgrade: bool,
}

impl Default for ApkInstallOptions {
    fn default() -> Self {
        Self {
            replace: true,
            grant_permissions: true,
            allow_downgrade: false,
        }
    }
}

/// Per-file outcome of a batch APK sideload installation.
#[derive(Debug, Clone)]
pub struct ApkInstallItemResult {
    pub file_name: String,
    pub source_path: String,
    pub success: bool,
    pub detail: String,
    pub split_count: usize,
}

#[derive(Debug, Clone)]
pub struct AdbClient {
    pub binary: String,
}

impl AdbClient {
    pub fn new(binary: String) -> Self {
        Self { binary }
    }

    pub fn detect_default(custom: Option<&str>) -> Self {
        if let Some(c) = custom
            && !c.trim().is_empty()
            && Path::new(c.trim()).is_file()
        {
            return Self {
                binary: c.trim().to_string(),
            };
        }
        Self {
            binary: find_adb_binary().unwrap_or_else(|| {
                if cfg!(target_os = "windows") {
                    "adb.exe".to_string()
                } else {
                    "adb".to_string()
                }
            }),
        }
    }

    pub fn check_version(&self) -> Result<String, String> {
        let out = self.run(&["version"])?;
        Ok(out.lines().next().unwrap_or("adb ready").trim().to_string())
    }

    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        let output = background_command(&self.binary)
            .args(args)
            .output()
            .map_err(|e| format!("Gagal menjalankan ADB ({}): {e}", self.binary))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if output.status.success() {
            Ok(stdout)
        } else {
            let msg = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                format!("ADB exit code {:?}", output.status.code())
            };
            Err(msg)
        }
    }

    pub fn shell(&self, serial: &str, shell_args: &[&str]) -> Result<String, String> {
        let mut args = vec!["-s", serial, "shell"];
        args.extend_from_slice(shell_args);
        self.run(&args)
    }

    /// Executes an ADB shell command and returns stdout even if some sub-paths return non-zero.
    fn shell_lossy(&self, serial: &str, shell_args: &[&str]) -> String {
        let mut args = vec!["-s", serial, "shell"];
        args.extend_from_slice(shell_args);
        match background_command(&self.binary).args(&args).output() {
            Ok(out) => String::from_utf8_lossy(&out.stdout).to_string(),
            Err(_) => String::new(),
        }
    }

    pub fn list_devices(&self) -> Result<Vec<AdbDeviceSummary>, String> {
        let out = self.run(&["devices", "-l"])?;
        Ok(parse_adb_devices(&out))
    }

    /// Android 11+ Wireless Debugging pairing (`adb pair IP:PORT CODE`).
    pub fn pair_wireless(&self, host_port: &str, pairing_code: &str) -> Result<String, String> {
        let addr = validate_wireless_endpoint(host_port, false)?;
        let code = validate_pairing_code(pairing_code)?;
        let out = self.run(&["pair", &addr, &code])?;
        if out.to_lowercase().contains("successfully paired") {
            Ok(out.trim().to_string())
        } else {
            Err(out.trim().to_string())
        }
    }

    /// Android 11+ Wireless Debugging QR Code pairing (`adb pair IP:PORT <qr_password>`).
    /// Unlike manual 6-digit codes, QR pairing passwords are random alphanumeric strings.
    pub fn pair_wireless_qr(&self, host_port: &str, password: &str) -> Result<String, String> {
        let addr = validate_wireless_endpoint(host_port, false)?;
        let pass = password.trim();
        if pass.is_empty() || pass.chars().any(char::is_whitespace) {
            return Err("Password QR pairing tidak valid.".into());
        }
        let out = self.run(&["pair", &addr, pass])?;
        if out.to_lowercase().contains("successfully paired") {
            Ok(out.trim().to_string())
        } else {
            Err(out.trim().to_string())
        }
    }

    /// Checks whether the active ADB binary supports mDNS discovery (required for QR pairing).
    pub fn check_mdns_available(&self) -> Result<String, String> {
        let out = self.run(&["mdns", "check"])?;
        let trimmed = out.trim();
        let low = trimmed.to_lowercase();
        if low.contains("mdns daemon version")
            || low.contains("openscreen")
            || low.contains("bonjour")
        {
            Ok(trimmed.to_string())
        } else {
            Err(format!(
                "ADB mDNS belum aktif ({trimmed}). Gunakan tombol 'Unduh ADB' untuk memasang Google Platform-Tools terbaru."
            ))
        }
    }

    /// After `adb pair` succeeds, polls `adb devices -l` and `adb mdns services` for up to 7s
    /// to automatically discover and connect to the phone's `_adb-tls-connect._tcp` port
    /// (fixing the common HyperOS / Android 11–16 issue where pairing succeeds but the connect port differs).
    pub fn auto_connect_after_pair(&self, target_ip: &str) -> Result<String, String> {
        let ip_clean = target_ip.trim().trim_matches(|c| c == '[' || c == ']');
        for _ in 0..14 {
            // 1. Check if ADB already auto-connected the wireless device via mDNS.
            if let Ok(devs) = self.list_devices()
                && let Some(dev) = devs.iter().find(|d| {
                    d.state == AdbConnectionState::Device
                        && (d.serial.starts_with(&format!("{ip_clean}:"))
                            || d.serial.starts_with(&format!("[{ip_clean}]:"))
                            || d.serial.contains("_adb-tls-connect"))
                })
            {
                return Ok(format!("Terhubung otomatis ({})", dev.display_name()));
            }

            // 2. Discover `_adb-tls-connect._tcp` matching the same device IP and connect.
            if let Ok(services) = self.discover_mdns_services()
                && let Some(conn) = services.iter().find(|s| {
                    !s.is_pairing
                        && (s.addr.starts_with(&format!("{ip_clean}:"))
                            || s.addr.starts_with(&format!("[{ip_clean}]:")))
                })
                && let Ok(msg) = self.connect_wireless(&conn.addr)
            {
                return Ok(msg);
            }

            std::thread::sleep(std::time::Duration::from_millis(500));
        }

        Err(format!(
            "Pairing sukses! Jika belum terhubung otomatis, masukkan Port dari layar utama Wireless Debugging (IP: {ip_clean}) di Langkah B."
        ))
    }

    /// Switches a currently USB-connected device to Wi-Fi ADB (`adb tcpip 5555`) and connects
    /// automatically over the local Wi-Fi IP — ideal fallback for Xiaomi HyperOS or routers blocking mDNS.
    pub fn enable_wifi_adb_from_usb(&self, usb_serial: &str) -> Result<String, String> {
        let wlan_ip = self.detect_device_wifi_ip(usb_serial)?;
        let tcpip_out = self.run(&["-s", usb_serial, "tcpip", "5555"])?;
        let low = tcpip_out.to_lowercase();
        if low.contains("error") || low.contains("failed") {
            return Err(format!(
                "Gagal menjalankan adb tcpip 5555: {}",
                tcpip_out.trim()
            ));
        }

        let target = format!("{wlan_ip}:5555");
        let mut last_err = String::new();
        for attempt in 0..4 {
            std::thread::sleep(std::time::Duration::from_millis(if attempt == 0 {
                1200
            } else {
                900
            }));
            match self.connect_wireless(&target) {
                Ok(msg) => {
                    return Ok(format!("{msg} — kabel USB sekarang boleh dilepas!"));
                }
                Err(e) => {
                    last_err = e;
                }
            }
        }
        Err(format!(
            "adb tcpip 5555 aktif di {target}, namun koneksi otomatis gagal ({last_err}). Pastikan HP & Mac/PC di Wi-Fi yang sama lalu klik Hubungkan ke {target}."
        ))
    }

    /// Reads the device's current Wi-Fi IPv4 address over ADB shell.
    pub fn detect_device_wifi_ip(&self, serial: &str) -> Result<String, String> {
        for args in [
            &["ip", "-f", "inet", "addr", "show", "wlan0"][..],
            &["ip", "route"][..],
            &["getprop", "dhcp.wlan0.ipaddress"][..],
        ] {
            if let Ok(out) = self.shell(serial, args)
                && let Some(ip) = parse_wlan_ipv4(&out)
            {
                return Ok(ip);
            }
        }
        Err("Tidak menemukan IP Wi-Fi di perangkat. Pastikan Wi-Fi HP aktif dan terhubung ke router yang sama dengan komputer.".into())
    }

    /// Connect to Wireless ADB (`adb connect IP:PORT`).
    /// Accepts bare LAN IPs (e.g. `192.168.43.88` on Car Head Units / STBs) and defaults to `:5555`.
    pub fn connect_wireless(&self, host_port: &str) -> Result<String, String> {
        let addr = validate_wireless_endpoint(host_port, true)?;
        let out = self.run(&["connect", &addr])?;
        let low = out.to_lowercase();
        if low.contains("connected to") || low.contains("already connected") {
            Ok(out.trim().to_string())
        } else {
            Err(out.trim().to_string())
        }
    }

    /// Discovers nearby Android 11–16 Wireless Debugging devices via `adb mdns services`.
    pub fn discover_mdns_services(&self) -> Result<Vec<MdnsAdbService>, String> {
        let out = self.run(&["mdns", "services"])?;
        Ok(parse_mdns_services(&out))
    }

    /// Installs a standalone `.apk` or a split-APK bundle (`.apks` / `.xapk` / `.zip`) onto the device.
    pub fn install_apk_or_bundle(
        &self,
        serial: &str,
        path: &Path,
        opts: ApkInstallOptions,
        dry_run: bool,
    ) -> ApkInstallItemResult {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("package.apk")
            .to_string();
        let source_path = path.to_string_lossy().to_string();

        if !path.is_file() {
            return ApkInstallItemResult {
                file_name,
                source_path,
                success: false,
                detail: "File APK tidak ditemukan di disk.".into(),
                split_count: 0,
            };
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == "apk" {
            if dry_run {
                return ApkInstallItemResult {
                    file_name,
                    source_path,
                    success: true,
                    detail: "[DRY RUN] adb install -r -g siap dijalankan.".into(),
                    split_count: 1,
                };
            }
            let mut args: Vec<String> = vec!["-s".into(), serial.into(), "install".into()];
            if opts.replace {
                args.push("-r".into());
            }
            if opts.grant_permissions {
                args.push("-g".into());
            }
            if opts.allow_downgrade {
                args.push("-d".into());
            }
            args.push(source_path.clone());
            let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            return match self.run(&refs) {
                Ok(out) => {
                    let ok = out.to_lowercase().contains("success");
                    ApkInstallItemResult {
                        file_name,
                        source_path,
                        success: ok,
                        detail: if out.trim().is_empty() {
                            "Success".into()
                        } else {
                            out.trim().to_string()
                        },
                        split_count: 1,
                    }
                }
                Err(e) => ApkInstallItemResult {
                    file_name,
                    source_path,
                    success: false,
                    detail: e,
                    split_count: 1,
                },
            };
        }

        if matches!(ext.as_str(), "apks" | "xapk" | "zip") {
            let stamp = Local::now().format("%Y%m%d_%H%M%S_%3f").to_string();
            let temp_dir = std::env::temp_dir().join(format!("colkeapp_sideload_{stamp}"));
            let extracted = match extract_apks_from_bundle(path, &temp_dir) {
                Ok(list) => list,
                Err(e) => {
                    let _ = fs::remove_dir_all(&temp_dir);
                    return ApkInstallItemResult {
                        file_name,
                        source_path,
                        success: false,
                        detail: e,
                        split_count: 0,
                    };
                }
            };
            let split_count = extracted.len();
            if dry_run {
                let _ = fs::remove_dir_all(&temp_dir);
                return ApkInstallItemResult {
                    file_name,
                    source_path,
                    success: true,
                    detail: format!(
                        "[DRY RUN] adb install-multiple ({split_count} split APK ditemukan di dalam paket)."
                    ),
                    split_count,
                };
            }
            let mut args: Vec<String> = vec!["-s".into(), serial.into()];
            if split_count == 1 {
                args.push("install".into());
            } else {
                args.push("install-multiple".into());
            }
            if opts.replace {
                args.push("-r".into());
            }
            if opts.grant_permissions {
                args.push("-g".into());
            }
            if opts.allow_downgrade {
                args.push("-d".into());
            }
            for p in &extracted {
                args.push(p.to_string_lossy().to_string());
            }
            let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let res = self.run(&refs);
            let _ = fs::remove_dir_all(&temp_dir);
            return match res {
                Ok(out) => {
                    let ok = out.to_lowercase().contains("success");
                    ApkInstallItemResult {
                        file_name,
                        source_path,
                        success: ok,
                        detail: if out.trim().is_empty() {
                            format!("Success ({split_count} split APK)")
                        } else {
                            out.trim().to_string()
                        },
                        split_count,
                    }
                }
                Err(e) => ApkInstallItemResult {
                    file_name,
                    source_path,
                    success: false,
                    detail: e,
                    split_count,
                },
            };
        }

        ApkInstallItemResult {
            file_name,
            source_path,
            success: false,
            detail: format!("Ekstensi .{ext} tidak didukung — pilih file .apk, .apks, atau .xapk."),
            split_count: 0,
        }
    }

    /// Extracts all base + split APK files of an installed package to a user-accessible folder.
    pub fn extract_package_apks_to_downloads(
        &self,
        serial: &str,
        device_label: &str,
        package_name: &str,
    ) -> Result<(PathBuf, usize, u64), String> {
        let path_out = self
            .shell(serial, &["pm", "path", "--user", "0", package_name])
            .ok()
            .filter(|out| !pm_output_has_shell_exception(out) && out.contains("package:"))
            .map(Ok)
            .unwrap_or_else(|| self.shell(serial, &["pm", "path", package_name]))?;
        let remote_paths: Vec<String> = path_out
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix("package:")
                    .map(|s| s.trim().to_string())
            })
            .filter(|s| !s.is_empty())
            .collect();

        if remote_paths.is_empty() {
            return Err(format!("Path APK untuk {package_name} tidak ditemukan."));
        }

        let safe_dev: String = device_label
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .trim_matches('_')
            .to_string();
        let folder_dev = if safe_dev.is_empty() {
            "android_device".to_string()
        } else {
            safe_dev
        };
        let root = dirs::download_dir()
            .unwrap_or_else(apk_backups_dir)
            .join("ColkeApp-Extracted-APKs")
            .join(folder_dev)
            .join(package_name);
        fs::create_dir_all(&root).map_err(|e| format!("Gagal membuat folder ekstrak APK: {e}"))?;

        let mut total_bytes = 0u64;
        for (idx, remote) in remote_paths.iter().enumerate() {
            let filename = Path::new(remote)
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("split_{idx}.apk"));
            let local_dest = root.join(filename);
            let local_str = local_dest.to_string_lossy().to_string();
            self.run(&["-s", serial, "pull", remote, &local_str])?;
            if let Ok(meta) = fs::metadata(&local_dest) {
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }

        Ok((root, remote_paths.len(), total_bytes))
    }

    /// Pulls all APK files (base + split APKs) of a package to local backup directory.
    pub fn backup_package_apks(&self, serial: &str, package_name: &str) -> Result<PathBuf, String> {
        let path_out = self
            .shell(serial, &["pm", "path", "--user", "0", package_name])
            .ok()
            .filter(|out| !pm_output_has_shell_exception(out) && out.contains("package:"))
            .map(Ok)
            .unwrap_or_else(|| self.shell(serial, &["pm", "path", package_name]))?;
        let remote_paths: Vec<String> = path_out
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix("package:")
                    .map(|s| s.trim().to_string())
            })
            .filter(|s| !s.is_empty())
            .collect();

        if remote_paths.is_empty() {
            return Err(format!("Path APK untuk {package_name} tidak ditemukan."));
        }

        let target_dir = apk_backups_dir().join(serial).join(package_name);
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Gagal membuat folder backup APK: {e}"))?;

        for (idx, remote) in remote_paths.iter().enumerate() {
            let filename = Path::new(remote)
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("split_{idx}.apk"));
            let local_dest = target_dir.join(filename);
            let local_str = local_dest.to_string_lossy().to_string();
            self.run(&["-s", serial, "pull", remote, &local_str])?;
        }

        Ok(target_dir)
    }

    /// Reads device specs & evaluates whether this Android phone supports safe ADB debloating.
    pub fn inspect_device(&self, summary: &AdbDeviceSummary) -> DeviceInfo {
        let mut checks = Vec::new();

        match &summary.state {
            AdbConnectionState::Device => {
                checks.push(CheckItem {
                    title: "Koneksi & Otorisasi ADB".into(),
                    level: CheckLevel::Pass,
                    detail: format!(
                        "Perangkat {} terhubung ({}) & terotorisasi.",
                        summary.serial,
                        if summary.is_wireless() {
                            "Wi-Fi"
                        } else {
                            "USB"
                        }
                    ),
                    fix_hint: None,
                });
            }
            AdbConnectionState::Unauthorized => {
                checks.push(CheckItem {
                    title: "Koneksi & Otorisasi ADB".into(),
                    level: CheckLevel::Fail,
                    detail: "Perangkat terdeteksi tetapi statusnya UNAUTHORIZED.".into(),
                    fix_hint: Some(
                        "Buka layar HP Anda lalu tekan 'Allow / Izinkan' pada pop-up RSA USB Debugging."
                            .into(),
                    ),
                });
                let unauth_model = summary.model.clone().unwrap_or_default();
                let unauth_codename = summary.device_codename.clone().unwrap_or_default();
                let unauth_product = summary.product.clone().unwrap_or_default();
                let unauth_ff = detect_device_form_factor(
                    &HashMap::new(),
                    OsFlavor::Other,
                    "",
                    &unauth_model,
                    &unauth_codename,
                    &unauth_product,
                    None,
                );
                return DeviceInfo {
                    serial: summary.serial.clone(),
                    connection_state: summary.state.clone(),
                    manufacturer: String::new(),
                    brand: String::new(),
                    model: unauth_model,
                    device_codename: unauth_codename,
                    product_name: unauth_product,
                    android_version: "?".into(),
                    sdk_int: 0,
                    build_incremental: String::new(),
                    os_flavor: OsFlavor::Other,
                    os_display: "Unauthorized".into(),
                    form_factor: unauth_ff,
                    screen_size: None,
                    bootloader_state: "?".into(),
                    users: vec![],
                    storage: None,
                    mdm_detected: false,
                    can_restore_existing: false,
                    compatibility: CompatibilityStatus::Unsupported,
                    checks,
                };
            }
            AdbConnectionState::Offline | AdbConnectionState::Other(_) => {
                checks.push(CheckItem {
                    title: "Koneksi & Otorisasi ADB".into(),
                    level: CheckLevel::Fail,
                    detail: format!("Status koneksi ADB: {}.", summary.state.label()),
                    fix_hint: Some(
                        "Cabut-pasang kabel USB, ubah mode USB ke File Transfer (MTP), atau aktifkan ulang USB Debugging."
                            .into(),
                    ),
                });
                let off_model = summary.model.clone().unwrap_or_default();
                let off_codename = summary.device_codename.clone().unwrap_or_default();
                let off_product = summary.product.clone().unwrap_or_default();
                let off_ff = detect_device_form_factor(
                    &HashMap::new(),
                    OsFlavor::Other,
                    "",
                    &off_model,
                    &off_codename,
                    &off_product,
                    None,
                );
                return DeviceInfo {
                    serial: summary.serial.clone(),
                    connection_state: summary.state.clone(),
                    manufacturer: String::new(),
                    brand: String::new(),
                    model: off_model,
                    device_codename: off_codename,
                    product_name: off_product,
                    android_version: "?".into(),
                    sdk_int: 0,
                    build_incremental: String::new(),
                    os_flavor: OsFlavor::Other,
                    os_display: "Offline".into(),
                    form_factor: off_ff,
                    screen_size: None,
                    bootloader_state: "?".into(),
                    users: vec![],
                    storage: None,
                    mdm_detected: false,
                    can_restore_existing: false,
                    compatibility: CompatibilityStatus::Unsupported,
                    checks,
                };
            }
        }

        let props = self
            .shell(&summary.serial, &["getprop"])
            .map(|s| parse_getprop(&s))
            .unwrap_or_default();

        let prop = |k: &str| props.get(k).cloned().unwrap_or_default();
        let manufacturer = prop("ro.product.manufacturer");
        let brand = prop("ro.product.brand");
        let model = {
            let m = prop("ro.product.marketname");
            if !m.is_empty() {
                m
            } else {
                let m2 = prop("ro.product.model");
                if !m2.is_empty() {
                    m2
                } else {
                    summary.model.clone().unwrap_or_default()
                }
            }
        };
        let device_codename = {
            let d = prop("ro.product.device");
            if !d.is_empty() {
                d
            } else {
                summary.device_codename.clone().unwrap_or_default()
            }
        };
        let product_name = {
            let p = prop("ro.product.name");
            if !p.is_empty() {
                p
            } else {
                summary.product.clone().unwrap_or_default()
            }
        };
        let android_version = prop("ro.build.version.release");
        let sdk_int: u32 = prop("ro.build.version.sdk").parse().unwrap_or(0);
        let build_incremental = prop("ro.build.version.incremental");
        let bootloader_state = {
            let v = prop("ro.boot.verifiedbootstate");
            if v.is_empty() {
                "unknown".to_string()
            } else {
                v
            }
        };

        let (os_flavor, os_display) = detect_os_flavor(&props, &brand, &build_incremental);

        let mut has_fail = false;
        let mut has_warn = false;
        let can_restore_existing = sdk_int >= 28;

        if sdk_int >= 28 {
            checks.push(CheckItem {
                title: "Versi Android & Fitur Restore".into(),
                level: CheckLevel::Pass,
                detail: format!(
                    "Android {} (API {}) — Mendukung debloat non-root (`--user 0`) & 1-click restore (`install-existing`).",
                    android_version, sdk_int
                ),
                fix_hint: None,
            });
        } else if sdk_int >= 21 {
            has_warn = true;
            checks.push(CheckItem {
                title: "Versi Android & Fitur Restore".into(),
                level: CheckLevel::Warn,
                detail: format!(
                    "Android {} (API {}) — Mendukung uninstall `--user 0`, namun `install-existing` mungkin terbatas (< Android 9).",
                    android_version, sdk_int
                ),
                fix_hint: Some(
                    "Gunakan aksi 'Disable' untuk aplikasi sistem jika ragu agar mudah diaktifkan kembali."
                        .into(),
                ),
            });
        } else {
            has_fail = true;
            checks.push(CheckItem {
                title: "Versi Android & Fitur Restore".into(),
                level: CheckLevel::Fail,
                detail: format!(
                    "API {} terlalu lama untuk metode ADB user-0 debloat.",
                    sdk_int
                ),
                fix_hint: Some("Dibutuhkan minimal Android 5.0 (API 21).".into()),
            });
        }

        // Probe Android Package Manager (`pm`) across OEM quirks:
        // On some Samsung One UI Android 10/11 devices (SM-P205, SM-A750GN — Metri Issue #11),
        // `pm path android` returns empty/restricted while `pm path com.android.settings` and
        // `pm list packages --user 0` succeed cleanly with 350+ packages.
        let pm_probe = [
            &["pm", "path", "--user", "0", "android"][..],
            &["pm", "path", "android"][..],
            &["pm", "path", "com.android.settings"][..],
            &["pm", "list", "packages", "--user", "0"][..],
            &["pm", "list", "packages"][..],
        ]
        .into_iter()
        .find_map(|args| {
            self.shell(&summary.serial, args)
                .ok()
                .filter(|out| !pm_output_has_shell_exception(out) && out.contains("package:"))
                .map(Ok)
        })
        .unwrap_or_else(|| self.shell(&summary.serial, &["pm", "path", "android"]));

        match pm_probe {
            Ok(out) if out.contains("package:") => {
                checks.push(CheckItem {
                    title: "Akses Package Manager (`pm`)".into(),
                    level: CheckLevel::Pass,
                    detail: "Shell Package Manager merespons normal & siap mengeksekusi perintah debloat.".into(),
                    fix_hint: None,
                });
            }
            Ok(out) => {
                has_fail = true;
                checks.push(CheckItem {
                    title: "Akses Package Manager (`pm`)".into(),
                    level: CheckLevel::Fail,
                    detail: format!("Respons `pm` tidak sesuai: {}", out.trim()),
                    fix_hint: Some("Pastikan perangkat tidak dalam mode Recovery/Fastboot.".into()),
                });
            }
            Err(e) => {
                has_fail = true;
                checks.push(CheckItem {
                    title: "Akses Package Manager (`pm`)".into(),
                    level: CheckLevel::Fail,
                    detail: format!("Gagal mengakses `pm`: {e}"),
                    fix_hint: Some(
                        "Periksa izin USB Debugging (Security Settings) di Developer Options."
                            .into(),
                    ),
                });
            }
        }

        let mdm_detected = match self.shell(&summary.serial, &["dumpsys", "device_policy"]) {
            Ok(dp) => match detect_mdm_policy(&dp) {
                MdmPolicyStatus::BlockingUser0(reason) => {
                    has_warn = true;
                    checks.push(CheckItem {
                        title: "Kebijakan MDM / Device Owner".into(),
                        level: CheckLevel::Warn,
                        detail: format!(
                            "Terdeteksi {reason} aktif pada User 0 (MDM / Family Link). Beberapa paket mungkin menolak di-uninstall."
                        ),
                        fix_hint: Some(
                            "Jika muncul error DELETE_FAILED_OWNER_BLOCKED, paket dilindungi kebijakan admin perangkat."
                                .into(),
                        ),
                    });
                    true
                }
                MdmPolicyStatus::SecondaryProfileOnly(profiles) => {
                    checks.push(CheckItem {
                        title: "Kebijakan MDM / Profil Sekunder".into(),
                        level: CheckLevel::Info,
                        detail: format!(
                            "Terdeteksi Profile Owner hanya di profil sekunder ({}). User 0 tetap aman untuk debloat standar.",
                            profiles.join(", ")
                        ),
                        fix_hint: None,
                    });
                    false
                }
                MdmPolicyStatus::None => {
                    checks.push(CheckItem {
                        title: "Kebijakan MDM / Device Owner".into(),
                        level: CheckLevel::Pass,
                        detail: "Tidak ada blokir MDM / Device Owner aktif.".into(),
                        fix_hint: None,
                    });
                    false
                }
            },
            Err(_) => {
                checks.push(CheckItem {
                    title: "Kebijakan MDM / Device Owner".into(),
                    level: CheckLevel::Info,
                    detail:
                        "Tidak dapat membaca device_policy (umumnya aman untuk debloat standar)."
                            .into(),
                    fix_hint: None,
                });
                false
            }
        };

        let users = self
            .shell(&summary.serial, &["pm", "list", "users"])
            .map(|s| parse_users(&s))
            .unwrap_or_default();

        if users.len() > 1 {
            let names: Vec<String> = users
                .iter()
                .map(|u| format!("User {} ({})", u.id, u.name))
                .collect();
            checks.push(CheckItem {
                title: "Multi-User / Dual Apps".into(),
                level: CheckLevel::Info,
                detail: format!(
                    "Terdeteksi {} profil: {}. ColkeApp hanya menyentuh User 0 agar Dual Apps tetap aman.",
                    users.len(),
                    names.join(", ")
                ),
                fix_hint: None,
            });
        } else {
            checks.push(CheckItem {
                title: "Profil User Android".into(),
                level: CheckLevel::Pass,
                detail: "Single user (User 0) aktif.".into(),
                fix_hint: None,
            });
        }

        match os_flavor {
            OsFlavor::HyperOS | OsFlavor::Miui => {
                checks.push(CheckItem {
                    title: format!("Deteksi ROM: {os_display}"),
                    level: CheckLevel::Pass,
                    detail: "Profil keamanan Xiaomi/HyperOS aktif — paket rawan bootloop (SecurityCenter, FindDevice, PackageInstaller, GPU Driver, Daemon) otomatis dikunci.".into(),
                    fix_hint: None,
                });
            }
            OsFlavor::OneUi | OsFlavor::ColorOs | OsFlavor::FuntouchOs | OsFlavor::Transsion => {
                checks.push(CheckItem {
                    title: format!("Deteksi ROM: {os_display}"),
                    level: CheckLevel::Pass,
                    detail: format!(
                        "Preset khusus {} & proteksi launcher sistem aktif.",
                        os_flavor.label()
                    ),
                    fix_hint: None,
                });
            }
            OsFlavor::CarHeadUnit => {
                checks.push(CheckItem {
                    title: format!("Deteksi Car Head Unit: {os_display}"),
                    level: CheckLevel::Pass,
                    detail: "Perisai Keamanan Car Head Unit AKTIF — Apple CarPlay / Android Auto (ZLink/CarLink/TLink/SpeedPlay/Gearhead), Radio FM, Bluetooth Hands-Free, Kontrol Kemudi (SWC) & CANBUS, MCU, Kamera Mundur/360, DSP/EQ, Video Out & GPS Peta Offline otomatis dikunci aman.".into(),
                    fix_hint: None,
                });
            }
            _ => {
                checks.push(CheckItem {
                    title: format!("Deteksi ROM: {os_display}"),
                    level: CheckLevel::Info,
                    detail: "Gunakan preset Universal atau sinkronisasi database UAD-ng untuk cakupan paket penuh.".into(),
                    fix_hint: None,
                });
            }
        }

        checks.push(CheckItem {
            title: "Keamanan Bootloader / Non-Root".into(),
            level: CheckLevel::Info,
            detail: format!(
                "Verified Boot: '{}' — Debloat ADB bekerja 100% tanpa root & tanpa unlock bootloader (partisi sistem tetap utuh).",
                bootloader_state
            ),
            fix_hint: None,
        });

        let storage = self
            .shell(&summary.serial, &["df", "-h", "/data"])
            .ok()
            .and_then(|s| parse_df_data(&s));

        let screen_size = self
            .shell(&summary.serial, &["wm", "size"])
            .ok()
            .and_then(|s| parse_wm_size(&s));

        let form_factor = detect_device_form_factor(
            &props,
            os_flavor,
            &brand,
            &model,
            &device_codename,
            &product_name,
            screen_size,
        );

        let compatibility = if has_fail {
            CompatibilityStatus::Unsupported
        } else if has_warn {
            CompatibilityStatus::Partial
        } else {
            CompatibilityStatus::Supported
        };

        DeviceInfo {
            serial: summary.serial.clone(),
            connection_state: summary.state.clone(),
            manufacturer,
            brand,
            model,
            device_codename,
            product_name,
            android_version,
            sdk_int,
            build_incremental,
            os_flavor,
            os_display,
            form_factor,
            screen_size,
            bootloader_state,
            users,
            storage,
            mdm_detected,
            can_restore_existing,
            compatibility,
            checks,
        }
    }

    /// Lists packages strictly for User 0 so restricted secondary profiles
    /// (such as Samsung Secure Folder user 150 or managed Work Profiles) never
    /// trigger `SecurityException: Shell does not have permission to access user N`.
    /// Also detects legacy Android 5.x/6.x `Unknown option: --user` / `usage: pm`
    /// outputs and falls back cleanly to flagless `pm list packages`.
    fn list_packages_u0(&self, serial: &str, flags: &[&str]) -> Result<String, String> {
        let mut pm_u0: Vec<&str> = Vec::with_capacity(5 + flags.len());
        pm_u0.extend_from_slice(&["pm", "list", "packages", "--user", "0"]);
        pm_u0.extend_from_slice(flags);

        match self.shell(serial, &pm_u0) {
            Ok(out)
                if !pm_output_has_shell_exception(&out) && !pm_output_has_option_error(&out) =>
            {
                return Ok(out);
            }
            Err(e) if e.to_ascii_lowercase().contains("still authorizing") => {
                // Right after ADB restarts a mismatched server (e.g. version 40 -> 41 on Windows),
                // trusted devices briefly report `device still authorizing` for ~1s while RSA settles.
                std::thread::sleep(std::time::Duration::from_millis(1200));
                match self.shell(serial, &pm_u0) {
                    Ok(out)
                        if !pm_output_has_shell_exception(&out)
                            && !pm_output_has_option_error(&out) =>
                    {
                        return Ok(out);
                    }
                    Err(e2) if e2.to_ascii_lowercase().contains("still authorizing") => {
                        return Err(e2);
                    }
                    Ok(_) | Err(_) => {}
                }
            }
            Ok(_) | Err(_) => {}
        }

        let mut cmd_u0: Vec<&str> = Vec::with_capacity(6 + flags.len());
        cmd_u0.extend_from_slice(&["cmd", "package", "list", "packages", "--user", "0"]);
        cmd_u0.extend_from_slice(flags);

        match self.shell(serial, &cmd_u0) {
            Ok(out)
                if !pm_output_has_shell_exception(&out) && !pm_output_has_option_error(&out) =>
            {
                return Ok(out);
            }
            Ok(out) => {
                // Only fall back to flagless legacy `pm list packages` on older
                // Android builds that don't understand `--user 0` (not on SecurityException).
                if !pm_output_has_option_error(&out) {
                    return Err(out.trim().to_string());
                }
            }
            Err(e) => {
                let low = e.to_lowercase();
                if !pm_output_has_option_error(&e)
                    && !low.contains("inaccessible or not found")
                    && !low.contains("cmd: not found")
                {
                    return Err(e);
                }
            }
        }

        let mut legacy: Vec<&str> = Vec::with_capacity(3 + flags.len());
        legacy.extend_from_slice(&["pm", "list", "packages"]);
        legacy.extend_from_slice(flags);
        let out = self.shell(serial, &legacy)?;
        if pm_output_has_shell_exception(&out) || pm_output_has_option_error(&out) {
            return Err(out.trim().to_string());
        }
        Ok(out)
    }

    pub fn scan_packages(
        &self,
        serial: &str,
        include_usage: bool,
        uad_db: &HashMap<String, KnownPackageMeta>,
    ) -> Result<Vec<PackageEntry>, String> {
        let third_out = self.list_packages_u0(serial, &["-3", "-i", "-f"])?;
        let sys_out = self.list_packages_u0(serial, &["-s", "-f"])?;
        let disabled_out = self.list_packages_u0(serial, &["-d"]).unwrap_or_default();
        let all_u_out = self
            .list_packages_u0(serial, &["-u", "-f"])
            .unwrap_or_default();

        let disabled_set: HashSet<String> = disabled_out
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix("package:")
                    .map(|s| s.trim().to_string())
            })
            .collect();

        let mut map: BTreeMap<String, PackageEntry> = BTreeMap::new();

        for line in third_out.lines() {
            if let Some((path, pkg, inst)) = parse_pm_list_line(line) {
                let is_disabled = disabled_set.contains(&pkg);
                map.insert(
                    pkg.clone(),
                    PackageEntry {
                        package_name: pkg,
                        apk_path: path,
                        apk_size_bytes: 0,
                        is_system: false,
                        is_installed_u0: true,
                        is_disabled,
                        installer: inst,
                        first_install_time: None,
                        last_used: None,
                        launch_count: 0,
                        is_game_flag: false,
                        known_meta: None,
                        auto_flag_reason: None,
                    },
                );
            }
        }

        for line in sys_out.lines() {
            if let Some((path, pkg, inst)) = parse_pm_list_line(line) {
                let is_disabled = disabled_set.contains(&pkg);
                // Ensure updated system apps (e.g. MIUI `com.mi.globalminusscreen`) that may also appear
                // in `-3` are accurately flagged `is_system = true` so Restore uses `install-existing`
                // without hitting MIUI's `INSTALL_FAILED_USER_RESTRICTED` USB-install lock!
                map.entry(pkg.clone())
                    .and_modify(|e| {
                        e.is_system = true;
                        e.is_installed_u0 = true;
                        e.is_disabled = is_disabled;
                    })
                    .or_insert_with(|| PackageEntry {
                        package_name: pkg,
                        apk_path: path,
                        apk_size_bytes: 0,
                        is_system: true,
                        is_installed_u0: true,
                        is_disabled,
                        installer: inst,
                        first_install_time: None,
                        last_used: None,
                        launch_count: 0,
                        is_game_flag: false,
                        known_meta: None,
                        auto_flag_reason: None,
                    });
            }
        }

        for line in all_u_out.lines() {
            if let Some((path, pkg, _)) = parse_pm_list_line(line) {
                map.entry(pkg.clone()).or_insert_with(|| PackageEntry {
                    package_name: pkg,
                    apk_path: path,
                    apk_size_bytes: 0,
                    is_system: true,
                    is_installed_u0: false,
                    is_disabled: false,
                    installer: None,
                    first_install_time: None,
                    last_used: None,
                    launch_count: 0,
                    is_game_flag: false,
                    known_meta: None,
                    auto_flag_reason: None,
                });
            }
        }

        if let Ok(dump) = self.shell(serial, &["dumpsys", "package", "packages"]) {
            enrich_from_dumpsys_packages(&dump, &mut map);
        }

        if include_usage && let Ok(usage) = self.shell(serial, &["dumpsys", "usagestats"]) {
            enrich_from_usagestats(&usage, &mut map);
        }

        self.enrich_apk_sizes(serial, &mut map);

        for entry in map.values_mut() {
            entry.known_meta = lookup_package_meta_with_uad(&entry.package_name, uad_db);
            entry.auto_flag_reason = detect_auto_game_or_bloat(
                &entry.package_name,
                entry.is_system,
                entry.is_game_flag,
                entry.installer.as_deref(),
            );
        }

        let mut list: Vec<PackageEntry> = map.into_values().collect();
        list.sort_by(|a, b| {
            a.effective_safety()
                .cmp(&b.effective_safety())
                .then_with(|| b.is_game_detected().cmp(&a.is_game_detected()))
                .then_with(|| a.package_name.cmp(&b.package_name))
        });
        Ok(list)
    }

    pub fn execute_package_action(
        &self,
        serial: &str,
        entry: &PackageEntry,
        action: DebloatAction,
        dry_run: bool,
        auto_backup_apk: bool,
    ) -> ActionResultRecord {
        let label = entry.display_label();

        if matches!(
            action,
            DebloatAction::UninstallUser0 | DebloatAction::Disable
        ) && entry.effective_safety().is_blocked()
        {
            return ActionResultRecord {
                package_name: entry.package_name.clone(),
                label,
                action,
                success: false,
                raw_output: "DIBLOKIR OLEH COLKEAPP: Paket kritis berisiko bootloop/rusak sistem."
                    .into(),
                is_system: entry.is_system,
                restored: false,
                backup_apk_dir: None,
                size_bytes: entry.apk_size_bytes,
            };
        }

        if dry_run {
            let backup_note = if matches!(action, DebloatAction::UninstallUser0)
                && !entry.is_system
                && auto_backup_apk
            {
                " (+ auto-backup APK)"
            } else {
                ""
            };
            let simulated_cmd = match action {
                DebloatAction::UninstallUser0 if entry.is_system => {
                    format!("[DRY RUN] pm uninstall -k --user 0 {}", entry.package_name)
                }
                DebloatAction::UninstallUser0 => {
                    format!(
                        "[DRY RUN] pm uninstall --user 0 {}{backup_note}",
                        entry.package_name
                    )
                }
                DebloatAction::Disable => {
                    format!("[DRY RUN] pm disable-user --user 0 {}", entry.package_name)
                }
                DebloatAction::Enable => {
                    format!("[DRY RUN] pm enable --user 0 {}", entry.package_name)
                }
                DebloatAction::RestoreExisting => {
                    format!(
                        "[DRY RUN] cmd package install-existing {}",
                        entry.package_name
                    )
                }
            };
            return ActionResultRecord {
                package_name: entry.package_name.clone(),
                label,
                action,
                success: true,
                raw_output: simulated_cmd,
                is_system: entry.is_system,
                restored: matches!(
                    action,
                    DebloatAction::RestoreExisting | DebloatAction::Enable
                ),
                backup_apk_dir: None,
                size_bytes: entry.apk_size_bytes,
            };
        }

        // Auto-backup 3rd-party APK(s) before uninstalling so even non-system apps can 1-Click Restore!
        let mut backup_apk_dir = None;
        if matches!(action, DebloatAction::UninstallUser0)
            && !entry.is_system
            && auto_backup_apk
            && let Ok(dir) = self.backup_package_apks(serial, &entry.package_name)
        {
            backup_apk_dir = Some(dir.to_string_lossy().to_string());
        }

        let res = match action {
            DebloatAction::UninstallUser0 => {
                if entry.is_system {
                    self.shell(
                        serial,
                        &["pm", "uninstall", "-k", "--user", "0", &entry.package_name],
                    )
                } else {
                    self.shell(
                        serial,
                        &["pm", "uninstall", "--user", "0", &entry.package_name],
                    )
                }
            }
            DebloatAction::Disable => self.shell(
                serial,
                &["pm", "disable-user", "--user", "0", &entry.package_name],
            ),
            DebloatAction::Enable => {
                let lifted = self.lift_soft_freeze(serial, &entry.package_name);
                match self.shell(
                    serial,
                    &["pm", "enable", "--user", "0", &entry.package_name],
                ) {
                    Ok(out) if !should_fallback_to_disable(&out) => Ok(out),
                    Ok(out) if lifted => Ok(format!(
                        "Soft-Freeze dicabut (success; OEM mengunci pm enable: {})",
                        out.trim()
                    )),
                    Err(err) if lifted && should_fallback_to_disable(&err) => Ok(format!(
                        "Soft-Freeze dicabut (success; OEM mengunci pm enable: {err})"
                    )),
                    other => other,
                }
            }
            DebloatAction::RestoreExisting => {
                let _ = self.lift_soft_freeze(serial, &entry.package_name);
                let first = self.shell(
                    serial,
                    &[
                        "cmd",
                        "package",
                        "install-existing",
                        "--user",
                        "0",
                        &entry.package_name,
                    ],
                );
                match first {
                    Ok(out) if out.to_lowercase().contains("installed") => {
                        let _ = self.shell(
                            serial,
                            &["pm", "enable", "--user", "0", &entry.package_name],
                        );
                        Ok(out)
                    }
                    _ => {
                        let fallback =
                            self.shell(serial, &["pm", "install-existing", &entry.package_name]);
                        if fallback.is_ok() {
                            let _ = self.shell(
                                serial,
                                &["pm", "enable", "--user", "0", &entry.package_name],
                            );
                        }
                        fallback
                    }
                }
            }
        };

        match res {
            Ok(out) => {
                let trimmed = out.trim().to_string();
                let lower = trimmed.to_lowercase();
                let ok = match action {
                    DebloatAction::UninstallUser0 => lower.contains("success"),
                    DebloatAction::Disable => {
                        lower.contains("new state: disabled") || lower.contains("success")
                    }
                    DebloatAction::Enable => {
                        lower.contains("new state: enabled") || lower.contains("success")
                    }
                    DebloatAction::RestoreExisting => {
                        lower.contains("installed") || lower.contains("success")
                    }
                };

                // Idempotent success when `pm uninstall --user 0` reports the package is already
                // absent for User 0 (e.g. previously uninstalled between scans — Metri Issue #16).
                if !ok
                    && action == DebloatAction::UninstallUser0
                    && is_package_unknown_error(&trimmed)
                {
                    return ActionResultRecord {
                        package_name: entry.package_name.clone(),
                        label,
                        action,
                        success: true,
                        raw_output: format!(
                            "Sudah tidak terpasang di User 0 (already absent): {trimmed}"
                        ),
                        is_system: entry.is_system,
                        restored: false,
                        backup_apk_dir,
                        size_bytes: entry.apk_size_bytes,
                    };
                }

                // Automatic 3-tier safe fallback for OEM-protected packages:
                // 1) Non-system preloads (`com.preff.kb.xm` on HyperOS): try `pm uninstall -k`
                // 2) System stubs (`com.miui.android.fashiongallery`, `com.nearme.gamecenter`): try `pm disable-user`
                // 3) Hard-locked `non-disable` / `protected` OEM packages (e.g. Motorola Android 15
                //    `com.amazon.appmanager` returning `Failure: package is non-disable`):
                //    automatically Soft-Freeze (force-stop + clear + appops background/wakelock ignore + standby restricted).
                if !ok
                    && matches!(
                        action,
                        DebloatAction::UninstallUser0 | DebloatAction::Disable
                    )
                    && should_fallback_to_disable(&trimmed)
                {
                    return self.try_protected_uninstall_fallback(
                        serial,
                        entry,
                        action,
                        label,
                        &trimmed,
                        backup_apk_dir,
                    );
                }

                ActionResultRecord {
                    package_name: entry.package_name.clone(),
                    label,
                    action,
                    success: ok,
                    raw_output: trimmed,
                    is_system: entry.is_system,
                    restored: ok
                        && matches!(
                            action,
                            DebloatAction::RestoreExisting | DebloatAction::Enable
                        ),
                    backup_apk_dir,
                    size_bytes: entry.apk_size_bytes,
                }
            }
            Err(err) => {
                // Idempotent success when `pm uninstall --user 0` exits non-zero with
                // `Failure [not installed for 0]` (e.g. Samsung One UI Android 11 — Metri Issue #16).
                if action == DebloatAction::UninstallUser0 && is_package_unknown_error(&err) {
                    return ActionResultRecord {
                        package_name: entry.package_name.clone(),
                        label,
                        action,
                        success: true,
                        raw_output: format!(
                            "Sudah tidak terpasang di User 0 (already absent): {}",
                            err.trim()
                        ),
                        is_system: entry.is_system,
                        restored: false,
                        backup_apk_dir,
                        size_bytes: entry.apk_size_bytes,
                    };
                }
                // If `pm uninstall --user 0` exited 255 with empty output (e.g. transient HyperOS
                // shell close), verify whether the package was actually removed before reporting error.
                if action == DebloatAction::UninstallUser0
                    && err.to_lowercase().contains("adb exit code some(255)")
                    && !self.is_package_installed_u0(serial, &entry.package_name)
                {
                    return ActionResultRecord {
                        package_name: entry.package_name.clone(),
                        label,
                        action,
                        success: true,
                        raw_output:
                            "Paket berhasil dihapus untuk User 0 (terverifikasi pasca exit 255)"
                                .to_string(),
                        is_system: entry.is_system,
                        restored: false,
                        backup_apk_dir,
                        size_bytes: entry.apk_size_bytes,
                    };
                }
                if matches!(
                    action,
                    DebloatAction::UninstallUser0 | DebloatAction::Disable
                ) && should_fallback_to_disable(&err)
                {
                    return self.try_protected_uninstall_fallback(
                        serial,
                        entry,
                        action,
                        label,
                        &err,
                        backup_apk_dir,
                    );
                }
                ActionResultRecord {
                    package_name: entry.package_name.clone(),
                    label,
                    action,
                    success: false,
                    raw_output: err,
                    is_system: entry.is_system,
                    restored: false,
                    backup_apk_dir,
                    size_bytes: entry.apk_size_bytes,
                }
            }
        }
    }

    /// Checks whether a package is still actively installed for User 0 (`pm list packages --user 0`).
    /// Returns `true` conservatively if the ADB query itself fails (e.g. cable disconnected) so we
    /// never falsely treat an ADB transport error as "already uninstalled".
    fn is_package_installed_u0(&self, serial: &str, pkg: &str) -> bool {
        let Ok(out) = self.shell(serial, &["pm", "list", "packages", "--user", "0", pkg]) else {
            return true;
        };
        if pm_output_has_shell_exception(&out) {
            return true;
        }
        let needle = format!("package:{pkg}");
        out.lines().any(|line| line.trim() == needle)
    }

    /// Lifts any Soft-Freeze restrictions (`pm unsuspend`, `appops default`, `standby-bucket active`,
    /// and Android 7/8 `am set-inactive false` / legacy `appops` syntax) so 1-Click Restore works
    /// seamlessly for OEM-locked packages that were soft-frozen across Android 7–17.
    fn lift_soft_freeze(&self, serial: &str, pkg: &str) -> bool {
        let unsuspended =
            shell_cmd_succeeded(&self.shell(serial, &["pm", "unsuspend", "--user", "0", pkg]));
        let bg_std = shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                pkg,
                "RUN_IN_BACKGROUND",
                "default",
            ],
        )) || shell_cmd_succeeded(&self.shell(
            serial,
            &["cmd", "appops", "set", pkg, "RUN_IN_BACKGROUND", "default"],
        ));
        let bg_any = shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                pkg,
                "RUN_ANY_IN_BACKGROUND",
                "default",
            ],
        ));
        let _ = self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                pkg,
                "WAKE_LOCK",
                "default",
            ],
        );
        let _ = self.shell(
            serial,
            &["cmd", "appops", "set", pkg, "WAKE_LOCK", "default"],
        );
        let bucket =
            shell_cmd_succeeded(&self.shell(serial, &["am", "set-standby-bucket", pkg, "active"]))
                || shell_cmd_succeeded(&self.shell(serial, &["am", "set-inactive", pkg, "false"]));
        bg_any || bg_std || unsuspended || bucket
    }

    /// 3-tier fallback sequence when `pm uninstall --user 0` or `pm disable-user --user 0` is
    /// rejected by an OEM protection lock (`Failure [-1000]`, `DELETE_FAILED_INTERNAL_ERROR`,
    /// `Failure: package is non-disable`, `package is protected`):
    /// 1) For non-system OEM preloads (`!is_system`), try `pm uninstall -k --user 0`.
    /// 2) Try `pm disable-user --user 0`.
    /// 3) If both uninstall & disable are hard-locked by the ROM, apply a reversible Soft-Freeze
    ///    (`am force-stop` + `appops` background/wakelock ignore + `standby-bucket restricted` +
    ///    best-effort `pm clear` & `pm suspend`).
    fn try_protected_uninstall_fallback(
        &self,
        serial: &str,
        entry: &PackageEntry,
        original_action: DebloatAction,
        label: String,
        original_err: &str,
        backup_apk_dir: Option<String>,
    ) -> ActionResultRecord {
        if original_action == DebloatAction::UninstallUser0
            && !entry.is_system
            && let Ok(k_out) = self.shell(
                serial,
                &["pm", "uninstall", "-k", "--user", "0", &entry.package_name],
            )
        {
            let k_trim = k_out.trim();
            if k_trim.to_lowercase().contains("success") {
                return ActionResultRecord {
                    package_name: entry.package_name.clone(),
                    label,
                    action: DebloatAction::UninstallUser0,
                    success: true,
                    raw_output: format!(
                        "Uninstall ditolak OEM ({original_err}) -> otomatis fallback uninstall -k berhasil: {k_trim}"
                    ),
                    is_system: entry.is_system,
                    restored: false,
                    backup_apk_dir,
                    size_bytes: entry.apk_size_bytes,
                };
            }
        }

        let mut disable_err_detail = String::new();
        if original_action == DebloatAction::UninstallUser0 {
            match self.shell(
                serial,
                &["pm", "disable-user", "--user", "0", &entry.package_name],
            ) {
                Ok(dis_out) => {
                    let dis_trim = dis_out.trim();
                    let dis_low = dis_trim.to_lowercase();
                    if dis_low.contains("new state: disabled") || dis_low.contains("success") {
                        return ActionResultRecord {
                            package_name: entry.package_name.clone(),
                            label,
                            action: DebloatAction::Disable,
                            success: true,
                            raw_output: format!(
                                "Uninstall ditolak OEM ({original_err}) -> otomatis fallback Disable berhasil: {dis_trim}"
                            ),
                            is_system: entry.is_system,
                            restored: false,
                            backup_apk_dir,
                            size_bytes: entry.apk_size_bytes,
                        };
                    }
                    disable_err_detail = dis_trim.to_string();
                }
                Err(dis_err) => {
                    disable_err_detail = dis_err;
                }
            }
        }

        // MIUI 12.5 / Android 10 edge case (e.g. `com.miui.android.fashiongallery` on Redmi Note 7):
        // `pm uninstall -k --user 0` returns `Failure [-1000]` and `pm disable-user --user 0` throws
        // `IllegalArgumentException: Unknown package: <pkg>`. Retry `pm disable-user <pkg>` without
        // `--user 0` first; if still unknown, verify whether the package is already absent for User 0.
        if is_package_unknown_error(&disable_err_detail) {
            if let Ok(alt_out) = self.shell(serial, &["pm", "disable-user", &entry.package_name]) {
                let alt_trim = alt_out.trim();
                let alt_low = alt_trim.to_lowercase();
                if alt_low.contains("new state: disabled") || alt_low.contains("success") {
                    return ActionResultRecord {
                        package_name: entry.package_name.clone(),
                        label,
                        action: DebloatAction::Disable,
                        success: true,
                        raw_output: format!(
                            "Uninstall ditolak OEM ({original_err}) -> otomatis fallback Disable berhasil: {alt_trim}"
                        ),
                        is_system: entry.is_system,
                        restored: false,
                        backup_apk_dir,
                        size_bytes: entry.apk_size_bytes,
                    };
                }
            }
            if !self.is_package_installed_u0(serial, &entry.package_name) {
                return ActionResultRecord {
                    package_name: entry.package_name.clone(),
                    label,
                    action: DebloatAction::UninstallUser0,
                    success: true,
                    raw_output: format!(
                        "Paket sudah tidak terpasang di User 0 ({original_err} -> stub OEM sudah bersih)"
                    ),
                    is_system: entry.is_system,
                    restored: false,
                    backup_apk_dir,
                    size_bytes: entry.apk_size_bytes,
                };
            }
        }

        // Tier 3: Reversible Soft-Freeze when OEM marks the package strictly `non-disable` /
        // protected against both uninstall and disable-user (e.g. Motorola Android 15 `com.amazon.appmanager`,
        // which also rejects `am force-stop` with `Failure: package is non-forcestop`).
        let stopped =
            shell_cmd_succeeded(&self.shell(serial, &["am", "force-stop", &entry.package_name]));
        let killed = if !stopped {
            shell_cmd_succeeded(&self.shell(serial, &["am", "kill", &entry.package_name]))
        } else {
            false
        };
        let bg_any = shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                &entry.package_name,
                "RUN_ANY_IN_BACKGROUND",
                "ignore",
            ],
        ));
        // Android 7–8 (e.g. ColorOS 5.2.1 on OPPO CPH1909, SDK 27) predates `--user 0` on
        // `cmd appops set` and `RUN_ANY_IN_BACKGROUND`; retry legacy `cmd appops set <pkg> ...`.
        let bg_std = shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                &entry.package_name,
                "RUN_IN_BACKGROUND",
                "ignore",
            ],
        )) || shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                &entry.package_name,
                "RUN_IN_BACKGROUND",
                "ignore",
            ],
        ));
        let bg_restricted = bg_any || bg_std;
        if !shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "cmd",
                "appops",
                "set",
                "--user",
                "0",
                &entry.package_name,
                "WAKE_LOCK",
                "ignore",
            ],
        )) {
            let _ = self.shell(
                serial,
                &[
                    "cmd",
                    "appops",
                    "set",
                    &entry.package_name,
                    "WAKE_LOCK",
                    "ignore",
                ],
            );
        }
        let (bucket_ok, bucket_label) = if shell_cmd_succeeded(&self.shell(
            serial,
            &[
                "am",
                "set-standby-bucket",
                &entry.package_name,
                "restricted",
            ],
        )) {
            (true, "standby restricted")
        } else if shell_cmd_succeeded(&self.shell(
            serial,
            &["am", "set-standby-bucket", &entry.package_name, "rare"],
        )) {
            // Android 10 (SDK 29) predates the `restricted` bucket; `rare` is the strictest tier.
            (true, "standby rare")
        } else if shell_cmd_succeeded(
            &self.shell(serial, &["am", "set-inactive", &entry.package_name, "true"]),
        ) {
            // Android 6–8 (SDK 23–27) predates `set-standby-bucket`; `am set-inactive` puts the app in App Standby.
            (true, "app standby inactive")
        } else {
            (false, "")
        };
        let cleared = self
            .shell(serial, &["pm", "clear", "--user", "0", &entry.package_name])
            .is_ok_and(|o| o.to_lowercase().contains("success"))
            || self
                .shell(serial, &["pm", "clear", &entry.package_name])
                .is_ok_and(|o| o.to_lowercase().contains("success"));
        let suspended = self
            .shell(
                serial,
                &["pm", "suspend", "--user", "0", &entry.package_name],
            )
            .is_ok_and(|o| pm_suspend_succeeded(&o));

        if bg_restricted || cleared || suspended || (stopped && bucket_ok) {
            let mut applied = Vec::new();
            if stopped {
                applied.push("force-stop");
            } else if killed {
                applied.push("kill");
            }
            if bg_restricted {
                applied.push("background/wakelock ignore");
            }
            if cleared {
                applied.push("clear data");
            }
            if bucket_ok {
                applied.push(bucket_label);
            }
            if suspended {
                applied.push("suspended");
            }
            return ActionResultRecord {
                package_name: entry.package_name.clone(),
                label,
                action: DebloatAction::Disable,
                success: true,
                raw_output: format!(
                    "Dikunci OEM ({original_err}) -> otomatis Soft-Freeze berhasil ({})",
                    applied.join(" + ")
                ),
                is_system: entry.is_system,
                restored: false,
                backup_apk_dir,
                size_bytes: entry.apk_size_bytes,
            };
        }

        let tail = if disable_err_detail.is_empty() {
            "fallback Soft-Freeze juga ditolak ROM".to_string()
        } else {
            format!("fallback disable-user gagal: {disable_err_detail}")
        };
        ActionResultRecord {
            package_name: entry.package_name.clone(),
            label,
            action: original_action,
            success: false,
            raw_output: format!("{original_err} | {tail}"),
            is_system: entry.is_system,
            restored: false,
            backup_apk_dir,
            size_bytes: entry.apk_size_bytes,
        }
    }

    fn enrich_apk_sizes(&self, serial: &str, map: &mut BTreeMap<String, PackageEntry>) {
        // 1) For /data/app/ apps (3rd-party & updated system apps), query total dir footprint via `du -sk`
        //    so split APKs + native .so libs are accurately counted.
        let mut dir_to_pkg: HashMap<String, String> = HashMap::new();
        let mut data_dirs: Vec<String> = Vec::new();
        let mut sys_path_to_pkg: HashMap<String, String> = HashMap::new();
        let mut sys_paths: Vec<String> = Vec::new();

        for (pkg, entry) in map.iter() {
            if !entry.is_installed_u0 || entry.is_overlay_or_apex() {
                continue;
            }
            if !is_safe_shell_path(&entry.apk_path) {
                continue;
            }
            if entry.apk_path.starts_with("/data/app/") {
                if let Some(parent) = Path::new(&entry.apk_path).parent().and_then(|p| p.to_str())
                    && is_safe_shell_path(parent)
                {
                    let parent_s = parent.to_string();
                    dir_to_pkg.insert(parent_s.clone(), pkg.clone());
                    data_dirs.push(parent_s);
                }
            } else if entry.apk_path.ends_with(".apk") {
                sys_path_to_pkg.insert(entry.apk_path.clone(), pkg.clone());
                sys_paths.push(entry.apk_path.clone());
            }
        }

        for chunk in data_dirs.chunks(75) {
            let mut args: Vec<&str> = Vec::with_capacity(chunk.len() + 2);
            args.push("du");
            args.push("-sk");
            for d in chunk {
                args.push(d.as_str());
            }
            let out = self.shell_lossy(serial, &args);
            for (dir, bytes) in parse_du_sk_output(&out) {
                if let Some(pkg) = dir_to_pkg.get(&dir)
                    && let Some(entry) = map.get_mut(pkg)
                {
                    entry.apk_size_bytes = bytes;
                }
            }
        }

        for chunk in sys_paths.chunks(75) {
            let mut args: Vec<&str> = Vec::with_capacity(chunk.len() + 3);
            args.push("stat");
            args.push("-c");
            args.push("%s %n");
            for p in chunk {
                args.push(p.as_str());
            }
            let out = self.shell_lossy(serial, &args);
            for (path, bytes) in parse_stat_bytes_output(&out) {
                if let Some(pkg) = sys_path_to_pkg.get(&path)
                    && let Some(entry) = map.get_mut(pkg)
                    && entry.apk_size_bytes == 0
                {
                    entry.apk_size_bytes = bytes;
                }
            }
        }
    }

    /// Restores system packages via `install-existing`, OR 3rd-party packages via backed-up `.apk`s!
    pub fn restore_record(
        &self,
        serial: &str,
        rec: &ActionResultRecord,
        dry_run: bool,
    ) -> ActionResultRecord {
        // Soft-Freeze restore: lift appops/standby/suspend without forcing `pm enable`
        // (OEM-protected `non-disable` packages were never disabled by ColkeApp and may
        // be factory-disabled by carrier/region policy such as Motorola EnableDisableApps).
        if rec.raw_output.contains("Soft-Freeze") {
            if dry_run {
                return ActionResultRecord {
                    package_name: rec.package_name.clone(),
                    label: rec.label.clone(),
                    action: DebloatAction::Enable,
                    success: true,
                    raw_output: "[DRY RUN] Lift Soft-Freeze (pm unsuspend + appops default + standby active)"
                        .to_string(),
                    is_system: rec.is_system,
                    restored: true,
                    backup_apk_dir: rec.backup_apk_dir.clone(),
                    size_bytes: rec.size_bytes,
                };
            }
            let lifted = self.lift_soft_freeze(serial, &rec.package_name);
            return ActionResultRecord {
                package_name: rec.package_name.clone(),
                label: rec.label.clone(),
                action: DebloatAction::Enable,
                success: lifted,
                raw_output: if lifted {
                    "Soft-Freeze dicabut (unsuspend + appops default + standby active)".to_string()
                } else {
                    "Gagal mencabut Soft-Freeze pada perangkat".to_string()
                },
                is_system: rec.is_system,
                restored: lifted,
                backup_apk_dir: rec.backup_apk_dir.clone(),
                size_bytes: rec.size_bytes,
            };
        }

        // If an uninstall was previously rejected by OEM/Device Admin (e.g. PayJoy / Knox),
        // the package is still installed for User 0 — treat restore as already intact instead of failing.
        if !dry_run
            && rec.action == DebloatAction::UninstallUser0
            && self.is_package_installed_u0(serial, &rec.package_name)
        {
            return ActionResultRecord {
                package_name: rec.package_name.clone(),
                label: rec.label.clone(),
                action: DebloatAction::RestoreExisting,
                success: true,
                raw_output: "Paket sudah terpasang & aktif di perangkat (User 0)".to_string(),
                is_system: rec.is_system,
                restored: true,
                backup_apk_dir: rec.backup_apk_dir.clone(),
                size_bytes: rec.size_bytes,
            };
        }

        // 3rd-party restore from backed-up APK directory
        if !rec.is_system
            && rec.action == DebloatAction::UninstallUser0
            && let Some(dir_str) = &rec.backup_apk_dir
        {
            let dir = Path::new(dir_str);
            let apks = collect_apk_files(dir);
            if !apks.is_empty() {
                if dry_run {
                    return ActionResultRecord {
                        package_name: rec.package_name.clone(),
                        label: rec.label.clone(),
                        action: DebloatAction::RestoreExisting,
                        success: true,
                        raw_output: format!(
                            "[DRY RUN] adb install ({} APK dari backup)",
                            apks.len()
                        ),
                        is_system: false,
                        restored: true,
                        backup_apk_dir: rec.backup_apk_dir.clone(),
                        size_bytes: rec.size_bytes,
                    };
                }

                let mut args: Vec<String> = vec!["-s".into(), serial.into()];
                if apks.len() == 1 {
                    args.push("install".into());
                    args.push("-r".into());
                    args.push(apks[0].clone());
                } else {
                    args.push("install-multiple".into());
                    args.push("-r".into());
                    args.extend(apks);
                }
                let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                let install_res = self.run(&arg_refs);
                match install_res {
                    Ok(out) if out.to_lowercase().contains("success") => {
                        return ActionResultRecord {
                            package_name: rec.package_name.clone(),
                            label: rec.label.clone(),
                            action: DebloatAction::RestoreExisting,
                            success: true,
                            raw_output: out.trim().to_string(),
                            is_system: false,
                            restored: true,
                            backup_apk_dir: rec.backup_apk_dir.clone(),
                            size_bytes: rec.size_bytes,
                        };
                    }
                    Ok(out) => {
                        // Fall back to `install-existing` if the package is actually an updated system
                        // app (e.g. MIUI `com.mi.globalminusscreen`) whose APK sideload was blocked!
                        if let Some(sys_ok) = self.try_restore_existing_fallback(serial, rec) {
                            return sys_ok;
                        }
                        let raw = format_restore_install_error(out.trim());
                        return ActionResultRecord {
                            package_name: rec.package_name.clone(),
                            label: rec.label.clone(),
                            action: DebloatAction::RestoreExisting,
                            success: false,
                            raw_output: raw,
                            is_system: false,
                            restored: false,
                            backup_apk_dir: rec.backup_apk_dir.clone(),
                            size_bytes: rec.size_bytes,
                        };
                    }
                    Err(e) => {
                        if let Some(sys_ok) = self.try_restore_existing_fallback(serial, rec) {
                            return sys_ok;
                        }
                        return ActionResultRecord {
                            package_name: rec.package_name.clone(),
                            label: rec.label.clone(),
                            action: DebloatAction::RestoreExisting,
                            success: false,
                            raw_output: format_restore_install_error(&e),
                            is_system: false,
                            restored: false,
                            backup_apk_dir: rec.backup_apk_dir.clone(),
                            size_bytes: rec.size_bytes,
                        };
                    }
                }
            }
        }

        let dummy = PackageEntry {
            package_name: rec.package_name.clone(),
            apk_path: String::new(),
            apk_size_bytes: rec.size_bytes,
            is_system: rec.is_system,
            is_installed_u0: false,
            is_disabled: rec.action == DebloatAction::Disable,
            installer: None,
            first_install_time: None,
            last_used: None,
            launch_count: 0,
            is_game_flag: false,
            known_meta: lookup_package_meta(&rec.package_name),
            auto_flag_reason: None,
        };
        let action = if rec.action == DebloatAction::Disable {
            DebloatAction::Enable
        } else {
            DebloatAction::RestoreExisting
        };
        let mut out = self.execute_package_action(serial, &dummy, action, dry_run, false);
        if !rec.label.is_empty() {
            out.label = rec.label.clone();
        }
        out.backup_apk_dir = rec.backup_apk_dir.clone();
        out
    }

    /// Tries restoring a package via Android's built-in `install-existing` (bypasses MIUI's
    /// "Install via USB" restriction for preloaded/updated system apps like `com.mi.globalminusscreen`).
    fn try_restore_existing_fallback(
        &self,
        serial: &str,
        rec: &ActionResultRecord,
    ) -> Option<ActionResultRecord> {
        let try_cmd = self
            .shell(
                serial,
                &[
                    "cmd",
                    "package",
                    "install-existing",
                    "--user",
                    "0",
                    &rec.package_name,
                ],
            )
            .ok()
            .filter(|o| {
                !pm_output_has_shell_exception(o)
                    && (o.to_lowercase().contains("installed")
                        || o.to_lowercase().contains("success"))
            })
            .or_else(|| {
                self.shell(serial, &["pm", "install-existing", &rec.package_name])
                    .ok()
                    .filter(|o| {
                        !pm_output_has_shell_exception(o)
                            && (o.to_lowercase().contains("installed")
                                || o.to_lowercase().contains("success"))
                    })
            })?;
        let _ = self.shell(serial, &["pm", "enable", "--user", "0", &rec.package_name]);
        Some(ActionResultRecord {
            package_name: rec.package_name.clone(),
            label: rec.label.clone(),
            action: DebloatAction::RestoreExisting,
            success: true,
            raw_output: format!(
                "Dipulihkan otomatis via install-existing (bypass blokir USB install): {}",
                try_cmd.trim()
            ),
            is_system: true,
            restored: true,
            backup_apk_dir: rec.backup_apk_dir.clone(),
            size_bytes: rec.size_bytes,
        })
    }

    // ==================== TOOLS: CACHE, MEMORY & MEDIA CLEANERS ====================

    pub fn get_data_free_kb(&self, serial: &str) -> Option<u64> {
        let out = self.shell(serial, &["df", "-k", "/data"]).ok()?;
        parse_df_avail_kb(&out)
    }

    /// Scans internal storage info + external cache directories (`/sdcard/Android/data/*/cache`,
    /// `.thumbnails`, MIUI debug logs) safely without touching user media or app logins.
    pub fn scan_external_caches(&self, serial: &str) -> Result<CacheScanReport, String> {
        let storage = self
            .shell(serial, &["df", "-h", "/data"])
            .ok()
            .and_then(|s| parse_df_data(&s));

        let cmd = "du -sk /sdcard/DCIM/.thumbnails /sdcard/Pictures/.thumbnails /sdcard/Movies/.thumbnails /sdcard/MIUI/debug_log /sdcard/Android/data/*/cache /sdcard/Android/data/*/files/cache 2>/dev/null || true";
        let out = self.shell_lossy(serial, &[cmd]);
        let mut entries: Vec<CacheEntry> = parse_du_sk_output(&out)
            .into_iter()
            .filter(|(p, bytes)| *bytes >= 16 * 1024 && is_safe_cache_delete_path(p))
            .map(|(path, size_bytes)| {
                let (label, category) = classify_cache_path(&path);
                CacheEntry {
                    path,
                    label,
                    category,
                    size_bytes,
                }
            })
            .collect();
        entries.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
        let total_external_bytes: u64 = entries.iter().map(|e| e.size_bytes).sum();

        Ok(CacheScanReport {
            storage,
            external_caches: entries,
            total_external_bytes,
            scanned_at: Local::now().format("%H:%M:%S").to_string(),
        })
    }

    /// Runs official Android `pm trim-caches 999G` to safely purge internal app caches across the phone.
    /// Returns `(estimated_bytes_freed, raw_output)`.
    pub fn trim_system_caches(&self, serial: &str, dry_run: bool) -> Result<(u64, String), String> {
        if dry_run {
            return Ok((
                0,
                "[DRY RUN] adb shell pm trim-caches 999G (aman, tanpa menghapus login/data)".into(),
            ));
        }
        let before_kb = self.get_data_free_kb(serial).unwrap_or(0);
        let out = self
            .shell(serial, &["pm", "trim-caches", "999G"])
            .or_else(|_| self.shell(serial, &["pm", "trim-caches", "128G"]))?;
        let after_kb = self.get_data_free_kb(serial).unwrap_or(before_kb);
        let freed_bytes = after_kb.saturating_sub(before_kb).saturating_mul(1024);
        let msg = if out.trim().is_empty() {
            "pm trim-caches selesai".to_string()
        } else {
            out.trim().to_string()
        };
        Ok((freed_bytes, msg))
    }

    /// Safely deletes selected external cache folders (strictly verified by `is_safe_cache_delete_path`).
    pub fn clean_external_cache_paths(
        &self,
        serial: &str,
        targets: &[(String, u64)],
        dry_run: bool,
    ) -> Result<(usize, u64), String> {
        let mut cleaned = 0usize;
        let mut bytes_total = 0u64;
        for (path, sz) in targets {
            if !is_safe_cache_delete_path(path) {
                continue;
            }
            if dry_run {
                cleaned += 1;
                bytes_total = bytes_total.saturating_add(*sz);
                continue;
            }
            let quoted = shell_single_quote(path);
            let cmd = format!("rm -rf -- {quoted}/* {quoted}/.* 2>/dev/null; true");
            let _ = self.shell_lossy(serial, &[&cmd]);
            cleaned += 1;
            bytes_total = bytes_total.saturating_add(*sz);
        }
        Ok((cleaned, bytes_total))
    }

    /// Reads `/proc/meminfo` and top RAM-consuming processes (`ps -A -o PID,RSS,NAME`).
    pub fn scan_memory(
        &self,
        serial: &str,
        known_packages: &[PackageEntry],
    ) -> Result<MemoryScanReport, String> {
        let mem_raw = self.shell(serial, &["cat", "/proc/meminfo"])?;
        let ram = parse_proc_meminfo(&mem_raw);

        let ps_raw = self.shell_lossy(serial, &["ps -A -o PID,RSS,NAME 2>/dev/null || ps"]);
        let processes = parse_ps_memory_processes(&ps_raw, known_packages);

        Ok(MemoryScanReport {
            ram,
            processes,
            scanned_at: Local::now().format("%H:%M:%S").to_string(),
        })
    }

    /// Runs `am kill-all` to safely release cached background RAM and measures before/after `/proc/meminfo`.
    pub fn optimize_memory_kill_all(
        &self,
        serial: &str,
        dry_run: bool,
    ) -> Result<(RamInfo, RamInfo, String), String> {
        let before = self
            .shell(serial, &["cat", "/proc/meminfo"])
            .map(|s| parse_proc_meminfo(&s))
            .unwrap_or_default();
        if dry_run {
            return Ok((
                before.clone(),
                before,
                "[DRY RUN] adb shell am kill-all".into(),
            ));
        }
        let kill_res = self.shell(serial, &["am", "kill-all"]);
        let mut msg = match kill_res {
            Ok(ref out) if !pm_output_has_shell_exception(out) => {
                if out.trim().is_empty() {
                    "Background processes dibersihkan (am kill-all)".to_string()
                } else {
                    out.trim().to_string()
                }
            }
            Ok(_) | Err(_) => {
                // MIUI 12.5 / Android 11 OEM bug: `am kill-all` throws NullPointerException inside
                // `ActivityManagerServiceInjector.modifyLowMemReportParameter`. Fall back safely!
                let _ = self.shell_lossy(
                    serial,
                    &[
                        "for p in $(pm list packages -3 2>/dev/null | cut -d: -f2 | head -n 40); do am kill \"$p\" >/dev/null 2>&1; done; am send-trim-memory --user 0 com.android.systemui MODERATE >/dev/null 2>&1; true",
                    ],
                );
                "Background processes dibersihkan (mode aman fallback OEM)".to_string()
            }
        };
        std::thread::sleep(std::time::Duration::from_millis(450));
        let after = self
            .shell(serial, &["cat", "/proc/meminfo"])
            .map(|s| parse_proc_meminfo(&s))
            .unwrap_or_else(|_| before.clone());
        if msg.is_empty() {
            msg = "Background processes dibersihkan".to_string();
        }
        Ok((before, after, msg))
    }

    /// Force-stops selected non-critical apps (`am force-stop <pkg>`) and measures RAM reclaimed.
    pub fn force_stop_packages(
        &self,
        serial: &str,
        packages: &[String],
        dry_run: bool,
    ) -> Result<(usize, RamInfo, RamInfo), String> {
        let before = self
            .shell(serial, &["cat", "/proc/meminfo"])
            .map(|s| parse_proc_meminfo(&s))
            .unwrap_or_default();
        let mut stopped = 0usize;
        for pkg in packages {
            if is_protected_memory_process(pkg) {
                continue;
            }
            if !dry_run {
                let _ = self.shell(serial, &["am", "force-stop", pkg]);
            }
            stopped += 1;
        }
        if !dry_run && stopped > 0 {
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        let after = if dry_run {
            before.clone()
        } else {
            self.shell(serial, &["cat", "/proc/meminfo"])
                .map(|s| parse_proc_meminfo(&s))
                .unwrap_or_else(|_| before.clone())
        };
        Ok((stopped, before, after))
    }

    /// Scans user photos, images, and videos across `/sdcard` media directories with size,
    /// last access timestamp (`atime`), and last modified timestamp (`mtime`).
    pub fn scan_large_media(
        &self,
        serial: &str,
        min_size_kb: u64,
    ) -> Result<Vec<MediaFileEntry>, String> {
        let size_arg = format!("+{}k", min_size_kb.max(100));
        let cmd = format!(
            "for d in /sdcard/DCIM /sdcard/Pictures /sdcard/Movies /sdcard/Download /sdcard/Android/media /sdcard/WhatsApp /sdcard/Telegram /sdcard/Documents /sdcard/ScreenRecorder /sdcard/MIUI/Gallery; do \
             [ -d \"$d\" ] && find \"$d\" -maxdepth 6 -type f ! -path '*/.thumbnails/*' ! -name '.trashed-*' \
             \\( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' -o -iname '*.webp' -o -iname '*.heic' -o -iname '*.heif' -o -iname '*.gif' \
             -o -iname '*.mp4' -o -iname '*.mkv' -o -iname '*.mov' -o -iname '*.avi' -o -iname '*.3gp' -o -iname '*.webm' -o -iname '*.m4v' \\) \
             -size {size_arg} -exec stat -c '%s|%X|%Y|%n' {{}} + 2>/dev/null; \
             done; true"
        );
        let out = self.shell_lossy(serial, &[&cmd]);
        let mut list = parse_media_stat_output(&out);
        list.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
        Ok(list)
    }

    /// Pulls a single media file into temp preview directory so the user can inspect it before deleting.
    pub fn pull_media_for_preview(
        &self,
        serial: &str,
        remote_path: &str,
    ) -> Result<PathBuf, String> {
        if !is_safe_media_path(remote_path) {
            return Err("Path media tidak valid.".into());
        }
        let dir = media_preview_dir().join(serial.replace(':', "_"));
        fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder preview: {e}"))?;
        let fname = Path::new(remote_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("preview_media");
        let dest = dir.join(fname);
        let dest_str = dest.to_string_lossy().to_string();
        self.run(&["-s", serial, "pull", remote_path, &dest_str])?;
        Ok(dest)
    }

    /// Optionally backs up selected media files to PC (`media_backups/<serial>/...`) and/or deletes
    /// them from the device, then triggers Android MediaStore refresh.
    pub fn process_media_files(
        &self,
        serial: &str,
        files: &[MediaFileEntry],
        backup_to_pc: bool,
        delete_from_phone: bool,
        dry_run: bool,
    ) -> Result<MediaCleanResult, String> {
        let mut backed_up_count = 0usize;
        let mut deleted_count = 0usize;
        let mut failed_count = 0usize;
        let mut bytes_reclaimed = 0u64;

        let backup_root = if backup_to_pc {
            let root = media_backups_dir()
                .join(serial.replace(':', "_"))
                .join(Local::now().format("%Y%m%d_%H%M%S").to_string());
            if !dry_run {
                fs::create_dir_all(&root)
                    .map_err(|e| format!("Gagal membuat folder backup media: {e}"))?;
            }
            Some(root)
        } else {
            None
        };

        for item in files {
            if !is_safe_media_path(&item.path) {
                failed_count += 1;
                continue;
            }

            // 1) Optional backup to PC BEFORE deleting
            if let Some(ref root) = backup_root {
                if dry_run {
                    backed_up_count += 1;
                } else {
                    let rel = item
                        .path
                        .trim_start_matches("/sdcard/")
                        .trim_start_matches("/storage/emulated/0/");
                    let safe_rel = rel.replace("..", "_");
                    let local_dest = root.join(safe_rel);
                    if let Some(parent) = local_dest.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let local_str = local_dest.to_string_lossy().to_string();
                    match self.run(&["-s", serial, "pull", &item.path, &local_str]) {
                        Ok(_) => backed_up_count += 1,
                        Err(_) => {
                            failed_count += 1;
                            // Safety: abort deleting this file if backup was requested and failed!
                            continue;
                        }
                    }
                }
            }

            // 2) Delete from Android storage if requested
            if delete_from_phone {
                if dry_run {
                    deleted_count += 1;
                    bytes_reclaimed = bytes_reclaimed.saturating_add(item.size_bytes);
                } else {
                    let quoted = shell_single_quote(&item.path);
                    let rm_cmd = format!("rm -f -- {quoted}");
                    match self.shell(serial, &[&rm_cmd]) {
                        Ok(_) => {
                            deleted_count += 1;
                            bytes_reclaimed = bytes_reclaimed.saturating_add(item.size_bytes);
                        }
                        Err(_) => failed_count += 1,
                    }
                }
            } else if backup_to_pc {
                bytes_reclaimed = bytes_reclaimed.saturating_add(item.size_bytes);
            }
        }

        // 3) Refresh Android MediaStore so Gallery immediately removes deleted thumbnails
        if delete_from_phone && !dry_run && deleted_count > 0 {
            let _ = self.shell_lossy(
                serial,
                &["content call --uri content://media --method scan_volume --arg external_primary 2>/dev/null || true"],
            );
        }

        Ok(MediaCleanResult {
            backed_up_count,
            deleted_count,
            failed_count,
            bytes_reclaimed,
            backup_root_dir: backup_root.map(|p| p.to_string_lossy().to_string()),
            dry_run,
        })
    }
}

pub fn collect_apk_files(dir: &Path) -> Vec<String> {
    let mut apks = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("apk") {
                apks.push(p.to_string_lossy().to_string());
            }
        }
    }
    apks.sort();
    apks
}

/// Cross-platform ADB binary discovery (ColkeApp managed > portable beside exe > SDK > PATH).
pub fn find_adb_binary() -> Option<String> {
    let managed = managed_adb_path();
    if managed.is_file() {
        return Some(managed.to_string_lossy().to_string());
    }

    let bin_name = if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    };

    let mut candidates = Vec::new();
    // Portable bundle support: check beside the running executable first.
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join(bin_name).to_string_lossy().to_string());
        candidates.push(
            exe_dir
                .join("platform-tools")
                .join(bin_name)
                .to_string_lossy()
                .to_string(),
        );
    }

    if let Some(home) = dirs::home_dir() {
        #[cfg(target_os = "macos")]
        {
            candidates.push(
                home.join("Library/Android/sdk/platform-tools/adb")
                    .to_string_lossy()
                    .to_string(),
            );
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(local_app) = dirs::data_local_dir() {
                candidates.push(
                    local_app
                        .join("Android\\Sdk\\platform-tools\\adb.exe")
                        .to_string_lossy()
                        .to_string(),
                );
            }
            candidates.push(
                home.join("AppData\\Local\\Android\\Sdk\\platform-tools\\adb.exe")
                    .to_string_lossy()
                    .to_string(),
            );
            candidates.push(
                home.join("scoop\\shims\\adb.exe")
                    .to_string_lossy()
                    .to_string(),
            );
        }
        #[cfg(target_os = "linux")]
        {
            candidates.push(
                home.join("Android/Sdk/platform-tools/adb")
                    .to_string_lossy()
                    .to_string(),
            );
        }
    }

    #[cfg(target_os = "windows")]
    candidates.extend([
        "C:\\platform-tools\\adb.exe".to_string(),
        "C:\\ProgramData\\chocolatey\\bin\\adb.exe".to_string(),
    ]);

    #[cfg(target_os = "macos")]
    candidates.extend([
        "/opt/homebrew/bin/adb".to_string(),
        "/usr/local/bin/adb".to_string(),
        "/opt/homebrew/Caskroom/android-platform-tools/latest/platform-tools/adb".to_string(),
    ]);

    #[cfg(target_os = "linux")]
    candidates.extend(["/usr/bin/adb".to_string(), "/usr/local/bin/adb".to_string()]);

    for path in candidates {
        if Path::new(&path).is_file() {
            return Some(path);
        }
    }

    let lookup_cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    if let Ok(output) = background_command(lookup_cmd).arg("adb").output()
        && output.status.success()
        && let Some(first) = String::from_utf8_lossy(&output.stdout).lines().next()
    {
        let p = first.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    None
}

/// Opens a file with the OS default viewer (Preview/QuickTime on macOS, default app on Win/Linux).
pub fn open_file_default(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = background_command("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

/// Opens a file or folder in Finder (macOS), Explorer (Windows), or File Manager (Linux).
pub fn reveal_in_file_manager(path: &Path, is_file: bool) {
    #[cfg(target_os = "macos")]
    {
        if is_file {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        } else {
            let _ = Command::new("open").arg(path).spawn();
        }
    }
    #[cfg(target_os = "windows")]
    {
        if is_file {
            let _ = Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        } else {
            let _ = Command::new("explorer").arg(path).spawn();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let target = if is_file {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

pub fn parse_adb_devices(output: &str) -> Vec<AdbDeviceSummary> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("List of devices") || trimmed.starts_with('*')
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state_str) = parts.next() else {
            continue;
        };
        let state = match state_str {
            "device" => AdbConnectionState::Device,
            "unauthorized" => AdbConnectionState::Unauthorized,
            "offline" => AdbConnectionState::Offline,
            other => AdbConnectionState::Other(other.to_string()),
        };

        let mut product = None;
        let mut model = None;
        let mut device_codename = None;
        let mut transport_id = None;

        for token in parts {
            if let Some(v) = token.strip_prefix("product:") {
                product = Some(v.to_string());
            } else if let Some(v) = token.strip_prefix("model:") {
                model = Some(v.to_string());
            } else if let Some(v) = token.strip_prefix("device:") {
                device_codename = Some(v.to_string());
            } else if let Some(v) = token.strip_prefix("transport_id:") {
                transport_id = Some(v.to_string());
            }
        }

        devices.push(AdbDeviceSummary {
            serial: serial.to_string(),
            state,
            product,
            model,
            device_codename,
            transport_id,
        });
    }
    devices
}

fn parse_getprop(output: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('[')
            && let Some((key, val_part)) = rest.split_once("]: [")
            && let Some(val) = val_part.strip_suffix(']')
        {
            map.insert(key.to_string(), val.to_string());
        }
    }
    map
}

fn detect_os_flavor(
    props: &HashMap<String, String>,
    brand: &str,
    incremental: &str,
) -> (OsFlavor, String) {
    let brand_l = brand.to_lowercase();
    if let Some(hu_disp) = detect_car_head_unit(props, brand, incremental) {
        return (OsFlavor::CarHeadUnit, hu_disp);
    }
    if let Some(mi_os) = props.get("ro.mi.os.version.name")
        && !mi_os.is_empty()
    {
        return (
            OsFlavor::HyperOS,
            format!("HyperOS {mi_os} ({incremental})"),
        );
    }
    if incremental.starts_with("OS")
        && (brand_l.contains("xiaomi") || brand_l.contains("redmi") || brand_l.contains("poco"))
    {
        return (OsFlavor::HyperOS, format!("HyperOS ({incremental})"));
    }
    if let Some(miui) = props.get("ro.miui.ui.version.name")
        && !miui.is_empty()
    {
        return (
            OsFlavor::Miui,
            format!("MIUI {} ({incremental})", format_miui_version(miui)),
        );
    }
    if let Some(oneui) = props.get("ro.build.version.oneui")
        && !oneui.is_empty()
    {
        return (
            OsFlavor::OneUi,
            format!("Samsung One UI {}", format_oneui_version(oneui)),
        );
    }
    if brand_l.contains("samsung") {
        return (OsFlavor::OneUi, format!("Samsung One UI ({incremental})"));
    }
    if brand_l.contains("infinix") || brand_l.contains("tecno") || brand_l.contains("itel") {
        let os = props
            .get("ro.os_product.version")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| incremental.to_string());
        return (OsFlavor::Transsion, format!("Transsion XOS/HiOS ({os})"));
    }
    if brand_l.contains("oppo") || brand_l.contains("realme") || brand_l.contains("oneplus") {
        let rom = first_nonempty_prop(
            props,
            &[
                "ro.build.version.realmeui",
                "ro.build.version.oplusrom",
                "ro.build.version.opporom",
                "ro.oxygen.version",
                "ro.rom.version",
            ],
        );
        let label = if brand_l.contains("realme") {
            "Realme UI"
        } else if brand_l.contains("oneplus") {
            "OxygenOS"
        } else {
            "ColorOS"
        };
        let disp = match rom {
            Some(v) => format!("{label} {v}"),
            None => format!("{label} ({incremental})"),
        };
        return (OsFlavor::ColorOs, disp);
    }
    if brand_l.contains("vivo") || brand_l.contains("iqoo") {
        let rom = first_nonempty_prop(
            props,
            &[
                "ro.vivo.os.build.display.id",
                "ro.iqoo.os.build.display.id",
                "ro.vivo.os.version",
            ],
        );
        let disp = match rom {
            Some(v)
                if v.to_lowercase().contains("funtouch") || v.to_lowercase().contains("origin") =>
            {
                v.to_string()
            }
            Some(v) => format!("Vivo Funtouch OS {v}"),
            None => format!("Vivo Funtouch OS ({incremental})"),
        };
        return (OsFlavor::FuntouchOs, disp);
    }
    if brand_l.contains("motorola") || brand_l.contains("moto") {
        let sdk: u32 = props
            .get("ro.build.version.sdk")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let ui_name = if sdk >= 34 {
            "Motorola Hello UI"
        } else {
            "Motorola MyUX"
        };
        return (OsFlavor::Motorola, format!("{ui_name} ({incremental})"));
    }
    if brand_l.contains("nothing") {
        return (OsFlavor::Nothing, format!("Nothing OS ({incremental})"));
    }
    if brand_l.contains("google") {
        return (
            OsFlavor::StockAndroid,
            format!("Pixel / Stock ({incremental})"),
        );
    }
    (OsFlavor::Other, format!("{brand} ({incremental})"))
}

/// Detects Android Car Head Units (Pioneer Android HU, FYT/SYU, Topway TS10/TS18,
/// UIS7862/UIS8581, XYAuto, Teyes, Junsun, Mekede, Nakamichi, Orca, Sansui, Mirai,
/// Asuka, DHD, Atoto, Joying, or `ro.build.characteristics=automotive`).
fn detect_car_head_unit(
    props: &HashMap<String, String>,
    brand: &str,
    incremental: &str,
) -> Option<String> {
    let characteristics = props
        .get("ro.build.characteristics")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let model = props
        .get("ro.product.model")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let manufacturer = props
        .get("ro.product.manufacturer")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let device = props
        .get("ro.product.device")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let display = props
        .get("ro.build.display.id")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let platform = props
        .get("ro.board.platform")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let fyt_ver = props
        .get("ro.build.fytmanufacturer")
        .or_else(|| props.get("sys.fyt.systemobd"))
        .or_else(|| props.get("ro.fyt.uiid"))
        .or_else(|| props.get("ro.syu.ver"));
    let topway_ver = props
        .get("ro.topway.version")
        .or_else(|| props.get("persist.ts.version"))
        .or_else(|| props.get("ro.ts.version"));

    let hay = format!(
        "{} {manufacturer} {model} {device} {display} {platform}",
        brand.to_lowercase()
    );

    let hu_brands = [
        "pioneer",
        "teyes",
        "junsun",
        "mekede",
        "navifly",
        "joying",
        "dasaita",
        "atoto",
        "eonon",
        "xtrons",
        "nakamichi",
        "orca",
        "sansui",
        "mirai",
        "asuka",
        "skeleton",
        "klyde",
        "ownice",
        "hizpo",
        "podofo",
        "idoking",
        "xyauto",
        "topway",
        "headunit",
        "carplay",
        "8227l",
        "ac8257",
        "ac8259",
        "uis7862",
        "uis8581",
        "ts10",
        "ts18",
    ];
    let has_hu_marker = characteristics.contains("automotive")
        || fyt_ver.is_some()
        || topway_ver.is_some()
        || hu_brands.iter().any(|k| hay.contains(k))
        || (hay.contains("fyt")
            && (hay.contains("ums512") || hay.contains("car") || hay.contains("sp9863")))
        || (hay.contains("dhd")
            && (hay.contains("car") || hay.contains("auto") || hay.contains("ac82")));

    if !has_hu_marker {
        return None;
    }

    let and_ver = props
        .get("ro.build.version.release")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Android");

    let tag = if hay.contains("pioneer") {
        "Pioneer Car Head Unit"
    } else if fyt_ver.is_some() || hay.contains("fyt") || hay.contains("uis7862") {
        "FYT / UIS Car Head Unit"
    } else if topway_ver.is_some()
        || hay.contains("ts10")
        || hay.contains("ts18")
        || hay.contains("topway")
    {
        "Topway TS Car Head Unit"
    } else if hay.contains("xyauto") || hay.contains("8227l") || hay.contains("ac825") {
        "XYAuto / AC82xx Car Head Unit"
    } else if !brand.trim().is_empty()
        && !brand.eq_ignore_ascii_case("alps")
        && !brand.eq_ignore_ascii_case("sprd")
    {
        return Some(format!("{brand} Car Head Unit (Android {and_ver})"));
    } else {
        "Android Car Head Unit"
    };

    let suffix = if incremental.is_empty() {
        format!("Android {and_ver}")
    } else {
        format!("Android {and_ver} · {incremental}")
    };
    Some(format!("{tag} ({suffix})"))
}

/// Parses `adb shell wm size` output (e.g. `Physical size: 1600x2560`, preferring `Override size:` if set).
pub fn parse_wm_size(raw: &str) -> Option<(u32, u32)> {
    let mut physical = None;
    let mut override_sz = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some((_, rhs)) = trimmed.split_once(':') else {
            continue;
        };
        let mut parts = rhs.trim().split(['x', 'X']);
        let (Some(w_s), Some(h_s)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(w), Ok(h)) = (w_s.trim().parse::<u32>(), h_s.trim().parse::<u32>())
            && w >= 200
            && h >= 200
        {
            if trimmed.to_lowercase().contains("override") {
                override_sz = Some((w, h));
            } else if physical.is_none() {
                physical = Some((w, h));
            }
        }
    }
    override_sz.or(physical)
}

fn has_word_token(hay: &str, token: &str) -> bool {
    hay.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

/// Classifies the connected Android hardware into `Phone`, `Tablet`, `Stb`, or `CarHeadUnit`
/// using build characteristics, SoC/platform hints, model/codename heuristics, and display `sw600dp`.
pub fn detect_device_form_factor(
    props: &HashMap<String, String>,
    os_flavor: OsFlavor,
    brand: &str,
    model: &str,
    codename: &str,
    product: &str,
    screen_size: Option<(u32, u32)>,
) -> DeviceFormFactor {
    let characteristics = [
        props
            .get("ro.build.characteristics")
            .map(|s| s.as_str())
            .unwrap_or(""),
        props
            .get("ro.product.characteristics")
            .map(|s| s.as_str())
            .unwrap_or(""),
    ]
    .join(",")
    .to_lowercase();

    // 1. Car Head Unit takes highest priority
    if os_flavor == OsFlavor::CarHeadUnit || characteristics.contains("automotive") {
        return DeviceFormFactor::CarHeadUnit;
    }

    let manufacturer = props
        .get("ro.product.manufacturer")
        .map(|s| s.as_str())
        .unwrap_or("");
    let platform = props
        .get("ro.board.platform")
        .map(|s| s.as_str())
        .unwrap_or("");
    let hardware = props.get("ro.hardware").map(|s| s.as_str()).unwrap_or("");
    let board = props
        .get("ro.product.board")
        .map(|s| s.as_str())
        .unwrap_or("");
    let display_id = props
        .get("ro.build.display.id")
        .map(|s| s.as_str())
        .unwrap_or("");
    let hdmi_type = props
        .get("ro.hdmi.device_type")
        .map(|s| s.trim())
        .unwrap_or("");

    let hay =
        format!("{brand} {manufacturer} {model} {codename} {product} {display_id}").to_lowercase();
    let hw_hay = format!("{platform} {hardware} {board}").to_lowercase();

    // Check explicit tablet markers first so a tablet with an unusual SoC isn't mislabeled as STB.
    let explicit_tablet = characteristics.contains("tablet")
        || [
            "tablet",
            "redmi pad",
            "xiaomi pad",
            "mi pad",
            "poco pad",
            "galaxy tab",
            "lenovo tab",
            "matepad",
            "mediapad",
            "oneplus pad",
            "oppo pad",
            "vivo pad",
            "realme pad",
            "pixel tablet",
            "honor pad",
            "infinix xpad",
            "megapad",
            "2405crp",
            "23043rp",
            "23073rp",
            "tangor",
            "gts7",
            "gts8",
            "gts9",
            "gts10",
            "gta4",
            "gta8",
            "gta9",
        ]
        .iter()
        .any(|k| hay.contains(k))
        || [
            "pad", "tab", "dizi", "ruan", "nabu", "elish", "enuma", "dagu", "pipa", "liuqin",
            "yudi", "sheng", "yunluo", "xun", "flute",
        ]
        .iter()
        .any(|tok| has_word_token(&hay, tok));

    // 2. STB / Android TV Box (before DPI sw600dp check since 1080p TVs often report >= 600dp)
    let is_stb_characteristic = has_word_token(&characteristics, "tv")
        || has_word_token(&characteristics, "stb")
        || characteristics.contains("leanback");
    let is_stb_hdmi = !hdmi_type.is_empty() && !explicit_tablet;
    let is_stb_model = [
        "hg680",
        "b860h",
        "b760h",
        "b866",
        "zxh10",
        "ax512",
        "ax810",
        "mibox",
        "mi box",
        "mi tv",
        "mitv",
        "chromecast",
        "sabrina",
        "boreal",
        "firetv",
        "androidtv",
        "android tv",
        "google tv",
        "tvbox",
        "tv box",
        "set top",
        "indihome",
        "useetv",
        "transvision",
        "mecool",
        "homatics",
        "beelink",
        "ugoos",
        "tanix",
        "vontar",
        "nvidia shield",
    ]
    .iter()
    .any(|k| hay.contains(k))
        || [
            "stb", "x96", "x96max", "x96mini", "tx3", "tx6", "tx9", "h96", "t95", "mxq", "darcy",
            "mdarcy", "foster", "onn", "p212", "p281", "q201", "u211", "franklin",
        ]
        .iter()
        .any(|tok| has_word_token(&hay, tok));
    let is_stb_soc = !explicit_tablet
        && ([
            "amlogic", "meson", "s905", "s912", "s922", "rk3229", "rk3318", "rk3328", "rk3528",
            "h616", "h618", "h313",
        ]
        .iter()
        .any(|k| hw_hay.contains(k))
            || ["gxl", "gxm", "g12a", "g12b", "sm1", "sc2"]
                .iter()
                .any(|tok| has_word_token(&hw_hay, tok)));

    if is_stb_characteristic || is_stb_hdmi || is_stb_model || is_stb_soc {
        return DeviceFormFactor::Stb;
    }

    // 3. Tablet via explicit markers or Android standard smallest-width >= 580dp (sw600dp)
    if explicit_tablet {
        return DeviceFormFactor::Tablet;
    }
    let density: u32 = props
        .get("ro.sf.lcd_density")
        .or_else(|| props.get("qemu.sf.lcd_density"))
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if let Some((w, h)) = screen_size
        && density >= 100
    {
        let smallest_px = w.min(h) as u64;
        let smallest_dp = (smallest_px * 160) / density as u64;
        if smallest_dp >= 580 {
            return DeviceFormFactor::Tablet;
        }
    }

    // 4. Default: Smartphone
    DeviceFormFactor::Phone
}

fn first_nonempty_prop<'a>(props: &'a HashMap<String, String>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| props.get(*k))
        .map(|v| v.trim())
        .find(|v| !v.is_empty())
}

/// Formats Samsung's numeric `ro.build.version.oneui` value (e.g. `60100` -> `6.1`,
/// `60101` -> `6.1.1`, `70000` -> `7.0`) into a clean human-readable label.
pub fn format_oneui_version(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(n) = trimmed.parse::<u32>()
        && n >= 10_000
    {
        let major = n / 10_000;
        let minor = (n % 10_000) / 100;
        let patch = n % 100;
        if patch > 0 {
            return format!("{major}.{minor}.{patch}");
        }
        return format!("{major}.{minor}");
    }
    trimmed.to_string()
}

fn parse_users(output: &str) -> Vec<UserProfileInfo> {
    let mut users = Vec::new();
    for line in output.lines() {
        let t = line.trim();
        if let Some(start) = t.find("UserInfo{")
            && let Some(end) = t[start..].find('}')
        {
            let inner = &t[start + 9..start + end];
            let parts: Vec<&str> = inner.split(':').collect();
            if parts.len() >= 2
                && let Ok(id) = parts[0].parse::<u32>()
            {
                users.push(UserProfileInfo {
                    id,
                    name: parts[1].to_string(),
                    running: t.contains("running"),
                });
            }
        }
    }
    users
}

fn parse_df_avail_kb(output: &str) -> Option<u64> {
    for line in output.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4
            && let Ok(avail) = cols[3].parse::<u64>()
        {
            return Some(avail);
        }
    }
    None
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn is_safe_cache_delete_path(path: &str) -> bool {
    let p = path.trim();
    if p.contains("..") || p.contains('\n') || p.contains('\r') {
        return false;
    }
    let valid_prefix = p.starts_with("/sdcard/") || p.starts_with("/storage/emulated/0/");
    let valid_suffix =
        p.ends_with("/cache") || p.ends_with("/.thumbnails") || p.ends_with("/MIUI/debug_log");
    valid_prefix && valid_suffix
}

pub fn is_safe_media_path(path: &str) -> bool {
    let p = path.trim();
    if p.contains("..") || p.contains('\n') || p.contains('\r') {
        return false;
    }
    (p.starts_with("/sdcard/") || p.starts_with("/storage/emulated/0/"))
        && !p.starts_with("/sdcard/Android/data/")
        && !p.starts_with("/sdcard/Android/obb/")
}

fn classify_cache_path(path: &str) -> (String, String) {
    if path.ends_with("/.thumbnails") {
        let parent = path
            .trim_start_matches("/sdcard/")
            .trim_end_matches("/.thumbnails");
        return (format!("Thumbnails ({parent})"), "Thumbnail Cache".into());
    }
    if path.ends_with("/MIUI/debug_log") {
        return ("MIUI / HyperOS Debug Logs".into(), "System Log".into());
    }
    if let Some(rest) = path.strip_prefix("/sdcard/Android/data/")
        && let Some(pkg) = rest.split('/').next()
    {
        let label = lookup_package_meta(pkg)
            .map(|m| m.label)
            .unwrap_or_else(|| pkg.rsplit('.').next().unwrap_or(pkg).to_string());
        return (format!("{label} ({pkg})"), "App External Cache".into());
    }
    (path.to_string(), "External Cache".into())
}

pub fn parse_proc_meminfo(output: &str) -> RamInfo {
    let mut info = RamInfo::default();
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val_str) = parts.next() else {
            continue;
        };
        let Ok(kb) = val_str.parse::<u64>() else {
            continue;
        };
        match key {
            "MemTotal:" => info.total_kb = kb,
            "MemFree:" => info.free_kb = kb,
            "MemAvailable:" => info.available_kb = kb,
            "Cached:" => info.cached_kb = kb,
            "SwapTotal:" => info.swap_total_kb = kb,
            "SwapFree:" => info.swap_free_kb = kb,
            _ => {}
        }
    }
    if info.available_kb == 0 && info.free_kb > 0 {
        info.available_kb = info.free_kb.saturating_add(info.cached_kb);
    }
    info
}

pub fn is_protected_memory_process(pkg: &str) -> bool {
    if !pkg.contains('.') {
        return true; // native/kernel daemons like system_server, surfaceflinger, adbd
    }
    if let Some(meta) = lookup_package_meta(pkg)
        && meta.safety.is_blocked()
    {
        return true;
    }
    matches!(
        pkg,
        "com.android.systemui"
            | "com.android.phone"
            | "com.android.settings"
            | "com.android.launcher3"
            | "com.google.android.gms"
            | "com.google.android.gsf"
            | "com.google.android.inputmethod.latin"
            | "com.miui.home"
            | "com.miui.securitycenter"
            | "com.xiaomi.finddevice"
            | "com.sec.android.app.launcher"
            | "com.oppo.launcher"
            | "com.bbk.launcher2"
            | "com.transsion.XOSLauncher"
            | "com.transsion.hilauncher"
    ) || pkg.starts_with("android.")
        || pkg.starts_with("com.android.providers.")
        || pkg.starts_with("com.qualcomm.")
        || pkg.starts_with("com.mediatek.")
        || pkg.starts_with("vendor.")
}

pub fn parse_ps_memory_processes(
    output: &str,
    known_packages: &[PackageEntry],
) -> Vec<RunningProcessInfo> {
    let pkg_lookup: HashMap<&str, &PackageEntry> = known_packages
        .iter()
        .map(|p| (p.package_name.as_str(), p))
        .collect();

    let mut agg: HashMap<String, (u64, usize)> = HashMap::new();
    for line in output.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        // Skip header (`PID RSS NAME`)
        let Ok(_pid) = cols[0].parse::<u32>() else {
            continue;
        };
        let Ok(rss_kb) = cols[1].parse::<u64>() else {
            continue;
        };
        if rss_kb < 4096 {
            continue; // ignore tiny < 4 MB daemons
        }
        let raw_name = cols[2].trim();
        if raw_name.starts_with('[') || raw_name.is_empty() {
            continue;
        }
        let base_pkg = raw_name.split(':').next().unwrap_or(raw_name).to_string();
        let entry = agg.entry(base_pkg).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(rss_kb);
        entry.1 += 1;
    }

    let mut list: Vec<RunningProcessInfo> = agg
        .into_iter()
        .map(|(pkg, (rss_kb, process_count))| {
            let entry_opt = pkg_lookup.get(pkg.as_str()).copied();
            let is_third_party = entry_opt.map(|e| !e.is_system).unwrap_or(false);
            let label = entry_opt
                .map(|e| e.display_label())
                .or_else(|| lookup_package_meta(&pkg).map(|m| m.label))
                .unwrap_or_else(|| pkg.rsplit('.').next().unwrap_or(&pkg).to_string());
            let is_system_protected = is_protected_memory_process(&pkg);
            RunningProcessInfo {
                package_name: pkg,
                label,
                rss_kb,
                process_count,
                is_system_protected,
                is_third_party,
            }
        })
        .collect();

    list.sort_by_key(|a| std::cmp::Reverse(a.rss_kb));
    list.truncate(80);
    list
}

pub fn parse_media_stat_output(output: &str) -> Vec<MediaFileEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Format: `size|atime|mtime|path` (splitn(4) preserves any `|` inside filenames!)
        let mut parts = trimmed.splitn(4, '|');
        let (Some(sz_s), Some(at_s), Some(mt_s), Some(path_s)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(size_bytes) = sz_s.trim().parse::<u64>() else {
            continue;
        };
        let last_access_epoch = at_s.trim().parse::<i64>().unwrap_or(0);
        let modified_epoch = mt_s.trim().parse::<i64>().unwrap_or(0);
        let path = path_s.trim().to_string();
        if path.is_empty() || !seen.insert(path.clone()) {
            continue;
        }

        let p = Path::new(&path);
        let file_name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&path)
            .to_string();
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let kind = match ext.as_str() {
            "mp4" | "mkv" | "mov" | "avi" | "3gp" | "webm" | "m4v" => MediaKind::Video,
            "jpg" | "jpeg" | "png" | "webp" | "heic" | "heif" | "gif" => MediaKind::Image,
            _ => continue,
        };
        let folder_display = p
            .parent()
            .and_then(|d| d.to_str())
            .unwrap_or("/sdcard")
            .trim_start_matches("/sdcard/")
            .trim_start_matches("/storage/emulated/0/")
            .to_string();

        results.push(MediaFileEntry {
            path,
            file_name,
            folder_display,
            extension: ext.to_uppercase(),
            kind,
            size_bytes,
            last_access_epoch,
            modified_epoch,
        });
    }
    results
}

fn parse_df_data(output: &str) -> Option<StorageInfo> {
    for line in output.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 5 {
            let pct = cols[4].trim_end_matches('%').parse::<u8>().unwrap_or(0);
            return Some(StorageInfo {
                size: cols[1].to_string(),
                used: cols[2].to_string(),
                available: cols[3].to_string(),
                use_percent: pct,
            });
        }
    }
    None
}

pub fn parse_pm_list_line(line: &str) -> Option<(String, String, Option<String>)> {
    let rest = line.trim().strip_prefix("package:")?;
    let (main_part, installer) = if let Some((left, inst_part)) = rest.split_once("installer=") {
        let inst = inst_part.trim();
        let inst_opt = if inst.is_empty() || inst == "null" {
            None
        } else {
            Some(inst.to_string())
        };
        (left.trim(), inst_opt)
    } else {
        (rest.trim(), None)
    };

    let (apk_path, pkg) = main_part.rsplit_once('=')?;
    if pkg.is_empty() {
        return None;
    }
    Some((apk_path.to_string(), pkg.to_string(), installer))
}

fn enrich_from_dumpsys_packages(dump: &str, map: &mut BTreeMap<String, PackageEntry>) {
    let active_section = dump
        .split("\nHidden system packages:")
        .next()
        .unwrap_or(dump);

    let mut current_pkg: Option<String> = None;
    let mut in_user0 = false;

    for line in active_section.lines() {
        if let Some(rest) = line.strip_prefix("  Package [") {
            if let Some((pkg, _)) = rest.split_once(']') {
                current_pkg = Some(pkg.to_string());
                in_user0 = false;
            }
            continue;
        }
        let Some(pkg) = current_pkg.as_deref() else {
            continue;
        };
        let Some(entry) = map.get_mut(pkg) else {
            continue;
        };

        let trimmed = line.trim();
        if let Some(flags) = trimmed.strip_prefix("flags=[") {
            if flags.contains("IS_GAME") {
                entry.is_game_flag = true;
            }
        } else if let Some(cat) = trimmed.strip_prefix("category=") {
            if cat.trim() == "0" {
                entry.is_game_flag = true;
            }
        } else if let Some(inst) = trimmed.strip_prefix("installerPackageName=") {
            let v = inst.trim();
            if entry.installer.is_none() && !v.is_empty() && v != "null" {
                entry.installer = Some(v.to_string());
            }
        } else if trimmed.starts_with("User 0:") {
            in_user0 = true;
        } else if trimmed.starts_with("User ") {
            in_user0 = false;
        } else if in_user0 && let Some(ts) = trimmed.strip_prefix("firstInstallTime=") {
            entry.first_install_time = Some(ts.trim().to_string());
        }
    }
}

fn enrich_from_usagestats(usage: &str, map: &mut BTreeMap<String, PackageEntry>) {
    let u0 = usage.split("\nuser=999").next().unwrap_or(usage);
    let Some(idx) = u0.find("In-memory yearly stats") else {
        return;
    };
    let section = &u0[idx..];

    for line in section.lines() {
        if let Some(p_idx) = line.find("package=") {
            let rest = &line[p_idx + 8..];
            let pkg = rest.split_whitespace().next().unwrap_or("");
            let Some(entry) = map.get_mut(pkg) else {
                continue;
            };
            if let Some(lc) = extract_attr(line, "appLaunchCount=")
                && let Ok(n) = lc.parse::<u32>()
                && n > entry.launch_count
            {
                entry.launch_count = n;
            }
            if let Some(lt) = extract_quoted_attr(line, "lastTimeUsed=\"")
                && !lt.starts_with("1970")
            {
                let replace = entry
                    .last_used
                    .as_deref()
                    .map(|cur| lt > cur)
                    .unwrap_or(true);
                if replace {
                    entry.last_used = Some(lt.to_string());
                }
            }
        }
    }
}

fn is_safe_shell_path(p: &str) -> bool {
    !p.is_empty()
        && p.starts_with('/')
        && !p.chars().any(|c| {
            c.is_whitespace() || matches!(c, '\'' | '"' | ';' | '|' | '&' | '$' | '`' | '\\')
        })
}

pub fn parse_du_sk_output(output: &str) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        if let (Some(kb_str), Some(path_part)) = (parts.next(), parts.next())
            && let Ok(kb) = kb_str.trim().parse::<u64>()
        {
            let path = path_part.trim();
            if !path.is_empty() {
                map.insert(path.to_string(), kb.saturating_mul(1024));
            }
        }
    }
    map
}

pub fn parse_stat_bytes_output(output: &str) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some((size_str, path_part)) = trimmed.split_once(' ')
            && let Ok(bytes) = size_str.trim().parse::<u64>()
        {
            let path = path_part.trim();
            if !path.is_empty() {
                map.insert(path.to_string(), bytes);
            }
        }
    }
    map
}

fn extract_attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let idx = line.find(key)?;
    line[idx + key.len()..].split_whitespace().next()
}

fn extract_quoted_attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let idx = line.find(key)?;
    let rest = &line[idx + key.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdmPolicyStatus {
    None,
    BlockingUser0(String),
    SecondaryProfileOnly(Vec<String>),
}

fn is_empty_policy_marker(val: &str) -> bool {
    let low = val.trim().to_lowercase();
    low.is_empty()
        || matches!(
            low.as_str(),
            "null" | "none" | "(none)" | "<none>" | "{}" | "n/a" | "not set" | "(not set)" | "0"
        )
}

fn next_indented_admin_component(lines: &[&str], idx: usize) -> Option<String> {
    for next_line in lines.iter().skip(idx + 1).take(4) {
        let indented = next_line.starts_with(' ') || next_line.starts_with('\t');
        if !indented {
            break;
        }
        let next_trim = next_line.trim();
        if next_trim.is_empty() {
            continue;
        }
        if let Some(after) = next_trim.strip_prefix("admin=") {
            if !is_empty_policy_marker(after) {
                return Some(after.trim().to_string());
            }
            return None;
        }
        if next_trim.contains("ComponentInfo{") {
            return Some(next_trim.to_string());
        }
    }
    None
}

/// Parses `dumpsys device_policy` output and distinguishes real User-0
/// Device/Profile Owners from secondary profile owners such as Samsung Secure
/// Folder (User 150), Xiaomi Dual Apps / XSpace (User 999), Work Profiles (User 10+),
/// or empty/null Android 14–16 `Profile Owner (User 0): null` placeholders.
pub fn detect_mdm_policy(dumpsys_output: &str) -> MdmPolicyStatus {
    let lines: Vec<&str> = dumpsys_output.lines().collect();
    let mut secondary_profiles: Vec<String> = Vec::new();

    for (idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();

        // Check active Device Owner (applies device-wide including User 0).
        if let Some(after) = trimmed.strip_prefix("Device Owner:") {
            let val = after.trim();
            if !is_empty_policy_marker(val) {
                return MdmPolicyStatus::BlockingUser0(format!("Device Owner ({val})"));
            }
            if val.is_empty()
                && let Some(admin) = next_indented_admin_component(&lines, idx)
            {
                return MdmPolicyStatus::BlockingUser0(format!("Device Owner ({admin})"));
            }
        }

        // Check Profile Owner (User <N>):
        if let Some(rest) = trimmed.strip_prefix("Profile Owner (")
            && let Some(end_paren) = rest.find(')')
        {
            let inside = rest[..end_paren].trim();
            let after_colon = rest[end_paren + 1..]
                .trim()
                .strip_prefix(':')
                .unwrap_or("")
                .trim();

            // Verify there is an ACTUAL assigned admin (Android 14/15/16 HyperOS/ColorOS
            // often prints `Profile Owner (User 0): null` or an empty header with no `admin=`).
            let active_admin = if !is_empty_policy_marker(after_colon) {
                Some(after_colon.to_string())
            } else if after_colon.is_empty() {
                next_indented_admin_component(&lines, idx)
            } else {
                None
            };

            let Some(admin_desc) = active_admin else {
                continue;
            };

            let user_id = inside
                .split_whitespace()
                .last()
                .and_then(|s| s.parse::<u32>().ok());
            match user_id {
                Some(0) => {
                    return MdmPolicyStatus::BlockingUser0(format!(
                        "Profile Owner (User 0: {admin_desc})"
                    ));
                }
                Some(uid) => {
                    let lookahead = format!(
                        "{} {}",
                        admin_desc,
                        lines
                            .get(idx..std::cmp::min(idx + 4, lines.len()))
                            .map(|s| s.join(" "))
                            .unwrap_or_default()
                    )
                    .to_lowercase();
                    let label = if uid == 150
                        || lookahead.contains("securefolder")
                        || lookahead.contains("knox")
                    {
                        format!("User {uid} / Samsung Secure Folder")
                    } else if uid == 999 || lookahead.contains("xspace") {
                        format!("User {uid} / Dual Apps (XSpace)")
                    } else {
                        format!("User {uid} / Work Profile")
                    };
                    if !secondary_profiles.contains(&label) {
                        secondary_profiles.push(label);
                    }
                }
                None => {
                    return MdmPolicyStatus::BlockingUser0(format!(
                        "Profile Owner ({inside}: {admin_desc})"
                    ));
                }
            }
        }
    }

    if !secondary_profiles.is_empty() {
        MdmPolicyStatus::SecondaryProfileOnly(secondary_profiles)
    } else {
        MdmPolicyStatus::None
    }
}

/// Validates and normalizes an IP:Port Wireless ADB address before invoking `adb pair`/`connect`.
/// Catches common user mistakes such as pasting the 6-digit Pairing Code into the Port field.
pub fn validate_wireless_endpoint(input: &str, allow_default_5555: bool) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Alamat IP:Port belum diisi.".into());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(
            "Alamat IP:Port tidak boleh mengandung spasi (contoh: 192.168.1.25:37891).".into(),
        );
    }
    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        let host = host.trim();
        let port_str = port_str.trim();
        if host.is_empty() {
            return Err("Alamat IP/host sebelum ':' kosong.".into());
        }
        if port_str.is_empty() {
            return Err("Nomor port setelah ':' belum diisi.".into());
        }
        match port_str.parse::<u32>() {
            Ok(p) if (1..=65535).contains(&p) => Ok(format!("{host}:{p}")),
            Ok(p) if port_str.len() == 6 => Err(format!(
                "Port '{p}' tidak valid (maks 65535) — jangan tertukar dengan 6 digit Pairing Code! Masukkan port dari layar HP."
            )),
            Ok(p) => Err(format!("Port '{p}' di luar rentang valid (1–65535).")),
            Err(_) => Err(format!(
                "Port '{port_str}' harus berupa angka (contoh: 192.168.1.25:41283)."
            )),
        }
    } else if allow_default_5555 {
        Ok(format!("{trimmed}:5555"))
    } else {
        Err("Format wajib IP:Port (contoh: 192.168.1.25:37421).".into())
    }
}

/// Validates Android 11–16 6-digit Wireless Debugging pairing codes.
pub fn validate_pairing_code(code: &str) -> Result<String, String> {
    let digits: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_digit()) {
        Ok(digits)
    } else {
        Err(
            "Kode pairing harus tepat 6 digit angka dari menu 'Pair device with pairing code'."
                .into(),
        )
    }
}

/// Extracts the first non-loopback IPv4 address from Android `ip addr show wlan0`,
/// `ip route`, or `getprop dhcp.wlan0.ipaddress` output.
pub fn parse_wlan_ipv4(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // `inet 192.168.1.42/24 brd ...`
        if let Some(rest) = trimmed.strip_prefix("inet ")
            && let Some(cidr) = rest.split_whitespace().next()
        {
            let ip = cidr.split('/').next().unwrap_or("");
            if is_valid_lan_ipv4(ip) {
                return Some(ip.to_string());
            }
        }
        // `192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.42`
        if let Some(pos) = trimmed.find(" src ") {
            let after = &trimmed[pos + 5..];
            if let Some(ip) = after.split_whitespace().next()
                && is_valid_lan_ipv4(ip)
            {
                return Some(ip.to_string());
            }
        }
        // Plain IP from getprop
        if is_valid_lan_ipv4(trimmed) {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn is_valid_lan_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    let nums: Vec<u8> = match parts.iter().map(|p| p.parse::<u8>()).collect() {
        Ok(v) => v,
        Err(_) => return false,
    };
    // Reject 0.x.x.x and 127.x.x.x loopback
    nums[0] != 0 && nums[0] != 127
}

/// Parses `adb mdns services` stdout into structured nearby Wireless Debugging targets.
pub fn parse_mdns_services(output: &str) -> Vec<MdnsAdbService> {
    let mut out = Vec::new();
    let mut seen: HashSet<(String, bool)> = HashSet::new();
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.to_lowercase().starts_with("list of discovered")
            || line.to_lowercase().starts_with("mdns")
        {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let name = parts[0].to_string();
        let service_type = parts[1].to_string();
        let addr = parts[2].to_string();
        if !addr.contains(':') {
            continue;
        }
        let low_type = service_type.to_lowercase();
        if !low_type.contains("_adb") {
            continue;
        }
        let is_pairing = low_type.contains("pairing");
        if seen.insert((addr.clone(), is_pairing)) {
            out.push(MdnsAdbService {
                name,
                service_type,
                addr,
                is_pairing,
            });
        }
    }
    // Sort connect endpoints before pairing endpoints for fastest 1-click flow.
    out.sort_by_key(|s| (s.is_pairing, s.addr.clone()));
    out
}

/// Extracts all `.apk` entries inside an `.apks`, `.xapk`, or `.zip` archive into `dest_dir`.
pub fn extract_apks_from_bundle(
    bundle_path: &Path,
    dest_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let file =
        File::open(bundle_path).map_err(|e| format!("Gagal membuka file bundle APK: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("File bukan arsip ZIP/.apks/.xapk yang valid: {e}"))?;
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Gagal menyiapkan direktori sementara: {e}"))?;

    let mut extracted = Vec::new();
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Gagal membaca isi arsip APK: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let inner_name = entry.name().to_string();
        if !inner_name.to_lowercase().ends_with(".apk") {
            continue;
        }
        let safe_base = Path::new(&inner_name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("split.apk");
        let dest = dest_dir.join(format!("{idx:02}_{safe_base}"));
        let mut out_file =
            File::create(&dest).map_err(|e| format!("Gagal mengekstrak {safe_base}: {e}"))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("Gagal menyalin {safe_base}: {e}"))?;
        extracted.push(dest);
    }
    if extracted.is_empty() {
        return Err("Tidak ditemukan file .apk di dalam paket .apks/.xapk ini.".into());
    }
    Ok(extracted)
}

/// Native cross-platform multi-file picker for `.apk` / `.apks` / `.xapk` sideloading.
pub fn pick_local_apk_files() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let script = r#"set picked to choose file with prompt "Pilih file APK / APKS / XAPK untuk di-install ke perangkat Android" of type {"apk", "apks", "xapk", "zip"} with multiple selections allowed
set outText to ""
repeat with f in picked
    set outText to outText & (POSIX path of f) & linefeed
end repeat
return outText"#;
        let Ok(out) = Command::new("osascript").args(["-e", script]).output() else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(out) = Command::new("zenity")
            .args([
                "--file-selection",
                "--multiple",
                "--separator=\n",
                "--title=Pilih File APK / APKS / XAPK",
                "--file-filter=Android Packages (*.apk *.apks *.xapk)|*.apk *.apks *.xapk",
            ])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "windows")]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; $f=New-Object System.Windows.Forms.OpenFileDialog; $f.Multiselect=$true; $f.Filter='Android Packages (*.apk;*.apks;*.xapk)|*.apk;*.apks;*.xapk|All Files (*.*)|*.*'; if($f.ShowDialog() -eq 'OK'){ $f.FileNames -join \"`n\" }";
        let Ok(out) = background_command("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-STA",
                "-Command",
                ps,
            ])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }
}

/// Reports whether `pm` output actually contains an Android binder/shell exception
/// (for instance `SecurityException: Shell does not have permission to access user 150`).
pub fn pm_output_has_shell_exception(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("securityexception")
        || lower.contains("exception occurred while executing")
        || lower.contains("permission denial")
        || lower.contains("nullpointerexception")
}

/// Reports whether `pm` rejected an unsupported flag (common on Android 5.x/6.x such as
/// OPPO ColorOS 3.0 / Android 5.1.1 printing `Error: Unknown option: --user` or `usage: pm`
/// while still exiting with status 0).
pub fn pm_output_has_option_error(output: &str) -> bool {
    let lower = output.trim().to_lowercase();
    lower.contains("unknown option")
        || lower.contains("usage: pm")
        || lower.starts_with("error:")
        || lower.contains("bad argument")
}

/// Formats `adb install` restore errors with actionable guidance for MIUI/HyperOS
/// `INSTALL_FAILED_USER_RESTRICTED` ("Install via USB" toggle disabled in Developer Options).
pub fn format_restore_install_error(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed
        .to_lowercase()
        .contains("install_failed_user_restricted")
    {
        return format!(
            "Diblokir keamanan ROM (INSTALL_FAILED_USER_RESTRICTED): Aktifkan 'Install via USB' / 'Pasang lewat USB' di Opsi Pengembang HP Anda lalu coba Restore lagi. ({trimmed})"
        );
    }
    trimmed.to_string()
}

/// Verifies that an `adb shell` command (`am force-stop`, `cmd appops set`,
/// `am set-standby-bucket`) truly succeeded and did not exit 0 with an Android
/// exception or error printed to stdout.
fn shell_cmd_succeeded(res: &Result<String, String>) -> bool {
    match res {
        Ok(out) => {
            let low = out.trim().to_lowercase();
            !pm_output_has_shell_exception(&low)
                && !low.starts_with("error")
                && !low.contains("error:")
                && !low.contains("unknown operation")
                && !low.contains("failure")
                && !low.contains("no package")
                && !low.contains("not found")
        }
        Err(_) => false,
    }
}

/// Converts raw `ro.miui.ui.version.name` codes such as `V125`, `V130`, `V140`, or `V12`
/// into human-readable labels (`12.5`, `13`, `14`, `12`).
fn format_miui_version(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix('V')
        .or_else(|| trimmed.strip_prefix('v'))
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        if rest.len() == 3 {
            let major = &rest[..2];
            let minor = &rest[2..];
            if minor == "0" {
                return major.to_string();
            }
            return format!("{major}.{minor}");
        }
        if !rest.is_empty() {
            return rest.to_string();
        }
    }
    trimmed.to_string()
}

/// Reports whether a `pm` error indicates that the package is unknown or already absent for User 0
/// (e.g. `java.lang.IllegalArgumentException: Unknown package: com.miui.android.fashiongallery`).
fn is_package_unknown_error(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("unknown package:") || lower.contains("not installed for 0")
}

/// Reports whether `pm suspend --user 0 <pkg>` actually transitioned the package
/// into suspended state (`new suspended state: true`), avoiding false positives on
/// OEM-protected packages where Android exits 0 with `new suspended state: false`.
fn pm_suspend_succeeded(output: &str) -> bool {
    let low = output.trim().to_lowercase();
    !pm_output_has_shell_exception(&low)
        && !low.contains("failure")
        && !low.contains("error")
        && !low.contains("state: false")
        && (low.contains("state: true") || low.contains("success"))
}

/// Reports whether a `pm uninstall --user 0` or `pm disable-user --user 0` failure
/// indicates an OEM-protected / non-disableable package where ColkeApp should
/// automatically attempt its 3-tier fallback (`uninstall -k` -> `disable-user` -> Soft-Freeze).
pub fn should_fallback_to_disable(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("failure [-1000]")
        || lower.contains("delete_failed_internal_error")
        || lower.contains("uninstall_failed_internal_error")
        || lower.contains("delete_failed_user_restricted")
        || lower.contains("delete_failed_device_policy_manager")
        || lower.contains("delete_failed_owner_blocked")
        || lower.contains("device owner")
        || lower.contains("package is non-disable")
        || lower.contains("package is protected")
        || lower.contains("non-disableable")
        || lower.contains("cannot disable")
        || lower.contains("only root can delete")
        || lower.contains("only root can")
        || lower.contains("cannot uninstall system")
        || lower.contains("shell cannot change component state")
        || lower.contains("new state: default")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pm_list_with_base64_padding_and_installer() {
        let line = "package:/data/app/~~FRLi0Fav-AcZ6_5IXdKsdg==/com.nebula.mahjongtile-uXxL2wTVGlfsGF_nJOLSqw==/base.apk=com.nebula.mahjongtile  installer=com.xiaomi.mipicks";
        let (path, pkg, inst) = parse_pm_list_line(line).unwrap();
        assert_eq!(pkg, "com.nebula.mahjongtile");
        assert_eq!(inst.as_deref(), Some("com.xiaomi.mipicks"));
        assert!(path.ends_with("/base.apk"));
    }

    #[test]
    fn parses_usb_and_wireless_adb_devices() {
        let out = "List of devices attached\n597DYL7X5DYDTGNZ device usb:1-1 product:aristotle_id model:2306EPN60G device:aristotle transport_id:6\n192.168.1.45:37891 device model:Infinix_X6833\nABCD1234 unauthorized\n";
        let devs = parse_adb_devices(out);
        assert_eq!(devs.len(), 3);
        assert!(!devs[0].is_wireless());
        assert!(devs[1].is_wireless());
        assert!(devs[1].display_name().contains("[Wi-Fi]"));
        assert_eq!(devs[2].state, AdbConnectionState::Unauthorized);
    }

    #[test]
    fn detects_transsion_and_hyperos_flavors() {
        let mut p = HashMap::new();
        p.insert("ro.mi.os.version.name".into(), "OS3.0".into());
        let (fl, _) = detect_os_flavor(&p, "Xiaomi", "OS3.0.301.0.WMFIDXM");
        assert_eq!(fl, OsFlavor::HyperOS);

        let p2 = HashMap::new();
        let (fl2, _) = detect_os_flavor(&p2, "Infinix", "X6833-V123");
        assert_eq!(fl2, OsFlavor::Transsion);

        // Samsung One UI numeric version formatting (60100 -> 6.1, 70000 -> 7.0, 60101 -> 6.1.1).
        let mut p_oneui = HashMap::new();
        p_oneui.insert("ro.build.version.oneui".into(), "60100".into());
        let (fl3, disp3) = detect_os_flavor(&p_oneui, "samsung", "M236BXXU");
        assert_eq!(fl3, OsFlavor::OneUi);
        assert_eq!(disp3, "Samsung One UI 6.1");
        assert_eq!(format_oneui_version("70000"), "7.0");
        assert_eq!(format_oneui_version("60101"), "6.1.1");

        // ColorOS / Realme UI / Funtouch OS prefer readable ROM props over raw timestamps.
        let mut p_oppo = HashMap::new();
        p_oppo.insert("ro.build.version.opporom".into(), "V6.1.2".into());
        let (fl4, disp4) = detect_os_flavor(&p_oppo, "OPPO", "1642488389");
        assert_eq!(fl4, OsFlavor::ColorOs);
        assert_eq!(disp4, "ColorOS V6.1.2");

        let mut p_vivo = HashMap::new();
        p_vivo.insert(
            "ro.vivo.os.build.display.id".into(),
            "Funtouch OS_12".into(),
        );
        let (fl5, disp5) = detect_os_flavor(&p_vivo, "vivo", "compiler02091803");
        assert_eq!(fl5, OsFlavor::FuntouchOs);
        assert_eq!(disp5, "Funtouch OS_12");
    }

    #[test]
    fn parses_du_sk_and_stat_apk_sizes() {
        let du_out = "114479\t/data/app/~~abc==/com.demo.game-xyz==\n908532\t/data/app/~~def==/com.big.app-123==\n";
        let du_map = parse_du_sk_output(du_out);
        assert_eq!(
            du_map.get("/data/app/~~abc==/com.demo.game-xyz=="),
            Some(&(114479 * 1024))
        );
        assert_eq!(
            du_map.get("/data/app/~~def==/com.big.app-123=="),
            Some(&(908532 * 1024))
        );

        let stat_out = "42543297 /product/app/MiBrowser/MiBrowser.apk\n";
        let stat_map = parse_stat_bytes_output(stat_out);
        assert_eq!(
            stat_map.get("/product/app/MiBrowser/MiBrowser.apk"),
            Some(&42543297)
        );
        assert_eq!(crate::models::format_bytes(42543297), "40.6 MB");
        assert_eq!(crate::models::format_bytes(0), "—");
    }

    #[test]
    fn parses_meminfo_ps_and_protects_critical_processes() {
        let mem = "MemTotal: 8000000 kB\nMemFree: 200000 kB\nMemAvailable: 3000000 kB\nCached: 2500000 kB\nSwapTotal: 4000000 kB\nSwapFree: 3500000 kB\n";
        let ram = parse_proc_meminfo(mem);
        assert_eq!(ram.total_kb, 8_000_000);
        assert_eq!(ram.used_kb(), 5_000_000);
        assert_eq!(ram.used_percent(), 63);

        let ps = "  PID   RSS NAME\n 2655 515304 system_server\n 6797 473884 com.instagram.barcelona\n 6799 20000 com.instagram.barcelona:push\n 4044 224624 com.android.systemui\n";
        let procs = parse_ps_memory_processes(ps, &[]);
        assert_eq!(procs.len(), 3);
        assert!(procs[0].is_system_protected); // system_server
        assert_eq!(procs[1].package_name, "com.instagram.barcelona");
        assert_eq!(procs[1].rss_kb, 493_884);
        assert_eq!(procs[1].process_count, 2);
        assert!(!procs[1].is_system_protected);
        assert!(procs[2].is_system_protected); // systemui
    }

    #[test]
    fn parses_media_stat_and_enforces_cache_path_guard() {
        let raw = "13037560|1767741325|1767741339|/sdcard/DCIM/Camera/clip 01.mp4\n2643195|1758479414|1758479413|/sdcard/Pictures/photo.JPG\n";
        let items = parse_media_stat_output(raw);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, MediaKind::Video);
        assert_eq!(items[0].file_name, "clip 01.mp4");
        assert_eq!(items[0].folder_display, "DCIM/Camera");
        assert_eq!(items[0].last_access_epoch, 1767741325);
        assert_eq!(items[1].kind, MediaKind::Image);
        assert_eq!(items[1].extension, "JPG");

        assert!(is_safe_cache_delete_path(
            "/sdcard/Android/data/com.google.android.apps.maps/cache"
        ));
        assert!(is_safe_cache_delete_path("/sdcard/DCIM/.thumbnails"));
        assert!(!is_safe_cache_delete_path("/sdcard/DCIM/Camera"));
        assert!(!is_safe_cache_delete_path("/sdcard/../system/cache"));
    }

    #[test]
    fn distinguishes_samsung_secure_folder_from_blocking_mdm() {
        let samsung_knox = "\
Current Device Policy Manager state:
  Enabled Device Admins (User 0, provisioningState: 0):
  Device Owner: null
  Profile Owner (User 150):
    admin=ComponentInfo{com.samsung.knox.securefolder/com.samsung.knox.securefolder.core.SecureFolderAdminReceiver}
    name=Secure Folder
";
        assert_eq!(
            detect_mdm_policy(samsung_knox),
            MdmPolicyStatus::SecondaryProfileOnly(vec!["User 150 / Samsung Secure Folder".into()])
        );

        let real_do = "\
  Device Owner:
    admin=ComponentInfo{com.company.mdm/com.company.mdm.AdminReceiver}
";
        assert!(matches!(
            detect_mdm_policy(real_do),
            MdmPolicyStatus::BlockingUser0(_)
        ));

        let user0_po = "\
  Profile Owner (User 0):
    admin=ComponentInfo{com.google.android.gms.supervision/.Receiver}
";
        assert!(matches!(
            detect_mdm_policy(user0_po),
            MdmPolicyStatus::BlockingUser0(_)
        ));

        let clean = "  Device Owner: null\n  Enabled Device Admins (User 0):\n";
        assert_eq!(detect_mdm_policy(clean), MdmPolicyStatus::None);
    }

    #[test]
    fn detects_shell_security_exception_and_miui_disable_fallback() {
        let samsung_err = "Exception occurred while executing 'list':\njava.lang.SecurityException: Shell does not have permission to access user 150";
        assert!(pm_output_has_shell_exception(samsung_err));
        assert!(!pm_output_has_shell_exception(
            "package:/system/app/Demo/Demo.apk=com.demo.app"
        ));

        assert!(should_fallback_to_disable("Failure [-1000]"));
        assert!(should_fallback_to_disable(
            "Failure [DELETE_FAILED_INTERNAL_ERROR]"
        ));
        assert!(should_fallback_to_disable(
            "Failure [DELETE_FAILED_DEVICE_POLICY_MANAGER]"
        ));
        assert!(should_fallback_to_disable(
            "Failure: package is non-disable"
        ));
        assert!(should_fallback_to_disable("Failure: package is protected"));
        assert!(should_fallback_to_disable(
            "Failure [only root can delete system app for a particular user]"
        ));
        assert!(should_fallback_to_disable(
            "java.lang.SecurityException: Shell cannot change component state for null to 3"
        ));
        assert!(should_fallback_to_disable(
            "Package com.heytap.market new state: default"
        ));
        assert!(pm_output_has_option_error(
            "Error: Unknown option: --user\nusage: pm list packages"
        ));
        assert!(!pm_output_has_option_error(
            "package:/system/app/Demo.apk=com.demo.app"
        ));
        assert!(
            format_restore_install_error(
                "Failure [INSTALL_FAILED_USER_RESTRICTED: Install canceled by user]"
            )
            .contains("Install via USB")
        );
        assert!(!should_fallback_to_disable("Success"));
        assert!(!should_fallback_to_disable("Failure [not installed for 0]"));
        assert!(shell_cmd_succeeded(&Ok(String::new())));
        assert!(!shell_cmd_succeeded(&Ok(
            "Error: Unknown operation RUN_ANY_IN_BACKGROUND".into()
        )));
        assert!(!shell_cmd_succeeded(&Ok(
            "java.lang.SecurityException: Permission Denial".into()
        )));
        assert!(!shell_cmd_succeeded(&Err("adb exit 1".into())));
        assert!(pm_suspend_succeeded(
            "Package com.example.app new suspended state: true"
        ));
        assert!(!pm_suspend_succeeded(
            "Package com.amazon.appmanager new suspended state: false"
        ));
        assert!(!pm_suspend_succeeded(
            "java.lang.SecurityException: Permission Denial"
        ));
        assert!(is_package_unknown_error(
            "Exception occurred while executing:\njava.lang.IllegalArgumentException: Unknown package: com.miui.android.fashiongallery"
        ));
        assert!(is_package_unknown_error("Failure [not installed for 0]"));
        assert!(!is_package_unknown_error("Failure [-1000]"));
        assert_eq!(format_miui_version("V125"), "12.5");
        assert_eq!(format_miui_version("V140"), "14");
        assert_eq!(format_miui_version("V130"), "13");
        assert_eq!(format_miui_version("V12"), "12");
    }

    /// Manual live-device smoke test (ignored during normal `cargo test`).
    /// Run with: `COLKEAPP_LIVE_PKG=com.amazon.appmanager cargo test live_device_non_disable_roundtrip -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_device_non_disable_roundtrip() {
        let pkg = std::env::var("COLKEAPP_LIVE_PKG")
            .unwrap_or_else(|_| "com.amazon.appmanager".to_string());
        let adb = AdbClient::detect_default(None);
        let devices = adb.list_devices().expect("list_devices failed");
        let summary = devices
            .into_iter()
            .find(|d| d.state == AdbConnectionState::Device)
            .expect("no authorized ADB device connected");

        let info = adb.inspect_device(&summary);
        println!(
            "Device: {} {} ({}) | OS: {} | Android {} (SDK {})",
            info.manufacturer,
            info.model,
            info.device_codename,
            info.os_display,
            info.android_version,
            info.sdk_int
        );

        let entry = PackageEntry {
            package_name: pkg.clone(),
            apk_path: String::new(),
            apk_size_bytes: 0,
            is_system: true,
            is_installed_u0: true,
            is_disabled: false,
            installer: None,
            first_install_time: None,
            last_used: None,
            launch_count: 0,
            is_game_flag: false,
            known_meta: lookup_package_meta(&pkg),
            auto_flag_reason: None,
        };

        let uninstall_res = adb.execute_package_action(
            &summary.serial,
            &entry,
            DebloatAction::UninstallUser0,
            false,
            false,
        );
        println!(
            "UninstallUser0 -> success={} action={:?} raw={}",
            uninstall_res.success, uninstall_res.action, uninstall_res.raw_output
        );
        assert!(
            uninstall_res.success,
            "expected Soft-Freeze fallback success"
        );
        assert!(uninstall_res.raw_output.contains("Soft-Freeze"));
        assert!(
            !uninstall_res.raw_output.contains("suspended"),
            "must not false-positive suspended when ROM returned state: false"
        );

        let disable_res = adb.execute_package_action(
            &summary.serial,
            &entry,
            DebloatAction::Disable,
            false,
            false,
        );
        println!(
            "Disable -> success={} action={:?} raw={}",
            disable_res.success, disable_res.action, disable_res.raw_output
        );
        assert!(disable_res.success, "expected Disable Soft-Freeze success");

        let restore_res = adb.restore_record(&summary.serial, &uninstall_res, false);
        println!(
            "Restore -> success={} restored={} raw={}",
            restore_res.success, restore_res.restored, restore_res.raw_output
        );
        assert!(restore_res.success && restore_res.restored);
    }

    #[test]
    fn detects_car_head_unit_pioneer_fyt_and_ts10() {
        let mut p1 = HashMap::new();
        p1.insert("ro.product.model".into(), "DMH-AP6650BT".into());
        p1.insert("ro.build.version.release".into(), "14".into());
        let (fl1, disp1) = detect_os_flavor(&p1, "Pioneer", "20260101");
        assert_eq!(fl1, OsFlavor::CarHeadUnit);
        assert!(disp1.contains("Pioneer"));

        let mut p2 = HashMap::new();
        p2.insert("ro.build.fytmanufacturer".into(), "116".into());
        p2.insert("ro.board.platform".into(), "ums512".into());
        p2.insert("ro.build.version.release".into(), "14".into());
        let (fl2, disp2) = detect_os_flavor(&p2, "alps", "FYT-UIS7862");
        assert_eq!(fl2, OsFlavor::CarHeadUnit);
        assert!(disp2.contains("FYT"));

        let mut p3 = HashMap::new();
        p3.insert("ro.product.model".into(), "TS10S_8_128".into());
        p3.insert("ro.build.version.release".into(), "14".into());
        let (fl3, disp3) = detect_os_flavor(&p3, "sprd", "TS10.2.2");
        assert_eq!(fl3, OsFlavor::CarHeadUnit);
        assert!(disp3.contains("Topway"));
    }

    #[test]
    fn classifies_device_form_factors_accurately() {
        // 1. Smartphone (Xiaomi 13T)
        let mut phone_props = HashMap::new();
        phone_props.insert("ro.build.characteristics".into(), "default".into());
        phone_props.insert("ro.sf.lcd_density".into(), "480".into());
        assert_eq!(
            detect_device_form_factor(
                &phone_props,
                OsFlavor::HyperOS,
                "Xiaomi",
                "Xiaomi 13T",
                "aristotle",
                "aristotle_id",
                Some((1220, 2712)),
            ),
            DeviceFormFactor::Phone
        );

        // 2. Tablet (Redmi Pad Pro - dizi / 2405CRPFDG)
        let mut tab_props = HashMap::new();
        tab_props.insert("ro.build.characteristics".into(), "tablet,nosdcard".into());
        tab_props.insert("ro.sf.lcd_density".into(), "320".into());
        assert_eq!(
            detect_device_form_factor(
                &tab_props,
                OsFlavor::HyperOS,
                "Redmi",
                "2405CRPFDG",
                "dizi",
                "dizi_global",
                Some((1600, 2560)),
            ),
            DeviceFormFactor::Tablet
        );

        // 2b. Generic tablet detected solely via sw600dp screen geometry
        let mut dpi_tab_props = HashMap::new();
        dpi_tab_props.insert("ro.sf.lcd_density".into(), "240".into());
        assert_eq!(
            detect_device_form_factor(
                &dpi_tab_props,
                OsFlavor::StockAndroid,
                "Generic",
                "M10",
                "tb125",
                "tb125_row",
                Some((1200, 2000)),
            ),
            DeviceFormFactor::Tablet
        );

        // 3. STB (FiberHome HG680-P Amlogic S905X + 1080p HDMI output)
        let mut stb_props = HashMap::new();
        stb_props.insert("ro.board.platform".into(), "gxl".into());
        stb_props.insert("ro.sf.lcd_density".into(), "240".into());
        assert_eq!(
            detect_device_form_factor(
                &stb_props,
                OsFlavor::Other,
                "FiberHome",
                "HG680-P",
                "p212",
                "HG680P",
                Some((1920, 1080)),
            ),
            DeviceFormFactor::Stb
        );

        // 4. Car Head Unit (Pioneer Android 14)
        let mut hu_props = HashMap::new();
        hu_props.insert("ro.sf.lcd_density".into(), "160".into());
        assert_eq!(
            detect_device_form_factor(
                &hu_props,
                OsFlavor::CarHeadUnit,
                "Pioneer",
                "DMH-AP6650BT",
                "pioneer_hu",
                "pioneer_car",
                Some((1280, 720)),
            ),
            DeviceFormFactor::CarHeadUnit
        );

        // 5. wm size parser prefers Override size if present
        assert_eq!(
            parse_wm_size("Physical size: 1600x2560\n"),
            Some((1600, 2560))
        );
        assert_eq!(
            parse_wm_size("Physical size: 1080x2400\nOverride size: 720x1600\n"),
            Some((720, 1600))
        );
    }

    #[test]
    fn mdm_parser_ignores_null_profile_owner_on_hyperos_and_coloros() {
        let hyperos2 = "\
Current Device Policy Manager state:
  Device Owner: null
  Profile Owner (User 0): null
  Profile Owner (User 999):
    admin=ComponentInfo{com.miui.securitycore/com.miui.xspace.XSpaceAdmin}
";
        assert!(matches!(
            detect_mdm_policy(hyperos2),
            MdmPolicyStatus::SecondaryProfileOnly(_)
        ));

        let coloros17 = "\
  Device Owner: <none>
  Profile Owner (User 0):
  Enabled Device Admins (User 0, provisioningState: 3):
";
        assert_eq!(detect_mdm_policy(coloros17), MdmPolicyStatus::None);

        let real_do = "\
  Device Owner:
    admin=ComponentInfo{com.payjoy.access/com.payjoy.access.DeviceAdmin}
";
        assert!(matches!(
            detect_mdm_policy(real_do),
            MdmPolicyStatus::BlockingUser0(_)
        ));
    }

    #[test]
    fn wireless_validation_catches_six_digit_code_in_port_and_parses_mdns() {
        assert!(validate_wireless_endpoint("192.168.1.10:444475", false).is_err());
        assert_eq!(
            validate_wireless_endpoint("192.168.43.88", true).unwrap(),
            "192.168.43.88:5555"
        );
        assert_eq!(validate_pairing_code("123 456").unwrap(), "123456");
        assert!(validate_pairing_code("1234").is_err());

        let mdns = "\
List of discovered mdns services
adb-597DYL7X5DYDTGNZ-aBcDeF\t_adb-tls-connect._tcp.\t192.168.1.25:41283
studio-99123\t_adb-tls-pairing._tcp.\t192.168.1.25:37421
";
        let svcs = parse_mdns_services(mdns);
        assert_eq!(svcs.len(), 2);
        assert!(!svcs[0].is_pairing);
        assert_eq!(svcs[0].addr, "192.168.1.25:41283");
        assert!(svcs[1].is_pairing);
        assert_eq!(svcs[1].addr, "192.168.1.25:37421");

        assert_eq!(
            parse_wlan_ipv4("    inet 192.168.1.88/24 brd 192.168.1.255 scope global wlan0"),
            Some("192.168.1.88".to_string())
        );
        assert_eq!(
            parse_wlan_ipv4("10.26.70.0/24 dev wlan0 proto kernel scope link src 10.26.70.55"),
            Some("10.26.70.55".to_string())
        );
        assert_eq!(parse_wlan_ipv4("127.0.0.1"), None);
    }

    #[test]
    fn windows_console_spawns_use_background_command() {
        // Guard against regressions that cause flashing Windows 11 Terminal / Console windows
        // when spawning console tools (`adb.exe`, `where`, `powershell`, `scrcpy`, `ssh`, `cmd`)
        // from our `windows_subsystem = "windows"` GUI executable.
        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let allowed_bare_targets = [
            "Command::new(program)",     // inside background_command itself
            "Command::new(\"open\")",    // macOS GUI
            "Command::new(\"xdg-open\"", // Linux GUI
            "Command::new(\"explorer\"", // Windows File Explorer GUI
            "Command::new(\"osascript\"",
            "Command::new(\"zenity\"",
            "Command::new(\"sw_vers\"",
            "Command::new(\"diskutil\"",
            "Command::new(\"lsblk\"",
            "Command::new(\"sync\"",
            "Command::new(\"udisksctl\"",
            "Command::new(\"pkexec\"",
            "Command::new(bin)", // Linux interactive terminal emulator
            "Command::new(exe)", // GUI self-respawn (--glow/--software)
        ];

        let needle = concat!("Command::", "new(");
        let mut stack = vec![src_dir];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                    continue;
                }
                let content = fs::read_to_string(&path).unwrap();
                for (line_no, line) in content.lines().enumerate() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("//") || trimmed.starts_with('"') {
                        continue;
                    }
                    if trimmed.contains(needle) {
                        let allowed = allowed_bare_targets.iter().any(|ok| trimmed.contains(ok));
                        assert!(
                            allowed,
                            "Found bare {needle} in {}:{} ({trimmed}) — use crate::adb::background_command() so Windows 11 never flashes a console window!",
                            path.display(),
                            line_no + 1
                        );
                    }
                }
            }
        }
    }
}
