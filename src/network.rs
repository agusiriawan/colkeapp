use crate::history::{history_dir, uad_cache_path};
use crate::models::{KnownPackageMeta, PackageCategory, SafetyTier, UpdateCheckInfo};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/agusiriawan/colkeapp/releases/latest";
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

/// Downloads Google's official Android Platform-Tools ZIP and extracts `adb` locally.
pub fn download_official_platform_tools() -> Result<PathBuf, String> {
    init_tls();
    let url = platform_tools_download_url();
    let bytes: Vec<u8> = ureq::get(url)
        .call()
        .map_err(|e| format!("Gagal mengunduh Google Platform-Tools: {e}"))?
        .body_mut()
        .with_config()
        .limit(50 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Gagal membaca file platform-tools: {e}"))?;

    let dest_root = history_dir();
    fs::create_dir_all(&dest_root)
        .map_err(|e| format!("Gagal membuat folder {}: {e}", dest_root.display()))?;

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
            let mut outfile = fs::File::create(&out_path)
                .map_err(|e| format!("Gagal menulis {}: {e}", out_path.display()))?;
            io::copy(&mut file, &mut outfile)
                .map_err(|e| format!("Gagal ekstrak {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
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
    let release_notes = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let published_at = val
        .get("published_at")
        .and_then(|v| v.as_str())
        .and_then(|s| s.split('T').next())
        .unwrap_or("")
        .to_string();
    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/agusiriawan/colkeapp/releases")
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

    let is_newer = is_semver_newer(current_ver, &latest_tag);
    Ok(UpdateCheckInfo {
        current_version: format!("v{}", current_ver.trim_start_matches('v')),
        latest_tag,
        release_name,
        release_notes,
        published_at,
        release_url,
        asset_name,
        asset_download_url,
        asset_size_bytes,
        is_newer,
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

    let bytes: Vec<u8> = ureq::get(url)
        .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
        .call()
        .map_err(|e| format!("Gagal mengunduh update dari GitHub: {e}"))?
        .body_mut()
        .with_config()
        .limit(80 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Gagal membaca installer update: {e}"))?;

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
    }
}
