use crate::history::{history_dir, uad_cache_path};
use crate::models::{KnownPackageMeta, PackageCategory, SafetyTier, UpdateCheckInfo};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/agusiriawan/colkeapp/releases/latest";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/agusiriawan/colkeapp/releases";
pub const UAD_LISTS_URL: &str = "https://raw.githubusercontent.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation/main/resources/assets/uad_lists.json";

/// Installs the pure-Rust `ring` crypto provider once for `ureq` HTTPS requests
/// (avoids requiring CMake / aws-lc-sys across macOS, Windows, and Linux builds).
#[allow(deprecated)]
pub fn init_tls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

pub fn managed_adb_path() -> PathBuf {
    let bin = if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    };
    history_dir().join("platform-tools").join(bin)
}

pub fn platform_tools_download_url() -> &'static str {
    if cfg!(target_os = "macos") {
        "https://dl.google.com/android/repository/platform-tools-latest-darwin.zip"
    } else if cfg!(target_os = "windows") {
        "https://dl.google.com/android/repository/platform-tools-latest-windows.zip"
    } else {
        "https://dl.google.com/android/repository/platform-tools-latest-linux.zip"
    }
}

/// Returns true when a network error indicates the user's machine is offline or DNS is unreachable
/// rather than an application bug (used to keep Metri telemetry clean for Metri #22).
pub fn is_offline_network_error(msg: &str) -> bool {
    let low = msg.to_lowercase();
    low.contains("failed to lookup address")
        || low.contains("nodename nor servname")
        || low.contains("no such host")
        || low.contains("temporary failure in name resolution")
        || low.contains("dns")
        || low.contains("network is unreachable")
        || low.contains("no route to host")
        || low.contains("os error 11001")
        || low.contains("os error 11002")
        || low.contains("getaddrinfo")
}

/// Downloads Google's official Android Platform-Tools ZIP and extracts `adb` locally.
pub fn download_official_platform_tools() -> Result<PathBuf, String> {
    init_tls();
    let url = platform_tools_download_url();
    let mut last_err = String::new();
    let mut bytes_opt: Option<Vec<u8>> = None;
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(800 * attempt as u64));
        }
        match ureq::get(url).call() {
            Ok(mut resp) => match resp
                .body_mut()
                .with_config()
                .limit(50 * 1024 * 1024)
                .read_to_vec()
            {
                Ok(buf) => {
                    bytes_opt = Some(buf);
                    break;
                }
                Err(e) => {
                    last_err = format!("Gagal membaca file platform-tools: {e}");
                }
            },
            Err(e) => {
                last_err = format!("Gagal mengunduh Google Platform-Tools: {e}");
                if is_offline_network_error(&last_err) {
                    break;
                }
            }
        }
    }
    let bytes = bytes_opt.ok_or(last_err)?;

    let dest_root = history_dir();
    fs::create_dir_all(&dest_root)
        .map_err(|e| format!("Gagal membuat folder {}: {e}", dest_root.display()))?;

    // Release any running adb.exe lock before overwriting platform-tools on Windows (Metri #22).
    stop_running_adb_before_extract(&managed_adb_path());

    extract_zip_safely(&bytes, &dest_root)?;

    let adb_path = managed_adb_path();
    if !adb_path.is_file() {
        return Err(format!(
            "Ekstraksi selesai tetapi binary ADB tidak ditemukan di {}",
            adb_path.display()
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in [
            "adb",
            "fastboot",
            "etc1tool",
            "hprof-conv",
            "make_f2fs",
            "mke2fs",
        ] {
            let p = dest_root.join("platform-tools").join(name);
            if p.is_file() {
                let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
            }
        }
    }

    Ok(adb_path)
}

fn extract_zip_safely(bytes: &[u8], dest_root: &Path) -> Result<(), String> {
    let reader = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| format!("File ZIP tidak valid: {e}"))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entri ZIP #{i}: {e}"))?;

        let rel = match file.enclosed_name() {
            Some(p) => p.to_owned(),
            None => continue,
        };

        // Extra zip-slip guard
        if rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir))
        {
            continue;
        }

        let out_path = dest_root.join(&rel);
        if file.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Gagal membuat dir {}: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Gagal membuat dir {}: {e}", parent.display()))?;
            }
            let mut outfile = create_file_with_retry(&out_path)
                .map_err(|e| format!("Gagal menulis {}: {e}", out_path.display()))?;
            io::copy(&mut file, &mut outfile)
                .map_err(|e| format!("Gagal ekstrak {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
}

fn stop_running_adb_before_extract(adb_path: &Path) {
    use crate::adb::background_command;
    use std::process::Stdio;

    if adb_path.is_file() {
        let _ = background_command(adb_path)
            .arg("kill-server")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(target_os = "windows")]
    {
        let _ = background_command("taskkill")
            .args(["/F", "/IM", "adb.exe"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn create_file_with_retry(path: &Path) -> io::Result<fs::File> {
    let mut last_err = None;
    for attempt in 0..4 {
        match fs::File::create(path) {
            Ok(f) => return Ok(f),
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(180 * (attempt + 1) as u64));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("unable to create file")))
}

/// Downloads & caches the Universal Android Debloater Next-Gen community package database.
pub fn sync_uad_database() -> Result<(PathBuf, usize), String> {
    init_tls();
    let json_text: String = ureq::get(UAD_LISTS_URL)
        .call()
        .map_err(|e| format!("Gagal mengunduh database UAD-ng: {e}"))?
        .body_mut()
        .with_config()
        .limit(15 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca JSON UAD-ng: {e}"))?;

    let parsed = parse_uad_json(&json_text)?;
    if parsed.is_empty() {
        return Err("Database UAD-ng kosong atau format tidak dikenali.".into());
    }

    let cache_path = uad_cache_path();
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder cache UAD: {e}"))?;
    }
    let tmp = cache_path.with_extension("json.tmp");
    fs::write(&tmp, json_text).map_err(|e| format!("Gagal menulis cache UAD: {e}"))?;
    fs::rename(&tmp, &cache_path).map_err(|e| format!("Gagal menyimpan cache UAD: {e}"))?;

    Ok((cache_path, parsed.len()))
}

pub fn load_cached_uad_database() -> HashMap<String, KnownPackageMeta> {
    let path = uad_cache_path();
    match fs::read_to_string(&path) {
        Ok(text) => parse_uad_json(&text).unwrap_or_default(),
        Err(_) => HashMap::new(),
    }
}

/// Parses both UAD-ng JSON object schema (`{ "pkg": { list, description, removal } }`)
/// and array schema (`[ { id/package, list, description, removal } ]`).
pub fn parse_uad_json(text: &str) -> Result<HashMap<String, KnownPackageMeta>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("JSON UAD-ng tidak valid: {e}"))?;

    let mut out = HashMap::new();

    if let Some(obj) = value.as_object() {
        for (pkg, entry) in obj {
            if let Some(meta) = uad_entry_to_meta(pkg, entry) {
                out.insert(pkg.clone(), meta);
            }
        }
    } else if let Some(arr) = value.as_array() {
        for entry in arr {
            let pkg = entry
                .get("id")
                .or_else(|| entry.get("package"))
                .and_then(|v| v.as_str());
            if let Some(pkg) = pkg
                && let Some(meta) = uad_entry_to_meta(pkg, entry)
            {
                out.insert(pkg.to_string(), meta);
            }
        }
    }

    Ok(out)
}

fn uad_entry_to_meta(pkg: &str, entry: &serde_json::Value) -> Option<KnownPackageMeta> {
    let desc = entry
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let list_str = entry
        .get("list")
        .and_then(|v| v.as_str())
        .unwrap_or("Oem")
        .to_lowercase();
    let removal = entry
        .get("removal")
        .and_then(|v| v.as_str())
        .unwrap_or("Advanced")
        .to_lowercase();

    let safety = match removal.as_str() {
        "recommended" => SafetyTier::Recommended,
        "advanced" | "expert" => SafetyTier::Caution,
        "unsafe" => SafetyTier::Critical,
        _ => SafetyTier::Unknown,
    };

    let category = match list_str.as_str() {
        "google" => PackageCategory::GoogleOptional,
        "carrier" => PackageCategory::PartnerBloat,
        "aosp" => PackageCategory::SystemCore,
        "misc" => PackageCategory::PartnerBloat,
        _ => PackageCategory::OemBloat,
    };

    let label = pkg.rsplit('.').next().unwrap_or(pkg).to_string();

    let full_desc = if removal == "expert" {
        format!("[UAD Expert] {desc}")
    } else if !desc.is_empty() {
        format!("[UAD-ng] {desc}")
    } else {
        format!("[UAD-ng] {list_str} package")
    };

    Some(KnownPackageMeta {
        package_name: pkg.to_string(),
        label,
        category,
        safety,
        description: full_desc,
        from_uad: true,
    })
}

/// Returns the expected release asset suffix for the current OS & CPU architecture.
pub fn expected_release_asset_suffix() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64.dmg"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-x64.dmg"
    } else if cfg!(target_os = "windows") {
        "windows-x64.zip"
    } else {
        "linux-x64.tar.gz"
    }
}

/// Remote version & force-update policy fetched from Metri (`GET /api/v1/app/update-policy`).
#[derive(Debug, Clone)]
pub struct MetriUpdatePolicy {
    pub latest_version: String,
    pub min_required_version: String,
    pub force_update: bool,
    pub update_required: bool,
    pub update_message: String,
    pub update_url: String,
}

fn normalize_tag(ver: &str) -> String {
    let trimmed = ver.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("v{trimmed}")
    }
}

/// Extracts optional invisible HTML comment directives from GitHub Release notes:
/// - `<!-- colkeapp:force-update -->` or `<!-- colkeapp:force-update=true -->`
/// - `<!-- colkeapp:min-version=v2.0.0 -->`
/// - `<!-- colkeapp:force-reason=... -->`
///
/// Returns `(cleaned_release_notes, force_flag, min_required_version, force_reason)`.
pub fn extract_release_force_directives(
    raw_body: &str,
) -> (String, bool, Option<String>, Option<String>) {
    let mut force_flag = false;
    let mut min_ver: Option<String> = None;
    let mut reason: Option<String> = None;
    let mut kept_lines = Vec::new();

    for line in raw_body.lines() {
        let trimmed = line.trim();
        if let Some(inner) = trimmed
            .strip_prefix("<!--")
            .and_then(|s| s.strip_suffix("-->"))
        {
            let body = inner.trim();
            let lower = body.to_lowercase();
            if lower.starts_with("colkeapp:") || lower.starts_with("force-update") {
                let directive = if lower.starts_with("colkeapp:") {
                    body[9..].trim()
                } else {
                    body
                };
                let d_low = directive.to_lowercase();
                if d_low == "force-update"
                    || d_low == "force-update=true"
                    || d_low == "force-update: true"
                    || d_low == "force-update=1"
                {
                    force_flag = true;
                } else if let Some(val) = directive
                    .strip_prefix("min-version=")
                    .or_else(|| directive.strip_prefix("min-version:"))
                    .or_else(|| directive.strip_prefix("min_version="))
                {
                    let norm = normalize_tag(val);
                    if !norm.is_empty() {
                        min_ver = Some(norm);
                    }
                } else if let Some(val) = directive
                    .strip_prefix("force-reason=")
                    .or_else(|| directive.strip_prefix("force-reason:"))
                    .or_else(|| directive.strip_prefix("force_reason="))
                {
                    let clean = val.trim();
                    if !clean.is_empty() {
                        reason = Some(clean.to_string());
                    }
                }
                continue;
            }
        }
        kept_lines.push(line);
    }

    let cleaned = kept_lines.join("\n").trim().to_string();
    (cleaned, force_flag, min_ver, reason)
}

/// Checks both Metri's centralized Update Policy (`GET /api/v1/app/update-policy`)
/// and GitHub Releases API, merging force-update rules with GitHub's OS installer assets.
pub fn check_app_updates() -> Result<UpdateCheckInfo, String> {
    let metri_res = if crate::telemetry::is_configured() {
        Some(fetch_metri_update_policy(APP_VERSION))
    } else {
        None
    };
    let github_res = check_latest_github_release();
    merge_update_info(github_res, metri_res, APP_VERSION)
}

/// Fetches live update & force-update policy from Metri using the app's existing `X-Metri-Key`.
pub fn fetch_metri_update_policy(current_ver: &str) -> Result<MetriUpdatePolicy, String> {
    init_tls();
    let Some(key) = crate::telemetry::resolve_ingest_key() else {
        return Err("Metri key not configured".into());
    };
    let base = crate::telemetry::resolve_base_url();
    let clean_ver = current_ver.trim().trim_start_matches(['v', 'V']);
    let url = format!("{base}/api/v1/app/update-policy?version={clean_ver}");

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4)))
        .build()
        .into();

    let json_text = agent
        .get(&url)
        .header("X-Metri-Key", &key)
        .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("Gagal mengecek kebijakan update Metri: {e}"))?
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca respons kebijakan update Metri: {e}"))?;

    parse_metri_update_policy_json(&json_text)
}

pub fn parse_metri_update_policy_json(json_text: &str) -> Result<MetriUpdatePolicy, String> {
    let val: serde_json::Value = serde_json::from_str(json_text)
        .map_err(|e| format!("JSON kebijakan update Metri tidak valid: {e}"))?;
    Ok(MetriUpdatePolicy {
        latest_version: val
            .get("latest_version")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string(),
        min_required_version: val
            .get("min_required_version")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string(),
        force_update: val
            .get("force_update")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        update_required: val
            .get("update_required")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        update_message: val
            .get("update_message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string(),
        update_url: val
            .get("update_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string(),
    })
}

/// Merges GitHub Release metadata (installer asset + changelog) with Metri's centralized
/// Update Policy (remote force-update switch, minimum required version, custom message/URL).
pub fn merge_update_info(
    github_res: Result<UpdateCheckInfo, String>,
    metri_res: Option<Result<MetriUpdatePolicy, String>>,
    current_ver: &str,
) -> Result<UpdateCheckInfo, String> {
    let metri_ok = metri_res.and_then(|r| r.ok());

    match (github_res, metri_ok) {
        (Ok(mut gh), Some(mp)) => {
            let metri_latest = normalize_tag(&mp.latest_version);
            let metri_min = normalize_tag(&mp.min_required_version);

            if !metri_latest.is_empty() && is_semver_newer(&gh.latest_tag, &metri_latest) {
                gh.latest_tag = metri_latest.clone();
                gh.release_name = format!("ColkeApp {metri_latest}");
                // Clear mismatched older asset so the user doesn't accidentally download an outdated binary
                gh.asset_name = None;
                gh.asset_download_url = None;
                gh.asset_size_bytes = 0;
            }

            if !metri_min.is_empty() {
                let replace_min = gh
                    .min_required_version
                    .as_deref()
                    .is_none_or(|cur_min| is_semver_newer(cur_min, &metri_min));
                if replace_min {
                    gh.min_required_version = Some(metri_min.clone());
                }
            }

            let below_min = gh
                .min_required_version
                .as_deref()
                .is_some_and(|m| is_semver_newer(current_ver, m));

            if below_min
                && let Some(m) = gh.min_required_version.clone()
                && is_semver_newer(&gh.latest_tag, &m)
            {
                gh.latest_tag = m.clone();
                gh.release_name = format!("ColkeApp {m}");
            }

            let is_newer = is_semver_newer(current_ver, &gh.latest_tag) || below_min;
            gh.is_newer = is_newer;

            let metri_forces =
                below_min || (mp.force_update && is_newer) || (mp.update_required && is_newer);
            gh.force_update = (gh.force_update && is_newer) || metri_forces;

            if !mp.update_message.is_empty() {
                gh.force_reason = Some(mp.update_message);
            }
            if !mp.update_url.is_empty() && (gh.force_update || gh.release_url.is_empty()) {
                gh.release_url = mp.update_url;
            }
            gh.policy_source = "Metri + GitHub".to_string();
            Ok(gh)
        }
        (Ok(gh), None) => Ok(gh),
        (Err(gh_err), Some(mp)) => {
            let latest_tag = {
                let l = normalize_tag(&mp.latest_version);
                let m = normalize_tag(&mp.min_required_version);
                if !m.is_empty() && (l.is_empty() || is_semver_newer(&l, &m)) {
                    m
                } else if !l.is_empty() {
                    l
                } else {
                    normalize_tag(current_ver)
                }
            };
            let min_opt = {
                let m = normalize_tag(&mp.min_required_version);
                if m.is_empty() { None } else { Some(m) }
            };
            let below_min = min_opt
                .as_deref()
                .is_some_and(|m| is_semver_newer(current_ver, m));
            let is_newer = is_semver_newer(current_ver, &latest_tag) || below_min;
            let force_update =
                below_min || (mp.force_update && is_newer) || (mp.update_required && is_newer);

            // If Metri has no version configured at all and GitHub failed, surface the GitHub error.
            if !is_newer && mp.latest_version.is_empty() && mp.min_required_version.is_empty() {
                return Err(gh_err);
            }

            let release_url = if !mp.update_url.is_empty() {
                mp.update_url
            } else {
                GITHUB_RELEASES_URL.to_string()
            };
            let force_reason = if mp.update_message.is_empty() {
                None
            } else {
                Some(mp.update_message)
            };

            Ok(UpdateCheckInfo {
                current_version: normalize_tag(current_ver),
                latest_tag: latest_tag.clone(),
                release_name: format!("ColkeApp {latest_tag}"),
                release_notes: force_reason.clone().unwrap_or_default(),
                published_at: String::new(),
                release_url,
                asset_name: None,
                asset_download_url: None,
                asset_size_bytes: 0,
                is_newer,
                force_update,
                min_required_version: min_opt,
                force_reason,
                policy_source: "Metri".to_string(),
            })
        }
        (Err(gh_err), None) => Err(gh_err),
    }
}

/// Checks GitHub Releases API for a newer version of ColkeApp, including release notes
/// and direct download URL matching the current OS & architecture.
pub fn check_latest_github_release() -> Result<UpdateCheckInfo, String> {
    init_tls();
    let json_text: String = ureq::get(GITHUB_LATEST_RELEASE_API)
        .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Gagal mengecek update GitHub: {e}"))?
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca respons GitHub Releases: {e}"))?;

    parse_github_release_json(&json_text, APP_VERSION, expected_release_asset_suffix())
}

pub fn parse_github_release_json(
    json_text: &str,
    current_ver: &str,
    asset_suffix: &str,
) -> Result<UpdateCheckInfo, String> {
    let val: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("JSON release tidak valid: {e}"))?;
    let latest_tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("v1.0.0")
        .to_string();
    let release_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&latest_tag)
        .to_string();
    let raw_notes = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let (release_notes, force_flag, min_required_version, force_reason) =
        extract_release_force_directives(raw_notes);
    let published_at = val
        .get("published_at")
        .and_then(|v| v.as_str())
        .and_then(|s| s.split('T').next())
        .unwrap_or("")
        .to_string();
    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(GITHUB_RELEASES_URL)
        .to_string();

    let mut asset_name = None;
    let mut asset_download_url = None;
    let mut asset_size_bytes = 0u64;

    if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.ends_with(asset_suffix) {
                asset_name = Some(name.to_string());
                asset_download_url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                asset_size_bytes = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                break;
            }
        }
    }

    let below_min = min_required_version
        .as_deref()
        .is_some_and(|m| is_semver_newer(current_ver, m));
    let is_newer = is_semver_newer(current_ver, &latest_tag) || below_min;
    let force_update = below_min || (force_flag && is_newer);

    Ok(UpdateCheckInfo {
        current_version: normalize_tag(current_ver),
        latest_tag,
        release_name,
        release_notes,
        published_at,
        release_url,
        asset_name,
        asset_download_url,
        asset_size_bytes,
        is_newer,
        force_update,
        min_required_version,
        force_reason,
        policy_source: "GitHub".to_string(),
    })
}

/// Downloads a matched ColkeApp release installer (`.dmg` / `.zip` / `.tar.gz`) into the user's
/// Downloads folder (or ColkeApp `updates/` fallback).
pub fn download_release_asset(url: &str, filename: &str) -> Result<PathBuf, String> {
    init_tls();
    let safe_name: String = filename
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if safe_name.is_empty() {
        return Err("Nama file installer tidak valid.".into());
    }

    let dest_dir = dirs::download_dir().unwrap_or_else(|| history_dir().join("updates"));
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Gagal membuat folder unduhan {}: {e}", dest_dir.display()))?;
    let dest_path = dest_dir.join(&safe_name);

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build();
    let agent: ureq::Agent = config.into();

    let mut last_err = String::new();
    let mut bytes_opt: Option<Vec<u8>> = None;
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(600 * attempt as u64));
        }
        match agent
            .get(url)
            .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
            .call()
        {
            Ok(mut resp) => match resp
                .body_mut()
                .with_config()
                .limit(80 * 1024 * 1024)
                .read_to_vec()
            {
                Ok(b) if !b.is_empty() => {
                    bytes_opt = Some(b);
                    break;
                }
                Ok(_) => {
                    last_err = "File installer yang diunduh kosong.".into();
                }
                Err(e) => {
                    last_err = format!("Gagal membaca installer update: {e}");
                }
            },
            Err(e) => {
                last_err = format!("Gagal mengunduh update dari GitHub: {e}");
            }
        }
    }
    let bytes = bytes_opt.ok_or(last_err)?;

    let tmp = dest_path.with_extension("download");
    fs::write(&tmp, &bytes).map_err(|e| format!("Gagal menulis file installer: {e}"))?;
    fs::rename(&tmp, &dest_path).map_err(|e| format!("Gagal menyimpan file installer: {e}"))?;

    Ok(dest_path)
}

pub fn is_semver_newer(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let clean = s
            .trim()
            .trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or("");
        let mut parts = clean.split('.').filter_map(|n| n.parse::<u32>().ok());
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(candidate) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_semver_newer("1.0.0", "v1.1.0"));
        assert!(is_semver_newer("1.1.0", "v2.0.0"));
        assert!(!is_semver_newer("1.1.0", "v1.1.0"));
        assert!(!is_semver_newer("1.1.0", "v1.0.9"));
    }

    #[test]
    fn parses_uad_object_and_array_schemas() {
        let obj_json = r#"{
            "com.example.bloat": {
                "list": "Oem",
                "description": "OEM promo app",
                "removal": "Recommended"
            },
            "com.example.core": {
                "list": "Aosp",
                "description": "Critical service",
                "removal": "Unsafe"
            }
        }"#;
        let map = parse_uad_json(obj_json).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["com.example.bloat"].safety, SafetyTier::Recommended);
        assert_eq!(map["com.example.core"].safety, SafetyTier::Critical);
        assert!(map["com.example.bloat"].from_uad);

        let arr_json = r#"[
            {"id": "com.carrier.promo", "list": "Carrier", "description": "Carrier bloat", "removal": "Recommended"}
        ]"#;
        let map2 = parse_uad_json(arr_json).unwrap();
        assert_eq!(map2.len(), 1);
        assert_eq!(
            map2["com.carrier.promo"].category,
            PackageCategory::PartnerBloat
        );
    }

    #[test]
    fn parses_github_release_notes_and_matches_os_asset() {
        let json = r###"{
            "tag_name": "v1.4.0",
            "name": "ColkeApp v1.4.0",
            "published_at": "2026-12-29T10:00:00Z",
            "html_url": "https://github.com/agusiriawan/colkeapp/releases/tag/v1.4.0",
            "body": "## What's New\n- Auto-update routine!",
            "assets": [
                {"name": "ColkeApp-v1.4.0-macos-arm64.dmg", "size": 8800000, "browser_download_url": "https://example.com/arm64.dmg"},
                {"name": "ColkeApp-v1.4.0-windows-x64.zip", "size": 9100000, "browser_download_url": "https://example.com/win.zip"},
                {"name": "SHA256SUMS.txt", "size": 420, "browser_download_url": "https://example.com/sha.txt"}
            ]
        }"###;
        let info = parse_github_release_json(json, "1.3.0", "macos-arm64.dmg").unwrap();
        assert!(info.is_newer);
        assert_eq!(info.latest_tag, "v1.4.0");
        assert_eq!(info.published_at, "2026-12-29");
        assert_eq!(
            info.asset_name.as_deref(),
            Some("ColkeApp-v1.4.0-macos-arm64.dmg")
        );
        assert_eq!(info.asset_size_bytes, 8_800_000);
        assert!(info.release_notes.contains("Auto-update routine"));
        assert!(!info.force_update);
    }

    #[test]
    fn parses_github_force_update_directives_and_strips_comments() {
        let json = r###"{
            "tag_name": "v2.0.0",
            "name": "ColkeApp v2.0.0",
            "published_at": "2027-01-15T10:00:00Z",
            "html_url": "https://github.com/agusiriawan/colkeapp/releases/tag/v2.0.0",
            "body": "<!-- colkeapp:force-update -->\n<!-- colkeapp:min-version=v2.0.0 -->\n<!-- colkeapp:force-reason=Perubahan layanan Pro & promo terbaru -->\n## What's New\n- Paket Pro & fitur baru",
            "assets": [
                {"name": "ColkeApp-v2.0.0-macos-arm64.dmg", "size": 9200000, "browser_download_url": "https://example.com/v2.dmg"}
            ]
        }"###;

        let older = parse_github_release_json(json, "1.6.1", "macos-arm64.dmg").unwrap();
        assert!(older.is_newer);
        assert!(older.force_update);
        assert_eq!(older.min_required_version.as_deref(), Some("v2.0.0"));
        assert_eq!(
            older.force_reason.as_deref(),
            Some("Perubahan layanan Pro & promo terbaru")
        );
        assert!(!older.release_notes.contains("colkeapp:force-update"));
        assert!(older.release_notes.contains("Paket Pro"));

        // Client already on 2.0.0 is NOT forced.
        let current = parse_github_release_json(json, "2.0.0", "macos-arm64.dmg").unwrap();
        assert!(!current.is_newer);
        assert!(!current.force_update);
    }

    #[test]
    fn merges_metri_force_update_policy_with_github_and_handles_github_outage() {
        let gh_json = r###"{
            "tag_name": "v2.0.0",
            "name": "ColkeApp v2.0.0",
            "published_at": "2027-01-15T10:00:00Z",
            "html_url": "https://github.com/agusiriawan/colkeapp/releases/tag/v2.0.0",
            "body": "Regular notes without force tag",
            "assets": [
                {"name": "ColkeApp-v2.0.0-macos-arm64.dmg", "size": 9200000, "browser_download_url": "https://example.com/v2.dmg"}
            ]
        }"###;
        let gh_info = parse_github_release_json(gh_json, "1.6.1", "macos-arm64.dmg").unwrap();
        assert!(!gh_info.force_update);

        let metri_policy = parse_metri_update_policy_json(
            r#"{
                "latest_version": "2.0.0",
                "min_required_version": "2.0.0",
                "force_update": true,
                "update_required": true,
                "update_message": "Wajib update ke v2.0 untuk paket langganan & promo aktif.",
                "update_url": "https://colkeapp.reatoz.com/upgrade"
            }"#,
        )
        .unwrap();

        // 1. Metri forces update even when GitHub release body had no directive, while keeping GitHub's .dmg asset!
        let merged =
            merge_update_info(Ok(gh_info), Some(Ok(metri_policy.clone())), "1.6.1").unwrap();
        assert!(merged.is_newer);
        assert!(merged.force_update);
        assert_eq!(merged.policy_source, "Metri + GitHub");
        assert_eq!(
            merged.asset_name.as_deref(),
            Some("ColkeApp-v2.0.0-macos-arm64.dmg")
        );
        assert_eq!(
            merged.force_reason.as_deref(),
            Some("Wajib update ke v2.0 untuk paket langganan & promo aktif.")
        );
        assert_eq!(merged.release_url, "https://colkeapp.reatoz.com/upgrade");

        // 2. Even if GitHub API is rate-limited/down, Metri policy alone enforces the mandatory update!
        let fallback = merge_update_info(
            Err("403 rate limit exceeded".into()),
            Some(Ok(metri_policy)),
            "1.6.1",
        )
        .unwrap();
        assert!(fallback.is_newer);
        assert!(fallback.force_update);
        assert_eq!(fallback.latest_tag, "v2.0.0");
        assert_eq!(fallback.policy_source, "Metri");
    }

    #[test]
    fn detects_offline_network_errors() {
        assert!(is_offline_network_error(
            "Gagal mengunduh Google Platform-Tools: io: failed to lookup address information: nodename nor servname provided, or not known"
        ));
        assert!(is_offline_network_error("dns error: no such host"));
        assert!(is_offline_network_error("Network is unreachable"));
        assert!(!is_offline_network_error("File ZIP tidak valid: corrupt"));
    }
}
