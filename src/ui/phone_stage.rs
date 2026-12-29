//! Signature Left Persistent Phone Preview Stage:
//! - Realistic vector Android smartphone chassis with smooth animated USB-C insertion cue
//!   when waiting for connection (Standby), snapped cable/Wi-Fi indicator when connected.
//! - Toggleable **Device Info** vs **Live Remote** screen mirror right inside the bezel
//!   with direct mouse tap, click-drag swipe, Android nav keys, text send, PNG snapshot,
//!   and 1-click `scrcpy` (60fps) launch.

use crate::app::{ColkeApp, PhoneStageMode, SetupBrand};
use crate::i18n::{Language, tr};
use crate::models::{AdbConnectionState, CompatibilityStatus};
use crate::remote::{TouchFeedback, map_screen_point};
use crate::ui::{ThemeColors, badge, compat_colors, primary_button, status_dot};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use std::time::{Duration, Instant};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    // Ensure scrcpy availability is detected once cheaply.
    app.remote.ensure_scrcpy_checked();

    let connected_authorized = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Device);
    let is_unauthorized = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Unauthorized);
    let is_wireless = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.serial.contains(':'));
    let adb_missing = app.adb_version_text.starts_with("Error:");

    // Auto-stop live screen capture when device disconnects or user switches back to Info mode.
    if !connected_authorized || app.phone_stage_mode != PhoneStageMode::LiveRemote {
        if app.remote.active {
            app.remote.stop();
        }
    } else if let Some(serial) = app.selected_serial.clone() {
        app.remote.start(app.adb.binary.clone(), serial);
        if app.remote.poll_frames(ui.ctx()) {
            ui.ctx().request_repaint();
        }
        // Keep polling smoothly while streaming live remote frames.
        ui.ctx().request_repaint_after(Duration::from_millis(80));
    }

    ui.vertical_centered(|ui| {
        // 1. Multi-device compact selector (when 1+ devices detected)
        if !app.devices.is_empty() {
            ui.horizontal(|ui| {
                let dot_col = if connected_authorized {
                    c.green
                } else if is_unauthorized {
                    c.amber
                } else {
                    c.muted
                };
                status_dot(ui, dot_col, 3.2);

                let selected_text = app
                    .selected_serial
                    .as_deref()
                    .and_then(|s| app.devices.iter().find(|d| d.serial == s))
                    .map(|d| d.display_name())
                    .unwrap_or_else(|| {
                        tr(lang, "Pilih perangkat...", "Select device...").to_string()
                    });

                let mut changed_serial = None;
                egui::ComboBox::from_id_salt("stage_device_selector")
                    .width((ui.available_width() - 24.0).max(160.0))
                    .selected_text(RichText::new(selected_text).size(11.5))
                    .show_ui(ui, |ui| {
                        for dev in &app.devices {
                            let sel = app.selected_serial.as_deref() == Some(&dev.serial);
                            if ui.selectable_label(sel, dev.display_name()).clicked() {
                                changed_serial = Some(dev.serial.clone());
                            }
                        }
                    });
                if let Some(new_ser) = changed_serial {
                    app.remote.stop();
                    app.selected_serial = Some(new_ser);
                    app.wizard_focused_step = None;
                    app.trigger_full_refresh();
                }
            });
            ui.add_space(6.0);
        }

        // 2. Mode switcher pill bar (only when connected & authorized)
        if connected_authorized {
            render_mode_switcher(app, ui, &c, lang);
            ui.add_space(8.0);
        } else {
            ui.add_space(16.0);
        }

        // 3. Responsive Smartphone Chassis + Bottom Cable/Remote Dock
        let avail_h = ui.available_height();
        let in_live_remote =
            connected_authorized && app.phone_stage_mode == PhoneStageMode::LiveRemote;
        let footer_reserve = if in_live_remote { 124.0 } else { 90.0 };
        let phone_h = (avail_h - footer_reserve).clamp(320.0, 444.0);
        let phone_w = (phone_h * 0.495).clamp(168.0, 222.0);

        let (chassis_rect, screen_rect, port_center) =
            paint_phone_chassis(ui, &c, Vec2::new(phone_w, phone_h));

        if in_live_remote {
            render_live_remote_screen(app, ui, &c, lang, screen_rect);
            ui.add_space(8.0);
            render_remote_controls_dock(app, ui, &c, lang);
        } else if connected_authorized {
            render_connected_info_screen(app, ui, &c, lang, screen_rect);
            if is_wireless {
                paint_wireless_indicator(ui, &c, chassis_rect);
            } else {
                paint_usb_cable(ui, &c, port_center, CableState::Connected);
            }
        } else if is_unauthorized {
            render_unauthorized_screen(ui, lang, screen_rect);
            paint_usb_cable(ui, &c, port_center, CableState::Unauthorized);
        } else {
            let brand = app.setup_brand;
            let action = render_standby_screen(ui, lang, screen_rect, brand, adb_missing);
            if let Some(act) = action {
                match act {
                    StandbyScreenAction::DownloadAdb => app.trigger_download_adb(),
                    StandbyScreenAction::OpenUsbGuide => app.show_usb_guide_modal = true,
                    StandbyScreenAction::Rescan => app.trigger_full_refresh(),
                }
            }
            paint_usb_cable(ui, &c, port_center, CableState::Waiting);
        }
    });
}

enum StandbyScreenAction {
    DownloadAdb,
    OpenUsbGuide,
    Rescan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CableState {
    Waiting,
    Unauthorized,
    Connected,
}

fn render_mode_switcher(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let dark_pill_fill = if c.dark {
        Color32::from_rgb(30, 88, 66)
    } else {
        Color32::from_rgb(30, 67, 53)
    };
    let on_dark = Color32::from_rgb(244, 250, 247);

    ui.horizontal(|ui| {
        Frame::new()
            .fill(c.bg_card_alt)
            .stroke(Stroke::new(1.0, c.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let info_active = app.phone_stage_mode == PhoneStageMode::DeviceInfo;
                let remote_active = app.phone_stage_mode == PhoneStageMode::LiveRemote;

                let info_btn = egui::Button::new(
                    RichText::new(tr(lang, "Info HP", "Device"))
                        .size(11.5)
                        .strong()
                        .color(if info_active {
                            on_dark
                        } else {
                            c.text_secondary
                        }),
                )
                .fill(if info_active {
                    dark_pill_fill
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6));
                if ui.add(info_btn).clicked() {
                    app.phone_stage_mode = PhoneStageMode::DeviceInfo;
                }

                let remote_lbl = if remote_active {
                    "● Live Remote"
                } else {
                    "Live Remote"
                };
                let remote_btn = egui::Button::new(
                    RichText::new(remote_lbl)
                        .size(11.5)
                        .strong()
                        .color(if remote_active {
                            on_dark
                        } else {
                            c.text_secondary
                        }),
                )
                .fill(if remote_active {
                    dark_pill_fill
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6));
                if ui
                    .add(remote_btn)
                    .on_hover_text(tr(
                        lang,
                        "Preview layar HP live & kontrol langsung dengan klik/tap atau drag/swipe.",
                        "Live phone screen preview with direct click/tap & drag/swipe control.",
                    ))
                    .clicked()
                {
                    app.phone_stage_mode = PhoneStageMode::LiveRemote;
                }
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let has_scrcpy = app.remote.scrcpy_binary.is_some();
            let scrcpy_btn = egui::Button::new(
                RichText::new(if has_scrcpy { "▶ scrcpy" } else { "scrcpy" })
                    .size(11.0)
                    .strong()
                    .color(if has_scrcpy {
                        c.green
                    } else {
                        c.text_secondary
                    }),
            )
            .fill(if has_scrcpy { c.green_bg } else { c.bg_card })
            .stroke(Stroke::new(
                1.0,
                if has_scrcpy { c.green_border } else { c.border },
            ))
            .corner_radius(CornerRadius::same(7));

            if ui
                .add(scrcpy_btn)
                .on_hover_text(if has_scrcpy {
                    tr(
                        lang,
                        "Buka mirror layar 60fps via scrcpy (menggunakan ADB ColkeApp).",
                        "Launch 60fps low-latency mirroring via scrcpy (reusing ColkeApp's ADB).",
                    )
                } else {
                    tr(
                        lang,
                        "scrcpy belum terpasang — klik untuk melihat panduan instalasi cepat 1-baris.",
                        "scrcpy not found — click for 1-line install instructions.",
                    )
                })
                .clicked()
            {
                app.trigger_launch_scrcpy();
            }
        });
    });
}

/// Allocates and paints the realistic vector Android smartphone bezel, side keys,
/// top camera pill, and USB-C charging port recess. Returns `(chassis_rect, inner_screen_rect, port_center)`.
fn paint_phone_chassis(ui: &mut Ui, c: &ThemeColors, size: Vec2) -> (Rect, Rect, Pos2) {
    // Allocate slightly wider for protruding physical buttons
    let alloc = Vec2::new(size.x + 10.0, size.y + 4.0);
    let (outer, _) = ui.allocate_exact_size(alloc, Sense::hover());
    let chassis = Rect::from_center_size(outer.center(), size);
    let screen = chassis.shrink(8.5);
    let p = ui.painter();

    // Soft studio drop shadow
    let shadow_col = if c.dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 110)
    } else {
        Color32::from_rgba_unmultiplied(20, 42, 34, 34)
    };
    p.rect_filled(
        chassis.translate(Vec2::new(0.0, 5.0)).expand(2.0),
        CornerRadius::same(32),
        shadow_col,
    );

    // Side physical buttons (left volume rocker + right power key)
    let btn_col = Color32::from_rgb(28, 46, 40);
    let vol_up = Rect::from_min_size(
        Pos2::new(chassis.left() - 3.5, chassis.top() + size.y * 0.22),
        Vec2::new(3.5, size.y * 0.085),
    );
    let vol_dn = Rect::from_min_size(
        Pos2::new(chassis.left() - 3.5, chassis.top() + size.y * 0.325),
        Vec2::new(3.5, size.y * 0.085),
    );
    let pwr = Rect::from_min_size(
        Pos2::new(chassis.right(), chassis.top() + size.y * 0.28),
        Vec2::new(3.5, size.y * 0.11),
    );
    p.rect_filled(vol_up, CornerRadius::same(2), btn_col);
    p.rect_filled(vol_dn, CornerRadius::same(2), btn_col);
    p.rect_filled(pwr, CornerRadius::same(2), btn_col);

    // Outer anodized chassis body
    let bezel_fill = Color32::from_rgb(24, 42, 36);
    let bezel_rim = Color32::from_rgb(50, 76, 67);
    p.rect_filled(chassis, CornerRadius::same(28), bezel_fill);
    p.rect_stroke(
        chassis,
        CornerRadius::same(28),
        Stroke::new(1.5, bezel_rim),
        StrokeKind::Inside,
    );

    // Inner OLED screen background (matching the iconic deep forest-emerald display)
    let oled_bg = Color32::from_rgb(27, 53, 45);
    p.rect_filled(screen, CornerRadius::same(21), oled_bg);
    p.rect_stroke(
        screen,
        CornerRadius::same(21),
        Stroke::new(1.0, Color32::from_rgb(16, 32, 27)),
        StrokeKind::Inside,
    );

    // Top speaker / camera notch pill
    let notch_w = (size.x * 0.28).clamp(44.0, 62.0);
    let notch_rect = Rect::from_center_size(
        Pos2::new(chassis.center().x, screen.top() + 10.0),
        Vec2::new(notch_w, 9.0),
    );
    p.rect_filled(
        notch_rect,
        CornerRadius::same(5),
        Color32::from_rgb(14, 26, 22),
    );
    p.circle_filled(
        Pos2::new(notch_rect.right() - 8.0, notch_rect.center().y),
        2.3,
        Color32::from_rgb(38, 66, 58),
    );

    // Bottom USB-C charging port recess on bezel bottom edge
    let port_center = Pos2::new(chassis.center().x, chassis.bottom());
    let port_slot = Rect::from_center_size(
        Pos2::new(port_center.x, chassis.bottom() - 2.0),
        Vec2::new(20.0, 3.5),
    );
    p.rect_filled(
        port_slot,
        CornerRadius::same(2),
        Color32::from_rgb(12, 21, 18),
    );

    (chassis, screen, port_center)
}

fn render_standby_screen(
    ui: &mut Ui,
    lang: Language,
    screen: Rect,
    brand: SetupBrand,
    adb_missing: bool,
) -> Option<StandbyScreenAction> {
    let t = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(Duration::from_millis(33));

    let pulse = ((t * 2.8).sin() * 0.5 + 0.5) as f32;
    let p = ui.painter();

    // 1. Pulsing amber `• STANDBY` header
    let status_y = screen.top() + screen.height() * 0.21;
    let dot_col = Color32::from_rgb(232, 162, 54);
    let glow_alpha = (50.0 + pulse * 85.0) as u8;
    let dot_pos = Pos2::new(screen.center().x - 36.0, status_y);
    p.circle_filled(
        dot_pos,
        5.5,
        Color32::from_rgba_unmultiplied(232, 162, 54, glow_alpha),
    );
    p.circle_filled(dot_pos, 3.0, dot_col);
    p.text(
        Pos2::new(screen.center().x + 6.0, status_y),
        Align2::CENTER_CENTER,
        "STANDBY",
        FontId::proportional(11.5),
        dot_col,
    );

    // 2. Crisp Brand Wordmark centered inside the phone screen (reacts to right-hand brand grid!)
    let wordmark_y = screen.top() + screen.height() * 0.42;
    let wordmark = brand.phone_wordmark();
    let wordmark_size = if wordmark.len() >= 9 { 21.0 } else { 27.0 };
    p.text(
        Pos2::new(screen.center().x, wordmark_y),
        Align2::CENTER_CENTER,
        wordmark,
        FontId::proportional(wordmark_size),
        Color32::from_rgb(240, 248, 244),
    );
    // Subtle hairline accent underline beneath wordmark
    let uw = (screen.width() * 0.26).clamp(32.0, 52.0);
    p.line_segment(
        [
            Pos2::new(screen.center().x - uw * 0.5, wordmark_y + 20.0),
            Pos2::new(screen.center().x + uw * 0.5, wordmark_y + 20.0),
        ],
        Stroke::new(1.5, Color32::from_rgba_unmultiplied(128, 178, 158, 110)),
    );

    // 3. Interactive pill button centered in lower-middle of screen (`USB SETUP` / `DOWNLOAD ADB`)
    let pill_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.68),
        Vec2::new((screen.width() * 0.66).clamp(108.0, 140.0), 30.0),
    );
    let pill_resp = ui.interact(
        pill_rect,
        ui.scope_id().with("phone_standby_cta"),
        Sense::click(),
    );
    if pill_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let pill_bg = if pill_resp.hovered() {
        Color32::from_rgba_unmultiplied(64, 114, 96, 170)
    } else {
        Color32::from_rgba_unmultiplied(44, 80, 68, 130)
    };
    let pill_stroke = if adb_missing {
        Color32::from_rgb(232, 162, 54)
    } else {
        Color32::from_rgba_unmultiplied(166, 206, 190, 140)
    };
    p.rect_filled(pill_rect, CornerRadius::same(6), pill_bg);
    p.rect_stroke(
        pill_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, pill_stroke),
        StrokeKind::Inside,
    );
    let pill_label = if adb_missing {
        tr(lang, "UNDUH ADB", "DOWNLOAD ADB")
    } else {
        tr(lang, "PANDUAN USB", "USB SETUP")
    };
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        pill_label,
        FontId::monospace(10.5),
        Color32::from_rgb(232, 244, 238),
    );

    // 4. Bottom waiting hint with gentle animated dots
    let dots = match ((t * 1.8) as usize) % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };
    let wait_txt = if adb_missing {
        tr(lang, "ADB belum terpasang", "ADB not installed")
    } else {
        tr(lang, "Menunggu kabel USB", "Waiting for USB port")
    };
    p.text(
        Pos2::new(screen.center().x, screen.bottom() - 28.0),
        Align2::CENTER_CENTER,
        format!("{wait_txt}{dots}"),
        FontId::proportional(11.0),
        Color32::from_rgb(162, 192, 180),
    );

    // Subtle tap-to-scan hint at very bottom
    let scan_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 12.0),
        Vec2::new(screen.width() * 0.7, 16.0),
    );
    let scan_resp = ui.interact(
        scan_rect,
        ui.scope_id().with("phone_standby_rescan"),
        Sense::click(),
    );
    if scan_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        scan_rect.center(),
        Align2::CENTER_CENTER,
        tr(lang, "Klik untuk scan ulang", "Click to rescan"),
        FontId::proportional(9.5),
        if scan_resp.hovered() {
            Color32::from_rgb(232, 162, 54)
        } else {
            Color32::from_rgba_unmultiplied(150, 182, 170, 150)
        },
    );

    if pill_resp.clicked() {
        if adb_missing {
            Some(StandbyScreenAction::DownloadAdb)
        } else {
            Some(StandbyScreenAction::OpenUsbGuide)
        }
    } else if scan_resp.clicked() {
        Some(StandbyScreenAction::Rescan)
    } else {
        None
    }
}

fn render_unauthorized_screen(ui: &mut Ui, lang: Language, screen: Rect) {
    let t = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(Duration::from_millis(40));
    let pulse = ((t * 3.2).sin() * 0.5 + 0.5) as f32;
    let p = ui.painter();

    let amber = Color32::from_rgb(242, 174, 64);
    let status_y = screen.top() + screen.height() * 0.19;
    p.circle_filled(
        Pos2::new(screen.center().x - 42.0, status_y),
        5.5,
        Color32::from_rgba_unmultiplied(242, 174, 64, (55.0 + pulse * 90.0) as u8),
    );
    p.circle_filled(Pos2::new(screen.center().x - 42.0, status_y), 3.0, amber);
    p.text(
        Pos2::new(screen.center().x + 6.0, status_y),
        Align2::CENTER_CENTER,
        "AUTHORIZE",
        FontId::proportional(11.5),
        amber,
    );

    // Mini visual RSA prompt mockup inside phone screen
    let dlg = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.center().y),
        Vec2::new(screen.width() * 0.82, 108.0),
    );
    p.rect_filled(dlg, CornerRadius::same(10), Color32::from_rgb(34, 62, 53));
    p.rect_stroke(
        dlg,
        CornerRadius::same(10),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(242, 174, 64, 150)),
        StrokeKind::Inside,
    );
    p.text(
        Pos2::new(dlg.center().x, dlg.top() + 22.0),
        Align2::CENTER_CENTER,
        "Allow USB debugging?",
        FontId::proportional(11.5),
        Color32::from_rgb(242, 248, 245),
    );
    p.text(
        Pos2::new(dlg.center().x, dlg.top() + 44.0),
        Align2::CENTER_CENTER,
        tr(lang, "Centang Always allow", "Check Always allow"),
        FontId::proportional(10.0),
        Color32::from_rgb(172, 200, 189),
    );

    let allow_btn = Rect::from_center_size(
        Pos2::new(dlg.center().x + 28.0, dlg.bottom() - 22.0),
        Vec2::new(66.0, 22.0),
    );
    p.rect_filled(
        allow_btn,
        CornerRadius::same(5),
        Color32::from_rgb(36, 152, 98),
    );
    p.text(
        allow_btn.center(),
        Align2::CENTER_CENTER,
        tr(lang, "IZINKAN", "ALLOW"),
        FontId::proportional(10.0),
        Color32::WHITE,
    );

    p.text(
        Pos2::new(screen.center().x, screen.bottom() - 28.0),
        Align2::CENTER_CENTER,
        tr(lang, "Ketuk Allow di layar HP", "Tap Allow on phone"),
        FontId::proportional(11.0),
        Color32::from_rgb(174, 204, 192),
    );
}

fn render_connected_info_screen(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    screen: Rect,
) {
    let Some(info) = app.active_device_info.clone() else {
        return;
    };
    let active_pkgs = app.packages.iter().filter(|p| p.is_installed_u0).count();
    let p = ui.painter();
    let emerald = Color32::from_rgb(76, 214, 150);

    // 1. Top status `• CONNECTED`
    let status_y = screen.top() + 34.0;
    p.circle_filled(
        Pos2::new(screen.center().x - 45.0, status_y),
        5.5,
        Color32::from_rgba_unmultiplied(76, 214, 150, 55),
    );
    p.circle_filled(Pos2::new(screen.center().x - 45.0, status_y), 3.0, emerald);
    p.text(
        Pos2::new(screen.center().x + 6.0, status_y),
        Align2::CENTER_CENTER,
        if info.serial.contains(':') {
            "WI-FI CONNECTED"
        } else {
            "USB CONNECTED"
        },
        FontId::proportional(10.5),
        emerald,
    );

    // 2. Brand + Model Name
    let brand_upper = if info.brand.is_empty() {
        info.os_flavor.brand_key().to_uppercase()
    } else {
        info.brand.to_uppercase()
    };
    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.25),
        Align2::CENTER_CENTER,
        brand_upper,
        FontId::monospace(10.5),
        Color32::from_rgb(154, 192, 177),
    );

    let model_title = if info.model.is_empty() {
        info.friendly_title()
    } else {
        info.model.clone()
    };
    let model_size = if model_title.len() > 16 { 14.5 } else { 17.5 };
    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.32),
        Align2::CENTER_CENTER,
        model_title,
        FontId::proportional(model_size),
        Color32::from_rgb(242, 250, 246),
    );

    // OS + Android version pill
    let os_short = format!("Android {} · API {}", info.android_version, info.sdk_int);
    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.39),
        Align2::CENTER_CENTER,
        os_short,
        FontId::proportional(11.0),
        Color32::from_rgb(176, 208, 196),
    );

    // Compatibility pill inside screen
    let (compat_fg, _, _) = compat_colors(c, info.compatibility);
    let compat_lbl = match info.compatibility {
        CompatibilityStatus::Supported => "SUPPORTED",
        CompatibilityStatus::Partial => "PARTIAL",
        CompatibilityStatus::Unsupported => "NOT READY",
    };
    let c_pill = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.47),
        Vec2::new(98.0, 22.0),
    );
    p.rect_filled(
        c_pill,
        CornerRadius::same(11),
        Color32::from_rgba_unmultiplied(compat_fg.r(), compat_fg.g(), compat_fg.b(), 38),
    );
    p.rect_stroke(
        c_pill,
        CornerRadius::same(11),
        Stroke::new(1.0, compat_fg),
        StrokeKind::Inside,
    );
    p.text(
        c_pill.center(),
        Align2::CENTER_CENTER,
        compat_lbl,
        FontId::monospace(10.0),
        Color32::from_rgb(236, 248, 242),
    );

    // 3. Compact live telemetry box inside phone screen (Packages + Storage)
    let box_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.65),
        Vec2::new(screen.width() * 0.84, 68.0),
    );
    p.rect_filled(
        box_rect,
        CornerRadius::same(9),
        Color32::from_rgba_unmultiplied(15, 32, 26, 175),
    );
    p.rect_stroke(
        box_rect,
        CornerRadius::same(9),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(110, 158, 138, 70)),
        StrokeKind::Inside,
    );

    p.text(
        Pos2::new(box_rect.left() + 10.0, box_rect.top() + 15.0),
        Align2::LEFT_CENTER,
        tr(lang, "Paket Aktif", "Active Apps"),
        FontId::proportional(10.0),
        Color32::from_rgb(154, 186, 174),
    );
    p.text(
        Pos2::new(box_rect.right() - 10.0, box_rect.top() + 15.0),
        Align2::RIGHT_CENTER,
        format!("{active_pkgs}"),
        FontId::monospace(11.0),
        Color32::from_rgb(240, 248, 244),
    );

    if let Some(st) = &info.storage {
        p.text(
            Pos2::new(box_rect.left() + 10.0, box_rect.top() + 36.0),
            Align2::LEFT_CENTER,
            "Storage",
            FontId::proportional(10.0),
            Color32::from_rgb(154, 186, 174),
        );
        p.text(
            Pos2::new(box_rect.right() - 10.0, box_rect.top() + 36.0),
            Align2::RIGHT_CENTER,
            format!("{} / {} ({}%)", st.used, st.size, st.use_percent),
            FontId::monospace(9.5),
            Color32::from_rgb(218, 236, 228),
        );
        let bar_bg = Rect::from_min_max(
            Pos2::new(box_rect.left() + 10.0, box_rect.bottom() - 14.0),
            Pos2::new(box_rect.right() - 10.0, box_rect.bottom() - 9.0),
        );
        p.rect_filled(bar_bg, CornerRadius::same(3), Color32::from_rgb(35, 62, 53));
        let frac = (st.use_percent as f32 / 100.0).clamp(0.0, 1.0);
        let bar_fill = Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * frac, 5.0));
        let bar_col = if st.use_percent >= 88 {
            Color32::from_rgb(238, 108, 102)
        } else if st.use_percent >= 72 {
            Color32::from_rgb(242, 174, 64)
        } else {
            emerald
        };
        p.rect_filled(bar_fill, CornerRadius::same(3), bar_col);
    }

    // 4. Direct CTA inside phone screen: `▶ Live Remote`
    let cta_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 34.0),
        Vec2::new((screen.width() * 0.80).clamp(124.0, 160.0), 32.0),
    );
    let cta_resp = ui.interact(
        cta_rect,
        ui.scope_id().with("phone_open_live_remote"),
        Sense::click(),
    );
    if cta_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let cta_fill = if cta_resp.hovered() {
        Color32::from_rgb(40, 164, 108)
    } else {
        Color32::from_rgb(32, 140, 92)
    };
    p.rect_filled(cta_rect, CornerRadius::same(8), cta_fill);
    p.text(
        cta_rect.center(),
        Align2::CENTER_CENTER,
        tr(lang, "▶ Live Remote (Tap)", "▶ Live Remote (Tap)"),
        FontId::proportional(11.0),
        Color32::WHITE,
    );
    if cta_resp.clicked() {
        app.phone_stage_mode = PhoneStageMode::LiveRemote;
    }
}

/// Interactive Live Screen Mirror inside the phone chassis with direct click/tap & drag/swipe.
fn render_live_remote_screen(
    app: &mut ColkeApp,
    ui: &mut Ui,
    _c: &ThemeColors,
    lang: Language,
    screen: Rect,
) {
    let p = ui.painter();
    // Clip cleanly inside OLED display area below top notch
    let display_area = Rect::from_min_max(
        Pos2::new(screen.left() + 3.0, screen.top() + 18.0),
        Pos2::new(screen.right() - 3.0, screen.bottom() - 4.0),
    );
    p.rect_filled(
        display_area,
        CornerRadius::same(16),
        Color32::from_rgb(10, 18, 15),
    );

    if let Some(tex) = &app.remote.texture {
        let tex_size = tex.resolution_vec2();
        let aspect = if tex_size.y > 0.0 {
            tex_size.x / tex_size.y
        } else {
            0.46
        };
        let avail = display_area.size();
        let (img_w, img_h) = if avail.x / avail.y > aspect {
            (avail.y * aspect, avail.y)
        } else {
            (avail.x, avail.x / aspect)
        };
        let img_rect = Rect::from_center_size(display_area.center(), Vec2::new(img_w, img_h));

        // Draw live Android frame texture
        p.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );

        // Handle direct tap & drag-swipe on the phone screen
        let resp = ui.interact(
            img_rect,
            ui.scope_id().with("live_remote_touch_surface"),
            Sense::click_and_drag(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        if resp.drag_started() {
            app.remote.drag_origin = resp.interact_pointer_pos();
        }

        if resp.drag_stopped() {
            if let (Some(start), Some(end), Some(serial)) = (
                app.remote.drag_origin.take(),
                resp.interact_pointer_pos(),
                app.selected_serial.clone(),
            ) {
                let dist = start.distance(end);
                let dw = app.remote.device_width;
                let dh = app.remote.device_height;
                if dist < 8.0 {
                    if let Some((px, py)) = map_screen_point(end, img_rect, dw, dh) {
                        let nx = ((end.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
                        let ny = ((end.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0);
                        app.remote.touch_feedback = Some(TouchFeedback {
                            start_norm: (nx, ny),
                            end_norm: None,
                            started_at: Instant::now(),
                        });
                        app.remote.send_tap(app.adb.binary.clone(), serial, px, py);
                    }
                } else if let (Some((x1, y1)), Some((x2, y2))) = (
                    map_screen_point(start, img_rect, dw, dh),
                    map_screen_point(end, img_rect, dw, dh),
                ) {
                    let s_nx = ((start.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
                    let s_ny = ((start.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0);
                    let e_nx = ((end.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
                    let e_ny = ((end.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0);
                    app.remote.touch_feedback = Some(TouchFeedback {
                        start_norm: (s_nx, s_ny),
                        end_norm: Some((e_nx, e_ny)),
                        started_at: Instant::now(),
                    });
                    app.remote
                        .send_swipe(app.adb.binary.clone(), serial, x1, y1, x2, y2, 230);
                }
            }
        } else if resp.clicked()
            && let (Some(pos), Some(serial)) =
                (resp.interact_pointer_pos(), app.selected_serial.clone())
            && let Some((px, py)) = map_screen_point(
                pos,
                img_rect,
                app.remote.device_width,
                app.remote.device_height,
            )
        {
            let nx = ((pos.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
            let ny = ((pos.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0);
            app.remote.touch_feedback = Some(TouchFeedback {
                start_norm: (nx, ny),
                end_norm: None,
                started_at: Instant::now(),
            });
            app.remote.send_tap(app.adb.binary.clone(), serial, px, py);
        }

        // Paint live drag line while user holds mouse down
        if resp.dragged()
            && let (Some(start), Some(cur)) = (app.remote.drag_origin, resp.interact_pointer_pos())
        {
            p.line_segment(
                [start, cur],
                Stroke::new(2.2, Color32::from_rgba_unmultiplied(76, 214, 150, 210)),
            );
            p.circle_filled(start, 4.0, Color32::from_rgb(76, 214, 150));
            p.circle_stroke(cur, 6.0, Stroke::new(1.8, Color32::from_rgb(242, 174, 64)));
        }

        // Paint fading tap ripple / swipe feedback
        if let Some(fb) = &app.remote.touch_feedback {
            let age = fb.started_at.elapsed().as_secs_f32();
            if age < 0.45 {
                let prog = age / 0.45;
                let alpha = ((1.0 - prog) * 220.0) as u8;
                let s_pos = Pos2::new(
                    img_rect.left() + fb.start_norm.0 * img_rect.width(),
                    img_rect.top() + fb.start_norm.1 * img_rect.height(),
                );
                if let Some((ex, ey)) = fb.end_norm {
                    let e_pos = Pos2::new(
                        img_rect.left() + ex * img_rect.width(),
                        img_rect.top() + ey * img_rect.height(),
                    );
                    p.line_segment(
                        [s_pos, e_pos],
                        Stroke::new(2.4, Color32::from_rgba_unmultiplied(76, 214, 150, alpha)),
                    );
                    p.circle_stroke(
                        e_pos,
                        6.0 + prog * 10.0,
                        Stroke::new(1.8, Color32::from_rgba_unmultiplied(76, 214, 150, alpha)),
                    );
                } else {
                    p.circle_stroke(
                        s_pos,
                        5.0 + prog * 14.0,
                        Stroke::new(2.0, Color32::from_rgba_unmultiplied(76, 214, 150, alpha)),
                    );
                    p.circle_filled(
                        s_pos,
                        3.0,
                        Color32::from_rgba_unmultiplied(242, 174, 64, alpha),
                    );
                }
                ui.ctx().request_repaint();
            } else {
                app.remote.touch_feedback = None;
            }
        }

        // Subtle live badge overlay at top-left of screen
        let live_badge = Rect::from_min_size(
            Pos2::new(img_rect.left() + 5.0, img_rect.top() + 5.0),
            Vec2::new(52.0, 15.0),
        );
        p.rect_filled(
            live_badge,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(12, 24, 20, 185),
        );
        p.circle_filled(
            Pos2::new(live_badge.left() + 8.0, live_badge.center().y),
            2.6,
            Color32::from_rgb(76, 214, 150),
        );
        p.text(
            Pos2::new(live_badge.left() + 15.0, live_badge.center().y),
            Align2::LEFT_CENTER,
            "LIVE",
            FontId::monospace(8.5),
            Color32::from_rgb(232, 248, 240),
        );
    } else if let Some(err) = &app.remote.last_error {
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y - 16.0),
            Align2::CENTER_CENTER,
            tr(lang, "Preview gagal", "Capture failed"),
            FontId::proportional(12.0),
            Color32::from_rgb(242, 174, 64),
        );
        let short_err: String = err.chars().take(48).collect();
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 6.0),
            Align2::CENTER_CENTER,
            short_err,
            FontId::proportional(9.5),
            Color32::from_rgb(176, 204, 194),
        );
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 26.0),
            Align2::CENTER_CENTER,
            tr(
                lang,
                "Coba nyalakan layar / scrcpy",
                "Wake phone or use scrcpy",
            ),
            FontId::proportional(9.5),
            Color32::from_rgb(142, 178, 166),
        );
    } else {
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y - 6.0),
            Align2::CENTER_CENTER,
            tr(lang, "Memuat layar HP...", "Capturing screen..."),
            FontId::proportional(11.5),
            Color32::from_rgb(186, 218, 204),
        );
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 14.0),
            Align2::CENTER_CENTER,
            tr(lang, "Tap / Drag untuk kontrol", "Tap / Drag to control"),
            FontId::proportional(10.0),
            Color32::from_rgb(138, 174, 162),
        );
    }
}

/// Interactive hardware navigation dock, quick text sender, and screenshot / scrcpy bar
/// displayed cleanly below the phone chassis when in `Live Remote` mode.
fn render_remote_controls_dock(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let Some(serial) = app.selected_serial.clone() else {
        return;
    };

    // Row 1: Android Navigation + Power + Refresh + Save Screenshot
    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let nav_btn = |ui: &mut Ui, lbl: &str, tip: &str| {
                        ui.add(
                            egui::Button::new(RichText::new(lbl).size(12.0).strong())
                                .min_size(Vec2::new(34.0, 24.0))
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text(tip)
                    };

                    if nav_btn(ui, "◀", "Back (KEYCODE_BACK)").clicked() {
                        app.remote.send_keyevent(
                            app.adb.binary.clone(),
                            serial.clone(),
                            "KEYCODE_BACK",
                        );
                    }
                    if nav_btn(ui, "●", "Home (KEYCODE_HOME)").clicked() {
                        app.remote.send_keyevent(
                            app.adb.binary.clone(),
                            serial.clone(),
                            "KEYCODE_HOME",
                        );
                    }
                    if nav_btn(ui, "▢", "Recents (KEYCODE_APP_SWITCH)").clicked() {
                        app.remote.send_keyevent(
                            app.adb.binary.clone(),
                            serial.clone(),
                            "KEYCODE_APP_SWITCH",
                        );
                    }
                    if nav_btn(
                        ui,
                        "⏻",
                        tr(lang, "Bangunkan / Kunci Layar", "Wake / Lock Screen"),
                    )
                    .clicked()
                    {
                        app.remote.send_keyevent(
                            app.adb.binary.clone(),
                            serial.clone(),
                            "KEYCODE_POWER",
                        );
                    }
                    if nav_btn(
                        ui,
                        "↻",
                        tr(lang, "Refresh frame layar sekarang", "Refresh screen now"),
                    )
                    .clicked()
                    {
                        app.remote.request_refresh();
                    }
                    if nav_btn(
                        ui,
                        "PNG",
                        tr(
                            lang,
                            "Simpan screenshot resolusi penuh ke Downloads",
                            "Save full-resolution PNG screenshot to Downloads",
                        ),
                    )
                    .clicked()
                    {
                        app.trigger_save_screenshot();
                    }
                });

                ui.add_space(5.0);

                // Row 2: Quick text input to focused field on Android phone
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut app.remote.text_input)
                            .desired_width((ui.available_width() - 56.0).max(110.0))
                            .hint_text(tr(lang, "Ketik teks ke HP...", "Type to phone...")),
                    );
                    let enter_pressed =
                        edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let send_clicked = primary_button(
                        ui,
                        c,
                        tr(lang, "Kirim", "Send"),
                        !app.remote.text_input.trim().is_empty(),
                        c.accent_btn,
                    )
                    .clicked();
                    if (enter_pressed || send_clicked) && !app.remote.text_input.trim().is_empty() {
                        let txt = std::mem::take(&mut app.remote.text_input);
                        app.remote
                            .send_text(app.adb.binary.clone(), serial.clone(), txt);
                    }
                });

                ui.add_space(4.0);

                // Row 3: Live resolution / latency telemetry strip
                ui.horizontal(|ui| {
                    if app.remote.device_width > 0 {
                        ui.label(
                            RichText::new(format!(
                                "{}×{} · {}ms",
                                app.remote.device_width,
                                app.remote.device_height,
                                app.remote.last_capture_ms
                            ))
                            .monospace()
                            .size(10.0)
                            .color(c.muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Klik = Tap · Drag = Swipe",
                                "Click = Tap · Drag = Swipe",
                            ))
                            .size(10.0)
                            .color(c.muted),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge(
                            ui,
                            tr(lang, "Tap & Swipe Aktif", "Tap & Swipe Ready"),
                            c.green,
                            c.green_bg,
                        );
                    });
                });
            });
        });
}

/// Paints the signature animated USB-C cable beneath the phone's charging port.
/// - `Waiting`: smooth sinusoidal upward insertion cue + glowing guide chevrons.
/// - `Unauthorized`: snapped into port with pulsing amber ring.
/// - `Connected`: snapped cleanly into port with calm emerald glow.
fn paint_usb_cable(ui: &mut Ui, c: &ThemeColors, port_center: Pos2, state: CableState) {
    let stage_h = 78.0;
    let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(140.0, stage_h), Sense::hover());
    let p = ui.painter();
    let cx = port_center.x;
    let top_y = port_center.y;

    let t = ui.input(|i| i.time);
    let (gap, halo_col) = match state {
        CableState::Waiting => {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            // Smooth upward insertion bounce: glides from 20px away up to 5px from port
            let wave = ((t * 2.5).sin() * 0.5 + 0.5) as f32;
            let eased = wave * wave * (3.0 - 2.0 * wave);
            (5.0 + eased * 15.0, None)
        }
        CableState::Unauthorized => {
            ui.ctx().request_repaint_after(Duration::from_millis(45));
            let pulse = ((t * 3.0).sin() * 0.5 + 0.5) as f32;
            let a = (45.0 + pulse * 95.0) as u8;
            (1.0, Some(Color32::from_rgba_unmultiplied(232, 162, 54, a)))
        }
        CableState::Connected => (
            1.0,
            Some(Color32::from_rgba_unmultiplied(
                c.green.r(),
                c.green.g(),
                c.green.b(),
                75,
            )),
        ),
    };

    // Connection halo when plugged in
    if let Some(halo) = halo_col {
        p.circle_filled(Pos2::new(cx, top_y + 1.0), 12.0, halo);
    }

    // Animated upward chevron arrows (`^ ^`) when waiting for USB insertion
    if state == CableState::Waiting {
        let chev_col = if c.dark {
            Color32::from_rgb(76, 206, 152)
        } else {
            Color32::from_rgb(30, 67, 53)
        };
        for idx in 0..2 {
            let phase = ((t * 1.9 + idx as f64 * 0.45) % 1.0) as f32;
            let cy = top_y + 20.0 - phase * 14.0;
            let alpha = ((1.0 - (phase - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 185.0) as u8;
            let col =
                Color32::from_rgba_unmultiplied(chev_col.r(), chev_col.g(), chev_col.b(), alpha);
            let left = Pos2::new(cx - 18.0, cy + 4.0);
            let mid = Pos2::new(cx - 13.0, cy);
            let right = Pos2::new(cx - 8.0, cy + 4.0);
            p.line_segment([left, mid], Stroke::new(1.5, col));
            p.line_segment([mid, right], Stroke::new(1.5, col));

            let r_left = Pos2::new(cx + 8.0, cy + 4.0);
            let r_mid = Pos2::new(cx + 13.0, cy);
            let r_right = Pos2::new(cx + 18.0, cy + 4.0);
            p.line_segment([r_left, r_mid], Stroke::new(1.5, col));
            p.line_segment([r_mid, r_right], Stroke::new(1.5, col));
        }
    }

    // Metallic USB-C connector tip
    let tip_top = top_y + gap;
    let tip_h = if state == CableState::Waiting {
        9.0
    } else {
        3.0
    };
    let tip_rect = Rect::from_min_size(Pos2::new(cx - 5.5, tip_top), Vec2::new(11.0, tip_h));
    p.rect_filled(
        tip_rect,
        CornerRadius::same(2),
        Color32::from_rgb(168, 180, 175),
    );
    p.rect_stroke(
        tip_rect,
        CornerRadius::same(2),
        Stroke::new(0.8, Color32::from_rgb(108, 122, 117)),
        StrokeKind::Inside,
    );

    // Molded USB-C connector housing body
    let body_top = tip_top + tip_h - 1.0;
    let body_rect = Rect::from_min_size(Pos2::new(cx - 9.5, body_top), Vec2::new(19.0, 22.0));
    let body_fill = Color32::from_rgb(36, 48, 44);
    let body_stroke = Color32::from_rgb(64, 82, 76);
    p.rect_filled(body_rect, CornerRadius::same(4), body_fill);
    p.rect_stroke(
        body_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, body_stroke),
        StrokeKind::Inside,
    );
    // Subtle grip ridges on USB-C housing
    for dy in [7.0_f32, 11.0, 15.0] {
        p.line_segment(
            [
                Pos2::new(body_rect.left() + 4.0, body_rect.top() + dy),
                Pos2::new(body_rect.right() - 4.0, body_rect.top() + dy),
            ],
            Stroke::new(1.0, Color32::from_rgb(66, 84, 78)),
        );
    }

    // Strain-relief neck
    let neck_rect = Rect::from_min_size(
        Pos2::new(cx - 5.0, body_rect.bottom() - 1.0),
        Vec2::new(10.0, 7.0),
    );
    p.rect_filled(
        neck_rect,
        CornerRadius::same(2),
        Color32::from_rgb(28, 38, 35),
    );

    // Vertical braided cord extending cleanly to bottom of stage
    let cord_bottom = stage_rect.bottom().max(neck_rect.bottom() + 26.0);
    p.line_segment(
        [
            Pos2::new(cx, neck_rect.bottom()),
            Pos2::new(cx, cord_bottom),
        ],
        Stroke::new(4.2, Color32::from_rgb(34, 46, 42)),
    );
}

fn paint_wireless_indicator(ui: &mut Ui, c: &ThemeColors, chassis: Rect) {
    let (stage, _) = ui.allocate_exact_size(Vec2::new(160.0, 56.0), Sense::hover());
    let p = ui.painter();
    let cx = chassis.center().x;
    let cy = stage.top() + 22.0;
    let col = c.green;

    p.circle_filled(Pos2::new(cx, cy + 6.0), 3.0, col);
    for (r, alpha) in [(9.0_f32, 210_u8), (15.0, 130), (21.0, 70)] {
        let mut pts = Vec::with_capacity(13);
        for k in 0..=12 {
            let ang = -std::f32::consts::FRAC_PI_4 * 3.0
                + (k as f32 / 12.0) * std::f32::consts::FRAC_PI_2;
            pts.push(Pos2::new(cx + r * ang.cos(), cy + 6.0 + r * ang.sin()));
        }
        p.add(egui::Shape::line(
            pts,
            Stroke::new(
                1.8,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha),
            ),
        ));
    }
    p.text(
        Pos2::new(cx, stage.bottom() - 10.0),
        Align2::CENTER_CENTER,
        "Wireless ADB Active",
        FontId::monospace(10.0),
        c.muted,
    );
}
