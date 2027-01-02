#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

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

use chrono::Local;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderMode {
    WgpuHardware,
    GlowOpenGL,
    WgpuSoftwareWarp,
}

impl RenderMode {
    fn label(self) -> &'static str {
        match self {
            RenderMode::WgpuHardware => "WGPU Hardware (DX12/Vulkan/Metal)",
            RenderMode::GlowOpenGL => "OpenGL (Glow)",
            RenderMode::WgpuSoftwareWarp => "WGPU Software Fallback (WARP/CPU)",
        }
    }

    fn cli_flag(self) -> Option<&'static str> {
        match self {
            RenderMode::WgpuHardware => None,
            RenderMode::GlowOpenGL => Some("--glow"),
            RenderMode::WgpuSoftwareWarp => Some("--software"),
        }
    }
}

/// Detects `winit` single-EventLoop-per-process errors or mid-frame `egui-wgpu` panics
/// (such as Windows DX12/Vulkan staging-buffer device-loss panics — Metri Issue #25)
/// where a clean child respawn with the next renderer flag succeeds where in-process
/// EventLoop recreation cannot.
fn should_respawn_with_next_renderer(msg: &str, args: &[String]) -> bool {
    if args.iter().any(|a| a == "--no-respawn") {
        return false;
    }
    let low = msg.to_lowercase();
    low.contains("staging buffer")
        || low.contains("recreat")
        || low.contains("event loop")
        || low.contains("egui-wgpu")
        || low.contains("device is lost")
}

/// Computes the ordered renderer fallback chain based on CLI flags and OS.
///
/// Default order:
/// 1. Hardware `wgpu` (`DX12 | VULKAN` on Windows, `PRIMARY | GL` elsewhere)
/// 2. Native OpenGL (`eframe::Renderer::Glow`)
/// 3. Software `wgpu` (`DeviceType::Cpu` — Microsoft Basic Render Driver / WARP on Windows)
fn renderer_launch_plan(args: &[String]) -> Vec<RenderMode> {
    let force_software = args
        .iter()
        .any(|a| matches!(a.as_str(), "--software" | "--warp" | "--safe-mode"));
    let force_glow = args
        .iter()
        .any(|a| matches!(a.as_str(), "--glow" | "--opengl"));

    if force_software {
        vec![RenderMode::WgpuSoftwareWarp, RenderMode::GlowOpenGL]
    } else if force_glow {
        vec![
            RenderMode::GlowOpenGL,
            RenderMode::WgpuSoftwareWarp,
            RenderMode::WgpuHardware,
        ]
    } else {
        vec![
            RenderMode::WgpuHardware,
            RenderMode::GlowOpenGL,
            RenderMode::WgpuSoftwareWarp,
        ]
    }
}

/// Selects safe `wgpu` graphics backends per platform.
///
/// On Windows, `wgpu-hal`'s GLES/WGL backend (`Backends::GL`) is prone to `unwrap()` panics in
/// `wglMakeCurrent` on older Intel/AMD drivers and Remote Desktop sessions (Metri Issues #13/#14).
/// Restricting Windows `wgpu` to `DX12 | VULKAN` (unless `WGPU_BACKEND` is explicitly overridden)
/// avoids that path completely; if neither DX12 nor Vulkan hardware works, `main()` falls back to
/// `eframe::Renderer::Glow` (OpenGL) and finally to Windows' built-in Microsoft WARP software adapter.
fn preferred_wgpu_backends(
    is_windows: bool,
    software_only: bool,
    env_override: Option<wgpu::Backends>,
) -> wgpu::Backends {
    if let Some(explicit) = env_override {
        return explicit;
    }
    if is_windows {
        if software_only {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::DX12 | wgpu::Backends::VULKAN
        }
    } else {
        wgpu::Backends::PRIMARY | wgpu::Backends::GL
    }
}

fn build_native_options(mode: RenderMode) -> eframe::NativeOptions {
    let software_only = mode == RenderMode::WgpuSoftwareWarp;
    let renderer = match mode {
        RenderMode::GlowOpenGL => eframe::Renderer::Glow,
        RenderMode::WgpuHardware | RenderMode::WgpuSoftwareWarp => eframe::Renderer::Wgpu,
    };

    let mut wgpu_setup = WgpuSetupCreateNew::without_display_handle();
    wgpu_setup.instance_descriptor.backends = preferred_wgpu_backends(
        cfg!(target_os = "windows"),
        software_only,
        wgpu::Backends::from_env(),
    );
    if software_only {
        wgpu_setup.power_preference = wgpu::PowerPreference::LowPower;
        wgpu_setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            let compatible =
                |a: &&wgpu::Adapter| surface.map(|s| a.is_surface_supported(s)).unwrap_or(true);
            // Prefer CPU / Microsoft Basic Render Driver (WARP) software adapter first.
            if let Some(cpu) = adapters
                .iter()
                .find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu && compatible(a))
            {
                return Ok(cpu.clone());
            }
            if let Some(any_compat) = adapters.iter().find(compatible) {
                return Ok(any_compat.clone());
            }
            Err("No compatible software/WARP graphics adapter available.".to_string())
        }));
    }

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

fn format_panic_payload(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unexpected renderer panic".to_string()
    }
}

fn write_startup_error_log(attempts: &[(RenderMode, String)]) -> Option<PathBuf> {
    let mut body = String::new();
    body.push_str(&format!(
        "ColkeApp v{} Startup Diagnostic Log\nTimestamp : {}\nOS / Arch : {} / {}\n\n",
        network::APP_VERSION,
        Local::now().format("%Y-%m-%d %H:%M:%S %z"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    body.push_str("Renderer startup attempts:\n");
    for (idx, (mode, err)) in attempts.iter().enumerate() {
        body.push_str(&format!("  {}. [{}] {}\n", idx + 1, mode.label(), err));
    }
    body.push_str("\nTroubleshooting (Windows):\n");
    body.push_str(
        "  - Pastikan seluruh file ZIP sudah di-Extract All sebelum menjalankan ColkeApp.exe\n",
    );
    body.push_str("  - Coba jalankan Run-ColkeApp-SafeMode.bat (atau ColkeApp.exe --software)\n");
    body.push_str("  - Pastikan driver VGA/DirectX 12 atau OpenGL aktif\n");

    let primary = history::history_dir().join("startup-error.log");
    if let Some(parent) = primary.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::write(&primary, &body).is_ok() {
        return Some(primary);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let fallback = dir.join("colkeapp-startup-error.log");
        if fs::write(&fallback, &body).is_ok() {
            return Some(fallback);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn attach_parent_console_if_available() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    // SAFETY: Standard Win32 AttachConsole call; safe to ignore when launched without a parent console.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(target_os = "windows"))]
fn attach_parent_console_if_available() {}

#[cfg(target_os = "windows")]
fn show_windows_startup_error_dialog(summary: &str, log_path: Option<&std::path::Path>) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const MB_ICONERROR: u32 = 0x0000_0010;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            u_type: u32,
        ) -> i32;
    }

    let log_hint = log_path
        .map(|p| format!("\n\nLog error tersimpan di:\n{}", p.display()))
        .unwrap_or_default();
    let body = format!(
        "ColkeApp v{} gagal membuka jendela grafis di PC Windows ini.\n\n\
         Detail:\n{}{}\n\n\
         Solusi cepat:\n\
         1. Pastikan file ZIP sudah di-Extract All (jangan jalankan dari dalam ZIP).\n\
         2. Coba jalankan Run-ColkeApp-SafeMode.bat (mode grafis kompatibilitas).\n\
         3. Perbarui driver VGA/Display Windows bila perlu.",
        network::APP_VERSION,
        summary,
        log_hint
    );
    let title = format!(
        "ColkeApp v{} — Gagal Membuka Aplikasi",
        network::APP_VERSION
    );

    let wide_text: Vec<u16> = OsStr::new(&body).encode_wide().chain(Some(0)).collect();
    let wide_title: Vec<u16> = OsStr::new(&title).encode_wide().chain(Some(0)).collect();

    // SAFETY: Both pointers reference null-terminated UTF-16 buffers valid for the duration of the call.
    unsafe {
        let _ = MessageBoxW(
            core::ptr::null_mut(),
            wide_text.as_ptr(),
            wide_title.as_ptr(),
            MB_ICONERROR,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn show_windows_startup_error_dialog(_summary: &str, _log_path: Option<&std::path::Path>) {}

fn cleanup_stale_update_files_on_startup(args: &[String]) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let post_update = args.iter().any(|a| a == "--post-update-cleanup");
    std::thread::spawn(move || {
        let max_attempts = if post_update { 40 } else { 1 };
        for attempt in 0..max_attempts {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if network::cleanup_stale_update_siblings(&exe) == 0 {
                break;
            }
        }
    });
}

fn main() -> eframe::Result {
    init_tls();
    telemetry::install_panic_hook();

    let args: Vec<String> = std::env::args().skip(1).collect();
    cleanup_stale_update_files_on_startup(&args);
    if args.iter().any(|a| a == "--version" || a == "-V") {
        attach_parent_console_if_available();
        println!("ColkeApp v{}", network::APP_VERSION);
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        attach_parent_console_if_available();
        println!(
            "ColkeApp v{} — Safe Android Debloater",
            network::APP_VERSION
        );
        println!("Usage: ColkeApp [--check] [--glow | --software] [--version]");
        return Ok(());
    }
    if args.iter().any(|a| a == "--check") {
        attach_parent_console_if_available();
        run_cli_check();
        return Ok(());
    }

    let plan = renderer_launch_plan(&args);
    let mut attempts: Vec<(RenderMode, String)> = Vec::new();
    let mut last_err: Option<eframe::Error> = None;

    for (idx, mode) in plan.iter().copied().enumerate() {
        let run_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            eframe::run_native(
                "ColkeApp",
                build_native_options(mode),
                Box::new(|cc| Ok(Box::new(ColkeApp::new(cc)))),
            )
        }));

        let failed_msg = match run_result {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(err)) => {
                let msg = err.to_string();
                eprintln!("ColkeApp: {} failed ({msg})", mode.label());
                attempts.push((mode, msg.clone()));
                last_err = Some(err);
                msg
            }
            Err(panic_payload) => {
                let msg = format!("panic: {}", format_panic_payload(panic_payload.as_ref()));
                eprintln!("ColkeApp: {} panicked ({msg})", mode.label());
                attempts.push((mode, msg.clone()));
                msg
            }
        };

        if idx + 1 < plan.len() {
            let next_mode = plan[idx + 1];
            if should_respawn_with_next_renderer(&failed_msg, &args)
                && let Some(flag) = next_mode.cli_flag()
                && let Ok(exe) = std::env::current_exe()
                && std::process::Command::new(exe)
                    .args([flag, "--no-respawn"])
                    .spawn()
                    .is_ok()
            {
                eprintln!(
                    "ColkeApp: respawned clean process with fallback renderer {} ({flag}).",
                    next_mode.label()
                );
                return Ok(());
            }
            eprintln!(
                "ColkeApp: retrying with fallback renderer: {}...",
                next_mode.label()
            );
        }
    }

    let log_path = write_startup_error_log(&attempts);
    let summary = attempts
        .iter()
        .map(|(m, e)| format!("• {}: {}", m.label(), e))
        .collect::<Vec<_>>()
        .join("\n");
    show_windows_startup_error_dialog(&summary, log_path.as_deref());

    if let Some(err) = last_err {
        return Err(err);
    }
    Err(eframe::Error::AppCreation(Box::new(std::io::Error::other(
        summary,
    ))))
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
        let win = preferred_wgpu_backends(true, false, None);
        assert!(win.contains(wgpu::Backends::DX12));
        assert!(win.contains(wgpu::Backends::VULKAN));
        assert!(!win.contains(wgpu::Backends::GL));

        let win_sw = preferred_wgpu_backends(true, true, None);
        assert_eq!(win_sw, wgpu::Backends::DX12);

        let non_win = preferred_wgpu_backends(false, false, None);
        assert!(non_win.contains(wgpu::Backends::PRIMARY));

        let forced = preferred_wgpu_backends(true, false, Some(wgpu::Backends::GL));
        assert_eq!(forced, wgpu::Backends::GL);
    }

    #[test]
    fn renderer_launch_plan_supports_3_tier_fallback_and_cli_overrides() {
        assert_eq!(
            renderer_launch_plan(&[]),
            vec![
                RenderMode::WgpuHardware,
                RenderMode::GlowOpenGL,
                RenderMode::WgpuSoftwareWarp,
            ]
        );
        assert_eq!(
            renderer_launch_plan(&["--software".to_string()]),
            vec![RenderMode::WgpuSoftwareWarp, RenderMode::GlowOpenGL]
        );
        assert_eq!(
            renderer_launch_plan(&["--glow".to_string()]),
            vec![
                RenderMode::GlowOpenGL,
                RenderMode::WgpuSoftwareWarp,
                RenderMode::WgpuHardware,
            ]
        );
        assert!(should_respawn_with_next_renderer(
            "panic: Failed to create staging buffer for index data",
            &[]
        ));
        assert!(should_respawn_with_next_renderer(
            "EventLoopError: recreation attempt",
            &[]
        ));
        assert!(!should_respawn_with_next_renderer(
            "panic: Failed to create staging buffer for index data",
            &["--no-respawn".to_string()]
        ));
    }
}
