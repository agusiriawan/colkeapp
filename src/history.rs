use crate::models::{
    ActionResultRecord, AppSettings, DebloatAction, DebloatSession, DeviceHistory, DeviceInfo,
    HistoryStore, PackageEntry, Preset,
};
use chrono::Local;
use std::fs;
use std::path::PathBuf;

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

pub fn apk_backups_dir() -> PathBuf {
    history_dir().join("apk_backups")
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

    entry.sessions.push(DebloatSession {
        id: session_id,
        timestamp,
        preset_name,
        dry_run,
        results,
    });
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
        md.push_str("| Package | Label | Action | Type | Restore Method |\n");
        md.push_str("|---|---|---|---|---|\n");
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
                "| `{}` | {} | {} | {} | {} |\n",
                rec.package_name,
                rec.label,
                rec.action.label(),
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
            }],
        );

        let remaining = store.devices[&dev.serial].active_debloated_packages();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].package_name, "com.xiaomi.glgm");
    }
}
