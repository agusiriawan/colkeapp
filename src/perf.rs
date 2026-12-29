//! Safe, 100% non-root Android Performance & Maintenance ADB engines:
//! 1. Quick Tune-Up: UI Animation Scale (`0.5x` / `1.0x`) & System Private DNS Ad-Blocker
//! 2. ART App Booster (`cmd package compile -m speed-profile` & `bg-dexopt-job`)
//! 3. App Hibernate / Background Restrictor (`cmd appops` + `am set-standby-bucket`)
//! 4. Thermal, Battery & Live CPU Health Monitor (`dumpsys battery`, `thermalservice`, `top`)
//! 5. Deep Junk & Leftover APK Cleaner (`.apk` installers, messenger bloat, orphan `/sdcard/Android/data/<pkg>`)

use crate::adb::{AdbClient, is_protected_memory_process};
use crate::models::{
    ArtBoostSummary, CpuProcessInfo, DeviceTuneState, HibernateAppEntry, JunkEntry, JunkItemKind,
    JunkScanReport, PackageEntry, SafetyTier, ThermalHealthReport,
};
use crate::presets::lookup_package_meta;
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

// ============================================================================
// 1. Quick Tune-Up: Animation Speed & System Private DNS
// ============================================================================

/// Reads animation scale settings and Private DNS configuration in one fast ADB shell call.
pub fn scan_tune_state(adb: &AdbClient, serial: &str) -> Result<DeviceTuneState, String> {
    let cmd = "echo \"W=$(settings get global window_animation_scale 2>/dev/null)\"; \
               echo \"T=$(settings get global transition_animation_scale 2>/dev/null)\"; \
               echo \"A=$(settings get global animator_duration_scale 2>/dev/null)\"; \
               echo \"DM=$(settings get global private_dns_mode 2>/dev/null)\"; \
               echo \"DS=$(settings get global private_dns_specifier 2>/dev/null)\"";
    let out = adb.shell(serial, &["sh", "-c", cmd])?;
    Ok(parse_tune_state(&out))
}

pub fn parse_tune_state(output: &str) -> DeviceTuneState {
    let mut state = DeviceTuneState::default();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("W=") {
            state.window_scale = parse_scale_val(val);
        } else if let Some(val) = trimmed.strip_prefix("T=") {
            state.transition_scale = parse_scale_val(val);
        } else if let Some(val) = trimmed.strip_prefix("A=") {
            state.animator_scale = parse_scale_val(val);
        } else if let Some(val) = trimmed.strip_prefix("DM=") {
            let clean = val.trim();
            if !clean.is_empty() && clean != "null" {
                state.private_dns_mode = clean.to_string();
            }
        } else if let Some(val) = trimmed.strip_prefix("DS=") {
            let clean = val.trim();
            if !clean.is_empty() && clean != "null" {
                state.private_dns_specifier = clean.to_string();
            }
        }
    }
    state
}

fn parse_scale_val(raw: &str) -> f32 {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("null") {
        return 1.0;
    }
    s.parse::<f32>().unwrap_or(1.0).clamp(0.0, 2.0)
}

/// Applies all 3 global Android animation scales (`0.0`, `0.5`, `0.75`, `1.0`).
pub fn apply_animation_scale(
    adb: &AdbClient,
    serial: &str,
    scale: f32,
    dry_run: bool,
) -> Result<String, String> {
    let clamped = scale.clamp(0.0, 2.0);
    let val = format!("{clamped:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string();
    let val = if val.is_empty() { "0".into() } else { val };

    if dry_run {
        return Ok(format!(
            "[DRY RUN] settings put global *_animation_scale {val}x"
        ));
    }
    adb.shell(
        serial,
        &["settings", "put", "global", "window_animation_scale", &val],
    )?;
    adb.shell(
        serial,
        &[
            "settings",
            "put",
            "global",
            "transition_animation_scale",
            &val,
        ],
    )?;
    adb.shell(
        serial,
        &["settings", "put", "global", "animator_duration_scale", &val],
    )?;
    Ok(format!("Skala animasi sistem diatur ke {val}x"))
}

/// Validates a Private DNS DoT hostname (e.g. `dns.adguard-dns.com`).
pub fn is_valid_dns_hostname(host: &str) -> bool {
    let h = host.trim();
    if h.len() < 4 || h.len() > 253 || !h.contains('.') {
        return false;
    }
    h.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// Sets Android 9+ Private DNS (`opportunistic` = Auto, `off`, or `hostname` + DoT host).
pub fn apply_private_dns(
    adb: &AdbClient,
    serial: &str,
    mode: &str,
    specifier: Option<&str>,
    dry_run: bool,
) -> Result<String, String> {
    let mode_clean = match mode {
        "hostname" | "opportunistic" | "off" => mode,
        _ => return Err(format!("Mode Private DNS tidak valid: {mode}")),
    };
    if mode_clean == "hostname" {
        let host = specifier.unwrap_or("").trim();
        if !is_valid_dns_hostname(host) {
            return Err("Hostname Private DNS tidak valid (contoh: dns.adguard-dns.com).".into());
        }
        if dry_run {
            return Ok(format!("[DRY RUN] Private DNS -> hostname ({host})"));
        }
        adb.shell(
            serial,
            &["settings", "put", "global", "private_dns_specifier", host],
        )?;
        adb.shell(
            serial,
            &["settings", "put", "global", "private_dns_mode", "hostname"],
        )?;
        return Ok(format!("Private DNS aktif: {host}"));
    }

    if dry_run {
        return Ok(format!("[DRY RUN] Private DNS -> {mode_clean}"));
    }
    adb.shell(
        serial,
        &["settings", "put", "global", "private_dns_mode", mode_clean],
    )?;
    let label = if mode_clean == "opportunistic" {
        "Automatic (Default)"
    } else {
        "Off"
    };
    Ok(format!("Private DNS diatur ke {label}"))
}

// ============================================================================
// 2. ART App Booster (speed-profile & bg-dexopt-job)
// ============================================================================

/// Compiles top 3rd-party / most-used apps using Android's official ART `speed-profile`
/// compiler (same optimization mechanism as Samsung Galaxy App Booster, works across all brands).
pub fn run_art_boost_fast(
    adb: &AdbClient,
    serial: &str,
    packages: &[String],
    dry_run: bool,
    on_progress: impl Fn(usize, usize, &str),
) -> Result<ArtBoostSummary, String> {
    let started = Instant::now();
    let total = packages.len();
    if total == 0 {
        return Err("Tidak ada aplikasi target untuk ART Booster.".into());
    }
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for (idx, pkg) in packages.iter().enumerate() {
        on_progress(idx + 1, total, pkg);
        if dry_run {
            succeeded += 1;
            continue;
        }
        match adb.shell(
            serial,
            &[
                "cmd",
                "package",
                "compile",
                "-m",
                "speed-profile",
                "-f",
                pkg,
            ],
        ) {
            Ok(out) => {
                let low = out.to_lowercase();
                if low.contains("success") || out.trim().is_empty() {
                    // Best-effort layout precompilation (Android 10+, ignored if unsupported).
                    let _ = adb.shell(
                        serial,
                        &["cmd", "package", "compile", "--compile-layouts", pkg],
                    );
                    succeeded += 1;
                } else {
                    failed += 1;
                }
            }
            Err(_) => failed += 1,
        }
    }

    Ok(ArtBoostSummary {
        mode_label: "Fast ART Boost (speed-profile)".into(),
        succeeded,
        failed,
        duration_ms: started.elapsed().as_millis(),
        dry_run,
        detail: format!("{succeeded}/{total} aplikasi dioptimalkan ke native machine code."),
    })
}

/// Triggers Android's official full background dexopt job (`cmd package bg-dexopt-job`).
pub fn run_art_bg_dexopt(
    adb: &AdbClient,
    serial: &str,
    dry_run: bool,
) -> Result<ArtBoostSummary, String> {
    let started = Instant::now();
    if dry_run {
        return Ok(ArtBoostSummary {
            mode_label: "Full ART Optimization (bg-dexopt-job)".into(),
            succeeded: 1,
            failed: 0,
            duration_ms: 0,
            dry_run: true,
            detail: "[DRY RUN] adb shell cmd package bg-dexopt-job".into(),
        });
    }
    let out = adb.shell(serial, &["cmd", "package", "bg-dexopt-job"])?;
    let trimmed = out.trim().to_string();
    let ok = trimmed.is_empty() || trimmed.to_lowercase().contains("success");
    Ok(ArtBoostSummary {
        mode_label: "Full ART Optimization (bg-dexopt-job)".into(),
        succeeded: usize::from(ok),
        failed: usize::from(!ok),
        duration_ms: started.elapsed().as_millis(),
        dry_run: false,
        detail: if trimmed.is_empty() {
            "bg-dexopt-job selesai dijalankan.".into()
        } else {
            trimmed
        },
    })
}

// ============================================================================
// 3. App Hibernate / Background Restrictor (`appops` + `standby-bucket`)
// ============================================================================

/// Returns a protection reason if restricting background execution of `pkg` could break
/// critical notifications (messaging, banking, alarms, keyboards, launchers, core services).
pub fn is_protected_hibernate_app(pkg: &str) -> Option<&'static str> {
    if is_protected_memory_process(pkg) {
        return Some("Core System / Launcher");
    }
    if let Some(meta) = lookup_package_meta(pkg)
        && meta.safety == SafetyTier::Critical
    {
        return Some("Critical System");
    }
    let low = pkg.to_lowercase();

    // Instant messaging & calls
    const MESSAGING: &[&str] = &[
        "com.whatsapp",
        "org.telegram",
        "org.thoughtcrime.securesms",
        "jp.naver.line",
        "com.viber",
        "com.facebook.orca",
        "com.discord",
        "com.slack",
        "com.microsoft.teams",
        "us.zoom",
        "com.google.android.apps.messaging",
        "com.google.android.dialer",
    ];
    if MESSAGING.iter().any(|p| low.starts_with(p)) {
        return Some("Chat / Notifikasi Penting");
    }

    // Banking, E-Wallet & Authenticator apps (Indonesia + Global)
    const BANKING_KEYWORDS: &[&str] = &[
        "com.bca",
        "id.co.bri",
        "brimo",
        "livin",
        "mandiri",
        "bni.mobile",
        "bsi.mobile",
        "cimb",
        "jenius",
        "bankjago",
        "seabank",
        "id.dana",
        "ovo.id",
        "com.gojek",
        "com.grabtaxi",
        "linkaja",
        "paypal",
        "authenticator",
        "authy",
        "bitwarden",
        "1password",
    ];
    if BANKING_KEYWORDS.iter().any(|kw| low.contains(kw)) {
        return Some("Banking / OTP / Transport");
    }

    // Clocks, Alarms & Keyboards
    if low.contains("deskclock")
        || low.contains(".clock")
        || low.contains("alarm")
        || low.contains("inputmethod")
        || low.contains("keyboard")
        || low.contains("swiftkey")
    {
        return Some("Alarm / Keyboard");
    }

    None
}

/// Identifies common background-heavy 3rd-party / e-commerce / social / game apps that benefit most
/// from background restriction without affecting normal foreground use.
pub fn is_heavy_background_candidate(pkg: &str, entry: &PackageEntry) -> bool {
    if is_protected_hibernate_app(pkg).is_some() {
        return false;
    }
    if entry.is_game_flag || entry.auto_flag_reason.is_some() {
        return true;
    }
    let low = pkg.to_lowercase();
    const HEAVY_PATTERNS: &[&str] = &[
        "shopee",
        "tokopedia",
        "lazada",
        "blibli",
        "bukalapak",
        "zalora",
        "tiktok",
        "musically",
        "trill",
        "facebook.katana",
        "facebook.lite",
        "instagram",
        "threads",
        "twitter",
        "reddit",
        "snapchat",
        "pinterest",
        "capcut",
        "canva",
        "netflix",
        "vidio",
        "wetv",
        "iqiyi",
        "spotify",
        "traveloka",
        "tiket.com",
        "agoda",
        "temu",
        "shein",
        "aliexpress",
        "mobile.legends",
        "pubg",
        "freefire",
        "genshin",
        "roblox",
    ];
    HEAVY_PATTERNS.iter().any(|kw| low.contains(kw))
}

/// Scans installed 3rd-party & safe bloat apps together with their live `RUN_IN_BACKGROUND`
/// restriction state and App Standby Bucket in 1 fast bulk ADB call.
pub fn scan_hibernate_apps(
    adb: &AdbClient,
    serial: &str,
    known_packages: &[PackageEntry],
) -> Result<Vec<HibernateAppEntry>, String> {
    let cmd = "echo '===APPOPS_BG==='; \
               cmd appops query-op --user 0 RUN_IN_BACKGROUND ignore 2>/dev/null; \
               cmd appops query-op --user 0 RUN_ANY_IN_BACKGROUND ignore 2>/dev/null; \
               echo '===BUCKETS==='; \
               am get-standby-bucket 2>/dev/null; true";
    let out = adb.shell(serial, &["sh", "-c", cmd])?;
    let (restricted_set, buckets) = parse_hibernate_scan_output(&out);

    let mut list: Vec<HibernateAppEntry> = known_packages
        .iter()
        .filter(|p| p.is_installed_u0 && !p.is_disabled && !p.is_overlay_or_apex())
        .filter(|p| {
            !p.is_system
                || matches!(
                    p.effective_safety(),
                    SafetyTier::Safe | SafetyTier::Recommended
                )
        })
        .map(|p| {
            let protect_reason = is_protected_hibernate_app(&p.package_name).map(str::to_string);
            let is_protected = protect_reason.is_some();
            let bucket = buckets
                .get(&p.package_name)
                .cloned()
                .unwrap_or_else(|| "active".into());
            let is_restricted = restricted_set.contains(&p.package_name) || bucket == "restricted";
            let is_heavy = is_heavy_background_candidate(&p.package_name, p);
            HibernateAppEntry {
                package_name: p.package_name.clone(),
                label: p.display_label(),
                is_restricted,
                standby_bucket: bucket,
                is_protected,
                protect_reason,
                is_heavy_candidate: is_heavy,
                apk_size_bytes: p.apk_size_bytes,
            }
        })
        .collect();

    list.sort_by(|a, b| {
        b.is_heavy_candidate
            .cmp(&a.is_heavy_candidate)
            .then_with(|| b.is_restricted.cmp(&a.is_restricted))
            .then_with(|| a.is_protected.cmp(&b.is_protected))
            .then_with(|| b.apk_size_bytes.cmp(&a.apk_size_bytes))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    Ok(list)
}

pub fn parse_hibernate_scan_output(output: &str) -> (HashSet<String>, HashMap<String, String>) {
    let mut restricted = HashSet::new();
    let mut buckets = HashMap::new();
    let mut section = "";

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed == "===APPOPS_BG===" {
            section = "appops";
            continue;
        }
        if trimmed == "===BUCKETS===" {
            section = "buckets";
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        match section {
            "appops" => {
                // `cmd appops query-op` prints package names (sometimes `pkg: ignore`)
                let pkg = trimmed.split([':', ' ', '\t']).next().unwrap_or("").trim();
                if pkg.contains('.') && !pkg.contains('/') {
                    restricted.insert(pkg.to_string());
                }
            }
            "buckets" => {
                // `am get-standby-bucket` prints lines like `com.shopee.id: 45` or `com.shopee.id: restricted`
                if let Some((pkg_part, val_part)) = trimmed.split_once(':') {
                    let pkg = pkg_part.trim();
                    let raw_v = val_part.trim();
                    if pkg.contains('.') {
                        let bucket_name = match raw_v {
                            "5" | "exempted" => "exempted",
                            "10" | "active" => "active",
                            "20" | "working_set" => "working_set",
                            "30" | "frequent" => "frequent",
                            "40" | "rare" => "rare",
                            "45" | "restricted" => "restricted",
                            "50" | "never" => "never",
                            other => other,
                        };
                        buckets.insert(pkg.to_string(), bucket_name.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    (restricted, buckets)
}

/// Restricts (`restrict = true`) or restores (`restrict = false`) background execution for
/// selected non-protected packages using `appops` + `am set-standby-bucket`.
pub fn set_packages_hibernate(
    adb: &AdbClient,
    serial: &str,
    packages: &[String],
    restrict: bool,
    dry_run: bool,
) -> Result<(usize, usize), String> {
    let mut succeeded = 0usize;
    let mut skipped_protected = 0usize;

    for pkg in packages {
        if restrict && is_protected_hibernate_app(pkg).is_some() {
            skipped_protected += 1;
            continue;
        }
        if dry_run {
            succeeded += 1;
            continue;
        }
        if restrict {
            let _ = adb.shell(
                serial,
                &[
                    "cmd",
                    "appops",
                    "set",
                    "--user",
                    "0",
                    pkg,
                    "RUN_IN_BACKGROUND",
                    "ignore",
                ],
            );
            let _ = adb.shell(
                serial,
                &[
                    "cmd",
                    "appops",
                    "set",
                    "--user",
                    "0",
                    pkg,
                    "RUN_ANY_IN_BACKGROUND",
                    "ignore",
                ],
            );
            let _ = adb.shell(serial, &["am", "set-standby-bucket", pkg, "restricted"]);
            let _ = adb.shell(serial, &["am", "force-stop", pkg]);
        } else {
            let _ = adb.shell(
                serial,
                &[
                    "cmd",
                    "appops",
                    "set",
                    "--user",
                    "0",
                    pkg,
                    "RUN_IN_BACKGROUND",
                    "allow",
                ],
            );
            let _ = adb.shell(
                serial,
                &[
                    "cmd",
                    "appops",
                    "set",
                    "--user",
                    "0",
                    pkg,
                    "RUN_ANY_IN_BACKGROUND",
                    "allow",
                ],
            );
            let _ = adb.shell(serial, &["am", "set-standby-bucket", pkg, "active"]);
        }
        succeeded += 1;
    }

    Ok((succeeded, skipped_protected))
}

// ============================================================================
// 4. Thermal, Battery & Live CPU Health Monitor
// ============================================================================

/// Collects live battery telemetry, thermal throttling status, and top CPU hogs in one round-trip.
pub fn scan_thermal_health(
    adb: &AdbClient,
    serial: &str,
    known_packages: &[PackageEntry],
) -> Result<ThermalHealthReport, String> {
    let cmd = "echo '===BATTERY==='; dumpsys battery 2>/dev/null; \
               echo '===THERMAL==='; dumpsys thermalservice 2>/dev/null | head -n 40; \
               echo '===TOP==='; top -b -n 1 -o PID,%CPU,ARGS 2>/dev/null | head -n 28 || top -n 1 -m 18 2>/dev/null; true";
    let out = adb.shell(serial, &["sh", "-c", cmd])?;
    Ok(parse_thermal_health_output(&out, known_packages))
}

pub fn parse_thermal_health_output(
    output: &str,
    known_packages: &[PackageEntry],
) -> ThermalHealthReport {
    let mut battery_buf = String::new();
    let mut thermal_buf = String::new();
    let mut top_buf = String::new();
    let mut section = "";

    for line in output.lines() {
        let t = line.trim();
        if t == "===BATTERY===" {
            section = "battery";
            continue;
        }
        if t == "===THERMAL===" {
            section = "thermal";
            continue;
        }
        if t == "===TOP===" {
            section = "top";
            continue;
        }
        match section {
            "battery" => {
                battery_buf.push_str(line);
                battery_buf.push('\n');
            }
            "thermal" => {
                thermal_buf.push_str(line);
                thermal_buf.push('\n');
            }
            "top" => {
                top_buf.push_str(line);
                top_buf.push('\n');
            }
            _ => {}
        }
    }

    let (level, temp_c, voltage_mv, health, status, tech, charge_mah) =
        parse_battery_dump(&battery_buf);
    let (thermal_level, thermal_status) = parse_thermal_service(&thermal_buf, temp_c);
    let top_cpu = parse_top_cpu_output(&top_buf, known_packages);

    ThermalHealthReport {
        battery_level: level,
        battery_temp_c: temp_c,
        battery_voltage_mv: voltage_mv,
        battery_health: health,
        battery_status: status,
        battery_tech: tech,
        charge_counter_mah: charge_mah,
        thermal_status,
        thermal_level,
        top_cpu,
        scanned_at: Local::now().format("%H:%M:%S").to_string(),
    }
}

pub fn parse_battery_dump(raw: &str) -> (u8, f32, u32, String, String, String, Option<u32>) {
    let mut level: u8 = 0;
    let mut temp_c: f32 = 0.0;
    let mut voltage_mv: u32 = 0;
    let mut health = "Good".to_string();
    let mut status = "Unknown".to_string();
    let mut tech = "Li-ion".to_string();
    let mut charge_mah: Option<u32> = None;

    for line in raw.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_lowercase();
        let val = v.trim();
        match key.as_str() {
            "level" => level = val.parse().unwrap_or(0),
            "temperature" => {
                if let Ok(t10) = val.parse::<f32>() {
                    temp_c = if t10 > 120.0 { t10 / 10.0 } else { t10 };
                }
            }
            "voltage" => {
                if let Ok(mv) = val.parse::<u32>() {
                    voltage_mv = if mv > 20_000 { mv / 1000 } else { mv };
                }
            }
            "health" => {
                health = match val {
                    "2" => "Good",
                    "3" => "Overheat",
                    "4" => "Dead",
                    "5" => "Over Voltage",
                    "6" => "Failure",
                    "7" => "Cold",
                    _ => "Unknown",
                }
                .to_string();
            }
            "status" => {
                status = match val {
                    "2" => "Charging",
                    "3" => "Discharging",
                    "4" => "Not Charging",
                    "5" => "Full",
                    _ => "Unknown",
                }
                .to_string();
            }
            "technology" if !val.is_empty() => tech = val.to_string(),
            "charge counter" => {
                if let Ok(uah) = val.parse::<u64>()
                    && uah > 0
                {
                    charge_mah = Some((uah / 1000) as u32);
                }
            }
            _ => {}
        }
    }
    (level, temp_c, voltage_mv, health, status, tech, charge_mah)
}

pub fn parse_thermal_service(raw: &str, temp_c: f32) -> (u8, String) {
    for line in raw.lines() {
        let trimmed = line.trim();
        let low = trimmed.to_lowercase();
        if low.starts_with("thermal status:")
            && let Some((_, v)) = trimmed.split_once(':')
            && let Ok(code) = v.trim().parse::<u8>()
        {
            let lbl = match code {
                0 => "Normal (No Throttling)",
                1 => "Light Warm",
                2 => "Moderate Throttling",
                3 => "Severe Throttling",
                4 => "Critical Heat",
                _ => "Emergency Heat",
            };
            return (code, lbl.to_string());
        }
    }
    // Fallback heuristic from battery temperature if `thermalservice` is unavailable (Android < 10)
    if temp_c >= 44.0 {
        (3, "Severe Heat (Battery)".into())
    } else if temp_c >= 40.5 {
        (2, "Moderate Warm (Battery)".into())
    } else if temp_c >= 37.5 {
        (1, "Light Warm".into())
    } else {
        (0, "Normal (Cool)".into())
    }
}

pub fn parse_top_cpu_output(raw: &str, known_packages: &[PackageEntry]) -> Vec<CpuProcessInfo> {
    let lookup: HashMap<&str, &PackageEntry> = known_packages
        .iter()
        .map(|p| (p.package_name.as_str(), p))
        .collect();
    let mut agg: HashMap<String, (u32, f32)> = HashMap::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let Ok(pid) = cols[0].parse::<u32>() else {
            continue;
        };

        // Support both `top -b -n 1 -o PID,%CPU,ARGS` (cols[1] = cpu, cols[2] = pkg)
        // and legacy `top` where %CPU contains `%` or appears later.
        let (cpu_pct, name_token) = if let Ok(v) = cols[1].trim_end_matches('%').parse::<f32>() {
            (v, cols[2])
        } else {
            let mut found_cpu = None;
            for col in &cols[1..cols.len().saturating_sub(1)] {
                if col.ends_with('%')
                    && let Ok(v) = col.trim_end_matches('%').parse::<f32>()
                {
                    found_cpu = Some(v);
                    break;
                }
            }
            let Some(v) = found_cpu else {
                continue;
            };
            (v, *cols.last().unwrap_or(&""))
        };

        let base_pkg = name_token
            .split(':')
            .next()
            .unwrap_or(name_token)
            .trim_matches(['[', ']']);
        if base_pkg.is_empty() || base_pkg == "top" || base_pkg == "sh" {
            continue;
        }
        let entry = agg.entry(base_pkg.to_string()).or_insert((pid, 0.0));
        entry.1 += cpu_pct;
    }

    let mut list: Vec<CpuProcessInfo> = agg
        .into_iter()
        .map(|(pkg, (pid, cpu))| {
            let label = lookup
                .get(pkg.as_str())
                .map(|p| p.display_label())
                .or_else(|| lookup_package_meta(&pkg).map(|m| m.label))
                .unwrap_or_else(|| pkg.rsplit('.').next().unwrap_or(&pkg).to_string());
            let is_protected = is_protected_memory_process(&pkg);
            CpuProcessInfo {
                pid,
                cpu_percent: (cpu * 10.0).round() / 10.0,
                package_name: pkg,
                label,
                is_protected,
            }
        })
        .collect();

    list.sort_by(|a, b| {
        b.cpu_percent
            .partial_cmp(&a.cpu_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.package_name.cmp(&b.package_name))
    });
    list.truncate(20);
    list
}

// ============================================================================
// 5. Deep Junk & Leftover APK Cleaner
// ============================================================================

/// Scans `/sdcard` for leftover `.apk` installers, heavy messenger Sent/Cache directories,
/// and orphan `/sdcard/Android/data/<pkg>` directories left behind by uninstalled apps.
pub fn scan_deep_junk(
    adb: &AdbClient,
    serial: &str,
    known_packages: &[PackageEntry],
) -> Result<JunkScanReport, String> {
    let installed_set: HashSet<&str> = known_packages
        .iter()
        .map(|p| p.package_name.as_str())
        .collect();

    let cmd = "echo '===APKS==='; \
               for d in /sdcard/Download /sdcard/Documents /sdcard/WhatsApp/Media/WhatsApp\\ Documents /sdcard/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp\\ Documents /sdcard/Telegram; do \
                 [ -d \"$d\" ] && find \"$d\" -maxdepth 4 -type f \\( -iname '*.apk' -o -iname '*.apks' -o -iname '*.xapk' \\) -exec stat -c '%s|%Y|%n' {} + 2>/dev/null; \
               done; \
               echo '===MESSENGER==='; \
               for d in \
                 '/sdcard/WhatsApp/Media/WhatsApp Video/Sent' \
                 '/sdcard/WhatsApp/Media/WhatsApp Images/Sent' \
                 '/sdcard/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Video/Sent' \
                 '/sdcard/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Images/Sent' \
                 '/sdcard/Telegram/Telegram Video' \
                 '/sdcard/Telegram/Telegram Images' \
                 '/sdcard/Android/data/org.telegram.messenger/cache'; do \
                 [ -d \"$d\" ] && du -sk \"$d\" 2>/dev/null; \
               done; \
               echo '===ORPHANS==='; \
               if [ -d /sdcard/Android/data ]; then \
                 for d in /sdcard/Android/data/*; do \
                   [ -d \"$d\" ] && du -sk \"$d\" 2>/dev/null; \
                 done; \
               fi; true";

    let out = adb.shell(serial, &["sh", "-c", cmd])?;
    let mut items = parse_junk_scan_output(&out, &installed_set);
    items.sort_by_key(|it| std::cmp::Reverse(it.size_bytes));
    let total_bytes = items.iter().map(|i| i.size_bytes).sum();

    Ok(JunkScanReport { items, total_bytes })
}

pub fn parse_junk_scan_output(output: &str, installed_pkgs: &HashSet<&str>) -> Vec<JunkEntry> {
    let mut items = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut section = "";

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed == "===APKS===" {
            section = "apks";
            continue;
        }
        if trimmed == "===MESSENGER===" {
            section = "messenger";
            continue;
        }
        if trimmed == "===ORPHANS===" {
            section = "orphans";
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }

        match section {
            "apks" => {
                let parts: Vec<&str> = trimmed.splitn(3, '|').collect();
                if parts.len() == 3
                    && let (Ok(sz), Ok(mtime)) = (parts[0].parse::<u64>(), parts[1].parse::<i64>())
                {
                    let path = parts[2].trim();
                    if sz > 0
                        && is_safe_junk_path(path, false)
                        && seen_paths.insert(path.to_string())
                    {
                        let fname = Path::new(path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or(path)
                            .to_string();
                        items.push(JunkEntry {
                            path: path.to_string(),
                            label: fname,
                            kind: JunkItemKind::LeftoverApk,
                            is_dir: false,
                            size_bytes: sz,
                            modified_epoch: mtime,
                        });
                    }
                }
            }
            "messenger" => {
                if let Some((kb_s, path_s)) = split_du_line(trimmed)
                    && let Ok(kb) = kb_s.parse::<u64>()
                {
                    let bytes = kb.saturating_mul(1024);
                    // Only surface messenger junk folders >= 512 KB
                    if bytes >= 512 * 1024
                        && is_safe_junk_path(path_s, true)
                        && seen_paths.insert(path_s.to_string())
                    {
                        let label = if path_s.contains("WhatsApp Video/Sent") {
                            "WhatsApp Video Sent (Copy)".into()
                        } else if path_s.contains("WhatsApp Images/Sent") {
                            "WhatsApp Images Sent (Copy)".into()
                        } else if path_s.contains("Telegram Video") {
                            "Telegram Cached Videos".into()
                        } else if path_s.contains("Telegram Images") {
                            "Telegram Cached Images".into()
                        } else if path_s.contains("org.telegram.messenger/cache") {
                            "Telegram App Cache".into()
                        } else {
                            path_s.to_string()
                        };
                        items.push(JunkEntry {
                            path: path_s.to_string(),
                            label,
                            kind: JunkItemKind::MessengerJunk,
                            is_dir: true,
                            size_bytes: bytes,
                            modified_epoch: 0,
                        });
                    }
                }
            }
            "orphans" => {
                if installed_pkgs.is_empty() {
                    continue;
                }
                if let Some((kb_s, path_s)) = split_du_line(trimmed)
                    && let Ok(kb) = kb_s.parse::<u64>()
                {
                    let bytes = kb.saturating_mul(1024);
                    if bytes < 128 * 1024 || !is_safe_junk_path(path_s, true) {
                        continue;
                    }
                    if let Some(pkg) = path_s.strip_prefix("/sdcard/Android/data/")
                        && !pkg.contains('/')
                        && pkg.contains('.')
                        && !installed_pkgs.contains(pkg)
                        && !pkg.starts_with("com.android.")
                        && !pkg.starts_with("com.google.android.")
                        && seen_paths.insert(path_s.to_string())
                    {
                        items.push(JunkEntry {
                            path: path_s.to_string(),
                            label: format!("Orphan: {pkg}"),
                            kind: JunkItemKind::OrphanAppData,
                            is_dir: true,
                            size_bytes: bytes,
                            modified_epoch: 0,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    items
}

fn split_du_line(line: &str) -> Option<(&str, &str)> {
    let idx = line.find(|c: char| c.is_whitespace())?;
    let kb = &line[..idx];
    let path = line[idx..].trim();
    if kb.is_empty() || path.is_empty() {
        None
    } else {
        Some((kb, path))
    }
}

/// Strict path-safety guard before removing any junk file or folder on `/sdcard`.
pub fn is_safe_junk_path(path: &str, is_dir: bool) -> bool {
    let p = path.trim();
    if p.contains("..") || p.contains('\n') || p.contains('\r') || p.contains('\0') {
        return false;
    }
    if !(p.starts_with("/sdcard/") || p.starts_with("/storage/emulated/0/")) {
        return false;
    }
    if !is_dir {
        let low = p.to_lowercase();
        return low.ends_with(".apk") || low.ends_with(".apks") || low.ends_with(".xapk");
    }
    // Allowed directory patterns ONLY:
    // 1) `/sdcard/Android/data/<pkg>` (single package level, not `/sdcard/Android/data` itself)
    if let Some(rest) = p
        .strip_prefix("/sdcard/Android/data/")
        .or_else(|| p.strip_prefix("/storage/emulated/0/Android/data/"))
    {
        if rest.contains('.') && !rest.contains('/') {
            return true;
        }
        if rest == "org.telegram.messenger/cache" {
            return true;
        }
    }
    // 2) Specific Messenger Sent / Telegram media cache folders
    p.ends_with("/WhatsApp Video/Sent")
        || p.ends_with("/WhatsApp Images/Sent")
        || p.ends_with("/Telegram/Telegram Video")
        || p.ends_with("/Telegram/Telegram Images")
}

/// Safely removes selected leftover APKs, messenger junk contents, or orphan app data folders.
pub fn clean_junk_entries(
    adb: &AdbClient,
    serial: &str,
    entries: &[JunkEntry],
    dry_run: bool,
) -> Result<(usize, u64), String> {
    let mut cleaned = 0usize;
    let mut freed_bytes = 0u64;

    for item in entries {
        if !is_safe_junk_path(&item.path, item.is_dir) {
            continue;
        }
        if dry_run {
            cleaned += 1;
            freed_bytes = freed_bytes.saturating_add(item.size_bytes);
            continue;
        }
        let quoted = format!("'{}'", item.path.replace('\'', "'\\''"));
        let cmd = if item.is_dir {
            if item.kind == JunkItemKind::OrphanAppData {
                format!("rm -rf -- {quoted}")
            } else {
                // Keep parent messenger folder intact, delete only files inside
                format!(
                    "find {quoted} -mindepth 1 -maxdepth 2 -delete 2>/dev/null || rm -rf -- {quoted}/*"
                )
            }
        } else {
            format!("rm -f -- {quoted}")
        };
        if adb.shell(serial, &["sh", "-c", &cmd]).is_ok() {
            cleaned += 1;
            freed_bytes = freed_bytes.saturating_add(item.size_bytes);
        }
    }

    Ok((cleaned, freed_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tune_state_and_validates_dns_hostnames() {
        let raw = "W=0.5\nT=0.5\nA=null\nDM=hostname\nDS=dns.adguard-dns.com\n";
        let st = parse_tune_state(raw);
        assert!((st.window_scale - 0.5).abs() < 0.01);
        assert!((st.transition_scale - 0.5).abs() < 0.01);
        assert!((st.animator_scale - 1.0).abs() < 0.01);
        assert_eq!(st.private_dns_mode, "hostname");
        assert_eq!(st.private_dns_specifier, "dns.adguard-dns.com");

        assert!(is_valid_dns_hostname("dns.adguard-dns.com"));
        assert!(is_valid_dns_hostname("one.one.one.one"));
        assert!(!is_valid_dns_hostname("bad host;rm -rf"));
        assert!(!is_valid_dns_hostname("localhost"));
    }

    #[test]
    fn parses_battery_thermal_and_top_cpu() {
        let raw = "\
===BATTERY===
  level: 78
  status: 3
  health: 2
  voltage: 4120
  temperature: 365
  technology: Li-poly
  Charge counter: 3820000
===THERMAL===
Thermal Status: 1
===TOP===
  PID %CPU ARGS
 4120 34.2 com.shopee.id
 4122  5.8 com.shopee.id:push
 1200 12.0 system_server
";
        let rep = parse_thermal_health_output(raw, &[]);
        assert_eq!(rep.battery_level, 78);
        assert!((rep.battery_temp_c - 36.5).abs() < 0.05);
        assert_eq!(rep.battery_voltage_mv, 4120);
        assert_eq!(rep.battery_health, "Good");
        assert_eq!(rep.battery_status, "Discharging");
        assert_eq!(rep.charge_counter_mah, Some(3820));
        assert_eq!(rep.thermal_level, 1);
        assert_eq!(rep.top_cpu[0].package_name, "com.shopee.id");
        assert!((rep.top_cpu[0].cpu_percent - 40.0).abs() < 0.1);
        assert!(!rep.top_cpu[0].is_protected);
        assert!(rep.top_cpu[1].is_protected); // system_server
    }

    #[test]
    fn protects_messaging_and_banking_from_hibernate() {
        assert!(is_protected_hibernate_app("com.whatsapp").is_some());
        assert!(is_protected_hibernate_app("org.telegram.messenger").is_some());
        assert!(is_protected_hibernate_app("com.bca.mybca.omni.android").is_some());
        assert!(is_protected_hibernate_app("id.dana").is_some());
        assert!(is_protected_hibernate_app("com.google.android.inputmethod.latin").is_some());
        assert!(is_protected_hibernate_app("com.shopee.id").is_none());
        assert!(is_protected_hibernate_app("com.zhiliaoapp.musically").is_none());
    }

    #[test]
    fn parses_appops_and_standby_buckets() {
        let raw = "\
===APPOPS_BG===
com.shopee.id
com.zhiliaoapp.musically: ignore
===BUCKETS===
com.shopee.id: 45
com.tokopedia.tkpd: 20
";
        let (restricted, buckets) = parse_hibernate_scan_output(raw);
        assert!(restricted.contains("com.shopee.id"));
        assert!(restricted.contains("com.zhiliaoapp.musically"));
        assert_eq!(
            buckets.get("com.shopee.id").map(String::as_str),
            Some("restricted")
        );
        assert_eq!(
            buckets.get("com.tokopedia.tkpd").map(String::as_str),
            Some("working_set")
        );
    }

    #[test]
    fn guards_junk_paths_and_detects_orphans_and_apks() {
        assert!(is_safe_junk_path("/sdcard/Download/ColkeTest.apk", false));
        assert!(!is_safe_junk_path("/sdcard/Download/photo.jpg", false));
        assert!(!is_safe_junk_path("/sdcard/../system/app.apk", false));
        assert!(is_safe_junk_path("/sdcard/Android/data/com.old.game", true));
        assert!(!is_safe_junk_path("/sdcard/Android/data", true));
        assert!(!is_safe_junk_path("/sdcard/DCIM", true));
        assert!(is_safe_junk_path(
            "/sdcard/WhatsApp/Media/WhatsApp Video/Sent",
            true
        ));

        let installed: HashSet<&str> = ["com.still.installed"].into_iter().collect();
        let raw = "\
===APKS===
52428800|1735400000|/sdcard/Download/old-installer.apk
===MESSENGER===
20480\t/sdcard/WhatsApp/Media/WhatsApp Video/Sent
===ORPHANS===
4096\t/sdcard/Android/data/com.deleted.game
8192\t/sdcard/Android/data/com.still.installed
";
        let items = parse_junk_scan_output(raw, &installed);
        assert_eq!(items.len(), 3);
        assert!(items.iter().any(|i| i.kind == JunkItemKind::LeftoverApk));
        assert!(items.iter().any(|i| i.kind == JunkItemKind::MessengerJunk));
        assert!(
            items
                .iter()
                .any(|i| i.kind == JunkItemKind::OrphanAppData
                    && i.path.ends_with("com.deleted.game"))
        );
        assert!(
            !items
                .iter()
                .any(|i| i.path.ends_with("com.still.installed"))
        );
    }
}
