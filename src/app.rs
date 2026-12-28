use crate::adb::{AdbClient, reveal_in_file_manager};
use crate::history::{
    export_full_backup_zip, import_full_backup_zip, load_history, load_settings, record_session,
    save_custom_preset, save_history, save_settings, upsert_device_snapshot,
};
use crate::i18n::{Language, tr};
use crate::models::{
    ActionResultRecord, AdbDeviceSummary, AppSettings, CompletionSummary, DebloatAction,
    DeviceInfo, HistoryStore, KnownPackageMeta, PackageEntry, Preset, UpdateCheckInfo,
    format_bytes,
};
use crate::network::{
    APP_VERSION, check_latest_github_release, download_official_platform_tools,
    load_cached_uad_database, sync_uad_database,
};
use crate::presets::{builtin_presets, import_preset_from_file, resolve_preset_matches};
use crate::ui::{
    ThemeColors, about_view, apply_pro_theme, badge, brand_emblem, compat_colors, device_view,
    history_view, kpi_card, packages_view, presets_view, primary_button, status_dot, wizard_bar,
};
use chrono::Local;
use egui::{Color32, CornerRadius, Frame, Margin, ProgressBar, RichText, ScrollArea, Stroke};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    DeviceCheck,
    Presets,
    Packages,
    History,
    About,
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
pub enum UsbGuideBrand {
    Xiaomi,
    Samsung,
    OppoRealme,
    VivoIqoo,
    InfinixTecno,
    PixelStock,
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
    UpdateCheckDone(Result<UpdateCheckInfo, String>),
    WirelessResult(Result<String, String>),
    ActionFinished {
        serial: String,
        preset_name: Option<String>,
        dry_run: bool,
        duration_ms: u128,
        results: Vec<ActionResultRecord>,
    },
    LogLine(String),
}

pub struct ColkeApp {
    pub active_tab: ActiveTab,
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
    pub wireless_connect_addr: String,
    pub wireless_pair_addr: String,
    pub wireless_pair_code: String,
    pub show_usb_guide_modal: bool,
    pub usb_guide_brand: UsbGuideBrand,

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

    // About & Info tab state
    pub about_subtab: AboutSubTab,
    pub supported_search_query: String,
    pub update_check_status: Option<Result<UpdateCheckInfo, String>>,

    pub pending_modal: Option<PendingActionModal>,
    pub completion_summary: Option<CompletionSummary>,
    pub toast: Option<(String, Color32)>,
    pub show_console: bool,
    pub logs: Vec<String>,

    preset_match_cache: HashMap<String, Vec<String>>,
    busy_message: Option<String>,
    hotplug_in_flight: bool,
    last_hotplug_poll: Instant,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl ColkeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = load_settings();
        apply_pro_theme(&cc.egui_ctx, settings.dark_mode);

        let adb = AdbClient::detect_default(settings.custom_adb_path.as_deref());
        let adb_path_input = adb.binary.clone();
        let history = load_history();
        let uad_db = load_cached_uad_database();
        let (tx, rx) = mpsc::channel();

        let mut app = Self {
            active_tab: ActiveTab::DeviceCheck,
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
            wizard_expanded: true,
            wizard_focused_step: None,
            wizard_preset_id: String::new(),
            show_wireless_modal: false,
            wireless_connect_addr: String::new(),
            wireless_pair_addr: String::new(),
            wireless_pair_code: String::new(),
            show_usb_guide_modal: false,
            usb_guide_brand: UsbGuideBrand::Xiaomi,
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
            about_subtab: AboutSubTab::AboutAndCredits,
            supported_search_query: String::new(),
            update_check_status: None,
            pending_modal: None,
            completion_summary: None,
            toast: None,
            show_console: false,
            logs: Vec::new(),
            preset_match_cache: HashMap::new(),
            busy_message: None,
            hotplug_in_flight: false,
            last_hotplug_poll: Instant::now(),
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
        app.trigger_full_refresh();
        app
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
        let brand_key = self
            .active_device_info
            .as_ref()
            .map(|d| d.os_flavor.brand_key())
            .unwrap_or("all");
        let list: Vec<Preset> = self
            .all_presets()
            .into_iter()
            .filter(|p| brand_key == "all" || p.matches_brand(brand_key))
            .collect();
        if list.is_empty() {
            self.all_presets()
        } else {
            list
        }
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

    pub fn trigger_check_updates(&mut self) {
        if self.is_busy() {
            return;
        }
        let lang = self.settings.language;
        self.busy_message = Some(
            tr(
                lang,
                "Mengecek rilis terbaru di GitHub...",
                "Checking latest release on GitHub...",
            )
            .into(),
        );
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(
                "Checking GitHub Releases API for latest ColkeApp version...".into(),
            ));
            let res = check_latest_github_release();
            let _ = tx.send(WorkerEvent::UpdateCheckDone(res));
        });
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
        self.busy_message = Some(format!("Pairing Wi-Fi ADB ({})...", addr.trim()));
        let adb = self.adb.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerEvent::LogLine(format!("-> adb pair {}", addr.trim())));
            let res = adb.pair_wireless(&addr, &code);
            let _ = tx.send(WorkerEvent::WirelessResult(res));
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
            let mut results = Vec::with_capacity(entries.len());
            for entry in entries {
                let _ = tx.send(WorkerEvent::LogLine(format!(
                    "-> {} : {}",
                    action.label(),
                    entry.package_name
                )));
                let rec = adb.execute_package_action(&serial, &entry, action, dry_run, auto_backup);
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
                            self.toast = Some((e, c.red));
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
                            self.toast = Some((e, c.red));
                        }
                    }
                }
                WorkerEvent::UpdateCheckDone(res) => {
                    self.busy_message = None;
                    match &res {
                        Ok(info) if info.is_newer => {
                            self.log(format!("Update available: {}", info.latest_tag));
                            self.toast = Some((
                                format!("Update ColkeApp {} tersedia di GitHub!", info.latest_tag),
                                c.amber,
                            ));
                        }
                        Ok(info) => {
                            self.log(format!(
                                "ColkeApp is up to date ({}).",
                                info.current_version
                            ));
                        }
                        Err(e) => {
                            self.log(format!("Update check failed: {e}"));
                        }
                    }
                    self.update_check_status = Some(res);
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
                            self.toast = Some((e, c.red));
                        }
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

                    self.active_device_info = device_info.map(|b| *b);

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
                            self.toast = Some((e, c.red));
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
            }
        }
    }

    fn render_backdrop(&self, ctx: &egui::Context, id: egui::Id) {
        let screen_rect = ctx.content_rect();
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                let _ = ui.allocate_response(screen_rect.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(
                        6,
                        9,
                        14,
                        if self.settings.dark_mode { 175 } else { 110 },
                    ),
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
                }

                ui.add_space(8.0);
                Frame::new()
                    .fill(c.bg_card_alt)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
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
            return;
        }
        let c = self.colors();
        let lang = self.settings.language;
        self.render_backdrop(ctx, backdrop_id);

        let mut close = false;
        let mut do_connect = None;
        let mut do_pair = None;
        let busy = self.is_busy();

        egui::Window::new(tr(
            lang,
            "Wireless ADB (Wi-Fi Debugging)",
            "Wireless ADB (Wi-Fi Debugging)",
        ))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(480.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Hubungkan HP Android tanpa kabel USB (Android 11+ Wireless Debugging pada jaringan Wi-Fi yang sama).",
                    "Connect Android wirelessly without a USB cable (Android 11+ Wireless Debugging on the same Wi-Fi).",
                ))
                .size(12.0)
                .color(c.text_secondary),
            );
            ui.add_space(10.0);

            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Langkah A — Pairing Perangkat Baru (sekali saja)",
                            "Step A — Pair New Device (first time only)",
                        ))
                        .strong()
                        .size(12.5)
                        .color(c.accent),
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Di HP: Opsi Pengembang -> Wireless Debugging -> Pair device with pairing code.",
                            "On Phone: Developer Options -> Wireless Debugging -> Pair device with pairing code.",
                        ))
                        .size(11.0)
                        .color(c.muted),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.wireless_pair_addr)
                                .desired_width(185.0)
                                .hint_text("192.168.1.25:37421"),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.wireless_pair_code)
                                .desired_width(110.0)
                                .hint_text("6-digit code"),
                        );
                        let ok = !busy
                            && !self.wireless_pair_addr.trim().is_empty()
                            && !self.wireless_pair_code.trim().is_empty();
                        if primary_button(ui, &c, "Pair", ok, c.accent_btn).clicked() {
                            do_pair = Some((
                                self.wireless_pair_addr.clone(),
                                self.wireless_pair_code.clone(),
                            ));
                        }
                    });
                });

            ui.add_space(10.0);

            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Langkah B — Connect (IP & Port Wireless Debugging)",
                            "Step B — Connect (Wireless Debugging IP & Port)",
                        ))
                        .strong()
                        .size(12.5)
                        .color(c.green),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.wireless_connect_addr)
                                .desired_width(295.0)
                                .hint_text("192.168.1.25:41283"),
                        );
                        let ok = !busy && !self.wireless_connect_addr.trim().is_empty();
                        if primary_button(ui, &c, "Connect", ok, c.accent_btn).clicked() {
                            do_connect = Some(self.wireless_connect_addr.clone());
                            close = true;
                        }
                    });
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                        close = true;
                    }
                });
            });
        });

        if close {
            self.show_wireless_modal = false;
        }
        if let Some((addr, code)) = do_pair {
            self.trigger_wireless_pair(addr, code);
        }
        if let Some(addr) = do_connect {
            self.trigger_wireless_connect(addr);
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
        let mut copied = false;

        egui::Window::new(tr(lang, "Ringkasan Debloat Selesai", "Debloat Complete"))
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
                            RichText::new(format!(
                                "{} • {}",
                                summary.os_display, summary.preset_name
                            ))
                            .size(11.5)
                            .color(c.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if summary.dry_run {
                            badge(ui, "DRY RUN", c.accent, c.blue_bg);
                        } else if summary.failed == 0 {
                            badge(ui, "100% SUKSES", c.green, c.green_bg);
                        } else {
                            badge(ui, &format!("{} FAIL", summary.failed), c.amber, c.amber_bg);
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
                            tr(lang, "Lihat History →", "View History →"),
                            true,
                            c.accent_btn,
                        )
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
}

impl eframe::App for ColkeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.maybe_poll_usb_hotplug(ui.ctx());
        if self.is_busy() {
            ui.ctx().request_repaint();
        }

        let c = self.colors();
        let lang = self.settings.language;

        // Top Chrome Bar
        egui::Panel::top("colke_top_bar")
            .frame(
                Frame::new()
                    .fill(c.bg_chrome)
                    .stroke(Stroke::new(1.0, c.border))
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    brand_emblem(ui, &c, 26.0);
                    ui.add_space(2.0);
                    ui.label(RichText::new("ColkeApp").size(16.5).strong().color(c.text));
                    badge(ui, &format!("v{APP_VERSION}"), c.accent, c.blue_bg);

                    ui.separator();

                    let selected_text = self
                        .selected_serial
                        .as_deref()
                        .and_then(|s| self.devices.iter().find(|d| d.serial == s))
                        .map(|d| d.display_name())
                        .unwrap_or_else(|| {
                            tr(lang, "Tidak ada HP terhubung", "No device connected").to_string()
                        });

                    let dot_color = match self.active_device_info.as_ref().map(|d| d.compatibility)
                    {
                        Some(crate::models::CompatibilityStatus::Supported) => c.green,
                        Some(crate::models::CompatibilityStatus::Partial) => c.amber,
                        Some(crate::models::CompatibilityStatus::Unsupported) => c.red,
                        None => c.muted,
                    };
                    status_dot(ui, dot_color, 3.5);

                    let mut changed_serial = None;
                    egui::ComboBox::from_id_salt("device_selector_v1")
                        .width(230.0)
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            if self.devices.is_empty() {
                                ui.label(tr(lang, "Belum ada perangkat ADB", "No ADB devices"));
                            } else {
                                for dev in &self.devices {
                                    let sel = self.selected_serial.as_deref() == Some(&dev.serial);
                                    if ui.selectable_label(sel, dev.display_name()).clicked() {
                                        changed_serial = Some(dev.serial.clone());
                                    }
                                }
                            }
                        });
                    if let Some(new_ser) = changed_serial {
                        self.selected_serial = Some(new_ser);
                        self.wizard_focused_step = None;
                        self.trigger_full_refresh();
                    }

                    if let Some(info) = &self.active_device_info {
                        let (fg, bg, _) = compat_colors(&c, info.compatibility);
                        let short = match info.compatibility {
                            crate::models::CompatibilityStatus::Supported => "SUPPORTED",
                            crate::models::CompatibilityStatus::Partial => "PARTIAL",
                            crate::models::CompatibilityStatus::Unsupported => "NOT READY",
                        };
                        badge(ui, short, fg, bg);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Theme switcher (Dark / Light)
                        let theme_lbl = if self.settings.dark_mode {
                            "Dark"
                        } else {
                            "Light"
                        };
                        if ui
                            .button(theme_lbl)
                            .on_hover_text(tr(
                                lang,
                                "Ganti tema Dark / Light",
                                "Toggle Dark / Light theme",
                            ))
                            .clicked()
                        {
                            self.settings.dark_mode = !self.settings.dark_mode;
                            apply_pro_theme(ui.ctx(), self.settings.dark_mode);
                            self.persist_settings();
                        }

                        // Language switcher (ID / EN)
                        if ui
                            .button(self.settings.language.code())
                            .on_hover_text("Switch Language (Indonesia / English)")
                            .clicked()
                        {
                            self.settings.language = self.settings.language.toggle();
                            self.persist_settings();
                        }

                        if ui
                            .button(if self.show_console {
                                tr(lang, "Tutup Log", "Hide Log")
                            } else {
                                "Console"
                            })
                            .clicked()
                        {
                            self.show_console = !self.show_console;
                        }

                        if ui.button("Wi-Fi ADB").clicked() {
                            self.show_wireless_modal = true;
                        }

                        if ui
                            .add_enabled(!self.is_busy(), egui::Button::new("Refresh"))
                            .clicked()
                        {
                            self.trigger_full_refresh();
                        }

                        if let Some(msg) = &self.busy_message {
                            ui.spinner();
                            ui.label(RichText::new(msg).size(11.5).color(c.accent));
                        }
                    });
                });
            });

        // Bottom Console Drawer
        if self.show_console {
            egui::Panel::bottom("colke_console_panel")
                .resizable(true)
                .default_size(144.0)
                .frame(
                    Frame::new()
                        .fill(if c.dark {
                            Color32::from_rgb(10, 13, 19)
                        } else {
                            Color32::from_rgb(236, 240, 246)
                        })
                        .stroke(Stroke::new(1.0, c.border))
                        .inner_margin(Margin::same(10)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ADB ACTIVITY CONSOLE")
                                .size(11.0)
                                .strong()
                                .color(c.accent),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Clear").clicked() {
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

        // Left Navigation Sidebar
        egui::Panel::left("colke_sidebar")
            .resizable(false)
            .exact_size(204.0)
            .frame(
                Frame::new()
                    .fill(c.bg_chrome)
                    .stroke(Stroke::new(1.0, c.border))
                    .inner_margin(Margin::same(12)),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr(lang, "NAVIGASI", "NAVIGATION"))
                        .size(10.5)
                        .strong()
                        .color(c.muted),
                );
                ui.add_space(8.0);

                let active_pkg_n = self.packages.iter().filter(|p| p.is_installed_u0).count();
                let preset_n = self.recommended_presets_for_active_device().len();
                let hist_n = self.history.devices.len();

                let dev_badge = match self.active_device_info.as_ref().map(|d| d.compatibility) {
                    Some(crate::models::CompatibilityStatus::Supported) => Some(("OK", c.green)),
                    Some(crate::models::CompatibilityStatus::Partial) => Some(("!", c.amber)),
                    Some(crate::models::CompatibilityStatus::Unsupported) => Some(("✕", c.red)),
                    None => None,
                };

                nav_item(
                    ui,
                    &c,
                    &mut self.active_tab,
                    ActiveTab::DeviceCheck,
                    tr(lang, "Device Check", "Device Check"),
                    dev_badge.map(|(t, col)| (t.to_string(), col)),
                );
                nav_item(
                    ui,
                    &c,
                    &mut self.active_tab,
                    ActiveTab::Presets,
                    "Quick Presets",
                    Some((preset_n.to_string(), c.accent)),
                );
                nav_item(
                    ui,
                    &c,
                    &mut self.active_tab,
                    ActiveTab::Packages,
                    "Packages",
                    if active_pkg_n > 0 {
                        Some((active_pkg_n.to_string(), c.muted))
                    } else {
                        None
                    },
                );
                nav_item(
                    ui,
                    &c,
                    &mut self.active_tab,
                    ActiveTab::History,
                    "History",
                    if hist_n > 0 {
                        Some((hist_n.to_string(), c.muted))
                    } else {
                        None
                    },
                );

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                nav_item(
                    ui,
                    &c,
                    &mut self.active_tab,
                    ActiveTab::About,
                    tr(lang, "About & Info", "About & Info"),
                    Some((format!("v{APP_VERSION}"), c.accent)),
                );

                // Anchored bottom status card
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            if let Some(info) = &self.active_device_info {
                                ui.horizontal(|ui| {
                                    status_dot(ui, c.green, 3.0);
                                    ui.label(
                                        RichText::new(info.friendly_title()).strong().size(12.0),
                                    );
                                });
                                ui.label(RichText::new(&info.os_display).size(10.5).color(c.muted));
                                if let Some(st) = &info.storage {
                                    ui.add_space(5.0);
                                    let frac = (st.use_percent as f32 / 100.0).clamp(0.0, 1.0);
                                    ui.add(
                                        ProgressBar::new(frac)
                                            .desired_height(6.0)
                                            .corner_radius(CornerRadius::same(3)),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} / {} ({}%)",
                                            st.used, st.size, st.use_percent
                                        ))
                                        .size(10.0)
                                        .color(c.muted),
                                    );
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    status_dot(ui, c.muted, 3.0);
                                    ui.label(
                                        RichText::new(tr(lang, "Belum terhubung", "Not connected"))
                                            .size(11.5)
                                            .color(c.muted),
                                    );
                                });
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Colok USB / Wi-Fi ADB",
                                        "Plug USB / Wi-Fi ADB",
                                    ))
                                    .size(10.5)
                                    .color(c.muted),
                                );
                            }
                        });
                });
            });

        // Main Workspace
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.bg_canvas)
                    .inner_margin(Margin::same(16)),
            )
            .show(ui, |ui| {
                wizard_bar::render(self, ui);
                ui.add_space(12.0);

                if let Some((msg, color)) = self.toast.clone() {
                    Frame::new()
                        .fill(c.bg_card)
                        .stroke(Stroke::new(1.0, color))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                status_dot(ui, color, 3.0);
                                ui.label(RichText::new(msg).color(color).strong().size(12.5));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("✕").clicked() {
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
                    ActiveTab::About => about_view::render(self, ui),
                }
            });

        let scope = ui.scope_id();
        self.render_confirmation_modal(ui.ctx(), scope.with("modal_confirm_bg"));
        self.render_wireless_modal(ui.ctx(), scope.with("modal_wireless_bg"));
        self.render_usb_guide_modal(ui.ctx(), scope.with("modal_usb_guide_bg"));
        self.render_completion_summary_modal(ui.ctx(), scope.with("modal_summary_bg"));
    }
}

fn nav_item(
    ui: &mut egui::Ui,
    c: &ThemeColors,
    current: &mut ActiveTab,
    target: ActiveTab,
    label: &str,
    right_badge: Option<(String, Color32)>,
) {
    let selected = *current == target;
    let width = ui.available_width();
    let height = 34.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *current = target;
    }

    let bg = if selected {
        c.blue_bg
    } else if resp.hovered() {
        c.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(7), bg);

    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 2.0, rect.top() + 7.0),
            egui::vec2(3.0, height - 14.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), c.accent);
    }

    let text_col = if selected { c.text } else { c.text_secondary };
    painter.text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        text_col,
    );

    if let Some((b_text, b_col)) = right_badge {
        painter.text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            b_text,
            egui::FontId::proportional(11.0),
            b_col,
        );
    }

    ui.add_space(3.0);
}
