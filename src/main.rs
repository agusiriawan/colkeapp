mod adb;
mod app;
mod experimental;
mod history;
mod i18n;
mod models;
mod network;
mod perf;
mod presets;
mod remote;
mod stb_flasher;
mod stb_ssh;
mod supported_devices;
mod telemetry;
mod ui;
mod wireless_qr;

use adb::AdbClient;
use app::ColkeApp;
use i18n::Language;
use network::{init_tls, load_cached_uad_database};
use presets::{builtin_presets, resolve_preset_matches};

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};

/// Selects safe `wgpu` graphics backends per platform.
///
/// On Windows, `wgpu-hal`'s GLES/WGL backend (`Backends::GL`) is prone to `unwrap()` panics in
/// `wglMakeCurrent` on older Intel/AMD drivers and Remote Desktop sessions (Metri Issues #13/#14).
/// Restricting Windows `wgpu` to `DX12 | VULKAN` (unless `WGPU_BACKEND` is explicitly overridden)
/// avoids that path completely; if neither DX12 nor Vulkan is available, `main()` falls back to
/// `eframe::Renderer::Glow` (native `egui_glow`/`glutin`).
fn preferred_wgpu_backends(
    is_windows: bool,
    env_override: Option<wgpu::Backends>,
) -> wgpu::Backends {
    if let Some(explicit) = env_override {
        return explicit;
    }
    if is_windows {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY | wgpu::Backends::GL
    }
}

fn build_native_options(renderer: eframe::Renderer) -> eframe::NativeOptions {
    let mut wgpu_setup = WgpuSetupCreateNew::without_display_handle();
    wgpu_setup.instance_descriptor.backends =
        preferred_wgpu_backends(cfg!(target_os = "windows"), wgpu::Backends::from_env());

    eframe::NativeOptions {
        renderer,
        viewport: egui::ViewportBuilder::default()
            .with_title("ColkeApp — Android Debloater")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([980.0, 660.0]),
        wgpu_options: WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(wgpu_setup),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    init_tls();
    telemetry::install_panic_hook();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        run_cli_check();
        return Ok(());
    }

    let force_glow = args.iter().any(|a| a == "--glow" || a == "--opengl");
    let primary_renderer = if force_glow {
        eframe::Renderer::Glow
    } else {
        eframe::Renderer::Wgpu
    };

    let res = eframe::run_native(
        "ColkeApp",
        build_native_options(primary_renderer),
        Box::new(|cc| Ok(Box::new(ColkeApp::new(cc)))),
    );

    if let Err(wgpu_err) = res {
        if primary_renderer == eframe::Renderer::Wgpu {
            eprintln!(
                "ColkeApp: wgpu renderer failed ({wgpu_err}); falling back to OpenGL (glow) renderer..."
            );
            return eframe::run_native(
                "ColkeApp",
                build_native_options(eframe::Renderer::Glow),
                Box::new(|cc| Ok(Box::new(ColkeApp::new(cc)))),
            );
        }
        return Err(wgpu_err);
    }

    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_wgpu_backends_exclude_unstable_gles_unless_overridden() {
        let win = preferred_wgpu_backends(true, None);
        assert!(win.contains(wgpu::Backends::DX12));
        assert!(win.contains(wgpu::Backends::VULKAN));
        assert!(!win.contains(wgpu::Backends::GL));

        let non_win = preferred_wgpu_backends(false, None);
        assert!(non_win.contains(wgpu::Backends::PRIMARY));

        let forced = preferred_wgpu_backends(true, Some(wgpu::Backends::GL));
        assert_eq!(forced, wgpu::Backends::GL);
    }
}
