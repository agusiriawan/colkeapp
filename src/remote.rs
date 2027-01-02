//! Built-in Live Android Screen Preview + Interactive Tap/Swipe/Key Remote over ADB,
//! plus 1-click `scrcpy` auto-discovery & high-FPS launcher.

use crate::adb::background_command;
use crate::models::DeviceFormFactor;
use chrono::Local;
use egui::{ColorImage, Pos2, Rect};
use image::imageops::FilterType;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// Maximum decoded preview width in pixels (keeps GPU texture upload crisp & fast).
const MAX_PREVIEW_WIDTH_PORTRAIT: u32 = 440;
/// Slightly wider cap for landscape Tablet / Car Head Unit / STB screens so fine text stays razor-sharp.
const MAX_PREVIEW_WIDTH_LANDSCAPE: u32 = 580;
/// Idle interval between background `screencap` frames while streaming.
const STREAM_INTERVAL_MS: u64 = 320;

/// One decoded frame from the connected Android phone.
pub struct RemoteFrame {
    pub color_image: ColorImage,
    pub device_width: u32,
    pub device_height: u32,
    pub capture_ms: u64,
}

enum CaptureMsg {
    Frame(RemoteFrame),
    Error(String),
}

/// Visual touch ripple shown on the live screen preview when the user taps or swipes.
#[derive(Debug, Clone)]
pub struct TouchFeedback {
    /// Normalized `[0.0..1.0]` start point inside the rendered image rect.
    pub start_norm: (f32, f32),
    /// Normalized `[0.0..1.0]` end point (present for swipes).
    pub end_norm: Option<(f32, f32)>,
    pub started_at: Instant,
}

/// Manages background live screen streaming (`adb exec-out screencap -p`) and
/// holds the latest GPU texture & device resolution for 1:1 tap/swipe mapping.
pub struct RemoteController {
    pub active: bool,
    pub serial: Option<String>,
    pub texture: Option<egui::TextureHandle>,
    pub device_width: u32,
    pub device_height: u32,
    pub last_capture_ms: u64,
    pub frame_count: u64,
    pub last_error: Option<String>,
    pub text_input: String,
    pub touch_feedback: Option<TouchFeedback>,
    pub drag_origin: Option<Pos2>,
    pub scrcpy_binary: Option<String>,
    pub scrcpy_checked: bool,

    stop_flag: Option<Arc<AtomicBool>>,
    wake_tx: Option<Sender<()>>,
    frame_rx: Option<Receiver<CaptureMsg>>,
}

impl Default for RemoteController {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteController {
    pub fn new() -> Self {
        Self {
            active: false,
            serial: None,
            texture: None,
            device_width: 0,
            device_height: 0,
            last_capture_ms: 0,
            frame_count: 0,
            last_error: None,
            text_input: String::new(),
            touch_feedback: None,
            drag_origin: None,
            scrcpy_binary: None,
            scrcpy_checked: false,
            stop_flag: None,
            wake_tx: None,
            frame_rx: None,
        }
    }

    pub fn ensure_scrcpy_checked(&mut self) {
        if !self.scrcpy_checked {
            self.scrcpy_binary = find_scrcpy_binary();
            self.scrcpy_checked = true;
        }
    }

    pub fn refresh_scrcpy(&mut self) {
        self.scrcpy_binary = find_scrcpy_binary();
        self.scrcpy_checked = true;
    }

    /// Starts (or switches) the background ADB live capture stream for `serial`.
    pub fn start(&mut self, adb_binary: String, serial: String) {
        if self.active && self.serial.as_deref() == Some(serial.as_str()) {
            self.request_refresh();
            return;
        }
        self.stop();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let (frame_tx, frame_rx) = mpsc::channel::<CaptureMsg>();
        let (wake_tx, wake_rx) = mpsc::channel::<()>();
        let serial_bg = serial.clone();

        thread::spawn(move || {
            let mut consecutive_errors: u32 = 0;
            while !stop_bg.load(Ordering::Relaxed) {
                let started = Instant::now();
                match capture_screen_frame(&adb_binary, &serial_bg) {
                    Ok(mut frame) => {
                        consecutive_errors = 0;
                        frame.capture_ms = started.elapsed().as_millis() as u64;
                        if frame_tx.send(CaptureMsg::Frame(frame)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        consecutive_errors = consecutive_errors.saturating_add(1);
                        let _ = frame_tx.send(CaptureMsg::Error(e));
                        if consecutive_errors >= 5 {
                            thread::sleep(Duration::from_millis(1200));
                        }
                    }
                }

                // Wait until either STREAM_INTERVAL_MS elapses or user interaction wakes us up.
                let _ = wake_rx.recv_timeout(Duration::from_millis(STREAM_INTERVAL_MS));
                // Drain extra queued wake signals so we capture one fresh frame promptly.
                while wake_rx.try_recv().is_ok() {}
            }
        });

        self.active = true;
        self.serial = Some(serial);
        self.last_error = None;
        self.frame_count = 0;
        self.stop_flag = Some(stop);
        self.wake_tx = Some(wake_tx);
        self.frame_rx = Some(frame_rx);
    }

    /// Cleanly terminates the background screen capture loop.
    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(w) = self.wake_tx.take() {
            let _ = w.send(());
        }
        self.frame_rx = None;
        self.active = false;
        self.drag_origin = None;
    }

    /// Nudges the capture thread to grab a fresh frame immediately.
    pub fn request_refresh(&self) {
        if let Some(w) = &self.wake_tx {
            let _ = w.send(());
        }
    }

    /// Drains any newly decoded frames from the background thread and uploads the
    /// newest frame to an `egui::TextureHandle`. Returns true if the screen updated.
    pub fn poll_frames(&mut self, ctx: &egui::Context) -> bool {
        let Some(rx) = &self.frame_rx else {
            return false;
        };
        let mut latest_frame: Option<RemoteFrame> = None;
        let mut latest_err: Option<String> = None;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                CaptureMsg::Frame(f) => {
                    latest_frame = Some(f);
                    latest_err = None;
                }
                CaptureMsg::Error(e) => {
                    latest_err = Some(e);
                }
            }
        }
        if let Some(f) = latest_frame {
            self.device_width = f.device_width;
            self.device_height = f.device_height;
            self.last_capture_ms = f.capture_ms;
            self.frame_count = self.frame_count.saturating_add(1);
            self.last_error = None;
            match &mut self.texture {
                Some(tex) => tex.set(f.color_image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "colke_live_device_screen",
                        f.color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
            return true;
        }
        if let Some(e) = latest_err {
            self.last_error = Some(e);
        }
        false
    }

    /// Sends a non-blocking tap (`input tap x y`) and triggers a quick frame refresh.
    pub fn send_tap(&mut self, adb_binary: String, serial: String, x: u32, y: u32) {
        let wake = self.wake_tx.clone();
        thread::spawn(move || {
            let xs = x.to_string();
            let ys = y.to_string();
            let _ = background_command(&adb_binary)
                .args(["-s", &serial, "shell", "input", "tap", &xs, &ys])
                .output();
            thread::sleep(Duration::from_millis(160));
            if let Some(w) = wake {
                let _ = w.send(());
            }
        });
    }

    /// Sends a non-blocking swipe (`input swipe x1 y1 x2 y2 duration_ms`) and refreshes.
    #[allow(clippy::too_many_arguments)]
    pub fn send_swipe(
        &mut self,
        adb_binary: String,
        serial: String,
        x1: u32,
        y1: u32,
        x2: u32,
        y2: u32,
        duration_ms: u32,
    ) {
        let wake = self.wake_tx.clone();
        thread::spawn(move || {
            let args = [
                "-s".to_string(),
                serial,
                "shell".to_string(),
                "input".to_string(),
                "swipe".to_string(),
                x1.to_string(),
                y1.to_string(),
                x2.to_string(),
                y2.to_string(),
                duration_ms.to_string(),
            ];
            let _ = background_command(&adb_binary).args(&args).output();
            thread::sleep(Duration::from_millis(180));
            if let Some(w) = wake {
                let _ = w.send(());
            }
        });
    }

    /// Sends an Android hardware/navigation keyevent (`KEYCODE_BACK`, `HOME`, `APP_SWITCH`, `POWER`, etc.).
    pub fn send_keyevent(&mut self, adb_binary: String, serial: String, keycode: &'static str) {
        let wake = self.wake_tx.clone();
        thread::spawn(move || {
            let _ = background_command(&adb_binary)
                .args(["-s", &serial, "shell", "input", "keyevent", keycode])
                .output();
            thread::sleep(Duration::from_millis(170));
            if let Some(w) = wake {
                let _ = w.send(());
            }
        });
    }

    /// Sends escaped text to the focused Android input field (`input text <escaped>`).
    pub fn send_text(&mut self, adb_binary: String, serial: String, text: String) {
        let escaped = escape_adb_input_text(&text);
        if escaped.is_empty() {
            return;
        }
        let wake = self.wake_tx.clone();
        thread::spawn(move || {
            let _ = background_command(&adb_binary)
                .args(["-s", &serial, "shell", "input", "text", &escaped])
                .output();
            thread::sleep(Duration::from_millis(170));
            if let Some(w) = wake {
                let _ = w.send(());
            }
        });
    }
}

impl Drop for RemoteController {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Captures one PNG screenshot via `adb -s <serial> exec-out screencap -p` and
/// decodes/downscales it into an `egui::ColorImage`.
pub fn capture_screen_frame(adb_binary: &str, serial: &str) -> Result<RemoteFrame, String> {
    let raw = capture_raw_png_bytes(adb_binary, serial)?;
    decode_png_to_remote_frame(&raw)
}

/// Raw binary-safe PNG bytes from `adb exec-out screencap -p`.
pub fn capture_raw_png_bytes(adb_binary: &str, serial: &str) -> Result<Vec<u8>, String> {
    let out = background_command(adb_binary)
        .args(["-s", serial, "exec-out", "screencap", "-p"])
        .output()
        .map_err(|e| format!("Gagal menjalankan screencap: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("screencap exit code {:?}", out.status.code())
        } else {
            err
        });
    }
    if out.stdout.len() < 24 || &out.stdout[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("Layar terkunci (FLAG_SECURE) atau output screencap kosong.".into());
    }
    Ok(out.stdout)
}

pub fn decode_png_to_remote_frame(bytes: &[u8]) -> Result<RemoteFrame, String> {
    let dyn_img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| format!("Decode PNG layar gagal: {e}"))?;
    let orig_w = dyn_img.width();
    let orig_h = dyn_img.height();

    let max_w = if orig_w > orig_h {
        MAX_PREVIEW_WIDTH_LANDSCAPE
    } else {
        MAX_PREVIEW_WIDTH_PORTRAIT
    };
    let preview = if orig_w > max_w {
        let ratio = max_w as f32 / orig_w as f32;
        let target_h = ((orig_h as f32 * ratio).round() as u32).max(1);
        dyn_img.resize_exact(max_w, target_h, FilterType::Triangle)
    } else {
        dyn_img
    };

    let rgba = preview.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok(RemoteFrame {
        color_image,
        device_width: orig_w,
        device_height: orig_h,
        capture_ms: 0,
    })
}

/// Saves a full-resolution PNG screenshot from the connected phone into Downloads
/// (or ColkeApp data directory if Downloads is unavailable).
pub fn save_device_screenshot(
    adb_binary: &str,
    serial: &str,
    device_label: &str,
) -> Result<PathBuf, String> {
    let bytes = capture_raw_png_bytes(adb_binary, serial)?;
    let dir = dirs::download_dir()
        .unwrap_or_else(crate::history::history_dir)
        .join("ColkeApp-Screenshots");
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder screenshot: {e}"))?;

    let safe_name: String = device_label
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let dest = dir.join(format!("ColkeApp_{safe_name}_{ts}.png"));
    fs::write(&dest, &bytes).map_err(|e| format!("Gagal menyimpan screenshot: {e}"))?;
    Ok(dest)
}

/// Maps a pointer position inside `image_rect` into exact Android display coordinates
/// `(px, py)` clamped to `[0..device_width-1, 0..device_height-1]`.
pub fn map_screen_point(
    pos: Pos2,
    image_rect: Rect,
    device_width: u32,
    device_height: u32,
) -> Option<(u32, u32)> {
    if device_width == 0
        || device_height == 0
        || image_rect.width() <= 1.0
        || image_rect.height() <= 1.0
    {
        return None;
    }
    let nx = ((pos.x - image_rect.left()) / image_rect.width()).clamp(0.0, 1.0);
    let ny = ((pos.y - image_rect.top()) / image_rect.height()).clamp(0.0, 1.0);
    let px = (nx * (device_width.saturating_sub(1)) as f32).round() as u32;
    let py = (ny * (device_height.saturating_sub(1)) as f32).round() as u32;
    Some((px, py))
}

/// Escapes text safely for `adb shell input text <arg>`.
pub fn escape_adb_input_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            ' ' => out.push_str("%s"),
            '\\' | '"' | '\'' | '`' | '$' | '&' | ';' | '|' | '(' | ')' | '<' | '>' | '*' | '?'
            | '~' | '#' | '!' => {
                out.push('\\');
                out.push(ch);
            }
            c if c.is_ascii() => out.push(c),
            _ => {}
        }
    }
    out
}

/// Discovers an installed `scrcpy` binary for optional 60fps ultra-low-latency mirroring.
pub fn find_scrcpy_binary() -> Option<String> {
    let bin_name = if cfg!(target_os = "windows") {
        "scrcpy.exe"
    } else {
        "scrcpy"
    };

    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(bin_name).to_string_lossy().to_string());
        candidates.push(
            dir.join("scrcpy")
                .join(bin_name)
                .to_string_lossy()
                .to_string(),
        );
    }

    #[cfg(target_os = "macos")]
    candidates.extend([
        "/opt/homebrew/bin/scrcpy".to_string(),
        "/usr/local/bin/scrcpy".to_string(),
    ]);

    #[cfg(target_os = "linux")]
    candidates.extend([
        "/usr/bin/scrcpy".to_string(),
        "/usr/local/bin/scrcpy".to_string(),
        "/snap/bin/scrcpy".to_string(),
    ]);

    #[cfg(target_os = "windows")]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(
                home.join("scoop\\shims\\scrcpy.exe")
                    .to_string_lossy()
                    .to_string(),
            );
        }
        candidates.extend([
            "C:\\scrcpy\\scrcpy.exe".to_string(),
            "C:\\ProgramData\\chocolatey\\bin\\scrcpy.exe".to_string(),
            "C:\\Program Files\\scrcpy\\scrcpy.exe".to_string(),
        ]);
    }

    for path in candidates {
        if Path::new(&path).is_file() {
            return Some(path);
        }
    }

    let lookup_cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    if let Ok(output) = background_command(lookup_cmd).arg("scrcpy").output()
        && output.status.success()
        && let Some(first) = String::from_utf8_lossy(&output.stdout).lines().next()
    {
        let p = first.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    None
}

/// Launches `scrcpy` attached to `serial`, passing ColkeApp's resolved `ADB` binary
/// and a clean form-factor-aware window title (`Phone`, `Tablet`, `STB`, `Head Unit`).
pub fn launch_scrcpy(
    scrcpy_bin: &str,
    adb_bin: &str,
    serial: &str,
    device_title: &str,
    form_factor: DeviceFormFactor,
) -> Result<String, String> {
    let tag = form_factor.scrcpy_tag();
    let title = format!("ColkeApp Remote — {tag} · {device_title}");
    background_command(scrcpy_bin)
        .env("ADB", adb_bin)
        .args(["-s", serial, "--window-title", &title])
        .spawn()
        .map_err(|e| format!("Gagal menjalankan scrcpy ({scrcpy_bin}): {e}"))?;
    Ok(format!("scrcpy diluncurkan untuk {tag} · {device_title}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_screen_coordinates_accurately_and_clamps() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 200.0), egui::vec2(200.0, 400.0));
        assert_eq!(
            map_screen_point(Pos2::new(100.0, 200.0), rect, 1080, 2400),
            Some((0, 0))
        );
        assert_eq!(
            map_screen_point(Pos2::new(200.0, 400.0), rect, 1080, 2400),
            Some((540, 1200))
        );
        assert_eq!(
            map_screen_point(Pos2::new(350.0, 700.0), rect, 1080, 2400),
            Some((1079, 2399))
        );
        assert_eq!(
            map_screen_point(Pos2::new(150.0, 250.0), rect, 0, 2400),
            None
        );
    }

    #[test]
    fn escapes_adb_input_text_safely() {
        assert_eq!(escape_adb_input_text("hello world"), "hello%sworld");
        assert_eq!(escape_adb_input_text("a&b;c$1(x)"), "a\\&b\\;c\\$1\\(x\\)");
        assert_eq!(escape_adb_input_text("line1\nline2"), "line1line2");
    }

    #[test]
    fn decodes_valid_png_into_remote_frame() {
        let img = image::RgbaImage::from_pixel(16, 32, image::Rgba([30, 67, 53, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let frame = decode_png_to_remote_frame(buf.get_ref()).unwrap();
        assert_eq!(frame.device_width, 16);
        assert_eq!(frame.device_height, 32);
        assert_eq!(frame.color_image.resolution(), [16, 32]);
    }
}
