use crate::models::{
    ActionResultRecord, AppSettings, BackupImportSummary, DebloatAction, DebloatSession,
    DeviceHistory, DeviceInfo, HistoryStore, OptimizationStats, PackageEntry, Preset, WinCategory,
    WinMilestone, format_bytes,
};
use crate::presets::lookup_package_meta;
use chrono::Local;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub fn history_dir() -> PathBuf {
    if let Some(base) = dirs::data_dir() {
        base.join("ColkeApp")
    } else {
        PathBuf::from(".colkeapp")
    }
}

pub fn history_file_path() -> PathBuf {
    history_dir().join("history.json")
}

pub fn settings_file_path() -> PathBuf {
    history_dir().join("settings.json")
}

pub fn uad_cache_path() -> PathBuf {
    history_dir().join("uad_lists.json")
}

pub fn supported_devices_cache_path() -> PathBuf {
    history_dir().join("supported_devices_cache.json")
}

pub fn apk_backups_dir() -> PathBuf {
    history_dir().join("apk_backups")
}

pub fn media_backups_dir() -> PathBuf {
    history_dir().join("media_backups")
}

pub fn media_preview_dir() -> PathBuf {
    std::env::temp_dir().join("colkeapp_media_preview")
}

pub fn presets_export_dir() -> PathBuf {
    history_dir().join("presets")
}

pub fn exports_dir() -> PathBuf {
    history_dir().join("exports")
}

pub fn load_settings() -> AppSettings {
    match fs::read_to_string(settings_file_path()) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Gagal membuat folder {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Gagal serialize settings: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Gagal menulis settings sementara: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan settings.json: {e}"))?;
    Ok(())
}

pub fn load_history() -> HistoryStore {
    let path = history_file_path();
    load_history_from(&path)
}

pub fn load_history_from(path: &PathBuf) -> HistoryStore {
    match fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(_) => HistoryStore::default(),
    }
}

pub fn save_history(store: &HistoryStore) -> Result<PathBuf, String> {
    let path = history_file_path();
    save_history_to(store, &path)?;
    Ok(path)
}

pub fn save_history_to(store: &HistoryStore, path: &PathBuf) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Gagal membuat folder {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(store)
        .map_err(|e| format!("Gagal serialize history JSON: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Gagal menulis file sementara: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Gagal menyimpan history.json: {e}"))?;
    Ok(())
}

pub fn upsert_device_snapshot(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    packages: &[PackageEntry],
) {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let installed_names: Vec<String> = packages
        .iter()
        .filter(|p| p.is_installed_u0)
        .map(|p| p.package_name.clone())
        .collect();

    let entry = store
        .devices
        .entry(info.serial.clone())
        .or_insert_with(|| DeviceHistory {
            serial: info.serial.clone(),
            brand: info.brand.clone(),
            model: info.model.clone(),
            device_codename: info.device_codename.clone(),
            os_display: info.os_display.clone(),
            android_version: info.android_version.clone(),
            first_seen: now.clone(),
            last_seen: now.clone(),
            initial_package_count: installed_names.len(),
            initial_packages_snapshot: installed_names.clone(),
            sessions: Vec::new(),
            optimization_stats: OptimizationStats::default(),
        });

    entry.brand = info.brand.clone();
    entry.model = info.model.clone();
    entry.device_codename = info.device_codename.clone();
    entry.os_display = info.os_display.clone();
    entry.android_version = info.android_version.clone();
    entry.last_seen = now;
    if entry.initial_packages_snapshot.is_empty() && !installed_names.is_empty() {
        entry.initial_package_count = installed_names.len();
        entry.initial_packages_snapshot = installed_names;
    }
}

pub fn record_session(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    preset_name: Option<String>,
    dry_run: bool,
    results: Vec<ActionResultRecord>,
) {
    let now = Local::now();
    let timestamp = now.format("%Y-%m-%d %H:%M:%S").to_string();
    let session_id = format!("sess_{}", now.format("%Y%m%d_%H%M%S"));

    let entry = store
        .devices
        .entry(info.serial.clone())
        .or_insert_with(|| DeviceHistory {
            serial: info.serial.clone(),
            brand: info.brand.clone(),
            model: info.model.clone(),
            device_codename: info.device_codename.clone(),
            os_display: info.os_display.clone(),
            android_version: info.android_version.clone(),
            first_seen: timestamp.clone(),
            last_seen: timestamp.clone(),
            initial_package_count: 0,
            initial_packages_snapshot: Vec::new(),
            sessions: Vec::new(),
            optimization_stats: OptimizationStats::default(),
        });

    entry.last_seen = timestamp.clone();
    entry.os_display = info.os_display.clone();

    if !dry_run {
        for r in &results {
            if r.success
                && matches!(
                    r.action,
                    DebloatAction::RestoreExisting | DebloatAction::Enable
                )
            {
                for prev_sess in &mut entry.sessions {
                    for prev_rec in &mut prev_sess.results {
                        if prev_rec.package_name == r.package_name {
                            prev_rec.restored = true;
                        }
                    }
                }
            }
        }
    }

    if !dry_run {
        let mut debloated_pkgs = 0u32;
        let mut debloated_bytes = 0u64;
        let mut apk_backups = 0u32;
        for r in &results {
            if r.success
                && matches!(
                    r.action,
                    DebloatAction::UninstallUser0 | DebloatAction::Disable
                )
            {
                debloated_pkgs += 1;
                debloated_bytes = debloated_bytes.saturating_add(r.size_bytes);
                if r.backup_apk_dir.is_some() {
                    apk_backups += 1;
                }
            }
        }
        if debloated_pkgs > 0 {
            // Ensure any pre-existing historical sessions are reflected before incrementing.
            let mut stats = entry.effective_kpi();
            stats.bloat_packages_removed =
                stats.bloat_packages_removed.saturating_add(debloated_pkgs);
            stats.bloat_bytes_freed = stats.bloat_bytes_freed.saturating_add(debloated_bytes);
            stats.debloat_sessions = stats.debloat_sessions.saturating_add(1);
            stats.apk_backups_saved = stats.apk_backups_saved.saturating_add(apk_backups);
            let headline = if debloated_bytes > 0 {
                format!(
                    "{debloated_pkgs} bloatware lenyap (~{})",
                    format_bytes(debloated_bytes)
                )
            } else {
                format!("{debloated_pkgs} bloatware lenyap")
            };
            stats.push_win(WinMilestone {
                timestamp: timestamp.clone(),
                category: WinCategory::Debloat,
                device_name: info.friendly_title(),
                headline,
                detail: preset_name
                    .clone()
                    .unwrap_or_else(|| "Manual Selection".into()),
                bytes_reclaimed: debloated_bytes,
            });
            entry.optimization_stats = stats;
        }
    }

    entry.sessions.push(DebloatSession {
        id: session_id,
        timestamp,
        preset_name,
        dry_run,
        results,
    });
}

fn ensure_device_entry<'a>(
    store: &'a mut HistoryStore,
    info: &DeviceInfo,
    timestamp: &str,
) -> &'a mut DeviceHistory {
    let entry = store
        .devices
        .entry(info.serial.clone())
        .or_insert_with(|| DeviceHistory {
            serial: info.serial.clone(),
            brand: info.brand.clone(),
            model: info.model.clone(),
            device_codename: info.device_codename.clone(),
            os_display: info.os_display.clone(),
            android_version: info.android_version.clone(),
            first_seen: timestamp.to_string(),
            last_seen: timestamp.to_string(),
            initial_package_count: 0,
            initial_packages_snapshot: Vec::new(),
            sessions: Vec::new(),
            optimization_stats: OptimizationStats::default(),
        });
    entry.last_seen = timestamp.to_string();
    entry.os_display = info.os_display.clone();
    entry
}

pub fn record_cache_win(store: &mut HistoryStore, info: &DeviceInfo, freed_bytes: u64) {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.cache_sessions = stats.cache_sessions.saturating_add(1);
    stats.cache_bytes_freed = stats.cache_bytes_freed.saturating_add(freed_bytes);
    if freed_bytes > stats.best_cache_bytes {
        stats.best_cache_bytes = freed_bytes;
    }
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::Cache,
        device_name: info.friendly_title(),
        headline: if freed_bytes > 0 {
            format!("Cache dibuang +{}", format_bytes(freed_bytes))
        } else {
            "Cache cleaner selesai".into()
        },
        detail: "Cache Cleaner".into(),
        bytes_reclaimed: freed_bytes,
    });
    entry.optimization_stats = stats;
}

pub fn record_memory_win(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    freed_bytes: u64,
    before_pct: u8,
    after_pct: u8,
) {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.memory_sessions = stats.memory_sessions.saturating_add(1);
    stats.ram_bytes_freed = stats.ram_bytes_freed.saturating_add(freed_bytes);
    if freed_bytes >= stats.best_ram_bytes && freed_bytes > 0 {
        stats.best_ram_bytes = freed_bytes;
        if before_pct > 0 && after_pct > 0 {
            stats.best_ram_before_pct = Some(before_pct);
            stats.best_ram_after_pct = Some(after_pct);
        }
    } else if stats.best_ram_before_pct.is_none() && before_pct > after_pct && after_pct > 0 {
        stats.best_ram_before_pct = Some(before_pct);
        stats.best_ram_after_pct = Some(after_pct);
    }
    let detail = if before_pct > 0 && after_pct > 0 {
        format!("RAM {before_pct}% -> {after_pct}%")
    } else {
        "Memory Cleaner".into()
    };
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::Memory,
        device_name: info.friendly_title(),
        headline: if freed_bytes > 0 {
            format!("Memory sampah +{}", format_bytes(freed_bytes))
        } else {
            format!("RAM dioptimalkan ({detail})")
        },
        detail,
        bytes_reclaimed: freed_bytes,
    });
    entry.optimization_stats = stats;
}

pub fn record_media_win(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    deleted_count: usize,
    backed_up_count: usize,
    reclaimed_bytes: u64,
) {
    if deleted_count == 0 && reclaimed_bytes == 0 {
        return;
    }
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.media_files_deleted = stats
        .media_files_deleted
        .saturating_add(deleted_count as u32);
    stats.media_files_backed_up = stats
        .media_files_backed_up
        .saturating_add(backed_up_count as u32);
    stats.media_bytes_freed = stats.media_bytes_freed.saturating_add(reclaimed_bytes);
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::Media,
        device_name: info.friendly_title(),
        headline: format!(
            "{deleted_count} media dibersihkan (+{})",
            format_bytes(reclaimed_bytes)
        ),
        detail: if backed_up_count > 0 {
            format!("{backed_up_count} file aman di-backup ke PC")
        } else {
            "Largest Media Cleaner".into()
        },
        bytes_reclaimed: reclaimed_bytes,
    });
    entry.optimization_stats = stats;
}

pub fn record_junk_win(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    cleaned_count: usize,
    freed_bytes: u64,
) {
    if cleaned_count == 0 && freed_bytes == 0 {
        return;
    }
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.junk_items_cleaned = stats
        .junk_items_cleaned
        .saturating_add(cleaned_count as u32);
    stats.junk_bytes_freed = stats.junk_bytes_freed.saturating_add(freed_bytes);
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::Junk,
        device_name: info.friendly_title(),
        headline: format!(
            "{cleaned_count} sampah dibuang (+{})",
            format_bytes(freed_bytes)
        ),
        detail: "Deep Junk Cleaner".into(),
        bytes_reclaimed: freed_bytes,
    });
    entry.optimization_stats = stats;
}

pub fn record_art_boost_win(
    store: &mut HistoryStore,
    info: &DeviceInfo,
    apps_boosted: usize,
    mode_label: &str,
) {
    if apps_boosted == 0 {
        return;
    }
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.art_sessions = stats.art_sessions.saturating_add(1);
    stats.art_apps_boosted = stats.art_apps_boosted.saturating_add(apps_boosted as u32);
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::ArtBoost,
        device_name: info.friendly_title(),
        headline: format!("{apps_boosted} app dioptimalkan (ART Boost)"),
        detail: mode_label.to_string(),
        bytes_reclaimed: 0,
    });
    entry.optimization_stats = stats;
}

pub fn record_hibernate_win(store: &mut HistoryStore, info: &DeviceInfo, restricted_count: usize) {
    if restricted_count == 0 {
        return;
    }
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.apps_hibernated = stats
        .apps_hibernated
        .saturating_add(restricted_count as u32);
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::Hibernate,
        device_name: info.friendly_title(),
        headline: format!("{restricted_count} app background di-hibernate"),
        detail: "App Hibernate (Hemat RAM & Baterai)".into(),
        bytes_reclaimed: 0,
    });
    entry.optimization_stats = stats;
}

pub fn record_tune_win(store: &mut HistoryStore, info: &DeviceInfo, detail: &str) {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let entry = ensure_device_entry(store, info, &timestamp);
    let mut stats = entry.effective_kpi();
    stats.tune_applied_count = stats.tune_applied_count.saturating_add(1);
    stats.push_win(WinMilestone {
        timestamp,
        category: WinCategory::TuneUp,
        device_name: info.friendly_title(),
        headline: "Quick Tune-Up diterapkan".into(),
        detail: detail.to_string(),
        bytes_reclaimed: 0,
    });
    entry.optimization_stats = stats;
}

pub fn save_custom_preset(store: &mut HistoryStore, name: String, packages: Vec<String>) {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let id = format!("custom_{slug}_{}", Local::now().format("%H%M%S"));
    store.custom_presets.push(Preset {
        id,
        name,
        subtitle: format!("Custom preset ({} packages)", packages.len()),
        description: "User-saved custom preset in ColkeApp.".into(),
        target_brands: vec!["all".into()],
        packages,
        include_auto_detected_games: false,
        is_custom: true,
    });
}

pub fn export_device_markdown(device: &DeviceHistory) -> String {
    let mut md = String::new();
    md.push_str(&format!(
        "# ColkeApp Debloat Report — {} {}\n\n",
        device.brand, device.model
    ));
    md.push_str(&format!("- **Serial:** `{}`\n", device.serial));
    md.push_str(&format!("- **Codename:** `{}`\n", device.device_codename));
    md.push_str(&format!("- **OS / ROM:** {}\n", device.os_display));
    md.push_str(&format!("- **Android:** {}\n", device.android_version));
    md.push_str(&format!("- **First Seen:** {}\n", device.first_seen));
    md.push_str(&format!("- **Last Activity:** {}\n\n", device.last_seen));

    let active = device.active_debloated_packages();
    md.push_str(&format!(
        "## Currently Debloated Packages ({})\n\n",
        active.len()
    ));
    if active.is_empty() {
        md.push_str("_No packages currently debloated._\n\n");
    } else {
        md.push_str("| Package | Label | Action | Size | Type | Restore Method |\n");
        md.push_str("|---|---|---|---|---|---|\n");
        for rec in &active {
            let restore_cmd = if rec.action == DebloatAction::Disable {
                format!("`adb shell pm enable --user 0 {}`", rec.package_name)
            } else if rec.is_system {
                format!(
                    "`adb shell cmd package install-existing {}`",
                    rec.package_name
                )
            } else if let Some(bdir) = &rec.backup_apk_dir {
                format!("1-Click Restore from APK backup (`{bdir}`)")
            } else {
                "_Reinstall via Play Store_".to_string()
            };
            md.push_str(&format!(
                "| `{}` | {} | {} | {} | {} | {} |\n",
                rec.package_name,
                rec.label,
                rec.action.label(),
                format_bytes(rec.size_bytes),
                if rec.is_system { "System" } else { "3rd-Party" },
                restore_cmd
            ));
        }
        md.push('\n');
    }

    md.push_str("## Session History\n\n");
    for sess in device.sessions.iter().rev() {
        let ok = sess.results.iter().filter(|r| r.success).count();
        let mode = if sess.dry_run { " [DRY RUN]" } else { "" };
        md.push_str(&format!(
            "### {} — {}{} ({}/{} succeeded)\n",
            sess.timestamp,
            sess.preset_name.as_deref().unwrap_or("Manual Selection"),
            mode,
            ok,
            sess.results.len()
        ));
        for r in &sess.results {
            let icon = if r.success { "OK" } else { "FAIL" };
            let bkp = if r.backup_apk_dir.is_some() {
                " [APK backed up]"
            } else {
                ""
            };
            md.push_str(&format!(
                "- [{}] `{}` ({}) — {}{} (`{}`)\n",
                icon,
                r.package_name,
                r.label,
                r.action.label(),
                bkp,
                r.raw_output
            ));
        }
        md.push('\n');
    }
    md
}

pub fn write_device_report(device: &DeviceHistory) -> Result<PathBuf, String> {
    let dir = exports_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder export: {e}"))?;
    let filename = format!(
        "ColkeApp_{}_{}.md",
        device.serial.replace(':', "_"),
        Local::now().format("%Y%m%d_%H%M%S")
    );
    let path = dir.join(filename);
    let content = export_device_markdown(device);
    fs::write(&path, content).map_err(|e| format!("Gagal menulis laporan: {e}"))?;
    Ok(path)
}

/// Exports full ColkeApp data (`history.json`, `settings.json`, `presets/`, `apk_backups/`)
/// into a portable `.zip` archive inside `exports/`.
pub fn export_full_backup_zip() -> Result<PathBuf, String> {
    let base = history_dir();
    let dir = exports_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder export: {e}"))?;
    let filename = format!(
        "ColkeApp_Backup_{}.zip",
        Local::now().format("%Y%m%d_%H%M%S")
    );
    let dest = dir.join(filename);
    export_full_backup_zip_from(&base, &dest)
}

pub fn export_full_backup_zip_from(base_dir: &Path, dest_zip: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder backup zip: {e}"))?;
    }
    let file =
        File::create(dest_zip).map_err(|e| format!("Gagal membuat file backup .zip: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for top_file in ["history.json", "settings.json"] {
        let p = base_dir.join(top_file);
        if p.is_file() {
            add_file_to_zip(&mut zip, &p, top_file, opts)?;
        }
    }
    for sub in ["presets", "apk_backups"] {
        let sub_dir = base_dir.join(sub);
        if sub_dir.is_dir() {
            add_dir_recursive_to_zip(&mut zip, base_dir, &sub_dir, opts)?;
        }
    }

    zip.finish()
        .map_err(|e| format!("Gagal menutup arsip backup .zip: {e}"))?;
    Ok(dest_zip.to_path_buf())
}

fn add_file_to_zip(
    zip: &mut ZipWriter<File>,
    file_path: &Path,
    archive_name: &str,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    let bytes = fs::read(file_path)
        .map_err(|e| format!("Gagal membaca {} untuk backup: {e}", file_path.display()))?;
    zip.start_file(archive_name, opts)
        .map_err(|e| format!("Gagal menambah entry zip {archive_name}: {e}"))?;
    zip.write_all(&bytes)
        .map_err(|e| format!("Gagal menulis data zip {archive_name}: {e}"))?;
    Ok(())
}

fn add_dir_recursive_to_zip(
    zip: &mut ZipWriter<File>,
    base_dir: &Path,
    cur_dir: &Path,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(cur_dir)
        .map_err(|e| format!("Gagal membaca folder {}: {e}", cur_dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            add_dir_recursive_to_zip(zip, base_dir, &p, opts)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(base_dir)
                .map_err(|e| format!("Path error: {e}"))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            add_file_to_zip(zip, &p, &rel_str, opts)?;
        }
    }
    Ok(())
}

/// Imports a ColkeApp `.zip` full backup safely (with zip-slip protection), merging device
/// histories, custom presets (sanitizing critical packages), and restoring APK backup folders.
pub fn import_full_backup_zip(
    zip_path: &Path,
    current_store: &mut HistoryStore,
) -> Result<BackupImportSummary, String> {
    let base = history_dir();
    let summary = import_full_backup_zip_into(zip_path, &base, current_store)?;
    save_history(current_store)?;
    Ok(summary)
}

pub fn import_full_backup_zip_into(
    zip_path: &Path,
    base_dir: &Path,
    current_store: &mut HistoryStore,
) -> Result<BackupImportSummary, String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Gagal membuka file backup {}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("File bukan arsip ZIP ColkeApp yang valid: {e}"))?;

    let mut devices_merged = 0usize;
    let mut presets_added = 0usize;
    let mut apk_files_restored = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entry ZIP #{i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let rel_norm = rel_path.to_string_lossy().replace('\\', "/");

        if rel_norm == "history.json" {
            let mut raw = String::new();
            entry
                .read_to_string(&mut raw)
                .map_err(|e| format!("Gagal membaca history.json dari ZIP: {e}"))?;
            let imported: HistoryStore = serde_json::from_str(&raw)
                .map_err(|e| format!("Format history.json di dalam ZIP tidak valid: {e}"))?;

            for (serial, imp_dev) in imported.devices {
                devices_merged += 1;
                if let Some(existing) = current_store.devices.get_mut(&serial) {
                    if imp_dev.last_seen > existing.last_seen {
                        existing.last_seen = imp_dev.last_seen;
                        existing.os_display = imp_dev.os_display;
                        existing.android_version = imp_dev.android_version;
                    }
                    if existing.initial_packages_snapshot.is_empty()
                        && !imp_dev.initial_packages_snapshot.is_empty()
                    {
                        existing.initial_package_count = imp_dev.initial_package_count;
                        existing.initial_packages_snapshot = imp_dev.initial_packages_snapshot;
                    }
                    for sess in imp_dev.sessions {
                        if !existing.sessions.iter().any(|s| s.id == sess.id) {
                            existing.sessions.push(sess);
                        }
                    }
                    if imp_dev.optimization_stats.total_reclaimed_bytes()
                        > existing.optimization_stats.total_reclaimed_bytes()
                    {
                        existing.optimization_stats = imp_dev.optimization_stats;
                    }
                } else {
                    current_store.devices.insert(serial, imp_dev);
                }
            }

            for mut preset in imported.custom_presets {
                preset.packages.retain(|pkg| {
                    !lookup_package_meta(pkg)
                        .map(|m| m.safety.is_blocked())
                        .unwrap_or(false)
                });
                let exists = current_store
                    .custom_presets
                    .iter()
                    .any(|p| p.id == preset.id || p.name == preset.name);
                if !exists {
                    current_store.custom_presets.push(preset);
                    presets_added += 1;
                }
            }
        } else if rel_norm.starts_with("apk_backups/") || rel_norm.starts_with("presets/") {
            let out_path = base_dir.join(&rel_path);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Gagal membuat folder restore: {e}"))?;
            }
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Gagal mengekstrak {rel_norm}: {e}"))?;
            fs::write(&out_path, buf)
                .map_err(|e| format!("Gagal menulis {}: {e}", out_path.display()))?;
            if rel_norm.ends_with(".apk") {
                apk_files_restored += 1;
            }
        }
    }

    Ok(BackupImportSummary {
        devices_merged,
        presets_added,
        apk_files_restored,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AdbConnectionState, CompatibilityStatus, OsFlavor};

    fn sample_device() -> DeviceInfo {
        DeviceInfo {
            serial: "597DYL7X5DYDTGNZ".into(),
            connection_state: AdbConnectionState::Device,
            manufacturer: "Xiaomi".into(),
            brand: "Xiaomi".into(),
            model: "2306EPN60G".into(),
            device_codename: "aristotle".into(),
            product_name: "aristotle_id".into(),
            android_version: "16".into(),
            sdk_int: 36,
            build_incremental: "OS3.0.301.0.WMFIDXM".into(),
            os_flavor: OsFlavor::HyperOS,
            os_display: "HyperOS (OS3.0.301.0.WMFIDXM)".into(),
            form_factor: crate::models::DeviceFormFactor::Phone,
            screen_size: Some((1220, 2712)),
            bootloader_state: "green".into(),
            users: vec![],
            storage: None,
            mdm_detected: false,
            can_restore_existing: true,
            compatibility: CompatibilityStatus::Supported,
            checks: vec![],
        }
    }

    #[test]
    fn records_debloat_with_apk_backup_and_tracks_restore() {
        let mut store = HistoryStore::default();
        let dev = sample_device();

        record_session(
            &mut store,
            &dev,
            Some("Anti-Game".into()),
            false,
            vec![
                ActionResultRecord {
                    package_name: "com.xiaomi.glgm".into(),
                    label: "Xiaomi Game Center".into(),
                    action: DebloatAction::UninstallUser0,
                    success: true,
                    raw_output: "Success".into(),
                    is_system: true,
                    restored: false,
                    backup_apk_dir: None,
                    size_bytes: 18_500_000,
                },
                ActionResultRecord {
                    package_name: "com.nebula.mahjongtile".into(),
                    label: "Mahjong Tile".into(),
                    action: DebloatAction::UninstallUser0,
                    success: true,
                    raw_output: "Success".into(),
                    is_system: false,
                    restored: false,
                    backup_apk_dir: Some("/tmp/backup/mahjong".into()),
                    size_bytes: 95_000_000,
                },
            ],
        );

        assert_eq!(
            store.devices[&dev.serial].active_debloated_packages().len(),
            2
        );

        record_session(
            &mut store,
            &dev,
            Some("Restore".into()),
            false,
            vec![ActionResultRecord {
                package_name: "com.nebula.mahjongtile".into(),
                label: "Mahjong Tile".into(),
                action: DebloatAction::RestoreExisting,
                success: true,
                raw_output: "Success".into(),
                is_system: false,
                restored: true,
                backup_apk_dir: Some("/tmp/backup/mahjong".into()),
                size_bytes: 95_000_000,
            }],
        );

        let remaining = store.devices[&dev.serial].active_debloated_packages();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].package_name, "com.xiaomi.glgm");
    }

    #[test]
    fn full_backup_zip_round_trip_merges_history_presets_and_apks() {
        let src_dir = std::env::temp_dir().join("colkeapp_test_zip_src");
        let dst_dir = std::env::temp_dir().join("colkeapp_test_zip_dst");
        let _ = fs::remove_dir_all(&src_dir);
        let _ = fs::remove_dir_all(&dst_dir);
        fs::create_dir_all(src_dir.join("apk_backups/SER123/com.demo.game")).unwrap();
        fs::write(
            src_dir.join("apk_backups/SER123/com.demo.game/base.apk"),
            b"fake-apk-bytes",
        )
        .unwrap();

        let mut store = HistoryStore::default();
        let dev = sample_device();
        record_session(
            &mut store,
            &dev,
            Some("Clean".into()),
            false,
            vec![ActionResultRecord {
                package_name: "com.xiaomi.glgm".into(),
                label: "Game Center".into(),
                action: DebloatAction::UninstallUser0,
                success: true,
                raw_output: "Success".into(),
                is_system: true,
                restored: false,
                backup_apk_dir: None,
                size_bytes: 12_000_000,
            }],
        );
        save_custom_preset(
            &mut store,
            "My Clean".into(),
            vec!["com.xiaomi.glgm".into(), "com.miui.securitycenter".into()],
        );
        save_history_to(&store, &src_dir.join("history.json")).unwrap();

        let zip_file = src_dir.join("backup.zip");
        export_full_backup_zip_from(&src_dir, &zip_file).unwrap();
        assert!(zip_file.is_file());

        let mut target_store = HistoryStore::default();
        let summary = import_full_backup_zip_into(&zip_file, &dst_dir, &mut target_store).unwrap();
        assert_eq!(summary.devices_merged, 1);
        assert_eq!(summary.presets_added, 1);
        assert_eq!(summary.apk_files_restored, 1);
        // Bootloop-critical package stripped during import!
        assert_eq!(
            target_store.custom_presets[0].packages,
            vec!["com.xiaomi.glgm".to_string()]
        );
        assert!(
            dst_dir
                .join("apk_backups/SER123/com.demo.game/base.apk")
                .is_file()
        );

        let _ = fs::remove_dir_all(&src_dir);
        let _ = fs::remove_dir_all(&dst_dir);
    }

    #[test]
    fn optimization_kpi_tracks_all_wins_and_backfills_legacy_history() {
        let mut store = HistoryStore::default();
        let dev = sample_device();

        // Simulate a legacy v1.5.2 history.json device (has DebloatSession, empty optimization_stats)
        store.devices.insert(
            dev.serial.clone(),
            DeviceHistory {
                serial: dev.serial.clone(),
                brand: dev.brand.clone(),
                model: dev.model.clone(),
                device_codename: dev.device_codename.clone(),
                os_display: dev.os_display.clone(),
                android_version: dev.android_version.clone(),
                first_seen: "2026-12-28 10:00:00".into(),
                last_seen: "2026-12-28 10:00:00".into(),
                initial_package_count: 180,
                initial_packages_snapshot: vec![],
                sessions: vec![DebloatSession {
                    id: "sess_legacy".into(),
                    timestamp: "2026-12-28 10:00:00".into(),
                    preset_name: Some("HyperOS Safe Clean".into()),
                    dry_run: false,
                    results: vec![ActionResultRecord {
                        package_name: "com.xiaomi.glgm".into(),
                        label: "Game Center".into(),
                        action: DebloatAction::UninstallUser0,
                        success: true,
                        raw_output: "Success".into(),
                        is_system: true,
                        restored: false,
                        backup_apk_dir: Some("/tmp/bkp".into()),
                        size_bytes: 250 * 1024 * 1024,
                    }],
                }],
                optimization_stats: OptimizationStats::default(),
            },
        );

        // Legacy backfill immediately sees the 250 MB bloatware win!
        let legacy_kpi = store.device_kpi(&dev.serial);
        assert!(legacy_kpi.has_any_win());
        assert_eq!(legacy_kpi.bloat_packages_removed, 1);
        assert_eq!(legacy_kpi.bloat_bytes_freed, 250 * 1024 * 1024);
        assert_eq!(legacy_kpi.apk_backups_saved, 1);

        // Now record cache, RAM (with before/after %), media, deep junk, ART boost & hibernate wins!
        record_cache_win(&mut store, &dev, 1536 * 1024 * 1024);
        record_memory_win(&mut store, &dev, 512 * 1024 * 1024, 86, 54);
        record_media_win(&mut store, &dev, 12, 12, 600 * 1024 * 1024);
        record_junk_win(&mut store, &dev, 7, 120 * 1024 * 1024);
        record_art_boost_win(&mut store, &dev, 30, "Fast ART Boost");
        record_hibernate_win(&mut store, &dev, 8);
        record_tune_win(&mut store, &dev, "Animation 0.5x + AdGuard DNS");

        let total = store.total_kpi();
        assert_eq!(total.cache_bytes_freed, 1536 * 1024 * 1024);
        assert_eq!(total.ram_bytes_freed, 512 * 1024 * 1024);
        assert_eq!(total.best_ram_before_pct, Some(86));
        assert_eq!(total.best_ram_after_pct, Some(54));
        assert_eq!(total.bloat_bytes_freed, 250 * 1024 * 1024);
        assert_eq!(total.files_and_junk_bytes(), 720 * 1024 * 1024);
        assert_eq!(total.art_apps_boosted, 30);
        assert_eq!(total.apps_hibernated, 8);
        assert_eq!(total.tune_applied_count, 1);
        assert_eq!(total.rank_tier().badge_id, "JUARA STORAGE");
        assert!(total.recent_wins.len() >= 7);

        let share = total.share_card_text("Xiaomi 13T", crate::i18n::Language::Id);
        assert!(share.contains("Anda Menang Banyak!!"));
        assert!(share.contains("RAM 86% -> 54%"));
        assert!(share.contains("Cache dibuang"));
        assert!(share.contains("Bloatware lenyap"));
    }
}
