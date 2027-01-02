use crate::history::{history_dir, uad_cache_path};
use crate::models::{
    KnownPackageMeta, PackageCategory, SafetyTier, UpdateCheckInfo, UpdateDownloadOutcome,
};
use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Read, Write};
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

/// Returns the prioritized release asset suffixes for the current OS & CPU architecture.
///
/// On Windows, in-app updates prefer the lightweight EXE-only `.exe.gz` (~9.4 MB, no redundant
/// `platform-tools`), falling back to raw `.exe` or `.zip` (still extracted in RAM to overwrite
/// `ColkeApp.exe` in place without leaving `.zip` files in Downloads).
pub fn expected_release_asset_suffixes() -> &'static [&'static str] {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["macos-arm64.dmg"]
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        &["macos-x64.dmg"]
    } else if cfg!(target_os = "windows") {
        &["windows-x64.exe.gz", "windows-x64.exe", "windows-x64.zip"]
    } else {
        &["linux-x64.tar.gz"]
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
                gh.asset_sha256_url = None;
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
                asset_sha256_url: None,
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

    parse_github_release_json_with_suffixes(
        &json_text,
        APP_VERSION,
        expected_release_asset_suffixes(),
    )
}

#[cfg(test)]
pub fn parse_github_release_json(
    json_text: &str,
    current_ver: &str,
    asset_suffix: &str,
) -> Result<UpdateCheckInfo, String> {
    parse_github_release_json_with_suffixes(json_text, current_ver, &[asset_suffix])
}

pub fn parse_github_release_json_with_suffixes(
    json_text: &str,
    current_ver: &str,
    asset_suffixes: &[&str],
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
    let mut asset_sha256_url = None;
    let mut asset_size_bytes = 0u64;

    if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                asset_sha256_url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                break;
            }
        }
        'outer: for suffix in asset_suffixes {
            let suffix_low = suffix.to_ascii_lowercase();
            for asset in assets {
                let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if name.to_ascii_lowercase().ends_with(&suffix_low) {
                    asset_name = Some(name.to_string());
                    asset_download_url = asset
                        .get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    asset_size_bytes = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                    break 'outer;
                }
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
        asset_sha256_url,
        asset_size_bytes,
        is_newer,
        force_update,
        min_required_version,
        force_reason,
        policy_source: "GitHub".to_string(),
    })
}

/// Pure-Rust FIPS 180-4 SHA-256 digest (hex-encoded lowercase) used to verify downloaded updates
/// against GitHub Release `SHA256SUMS.txt` without adding external crates.
pub fn sha256_hex(data: &[u8]) -> String {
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

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}

pub fn parse_sha256sums_for_asset(sums_text: &str, filename: &str) -> Option<String> {
    let target = filename.trim();
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let clean_name = name.trim_start_matches('*');
        if clean_name.eq_ignore_ascii_case(target)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn download_bytes_with_retry(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    init_tls();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build();
    let agent: ureq::Agent = config.into();

    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(600 * attempt as u64));
        }
        match agent
            .get(url)
            .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
            .call()
        {
            Ok(mut resp) => match resp.body_mut().with_config().limit(max_bytes).read_to_vec() {
                Ok(b) if !b.is_empty() => return Ok(b),
                Ok(_) => {
                    last_err = "File update yang diunduh kosong.".into();
                }
                Err(e) => {
                    last_err = format!("Gagal membaca file update: {e}");
                }
            },
            Err(e) => {
                last_err = format!("Gagal mengunduh update dari GitHub: {e}");
                if is_offline_network_error(&last_err) {
                    break;
                }
            }
        }
    }
    Err(last_err)
}

fn verify_downloaded_asset_sha256(
    bytes: &[u8],
    filename: &str,
    sha256_url: Option<&str>,
) -> Result<(), String> {
    let Some(url) = sha256_url.filter(|u| !u.trim().is_empty()) else {
        return Ok(());
    };
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .build();
    let agent: ureq::Agent = config.into();

    let mut sums_text: Option<String> = None;
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(400));
        }
        if let Ok(mut resp) = agent
            .get(url)
            .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
            .call()
            && let Ok(text) = resp
                .body_mut()
                .with_config()
                .limit(256 * 1024)
                .read_to_string()
        {
            sums_text = Some(text);
            break;
        }
    }

    if let Some(txt) = sums_text
        && let Some(expected) = parse_sha256sums_for_asset(&txt, filename)
    {
        let actual = sha256_hex(bytes);
        if actual != expected {
            return Err(format!(
                "Verifikasi SHA-256 untuk {filename} gagal (unduhan rusak/terpotong). Coba ulangi update."
            ));
        }
    }
    Ok(())
}

/// Validates that `bytes` represent a valid 64-bit Windows GUI PE executable (`MZ` + `PE\0\0` +
/// `IMAGE_FILE_MACHINE_AMD64` + PE32+ + `IMAGE_SUBSYSTEM_WINDOWS_GUI`).
pub fn validate_windows_pe_header(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 0x100 || &bytes[0..2] != b"MZ" {
        return Err(
            "File update bukan executable Windows (.exe) yang valid (header MZ tidak ditemukan)."
                .into(),
        );
    }
    let pe_offset =
        u32::from_le_bytes([bytes[0x3c], bytes[0x3d], bytes[0x3e], bytes[0x3f]]) as usize;
    if pe_offset + 0x60 > bytes.len() || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return Err("Header PE pada ColkeApp.exe baru tidak valid atau terpotong.".into());
    }
    let machine = u16::from_le_bytes([bytes[pe_offset + 4], bytes[pe_offset + 5]]);
    if machine != 0x8664 {
        return Err(format!(
            "Arsitektur executable tidak cocok (ditemukan 0x{machine:04x}, diharapkan x64 0x8664)."
        ));
    }
    let opt_off = pe_offset + 24;
    let magic = u16::from_le_bytes([bytes[opt_off], bytes[opt_off + 1]]);
    if magic != 0x20B {
        return Err("Header PE32+ pada ColkeApp.exe baru tidak valid.".into());
    }
    let subsystem = u16::from_le_bytes([bytes[opt_off + 68], bytes[opt_off + 69]]);
    if subsystem != 2 {
        return Err(format!(
            "Subsystem Windows executable tidak valid (ditemukan {subsystem}, diharapkan GUI=2)."
        ));
    }
    Ok(())
}

/// Extracts ONLY the `ColkeApp.exe` payload in memory from a `.exe.gz`, raw `.exe`, or `.zip`
/// release asset — never saving any `.zip` file to disk.
pub fn extract_windows_exe_payload(bytes: &[u8], asset_name: &str) -> Result<Vec<u8>, String> {
    const MAX_EXE_BYTES: u64 = 120 * 1024 * 1024;
    let low = asset_name.to_ascii_lowercase();

    let exe_bytes = if low.ends_with(".exe.gz") {
        let decoder = GzDecoder::new(Cursor::new(bytes));
        let mut out = Vec::new();
        decoder
            .take(MAX_EXE_BYTES + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("Gagal mengekstrak biner update (.exe.gz): {e}"))?;
        if out.len() as u64 > MAX_EXE_BYTES {
            return Err("Ukuran ColkeApp.exe melebihi batas aman (120 MB).".into());
        }
        out
    } else if low.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("Arsip ZIP update tidak valid: {e}"))?;
        let mut found: Option<Vec<u8>> = None;
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| format!("Gagal membaca entri ZIP update #{i}: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            if rel
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::RootDir))
            {
                continue;
            }
            let is_colke_exe = rel
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("ColkeApp.exe"));
            if is_colke_exe {
                let mut buf = Vec::new();
                entry
                    .take(MAX_EXE_BYTES + 1)
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Gagal membaca ColkeApp.exe dari ZIP update: {e}"))?;
                if buf.len() as u64 > MAX_EXE_BYTES {
                    return Err("Ukuran ColkeApp.exe di dalam ZIP melebihi batas aman.".into());
                }
                found = Some(buf);
                break;
            }
        }
        found.ok_or_else(|| {
            "ColkeApp.exe tidak ditemukan di dalam paket rilis Windows.".to_string()
        })?
    } else if low.ends_with(".exe") {
        bytes.to_vec()
    } else {
        return Err(format!(
            "Format paket update Windows tidak dikenali: {asset_name}"
        ));
    };

    validate_windows_pe_header(&exe_bytes)?;
    Ok(exe_bytes)
}

/// Detects when Windows Explorer launched `ColkeApp.exe` directly from inside a temporary `.zip`
/// preview folder (`%TEMP%\Temp1_ColkeApp-....zip\ColkeApp.exe`).
pub fn is_running_from_zip_preview(exe_path: &Path) -> bool {
    let norm = exe_path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    (norm.contains("/appdata/local/temp/") || norm.contains("/temp/")) && norm.contains(".zip/")
}

fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last_err = None;
    for attempt in 0..8 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 7 {
                    std::thread::sleep(Duration::from_millis(150 + (attempt as u64 * 50)));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("rename failed")))
}

/// Atomically replaces `target_exe` in place using the same-directory NTFS rename-swap pattern:
/// 1. Write & flush new binary to `<exe>.new`
/// 2. Rename running `<exe>` -> `<exe>.old` (permitted on Windows NTFS while running!)
/// 3. Rename `<exe>.new` -> `<exe>` (with AV-resilient retry + automatic rollback on failure)
///
/// Cleanup of `<exe>.old` happens automatically right after the new process starts.
pub fn replace_executable_in_place(
    target_exe: &Path,
    new_exe_bytes: &[u8],
) -> Result<PathBuf, String> {
    if is_running_from_zip_preview(target_exe) {
        return Err(
            "ColkeApp sedang dijalankan dari dalam pratinjau file ZIP sementara. Ekstrak folder ColkeApp ke folder permanen (mis. C:\\ColkeApp) terlebih dahulu agar fitur timpa otomatis bisa menyimpan versi baru."
                .into(),
        );
    }

    let parent = target_exe.parent().ok_or_else(|| {
        format!(
            "Tidak dapat menentukan folder instalasi untuk {}",
            target_exe.display()
        )
    })?;
    let exe_name = target_exe
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Nama file ColkeApp.exe tidak valid.".to_string())?;

    let staged_path = parent.join(format!("{exe_name}.new"));
    let _ = fs::remove_file(&staged_path);

    {
        let mut staged_file = fs::File::create(&staged_path).map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                format!(
                    "Folder instalasi ({}) tidak dapat ditulis. Jalankan ColkeApp sebagai Administrator atau pindahkan ke folder pengguna (mis. C:\\ColkeApp).",
                    parent.display()
                )
            } else {
                format!("Gagal menyiapkan file update {}: {e}", staged_path.display())
            }
        })?;
        staged_file
            .write_all(new_exe_bytes)
            .and_then(|()| staged_file.sync_all())
            .map_err(|e| {
                let _ = fs::remove_file(&staged_path);
                format!("Gagal menulis ColkeApp.exe baru ke disk: {e}")
            })?;
    }

    // Pick a clean backup name in the same directory; fall back to PID suffix if a prior `.old` is locked.
    let primary_backup = parent.join(format!("{exe_name}.old"));
    let backup_path = if primary_backup.exists() && fs::remove_file(&primary_backup).is_err() {
        parent.join(format!("{exe_name}.old.{}", std::process::id()))
    } else {
        primary_backup
    };

    if let Err(e) = rename_with_retry(target_exe, &backup_path) {
        let _ = fs::remove_file(&staged_path);
        return Err(format!(
            "Gagal menukar ColkeApp.exe lama ({}): {e}",
            target_exe.display()
        ));
    }

    if let Err(e) = rename_with_retry(&staged_path, target_exe) {
        // Automatic rollback so the existing executable is never lost.
        let _ = rename_with_retry(&backup_path, target_exe);
        let _ = fs::remove_file(&staged_path);
        return Err(format!(
            "Gagal menerapkan ColkeApp.exe baru (rollback otomatis selesai): {e}"
        ));
    }

    Ok(target_exe.to_path_buf())
}

/// Removes leftover `<exe>.old*` and `<exe>.new*` sibling files left by an in-place Windows update.
/// Returns how many matching sibling files still remain (e.g. still locked while the previous process exits).
pub fn cleanup_stale_update_siblings(current_exe: &Path) -> usize {
    let Some(parent) = current_exe.parent() else {
        return 0;
    };
    let Some(exe_name) = current_exe.file_name().and_then(|s| s.to_str()) else {
        return 0;
    };
    let old_prefix = format!("{exe_name}.old").to_ascii_lowercase();
    let new_prefix = format!("{exe_name}.new").to_ascii_lowercase();

    let Ok(entries) = fs::read_dir(parent) else {
        return 0;
    };

    let mut remaining = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let low = name.to_string_lossy().to_ascii_lowercase();
        if low.starts_with(&old_prefix) || low.starts_with(&new_prefix) {
            let path = entry.path();
            if path.is_file() && fs::remove_file(&path).is_err() {
                remaining += 1;
            }
        }
    }
    remaining
}

/// Downloads a Windows release asset (`.exe.gz`, `.exe`, or `.zip` fallback) into RAM, verifies its
/// SHA-256 + Windows x64 GUI PE header, and overwrites the running `ColkeApp.exe` in place without
/// saving any `.zip` file to `Downloads/`.
pub fn apply_windows_inplace_update(
    url: &str,
    filename: &str,
    sha256_url: Option<&str>,
) -> Result<UpdateDownloadOutcome, String> {
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Gagal membaca lokasi ColkeApp.exe saat ini: {e}"))?;
    if is_running_from_zip_preview(&current_exe) {
        return Err(
            "ColkeApp sedang dijalankan dari dalam pratinjau file ZIP sementara. Ekstrak folder ColkeApp ke folder permanen (mis. C:\\ColkeApp) terlebih dahulu agar update bisa menimpa ColkeApp.exe langsung."
                .into(),
        );
    }

    let raw_bytes = download_bytes_with_retry(url, 80 * 1024 * 1024)?;
    verify_downloaded_asset_sha256(&raw_bytes, filename, sha256_url)?;
    let exe_bytes = extract_windows_exe_payload(&raw_bytes, filename)?;
    if exe_bytes.len() < 512 * 1024 {
        return Err("Ukuran ColkeApp.exe hasil unduhan terlalu kecil / tidak lengkap.".into());
    }

    let target_exe = replace_executable_in_place(&current_exe, &exe_bytes)?;
    Ok(UpdateDownloadOutcome::ReplacedInPlace {
        target_exe,
        asset_name: filename.to_string(),
    })
}

/// Downloads a matched ColkeApp release installer (`.dmg` / `.tar.gz`) into the user's
/// Downloads folder (or ColkeApp `updates/` fallback) and verifies its SHA-256 if available.
pub fn download_release_asset(
    url: &str,
    filename: &str,
    sha256_url: Option<&str>,
) -> Result<PathBuf, String> {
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

    let bytes = download_bytes_with_retry(url, 80 * 1024 * 1024)?;
    verify_downloaded_asset_sha256(&bytes, filename, sha256_url)?;

    let tmp = dest_path.with_extension("download");
    fs::write(&tmp, &bytes).map_err(|e| format!("Gagal menulis file installer: {e}"))?;
    fs::rename(&tmp, &dest_path).map_err(|e| format!("Gagal menyimpan file installer: {e}"))?;

    Ok(dest_path)
}

/// Dispatches platform-appropriate update installation:
/// - **Windows**: downloads the lightweight EXE binary in memory and replaces `ColkeApp.exe`
///   in place (zero `.zip` saved in `Downloads/`).
/// - **macOS / Linux**: downloads the `.dmg` / `.tar.gz` installer into `Downloads/`.
pub fn download_or_apply_update(
    url: &str,
    filename: &str,
    sha256_url: Option<&str>,
) -> Result<UpdateDownloadOutcome, String> {
    if cfg!(target_os = "windows") {
        apply_windows_inplace_update(url, filename, sha256_url)
    } else {
        download_release_asset(url, filename, sha256_url).map(UpdateDownloadOutcome::DownloadedFile)
    }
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

    fn synthetic_windows_x64_gui_pe(extra_payload: &[u8]) -> Vec<u8> {
        let mut pe = vec![0u8; 0x200];
        pe[0..2].copy_from_slice(b"MZ");
        let pe_off: u32 = 0x80;
        pe[0x3c..0x40].copy_from_slice(&pe_off.to_le_bytes());
        let off = pe_off as usize;
        pe[off..off + 4].copy_from_slice(b"PE\0\0");
        pe[off + 4..off + 6].copy_from_slice(&0x8664u16.to_le_bytes()); // AMD64
        let opt = off + 24;
        pe[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes()); // PE32+
        pe[opt + 68..opt + 70].copy_from_slice(&2u16.to_le_bytes()); // IMAGE_SUBSYSTEM_WINDOWS_GUI
        pe.extend_from_slice(extra_payload);
        pe
    }

    #[test]
    fn sha256_matches_nist_vectors_and_parses_sha256sums() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        let sums = "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ColkeApp-v1.8.6-windows-x64.exe.gz\n\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *ColkeApp-v1.8.6-windows-x64.zip\n";
        assert_eq!(
            parse_sha256sums_for_asset(sums, "ColkeApp-v1.8.6-windows-x64.exe.gz").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            parse_sha256sums_for_asset(sums, "ColkeApp-v1.8.6-windows-x64.zip").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(parse_sha256sums_for_asset(sums, "missing.exe"), None);
    }

    #[test]
    fn windows_asset_selection_prefers_exe_gz_and_captures_sha256_url() {
        let win_suffixes = &["windows-x64.exe.gz", "windows-x64.exe", "windows-x64.zip"];
        let json_both = r###"{
            "tag_name": "v1.8.6",
            "name": "ColkeApp v1.8.6",
            "published_at": "2027-01-03T10:00:00Z",
            "html_url": "https://github.com/agusiriawan/colkeapp/releases/tag/v1.8.6",
            "body": "In-place Windows update!",
            "assets": [
                {"name": "ColkeApp-v1.8.6-windows-x64.zip", "size": 14300000, "browser_download_url": "https://example.com/win.zip"},
                {"name": "ColkeApp-v1.8.6-windows-x64.exe.gz", "size": 9380000, "browser_download_url": "https://example.com/win.exe.gz"},
                {"name": "SHA256SUMS.txt", "size": 420, "browser_download_url": "https://example.com/SHA256SUMS.txt"}
            ]
        }"###;
        let info =
            parse_github_release_json_with_suffixes(json_both, "1.8.5", win_suffixes).unwrap();
        assert_eq!(
            info.asset_name.as_deref(),
            Some("ColkeApp-v1.8.6-windows-x64.exe.gz")
        );
        assert_eq!(
            info.asset_download_url.as_deref(),
            Some("https://example.com/win.exe.gz")
        );
        assert_eq!(
            info.asset_sha256_url.as_deref(),
            Some("https://example.com/SHA256SUMS.txt")
        );

        // Older release without `.exe.gz` falls back cleanly to `.zip` (still extracted in RAM).
        let json_zip_only = r###"{
            "tag_name": "v1.8.5",
            "name": "ColkeApp v1.8.5",
            "published_at": "2027-01-02T10:00:00Z",
            "html_url": "https://github.com/agusiriawan/colkeapp/releases/tag/v1.8.5",
            "body": "Legacy release",
            "assets": [
                {"name": "ColkeApp-v1.8.5-windows-x64.zip", "size": 14300000, "browser_download_url": "https://example.com/v185.zip"}
            ]
        }"###;
        let fallback =
            parse_github_release_json_with_suffixes(json_zip_only, "1.8.4", win_suffixes).unwrap();
        assert_eq!(
            fallback.asset_name.as_deref(),
            Some("ColkeApp-v1.8.5-windows-x64.zip")
        );
    }

    #[test]
    fn extracts_and_validates_windows_pe_from_exe_gz_and_zip_in_memory() {
        use flate2::Compression;
        use flate2::write::GzEncoder;

        let exe_v2 = synthetic_windows_x64_gui_pe(b"COLKEAPP_V2_PAYLOAD");
        validate_windows_pe_header(&exe_v2).unwrap();

        // 1. `.exe.gz` decompression & PE check
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&exe_v2).unwrap();
        let gz_bytes = gz.finish().unwrap();
        let out_gz =
            extract_windows_exe_payload(&gz_bytes, "ColkeApp-v1.8.6-windows-x64.exe.gz").unwrap();
        assert_eq!(out_gz, exe_v2);

        // 2. `.zip` in-memory extraction of ONLY `ColkeApp.exe`
        let mut zip_buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut zip_buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("platform-tools/adb.exe", opts).unwrap();
            zw.write_all(b"dummy adb").unwrap();
            zw.start_file("ColkeApp.exe", opts).unwrap();
            zw.write_all(&exe_v2).unwrap();
            zw.finish().unwrap();
        }
        let out_zip =
            extract_windows_exe_payload(zip_buf.get_ref(), "ColkeApp-v1.8.5-windows-x64.zip")
                .unwrap();
        assert_eq!(out_zip, exe_v2);

        // 3. Rejects non-PE / HTML error pages and console-subsystem binaries
        assert!(extract_windows_exe_payload(b"<html>502 Bad Gateway</html>", "a.exe").is_err());
        let mut console_pe = exe_v2.clone();
        console_pe[0x80 + 24 + 68..0x80 + 24 + 70].copy_from_slice(&3u16.to_le_bytes()); // CUI=3
        assert!(validate_windows_pe_header(&console_pe).is_err());
    }

    #[test]
    fn replaces_executable_in_place_and_cleans_up_old_siblings() {
        assert!(is_running_from_zip_preview(Path::new(
            r"C:\Users\Agus\AppData\Local\Temp\Temp1_ColkeApp-v1.8.5-windows-x64.zip\ColkeApp.exe"
        )));
        assert!(!is_running_from_zip_preview(Path::new(
            r"C:\ColkeApp\ColkeApp.exe"
        )));

        let tmp_dir =
            std::env::temp_dir().join(format!("colkeapp_inplace_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(tmp_dir.join("platform-tools")).unwrap();

        let exe_path = tmp_dir.join("ColkeApp.exe");
        let adb_path = tmp_dir.join("platform-tools").join("adb.exe");
        let v1_bytes = synthetic_windows_x64_gui_pe(b"VERSION_1_8_5");
        let v2_bytes = synthetic_windows_x64_gui_pe(b"VERSION_1_8_6");

        fs::write(&exe_path, &v1_bytes).unwrap();
        fs::write(&adb_path, b"keep-my-platform-tools").unwrap();

        let replaced = replace_executable_in_place(&exe_path, &v2_bytes).unwrap();
        assert_eq!(replaced, exe_path);
        assert_eq!(fs::read(&exe_path).unwrap(), v2_bytes);
        assert_eq!(
            fs::read(tmp_dir.join("ColkeApp.exe.old")).unwrap(),
            v1_bytes
        );
        assert!(!tmp_dir.join("ColkeApp.exe.new").exists());
        assert_eq!(fs::read(&adb_path).unwrap(), b"keep-my-platform-tools");

        let remaining = cleanup_stale_update_siblings(&exe_path);
        assert_eq!(remaining, 0);
        assert!(!tmp_dir.join("ColkeApp.exe.old").exists());
        assert!(exe_path.is_file());
        assert!(adb_path.is_file());

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
