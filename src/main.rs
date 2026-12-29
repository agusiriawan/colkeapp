mod adb;
mod app;
mod history;
mod i18n;
mod models;
mod network;
mod perf;
mod presets;
mod remote;
mod telemetry;
mod ui;

use adb::AdbClient;
use app::ColkeApp;
use i18n::Language;
use network::{init_tls, load_cached_uad_database};
use presets::{builtin_presets, resolve_preset_matches};

fn main() -> eframe::Result {
    init_tls();
    telemetry::install_panic_hook();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        run_cli_check();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ColkeApp — Android Debloater")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([980.0, 660.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ColkeApp",
        options,
        Box::new(|cc| Ok(Box::new(ColkeApp::new(cc)))),
    )
}

fn run_cli_check() {
    let settings = history::load_settings();
    let adb = AdbClient::detect_default(settings.custom_adb_path.as_deref());
    let uad_db = load_cached_uad_database();

    println!("ColkeApp v{} Diagnostic Check", network::APP_VERSION);
    println!("ADB binary : {}", adb.binary);
    println!("UAD-ng DB  : {} cached packages", uad_db.len());
    match adb.check_version() {
        Ok(v) => println!("ADB version: {v}"),
        Err(e) => {
            eprintln!("ADB error  : {e}");
            std::process::exit(1);
        }
    }

    let devices = match adb.list_devices() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to list devices: {e}");
            std::process::exit(1);
        }
    };

    if devices.is_empty() {
        println!("No Android devices connected.");
        return;
    }

    for dev in &devices {
        println!(
            "\n=== Device: {} ({}) ===",
            dev.display_name(),
            dev.state.label()
        );
        let info = adb.inspect_device(dev);
        println!("Verdict    : {}", info.compatibility.label(Language::En));
        println!(
            "OS         : {} | Android {} (API {})",
            info.os_display, info.android_version, info.sdk_int
        );
        if let Some(st) = &info.storage {
            println!(
                "Storage    : {} / {} ({}% used, {} free)",
                st.used, st.size, st.use_percent, st.available
            );
        }
        for c in &info.checks {
            println!("  [{:?}] {} — {}", c.level, c.title, c.detail);
        }

        if matches!(info.connection_state, models::AdbConnectionState::Device) {
            match adb.scan_packages(&dev.serial, true, &uad_db) {
                Ok(pkgs) => {
                    let active = pkgs.iter().filter(|p| p.is_installed_u0).count();
                    let games: Vec<&models::PackageEntry> = pkgs
                        .iter()
                        .filter(|p| p.is_installed_u0 && p.is_game_detected())
                        .collect();
                    println!(
                        "Packages   : {} total ({} active User 0)",
                        pkgs.len(),
                        active
                    );
                    println!("Games/Auto : {}", games.len());
                    for g in &games {
                        println!(
                            "  - {} [{}] (installer={:?}, launches={})",
                            g.package_name,
                            g.display_label(),
                            g.installer,
                            g.launch_count
                        );
                    }
                    println!("Matching Quick Presets:");
                    for preset in builtin_presets()
                        .into_iter()
                        .filter(|p| p.matches_brand(info.os_flavor.brand_key()))
                    {
                        let m = resolve_preset_matches(&preset, &pkgs);
                        println!("  - {} => {} packages matched", preset.name, m.len());
                    }
                }
                Err(e) => eprintln!("Scan packages error: {e}"),
            }
        }
    }
}
