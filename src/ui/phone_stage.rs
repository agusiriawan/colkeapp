//! Signature Left Persistent Device Stage:
//! - Form-factor-aware vector hardware chassis matching the connected (or selected Standby) device:
//!   - **Smartphone (`Phone`)**: Portrait anodized chassis with side keys, top camera pill & USB-C cable.
//!   - **Tablet (`Tablet`)**: Slim-bezel landscape/portrait slate with edge keys, centered webcam & stylus bar.
//!   - **Car Head Unit (`CarHeadUnit`)**: Wide 9"/10" double-DIN dashboard display with interactive left
//!     capacitive touch strip (`⏻`, `⌂`, `◀`, `+`, `−`), chrome trim & CarPlay/AA/SWC engraving.
//!   - **STB / Android TV Box (`Stb`)**: Widescreen 16:9 TV preview linked via HDMI to a sleek physical
//!     Set-Top Box chassis with status LED, IR receiver window & `HDMI · LAN · USB · SD` micro-ports.
//! - Toggleable **Device Info** (`Info HP` / `Info Tablet` / `Info STB` / `Info Head Unit`) vs
//!   **Live Remote** screen mirror with direct click/tap, drag/swipe, nav dock, text send,
//!   PNG snapshot, and 1-click `scrcpy` (60fps) launch.

use crate::app::{ColkeApp, PhoneStageMode, SetupBrand};
use crate::i18n::{Language, tr};
use crate::models::{
    AdbConnectionState, CompatibilityStatus, DeviceFormFactor, is_wireless_serial,
};
use crate::remote::{TouchFeedback, map_screen_point};
use crate::ui::{ThemeColors, badge, compat_colors, primary_button, status_dot};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::time::{Duration, Instant};

struct HuTouchKey {
    rect: Rect,
    keycode: &'static str,
    symbol: &'static str,
    tooltip: &'static str,
}

struct HardwareStage {
    chassis_rect: Rect,
    screen_rect: Rect,
    port_center: Pos2,
    remote_top_inset: f32,
    screen_radius: u8,
    hu_touch_keys: Vec<HuTouchKey>,
}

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
        .is_some_and(|d| is_wireless_serial(&d.serial));
    let adb_missing = app.adb_version_text.starts_with("Error:");

    // Resolve active hardware form factor: detected device when present, else selected Standby preset.
    let form_factor = app
        .active_device_info
        .as_ref()
        .map(|d| d.form_factor)
        .unwrap_or_else(|| app.setup_brand.form_factor());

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

    // Capture the exact inner width of the left panel BEFORE rendering any child widget
    // (critical on macOS/Windows/Linux so long mDNS device names or wider system fonts
    // can never expand the horizontal layout and clip the hardware frame).
    let panel_w = ui.available_width().clamp(210.0, 296.0);

    // 1. Multi-device compact selector (strictly bounded to panel_w with `.truncate()`)
    if !app.devices.is_empty() {
        let mut changed_serial = None;
        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_max_width(panel_w);
                let dot_col = if connected_authorized {
                    c.green
                } else if is_unauthorized {
                    c.amber
                } else {
                    c.muted
                };
                status_dot(ui, dot_col, 3.2);

                let selected_dev = app
                    .selected_serial
                    .as_deref()
                    .and_then(|s| app.devices.iter().find(|d| d.serial == s));
                let selected_text = selected_dev
                    .map(|d| d.stage_dropdown_label())
                    .unwrap_or_else(|| {
                        tr(lang, "Pilih perangkat...", "Select device...").to_string()
                    });
                let full_tip = selected_dev.map(|d| d.display_name()).unwrap_or_default();

                let combo_w = (panel_w - 22.0).max(150.0);
                let combo_resp = egui::ComboBox::from_id_salt("stage_device_selector")
                    .width(combo_w)
                    .truncate()
                    .selected_text(RichText::new(selected_text).size(11.3))
                    .show_ui(ui, |ui| {
                        for dev in &app.devices {
                            let sel = app.selected_serial.as_deref() == Some(&dev.serial);
                            if ui.selectable_label(sel, dev.display_name()).clicked() {
                                changed_serial = Some(dev.serial.clone());
                            }
                        }
                    })
                    .response;
                if !full_tip.is_empty() {
                    combo_resp.on_hover_text(full_tip);
                }
            },
        );
        if let Some(new_ser) = changed_serial {
            app.remote.stop();
            app.selected_serial = Some(new_ser);
            app.wizard_focused_step = None;
            app.trigger_full_refresh();
        }
        ui.add_space(6.0);
    }

    // 2. Mode switcher pill bar (bounded strictly inside panel_w)
    if connected_authorized {
        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_max_width(panel_w);
                render_mode_switcher(app, ui, &c, lang, form_factor);
            },
        );
        ui.add_space(8.0);
    } else {
        ui.add_space(10.0);
    }

    // 3. Adaptive Hardware Chassis inside a width-locked vertical ScrollArea so neither
    // horizontal clipping (long labels / DPI) nor vertical clipping (768p Windows/Linux) can occur.
    let avail_h = ui.available_height();
    let in_live_remote = connected_authorized && app.phone_stage_mode == PhoneStageMode::LiveRemote;
    let live_portrait = in_live_remote
        && app.remote.device_width > 0
        && app.remote.device_height > app.remote.device_width;

    ScrollArea::vertical()
        .id_salt("phone_stage_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(panel_w);
            ui.set_max_width(panel_w);
            ui.vertical_centered(|ui| {
                ui.set_width(panel_w);
                ui.set_max_width(panel_w);

                let chassis_size = compute_stage_chassis_size(
                    form_factor,
                    panel_w,
                    avail_h,
                    in_live_remote,
                    live_portrait,
                );

                let stage = match form_factor {
                    DeviceFormFactor::Phone => paint_phone_chassis(ui, &c, chassis_size),
                    DeviceFormFactor::Tablet => {
                        if !live_portrait {
                            ui.add_space(if in_live_remote { 6.0 } else { 14.0 });
                        }
                        paint_tablet_chassis(ui, &c, chassis_size, live_portrait)
                    }
                    DeviceFormFactor::CarHeadUnit => {
                        ui.add_space(if in_live_remote { 8.0 } else { 18.0 });
                        paint_car_head_unit_chassis(ui, &c, chassis_size)
                    }
                    DeviceFormFactor::Stb => {
                        ui.add_space(if in_live_remote { 4.0 } else { 10.0 });
                        let stb_label = app
                            .active_device_info
                            .as_ref()
                            .map(|d| {
                                let m = d.model.trim();
                                if m.is_empty() {
                                    "ANDROID TV BOX".to_string()
                                } else {
                                    m.chars().take(14).collect::<String>().to_uppercase()
                                }
                            })
                            .unwrap_or_else(|| "STB · ARMBIAN".to_string());
                        let led_col = if connected_authorized {
                            Color32::from_rgb(76, 214, 150)
                        } else {
                            Color32::from_rgb(232, 162, 54)
                        };
                        paint_stb_tv_chassis(ui, &c, chassis_size, &stb_label, led_col)
                    }
                };

                // Interactive capacitive touch strip on Car Head Unit chassis
                if !stage.hu_touch_keys.is_empty() {
                    handle_hu_capacitive_strip(app, ui, &stage.hu_touch_keys, connected_authorized);
                }

                // 4. Screen Content + Cable / Wi-Fi / Live Remote Controls Dock
                if in_live_remote {
                    render_live_remote_screen(app, ui, &c, lang, &stage, form_factor);
                    ui.add_space(8.0);
                    render_remote_controls_dock(app, ui, &c, lang, form_factor);
                } else if connected_authorized {
                    render_connected_info_screen(app, ui, &c, lang, stage.screen_rect, form_factor);
                    if is_wireless {
                        paint_wireless_indicator(ui, &c, stage.chassis_rect, form_factor);
                    } else {
                        paint_usb_cable(ui, &c, stage.port_center, CableState::Connected);
                    }
                    if form_factor.is_landscape_preferred() {
                        ui.add_space(6.0);
                        render_hardware_identity_card(app, ui, &c, lang, form_factor);
                    }
                } else if is_unauthorized {
                    render_unauthorized_screen(ui, lang, stage.screen_rect, form_factor);
                    paint_usb_cable(ui, &c, stage.port_center, CableState::Unauthorized);
                    if form_factor.is_landscape_preferred() {
                        ui.add_space(6.0);
                        render_hardware_identity_card(app, ui, &c, lang, form_factor);
                    }
                } else {
                    let brand = app.setup_brand;
                    let action = render_standby_screen(
                        ui,
                        lang,
                        stage.screen_rect,
                        brand,
                        form_factor,
                        adb_missing,
                    );
                    if let Some(act) = action {
                        match act {
                            StandbyScreenAction::DownloadAdb => app.trigger_download_adb(),
                            StandbyScreenAction::OpenUsbGuide => app.show_usb_guide_modal = true,
                            StandbyScreenAction::Rescan => app.trigger_full_refresh(),
                        }
                    }
                    paint_usb_cable(ui, &c, stage.port_center, CableState::Waiting);
                    if form_factor.is_landscape_preferred() {
                        ui.add_space(6.0);
                        render_hardware_identity_card(app, ui, &c, lang, form_factor);
                    }
                }
            });
        });
}

/// Computes strictly panel-safe `(width, height)` for each hardware form factor across
/// macOS, Windows (including 125%/150% DPI & 1366×768), and Linux viewports.
pub fn compute_stage_chassis_size(
    form_factor: DeviceFormFactor,
    panel_w: f32,
    avail_h: f32,
    in_live_remote: bool,
    tablet_live_portrait: bool,
) -> Vec2 {
    let safe_w = panel_w.max(180.0);
    match form_factor {
        DeviceFormFactor::Phone => {
            let footer_reserve = if in_live_remote { 134.0 } else { 92.0 };
            let max_w = (safe_w - 18.0).clamp(150.0, 218.0);
            let target_h = (avail_h - footer_reserve).clamp(290.0, 440.0);
            let w = (target_h * 0.495).clamp(150.0, max_w);
            let h = (w / 0.495).min(target_h);
            Vec2::new(w, h)
        }
        DeviceFormFactor::Tablet => {
            if tablet_live_portrait {
                let max_w = (safe_w - 18.0).clamp(160.0, 224.0);
                let w = (safe_w * 0.78).clamp(160.0, max_w);
                let max_h = (avail_h - 136.0).clamp(240.0, 332.0);
                let h = (w * 1.38).clamp(220.0, max_h);
                Vec2::new(w, h)
            } else {
                let max_w = (safe_w - 14.0).clamp(180.0, 276.0);
                let w = max_w;
                let h = (w * 0.72).clamp(140.0, 206.0);
                Vec2::new(w, h)
            }
        }
        DeviceFormFactor::CarHeadUnit => {
            let w = (safe_w - 12.0).clamp(180.0, 280.0);
            let h = (w * 0.66).clamp(132.0, 190.0);
            Vec2::new(w, h)
        }
        DeviceFormFactor::Stb => {
            let w = (safe_w - 12.0).clamp(180.0, 280.0);
            let h = (w * 0.565).clamp(112.0, 160.0);
            Vec2::new(w, h)
        }
    }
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

fn render_mode_switcher(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    form_factor: DeviceFormFactor,
) {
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
                    RichText::new(form_factor.info_tab_label(lang))
                        .size(11.0)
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
                let remote_btn =
                    egui::Button::new(RichText::new(remote_lbl).size(11.0).strong().color(
                        if remote_active {
                            on_dark
                        } else {
                            c.text_secondary
                        },
                    ))
                    .fill(if remote_active {
                        dark_pill_fill
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6));
                if ui
                    .add(remote_btn)
                    .on_hover_text(form_factor.live_remote_tooltip(lang))
                    .clicked()
                {
                    app.phone_stage_mode = PhoneStageMode::LiveRemote;
                }
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let has_scrcpy = app.remote.scrcpy_binary.is_some();
            let scrcpy_btn = egui::Button::new(
                RichText::new(if has_scrcpy { "▶ scrcpy" } else { "scrcpy" })
                    .size(10.8)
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
                .on_hover_text(form_factor.scrcpy_tooltip(lang, has_scrcpy))
                .clicked()
            {
                app.trigger_launch_scrcpy();
            }
        });
    });
}

/// Smartphone Chassis: Portrait anodized bezel, side volume/power keys, top camera pill & USB-C.
fn paint_phone_chassis(ui: &mut Ui, c: &ThemeColors, size: Vec2) -> HardwareStage {
    let alloc = Vec2::new(size.x + 10.0, size.y + 4.0);
    let (outer, _) = ui.allocate_exact_size(alloc, Sense::hover());
    let chassis = Rect::from_center_size(outer.center(), size);
    let screen = chassis.shrink(8.5);
    let p = ui.painter();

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

    // Inner OLED display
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

    // Bottom USB-C charging port recess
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

    HardwareStage {
        chassis_rect: chassis,
        screen_rect: screen,
        port_center,
        remote_top_inset: 18.0,
        screen_radius: 16,
        hu_touch_keys: Vec::new(),
    }
}

/// Tablet Chassis: Sleek symmetric slate (landscape or portrait) with top/side keys,
/// centered bezel camera lens, magnetic stylus bar & quad speaker micro-grilles.
fn paint_tablet_chassis(
    ui: &mut Ui,
    c: &ThemeColors,
    size: Vec2,
    is_portrait: bool,
) -> HardwareStage {
    let alloc = Vec2::new(size.x + 8.0, size.y + 8.0);
    let (outer, _) = ui.allocate_exact_size(alloc, Sense::hover());
    let chassis = Rect::from_center_size(outer.center(), size);
    let screen = chassis.shrink(7.5);
    let p = ui.painter();

    let shadow_col = if c.dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 115)
    } else {
        Color32::from_rgba_unmultiplied(20, 42, 34, 34)
    };
    p.rect_filled(
        chassis.translate(Vec2::new(0.0, 5.0)).expand(2.0),
        CornerRadius::same(20),
        shadow_col,
    );

    let btn_col = Color32::from_rgb(42, 66, 58);
    if is_portrait {
        // Right-edge power & volume keys in portrait tablet orientation
        let vol_up = Rect::from_min_size(
            Pos2::new(chassis.right(), chassis.top() + size.y * 0.16),
            Vec2::new(3.0, 22.0),
        );
        let vol_dn = Rect::from_min_size(
            Pos2::new(chassis.right(), chassis.top() + size.y * 0.25),
            Vec2::new(3.0, 22.0),
        );
        let pwr = Rect::from_min_size(
            Pos2::new(chassis.left() + 26.0, chassis.top() - 3.0),
            Vec2::new(24.0, 3.0),
        );
        p.rect_filled(vol_up, CornerRadius::same(2), btn_col);
        p.rect_filled(vol_dn, CornerRadius::same(2), btn_col);
        p.rect_filled(pwr, CornerRadius::same(2), btn_col);
    } else {
        // Top-edge volume rocker + left-edge power button (Redmi Pad Pro / Galaxy Tab style)
        let vol_up = Rect::from_min_size(
            Pos2::new(chassis.left() + 28.0, chassis.top() - 3.0),
            Vec2::new(22.0, 3.0),
        );
        let vol_dn = Rect::from_min_size(
            Pos2::new(chassis.left() + 55.0, chassis.top() - 3.0),
            Vec2::new(22.0, 3.0),
        );
        let pwr = Rect::from_min_size(
            Pos2::new(chassis.left() - 3.0, chassis.top() + 24.0),
            Vec2::new(3.0, 22.0),
        );
        p.rect_filled(vol_up, CornerRadius::same(2), btn_col);
        p.rect_filled(vol_dn, CornerRadius::same(2), btn_col);
        p.rect_filled(pwr, CornerRadius::same(2), btn_col);

        // Subtle magnetic stylus dock strip along top-right frame edge
        let stylus = Rect::from_min_size(
            Pos2::new(chassis.right() - 78.0, chassis.top() + 1.0),
            Vec2::new(48.0, 2.2),
        );
        p.rect_filled(
            stylus,
            CornerRadius::same(1),
            Color32::from_rgb(76, 108, 96),
        );
    }

    // Brushed aluminum-slate outer frame
    let bezel_fill = Color32::from_rgb(24, 41, 36);
    let bezel_rim = Color32::from_rgb(72, 102, 92);
    p.rect_filled(chassis, CornerRadius::same(17), bezel_fill);
    p.rect_stroke(
        chassis,
        CornerRadius::same(17),
        Stroke::new(1.8, bezel_rim),
        StrokeKind::Inside,
    );

    // Inner display glass
    let oled_bg = Color32::from_rgb(26, 52, 44);
    p.rect_filled(screen, CornerRadius::same(11), oled_bg);
    p.rect_stroke(
        screen,
        CornerRadius::same(11),
        Stroke::new(1.0, Color32::from_rgb(14, 28, 23)),
        StrokeKind::Inside,
    );

    // Centered pinpoint front webcam + sensor in the slim top bezel
    let cam_y = chassis.top() + 3.8;
    p.circle_filled(
        Pos2::new(chassis.center().x, cam_y),
        2.1,
        Color32::from_rgb(12, 22, 18),
    );
    p.circle_filled(
        Pos2::new(chassis.center().x, cam_y),
        1.1,
        Color32::from_rgb(56, 106, 92),
    );
    p.circle_filled(
        Pos2::new(chassis.center().x + 9.0, cam_y),
        1.1,
        Color32::from_rgb(38, 66, 56),
    );

    // Quad speaker micro-grilles on left & right edges (landscape)
    if !is_portrait {
        let spk_col = Color32::from_rgb(54, 80, 71);
        for dy in [-34.0_f32, -28.0, 28.0, 34.0] {
            p.circle_filled(
                Pos2::new(chassis.left() + 3.5, chassis.center().y + dy),
                1.0,
                spk_col,
            );
            p.circle_filled(
                Pos2::new(chassis.right() - 3.5, chassis.center().y + dy),
                1.0,
                spk_col,
            );
        }
    }

    // Bottom USB-C port recess
    let port_center = Pos2::new(chassis.center().x, chassis.bottom());
    let port_slot = Rect::from_center_size(
        Pos2::new(port_center.x, chassis.bottom() - 2.0),
        Vec2::new(20.0, 3.2),
    );
    p.rect_filled(
        port_slot,
        CornerRadius::same(2),
        Color32::from_rgb(12, 20, 17),
    );

    HardwareStage {
        chassis_rect: chassis,
        screen_rect: screen,
        port_center,
        remote_top_inset: 3.0,
        screen_radius: 9,
        hu_touch_keys: Vec::new(),
    }
}

/// Car Head Unit Chassis: 9"/10" Double-DIN automotive touchscreen fascia with brushed bezel,
/// interactive left-edge capacitive touch column (`⏻`, `⌂`, `◀`, `+`, `−`), bottom chrome trim
/// & `CARPLAY · ANDROID AUTO · FM · SWC` micro-engraving.
fn paint_car_head_unit_chassis(ui: &mut Ui, c: &ThemeColors, size: Vec2) -> HardwareStage {
    let alloc = Vec2::new(size.x + 6.0, size.y + 10.0);
    let (outer, _) = ui.allocate_exact_size(alloc, Sense::hover());
    let chassis = Rect::from_center_size(Pos2::new(outer.center().x, outer.center().y - 1.0), size);
    let p = ui.painter();

    // Subtle Double-DIN dashboard mounting housing shadow
    let mount_shadow = Rect::from_center_size(
        Pos2::new(chassis.center().x, chassis.bottom() + 2.0),
        Vec2::new(size.x * 0.72, 10.0),
    );
    p.rect_filled(
        mount_shadow,
        CornerRadius::same(4),
        Color32::from_rgb(18, 28, 25),
    );

    let shadow_col = if c.dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 125)
    } else {
        Color32::from_rgba_unmultiplied(20, 40, 34, 42)
    };
    p.rect_filled(
        chassis.translate(Vec2::new(0.0, 5.0)).expand(2.0),
        CornerRadius::same(14),
        shadow_col,
    );

    // Matte piano-black / gunmetal automotive fascia
    let fascia_fill = Color32::from_rgb(20, 30, 28);
    let fascia_rim = Color32::from_rgb(76, 98, 92);
    p.rect_filled(chassis, CornerRadius::same(11), fascia_fill);
    p.rect_stroke(
        chassis,
        CornerRadius::same(11),
        Stroke::new(1.6, fascia_rim),
        StrokeKind::Inside,
    );

    // Subtle brushed silver metallic trim line along bottom chin
    let chin_h = 15.0;
    let strip_w = 25.0;
    let chin_top = chassis.bottom() - chin_h;
    p.line_segment(
        [
            Pos2::new(chassis.left() + 8.0, chin_top),
            Pos2::new(chassis.right() - 8.0, chin_top),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(128, 162, 150, 85)),
    );
    p.text(
        Pos2::new(chassis.center().x + 8.0, chin_top + chin_h * 0.52),
        Align2::CENTER_CENTER,
        "CARPLAY · ANDROID AUTO · FM · SWC",
        FontId::monospace(7.5),
        Color32::from_rgb(120, 150, 140),
    );

    // Left capacitive glass touch strip column
    let strip_rect = Rect::from_min_max(
        Pos2::new(chassis.left() + 3.0, chassis.top() + 4.0),
        Pos2::new(chassis.left() + 3.0 + strip_w, chin_top - 2.0),
    );
    p.rect_filled(
        strip_rect,
        CornerRadius::same(5),
        Color32::from_rgb(15, 24, 22),
    );
    // Separator hairline between touch strip and main screen
    p.line_segment(
        [
            Pos2::new(strip_rect.right() + 1.5, strip_rect.top() + 4.0),
            Pos2::new(strip_rect.right() + 1.5, strip_rect.bottom() - 4.0),
        ],
        Stroke::new(1.0, Color32::from_rgb(38, 56, 50)),
    );

    // MIC + RST pinholes at top of capacitive strip
    let mic_y = strip_rect.top() + 7.0;
    p.circle_filled(
        Pos2::new(strip_rect.center().x - 5.0, mic_y),
        1.3,
        Color32::from_rgb(66, 94, 86),
    );
    p.circle_filled(
        Pos2::new(strip_rect.center().x + 5.0, mic_y),
        1.1,
        Color32::from_rgb(50, 74, 66),
    );
    p.text(
        Pos2::new(strip_rect.center().x, mic_y + 7.0),
        Align2::CENTER_CENTER,
        "MIC",
        FontId::monospace(5.8),
        Color32::from_rgb(90, 118, 108),
    );

    // 5 backlit capacitive touch buttons (Power, Home, Back, Vol+, Vol-)
    let keys_spec: [(&str, &str, &str); 5] = [
        ("KEYCODE_POWER", "⏻", "Power / Mute (KEYCODE_POWER)"),
        ("KEYCODE_HOME", "⌂", "Home (KEYCODE_HOME)"),
        ("KEYCODE_BACK", "◀", "Back (KEYCODE_BACK)"),
        ("KEYCODE_VOLUME_UP", "+", "Volume + (KEYCODE_VOLUME_UP)"),
        ("KEYCODE_VOLUME_DOWN", "−", "Volume − (KEYCODE_VOLUME_DOWN)"),
    ];
    let keys_top = strip_rect.top() + 20.0;
    let keys_avail_h = (strip_rect.bottom() - keys_top - 4.0).max(80.0);
    let step_h = keys_avail_h / keys_spec.len() as f32;
    let mut hu_touch_keys = Vec::with_capacity(keys_spec.len());
    for (idx, (keycode, symbol, tooltip)) in keys_spec.iter().enumerate() {
        let cy = keys_top + step_h * (idx as f32 + 0.5);
        let k_rect = Rect::from_center_size(
            Pos2::new(strip_rect.center().x, cy),
            Vec2::new(strip_w - 4.0, (step_h - 3.0).clamp(16.0, 24.0)),
        );
        hu_touch_keys.push(HuTouchKey {
            rect: k_rect,
            keycode,
            symbol,
            tooltip,
        });
    }

    // Main widescreen IPS touchscreen panel
    let screen = Rect::from_min_max(
        Pos2::new(strip_rect.right() + 4.5, chassis.top() + 5.5),
        Pos2::new(chassis.right() - 5.5, chin_top - 4.5),
    );
    let oled_bg = Color32::from_rgb(26, 51, 43);
    p.rect_filled(screen, CornerRadius::same(6), oled_bg);
    p.rect_stroke(
        screen,
        CornerRadius::same(6),
        Stroke::new(1.0, Color32::from_rgb(12, 24, 20)),
        StrokeKind::Inside,
    );

    // Bottom Dual-USB / Harness ADB port recess
    let port_center = Pos2::new(chassis.center().x, chassis.bottom());
    let port_slot = Rect::from_center_size(
        Pos2::new(port_center.x, chassis.bottom() - 2.0),
        Vec2::new(22.0, 3.2),
    );
    p.rect_filled(
        port_slot,
        CornerRadius::same(2),
        Color32::from_rgb(10, 18, 16),
    );

    HardwareStage {
        chassis_rect: chassis,
        screen_rect: screen,
        port_center,
        remote_top_inset: 2.5,
        screen_radius: 5,
        hu_touch_keys,
    }
}

fn handle_hu_capacitive_strip(
    app: &mut ColkeApp,
    ui: &mut Ui,
    keys: &[HuTouchKey],
    connected_authorized: bool,
) {
    let p = ui.painter();
    let serial = app.selected_serial.clone();

    for (idx, k) in keys.iter().enumerate() {
        let resp = ui.interact(
            k.rect,
            ui.scope_id().with(("hu_cap_key", idx)),
            if connected_authorized {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let hovered = resp.hovered() && connected_authorized;
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            p.rect_filled(
                k.rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(76, 214, 150, 48),
            );
        }
        let col = if hovered {
            Color32::from_rgb(112, 240, 180)
        } else if connected_authorized {
            Color32::from_rgb(174, 214, 198)
        } else {
            Color32::from_rgb(116, 146, 136)
        };
        p.text(
            k.rect.center(),
            Align2::CENTER_CENTER,
            k.symbol,
            FontId::proportional(10.5),
            col,
        );
        let clicked = resp.on_hover_text(k.tooltip).clicked();
        if clicked
            && connected_authorized
            && let Some(ser) = &serial
        {
            app.remote
                .send_keyevent(app.adb.binary.clone(), ser.clone(), k.keycode);
        }
    }
}

/// STB / Android TV Box Chassis: Cohesive 16:9 TV monitor preview connected via vertical HDMI
/// link down to a matte-black physical Set-Top Box unit (status LED, IR eye, port strip).
fn paint_stb_tv_chassis(
    ui: &mut Ui,
    c: &ThemeColors,
    tv_size: Vec2,
    stb_label: &str,
    led_col: Color32,
) -> HardwareStage {
    let stand_h = 9.0;
    let hdmi_gap = 15.0;
    let stb_h = 36.0;
    let total_h = tv_size.y + stand_h + hdmi_gap + stb_h + 6.0;
    let alloc = Vec2::new(tv_size.x + 6.0, total_h);
    let (outer, _) = ui.allocate_exact_size(alloc, Sense::hover());
    let p = ui.painter();

    let shadow_col = if c.dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 118)
    } else {
        Color32::from_rgba_unmultiplied(20, 42, 34, 36)
    };

    // --- A. Top 16:9 TV / Monitor ---
    let tv_rect = Rect::from_min_size(
        Pos2::new(outer.center().x - tv_size.x * 0.5, outer.top() + 2.0),
        tv_size,
    );
    p.rect_filled(
        tv_rect.translate(Vec2::new(0.0, 4.0)).expand(1.5),
        CornerRadius::same(10),
        shadow_col,
    );
    p.rect_filled(
        tv_rect,
        CornerRadius::same(8),
        Color32::from_rgb(20, 32, 28),
    );
    p.rect_stroke(
        tv_rect,
        CornerRadius::same(8),
        Stroke::new(1.4, Color32::from_rgb(64, 90, 82)),
        StrokeKind::Inside,
    );

    let screen = Rect::from_min_max(
        Pos2::new(tv_rect.left() + 5.0, tv_rect.top() + 5.0),
        Pos2::new(tv_rect.right() - 5.0, tv_rect.bottom() - 8.5),
    );
    p.rect_filled(screen, CornerRadius::same(4), Color32::from_rgb(25, 50, 42));
    p.rect_stroke(
        screen,
        CornerRadius::same(4),
        Stroke::new(0.9, Color32::from_rgb(12, 24, 20)),
        StrokeKind::Inside,
    );
    // Tiny centered TV status dot on lower bezel lip
    p.circle_filled(
        Pos2::new(tv_rect.center().x, tv_rect.bottom() - 4.0),
        1.5,
        led_col,
    );

    // Minimalist TV stand neck & foot
    let neck = Rect::from_min_size(
        Pos2::new(tv_rect.center().x - 10.0, tv_rect.bottom()),
        Vec2::new(20.0, 6.0),
    );
    let foot = Rect::from_min_size(
        Pos2::new(tv_rect.center().x - 36.0, neck.bottom() - 1.0),
        Vec2::new(72.0, 3.5),
    );
    p.rect_filled(neck, CornerRadius::same(1), Color32::from_rgb(44, 62, 56));
    p.rect_filled(foot, CornerRadius::same(2), Color32::from_rgb(62, 86, 78));

    // --- B. Vertical HDMI link from TV down to STB Box ---
    let stb_w = (tv_size.x * 0.78).clamp(186.0, 224.0);
    let stb_top = foot.bottom() + hdmi_gap;
    let stb_rect = Rect::from_min_size(
        Pos2::new(outer.center().x - stb_w * 0.5, stb_top),
        Vec2::new(stb_w, stb_h),
    );

    p.line_segment(
        [
            Pos2::new(outer.center().x, foot.bottom()),
            Pos2::new(outer.center().x, stb_rect.top()),
        ],
        Stroke::new(2.0, Color32::from_rgb(64, 118, 98)),
    );
    let hdmi_pill = Rect::from_center_size(
        Pos2::new(outer.center().x, (foot.bottom() + stb_rect.top()) * 0.5),
        Vec2::new(34.0, 12.0),
    );
    p.rect_filled(
        hdmi_pill,
        CornerRadius::same(4),
        Color32::from_rgb(24, 48, 40),
    );
    p.rect_stroke(
        hdmi_pill,
        CornerRadius::same(4),
        Stroke::new(0.8, Color32::from_rgb(76, 152, 122)),
        StrokeKind::Inside,
    );
    p.text(
        hdmi_pill.center(),
        Align2::CENTER_CENTER,
        "HDMI",
        FontId::monospace(7.2),
        Color32::from_rgb(176, 224, 206),
    );

    // --- C. Physical Set-Top Box Enclosure ---
    p.rect_filled(
        stb_rect.translate(Vec2::new(0.0, 3.5)).expand(1.0),
        CornerRadius::same(8),
        shadow_col,
    );
    // Tiny rubber feet under STB
    for fx in [stb_rect.left() + 14.0, stb_rect.right() - 26.0] {
        p.rect_filled(
            Rect::from_min_size(Pos2::new(fx, stb_rect.bottom() - 0.5), Vec2::new(12.0, 2.5)),
            CornerRadius::same(1),
            Color32::from_rgb(16, 24, 22),
        );
    }
    p.rect_filled(
        stb_rect,
        CornerRadius::same(7),
        Color32::from_rgb(22, 34, 30),
    );
    p.rect_stroke(
        stb_rect,
        CornerRadius::same(7),
        Stroke::new(1.3, Color32::from_rgb(66, 94, 84)),
        StrokeKind::Inside,
    );
    // Top chamfer highlight line on STB front
    p.line_segment(
        [
            Pos2::new(stb_rect.left() + 8.0, stb_rect.top() + 3.0),
            Pos2::new(stb_rect.right() - 8.0, stb_rect.top() + 3.0),
        ],
        Stroke::new(0.8, Color32::from_rgba_unmultiplied(142, 182, 168, 65)),
    );

    // Glowing front power LED
    let led_pos = Pos2::new(stb_rect.left() + 13.0, stb_rect.center().y + 1.0);
    p.circle_filled(
        led_pos,
        5.5,
        Color32::from_rgba_unmultiplied(led_col.r(), led_col.g(), led_col.b(), 65),
    );
    p.circle_filled(led_pos, 2.6, led_col);

    // Translucent IR receiver window
    let ir_box = Rect::from_center_size(
        Pos2::new(stb_rect.left() + 31.0, stb_rect.center().y + 1.0),
        Vec2::new(15.0, 9.0),
    );
    p.rect_filled(ir_box, CornerRadius::same(3), Color32::from_rgb(11, 18, 16));
    p.rect_stroke(
        ir_box,
        CornerRadius::same(3),
        Stroke::new(0.7, Color32::from_rgb(50, 74, 66)),
        StrokeKind::Inside,
    );
    p.text(
        ir_box.center(),
        Align2::CENTER_CENTER,
        "IR",
        FontId::monospace(6.2),
        Color32::from_rgb(116, 148, 138),
    );

    // STB Hardware label + right-side micro ports
    p.text(
        Pos2::new(stb_rect.left() + 45.0, stb_rect.top() + 13.0),
        Align2::LEFT_CENTER,
        stb_label,
        FontId::monospace(8.5),
        Color32::from_rgb(218, 238, 230),
    );
    p.text(
        Pos2::new(stb_rect.left() + 45.0, stb_rect.bottom() - 10.0),
        Align2::LEFT_CENTER,
        "HDMI · LAN · USB · SD",
        FontId::monospace(6.8),
        Color32::from_rgb(122, 158, 146),
    );

    // Bottom ADB / USB / LAN port recess on STB enclosure
    let port_center = Pos2::new(stb_rect.center().x, stb_rect.bottom());
    let port_slot = Rect::from_center_size(
        Pos2::new(port_center.x, stb_rect.bottom() - 1.5),
        Vec2::new(20.0, 3.0),
    );
    p.rect_filled(
        port_slot,
        CornerRadius::same(2),
        Color32::from_rgb(10, 18, 15),
    );

    HardwareStage {
        chassis_rect: stb_rect,
        screen_rect: screen,
        port_center,
        remote_top_inset: 2.0,
        screen_radius: 3,
        hu_touch_keys: Vec::new(),
    }
}

fn render_standby_screen(
    ui: &mut Ui,
    lang: Language,
    screen: Rect,
    brand: SetupBrand,
    form_factor: DeviceFormFactor,
    adb_missing: bool,
) -> Option<StandbyScreenAction> {
    let t = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(Duration::from_millis(33));

    let pulse = ((t * 2.8).sin() * 0.5 + 0.5) as f32;
    let p = ui.painter();
    let is_landscape = screen.width() > screen.height() * 1.05;

    let dot_col = Color32::from_rgb(232, 162, 54);
    let glow_alpha = (50.0 + pulse * 85.0) as u8;
    let dots = match ((t * 1.8) as usize) % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };
    let pill_label = if adb_missing {
        tr(lang, "UNDUH ADB", "DOWNLOAD ADB")
    } else {
        tr(lang, "PANDUAN USB", "USB SETUP")
    };
    let wait_txt = if adb_missing {
        tr(lang, "ADB belum terpasang", "ADB not installed")
    } else {
        match form_factor {
            DeviceFormFactor::CarHeadUnit => {
                tr(lang, "Menunggu Wi-Fi / Dual-USB", "Waiting for Wi-Fi / USB")
            }
            DeviceFormFactor::Stb => tr(lang, "Menunggu LAN / USB ADB", "Waiting for LAN / USB"),
            _ => tr(lang, "Menunggu kabel USB", "Waiting for USB port"),
        }
    };

    if is_landscape {
        // --- Sleek Horizontal Standby Screen (Tablet / Car Head Unit / STB TV) ---
        let status_y = screen.top() + 15.0;
        let header_txt = format!("STANDBY · {}", form_factor.standby_tag());
        let dot_x =
            (screen.center().x - (header_txt.len() as f32 * 3.1) - 8.0).max(screen.left() + 14.0);
        p.circle_filled(
            Pos2::new(dot_x, status_y),
            4.5,
            Color32::from_rgba_unmultiplied(232, 162, 54, glow_alpha),
        );
        p.circle_filled(Pos2::new(dot_x, status_y), 2.5, dot_col);
        p.text(
            Pos2::new(screen.center().x + 4.0, status_y),
            Align2::CENTER_CENTER,
            header_txt,
            FontId::monospace(9.5),
            dot_col,
        );

        let wordmark_y = screen.top() + screen.height() * 0.40;
        let wordmark = brand.phone_wordmark();
        let wm_size = if wordmark.len() >= 11 { 17.5 } else { 21.0 };
        p.text(
            Pos2::new(screen.center().x, wordmark_y),
            Align2::CENTER_CENTER,
            wordmark,
            FontId::proportional(wm_size),
            Color32::from_rgb(240, 248, 244),
        );
        let uw = (screen.width() * 0.28).clamp(40.0, 64.0);
        p.line_segment(
            [
                Pos2::new(screen.center().x - uw * 0.5, wordmark_y + 15.0),
                Pos2::new(screen.center().x + uw * 0.5, wordmark_y + 15.0),
            ],
            Stroke::new(1.3, Color32::from_rgba_unmultiplied(128, 178, 158, 110)),
        );

        // Compact CTA button centered in lower middle
        let pill_rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.bottom() - 40.0),
            Vec2::new((screen.width() * 0.52).clamp(108.0, 142.0), 24.0),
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
            dot_col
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
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            pill_label,
            FontId::monospace(9.8),
            Color32::from_rgb(232, 244, 238),
        );

        let scan_rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.bottom() - 14.0),
            Vec2::new(screen.width() * 0.88, 18.0),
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
            format!("{wait_txt}{dots}"),
            FontId::proportional(9.8),
            if scan_resp.hovered() {
                dot_col
            } else {
                Color32::from_rgb(162, 192, 180)
            },
        );

        if pill_resp.clicked() {
            return Some(if adb_missing {
                StandbyScreenAction::DownloadAdb
            } else {
                StandbyScreenAction::OpenUsbGuide
            });
        } else if scan_resp.clicked() {
            return Some(StandbyScreenAction::Rescan);
        }
        return None;
    }

    // --- Portrait Standby Screen (Smartphone) ---
    let status_y = screen.top() + screen.height() * 0.21;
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
        tr(lang, "SIAGA", "STANDBY"),
        FontId::proportional(11.5),
        dot_col,
    );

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
    let uw = (screen.width() * 0.26).clamp(32.0, 52.0);
    p.line_segment(
        [
            Pos2::new(screen.center().x - uw * 0.5, wordmark_y + 20.0),
            Pos2::new(screen.center().x + uw * 0.5, wordmark_y + 20.0),
        ],
        Stroke::new(1.5, Color32::from_rgba_unmultiplied(128, 178, 158, 110)),
    );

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
        dot_col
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
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        pill_label,
        FontId::monospace(10.5),
        Color32::from_rgb(232, 244, 238),
    );

    p.text(
        Pos2::new(screen.center().x, screen.bottom() - 28.0),
        Align2::CENTER_CENTER,
        format!("{wait_txt}{dots}"),
        FontId::proportional(11.0),
        Color32::from_rgb(162, 192, 180),
    );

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
            dot_col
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

fn render_unauthorized_screen(
    ui: &mut Ui,
    lang: Language,
    screen: Rect,
    form_factor: DeviceFormFactor,
) {
    let t = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(Duration::from_millis(40));
    let pulse = ((t * 3.2).sin() * 0.5 + 0.5) as f32;
    let p = ui.painter();
    let is_landscape = screen.width() > screen.height() * 1.05;
    let amber = Color32::from_rgb(242, 174, 64);

    if is_landscape {
        let status_y = screen.top() + 15.0;
        p.circle_filled(
            Pos2::new(screen.center().x - 42.0, status_y),
            4.8,
            Color32::from_rgba_unmultiplied(242, 174, 64, (55.0 + pulse * 90.0) as u8),
        );
        p.circle_filled(Pos2::new(screen.center().x - 42.0, status_y), 2.6, amber);
        p.text(
            Pos2::new(screen.center().x + 6.0, status_y),
            Align2::CENTER_CENTER,
            "AUTHORIZE",
            FontId::monospace(10.5),
            amber,
        );

        let dlg = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.center().y + 2.0),
            Vec2::new(screen.width() * 0.86, 62.0),
        );
        p.rect_filled(dlg, CornerRadius::same(8), Color32::from_rgb(34, 62, 53));
        p.rect_stroke(
            dlg,
            CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(242, 174, 64, 150)),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(dlg.left() + 10.0, dlg.top() + 21.0),
            Align2::LEFT_CENTER,
            "Allow USB debugging?",
            FontId::proportional(10.8),
            Color32::from_rgb(242, 248, 245),
        );
        p.text(
            Pos2::new(dlg.left() + 10.0, dlg.top() + 41.0),
            Align2::LEFT_CENTER,
            tr(lang, "Centang Always allow", "Check Always allow"),
            FontId::proportional(9.5),
            Color32::from_rgb(172, 200, 189),
        );

        let allow_btn = Rect::from_center_size(
            Pos2::new(dlg.right() - 36.0, dlg.center().y),
            Vec2::new(56.0, 22.0),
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
            FontId::proportional(9.5),
            Color32::WHITE,
        );

        p.text(
            Pos2::new(screen.center().x, screen.bottom() - 14.0),
            Align2::CENTER_CENTER,
            form_factor.allow_prompt_label(lang),
            FontId::proportional(10.0),
            Color32::from_rgb(174, 204, 192),
        );
        return;
    }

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
        form_factor.allow_prompt_label(lang),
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
    form_factor: DeviceFormFactor,
) {
    let Some(info) = app.active_device_info.clone() else {
        return;
    };
    let active_pkgs = app.packages.iter().filter(|p| p.is_installed_u0).count();
    let p = ui.painter();
    let emerald = Color32::from_rgb(76, 214, 150);
    let is_landscape = screen.width() > screen.height() * 1.05;

    let (compat_fg, _, _) = compat_colors(c, info.compatibility);
    let compat_lbl = match info.compatibility {
        CompatibilityStatus::Supported => "SUPPORTED",
        CompatibilityStatus::Partial => "PARTIAL",
        CompatibilityStatus::Unsupported => "NOT READY",
    };

    let brand_upper = if info.brand.is_empty() {
        info.os_flavor.brand_key().to_uppercase()
    } else {
        info.brand.to_uppercase()
    };
    let model_title = if info.model.is_empty() {
        info.friendly_title()
    } else {
        info.model.clone()
    };
    let os_short = format!("Android {} · API {}", info.android_version, info.sdk_int);
    let conn_label = if is_wireless_serial(&info.serial) {
        if form_factor == DeviceFormFactor::Stb {
            "LAN / WI-FI"
        } else {
            "WI-FI ADB"
        }
    } else {
        "USB ADB"
    };

    if is_landscape {
        // --- Sleek 2-Column Landscape Dashboard (Tablet / Car Head Unit / STB TV) ---
        let top_y = screen.top() + 13.0;
        p.circle_filled(
            Pos2::new(screen.left() + 12.0, top_y),
            4.5,
            Color32::from_rgba_unmultiplied(76, 214, 150, 55),
        );
        p.circle_filled(Pos2::new(screen.left() + 12.0, top_y), 2.5, emerald);
        p.text(
            Pos2::new(screen.left() + 20.0, top_y),
            Align2::LEFT_CENTER,
            conn_label,
            FontId::monospace(8.8),
            emerald,
        );

        let c_pill = Rect::from_min_size(
            Pos2::new(screen.right() - 74.0, top_y - 8.5),
            Vec2::new(66.0, 17.0),
        );
        p.rect_filled(
            c_pill,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(compat_fg.r(), compat_fg.g(), compat_fg.b(), 38),
        );
        p.rect_stroke(
            c_pill,
            CornerRadius::same(8),
            Stroke::new(0.9, compat_fg),
            StrokeKind::Inside,
        );
        p.text(
            c_pill.center(),
            Align2::CENTER_CENTER,
            compat_lbl,
            FontId::monospace(8.0),
            Color32::from_rgb(236, 248, 242),
        );

        // Middle 2-column content area
        let mid_top = screen.top() + 28.0;
        let mid_bot = screen.bottom() - 34.0;
        let mid_cy = (mid_top + mid_bot) * 0.5;
        let left_x = screen.left() + 10.0;

        // Left Column: Brand · Form Factor, Model, OS version
        let tag_line = format!(
            "{} · {}",
            brand_upper.chars().take(10).collect::<String>(),
            form_factor.short_label(lang).to_uppercase()
        );
        p.text(
            Pos2::new(left_x, mid_cy - 21.0),
            Align2::LEFT_CENTER,
            tag_line,
            FontId::monospace(8.5),
            Color32::from_rgb(148, 194, 176),
        );

        let compact_model: String = if model_title.chars().count() > 16 {
            format!("{}…", model_title.chars().take(15).collect::<String>())
        } else {
            model_title
        };
        let m_size = if compact_model.len() > 13 { 12.8 } else { 14.5 };
        p.text(
            Pos2::new(left_x, mid_cy - 3.0),
            Align2::LEFT_CENTER,
            compact_model,
            FontId::proportional(m_size),
            Color32::from_rgb(242, 250, 246),
        );

        p.text(
            Pos2::new(left_x, mid_cy + 15.0),
            Align2::LEFT_CENTER,
            os_short,
            FontId::proportional(9.5),
            Color32::from_rgb(174, 206, 194),
        );

        // Right Column: Compact dark telemetry box (Apps + Storage bar)
        let box_w = (screen.width() * 0.39).clamp(86.0, 106.0);
        let box_h = (mid_bot - mid_top - 4.0).clamp(52.0, 68.0);
        let box_rect = Rect::from_min_size(
            Pos2::new(screen.right() - box_w - 8.0, mid_cy - box_h * 0.5),
            Vec2::new(box_w, box_h),
        );
        p.rect_filled(
            box_rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(13, 28, 23, 185),
        );
        p.rect_stroke(
            box_rect,
            CornerRadius::same(7),
            Stroke::new(0.9, Color32::from_rgba_unmultiplied(110, 158, 138, 70)),
            StrokeKind::Inside,
        );

        p.text(
            Pos2::new(box_rect.left() + 7.0, box_rect.top() + 13.0),
            Align2::LEFT_CENTER,
            tr(lang, "Paket", "Apps"),
            FontId::proportional(9.0),
            Color32::from_rgb(154, 186, 174),
        );
        p.text(
            Pos2::new(box_rect.right() - 7.0, box_rect.top() + 13.0),
            Align2::RIGHT_CENTER,
            format!("{active_pkgs}"),
            FontId::monospace(10.0),
            Color32::from_rgb(240, 248, 244),
        );

        if let Some(st) = &info.storage {
            p.text(
                Pos2::new(box_rect.left() + 7.0, box_rect.top() + 31.0),
                Align2::LEFT_CENTER,
                "Disk",
                FontId::proportional(9.0),
                Color32::from_rgb(154, 186, 174),
            );
            p.text(
                Pos2::new(box_rect.right() - 7.0, box_rect.top() + 31.0),
                Align2::RIGHT_CENTER,
                format!("{}%", st.use_percent),
                FontId::monospace(9.5),
                Color32::from_rgb(218, 236, 228),
            );
            let bar_bg = Rect::from_min_max(
                Pos2::new(box_rect.left() + 7.0, box_rect.bottom() - 12.0),
                Pos2::new(box_rect.right() - 7.0, box_rect.bottom() - 7.5),
            );
            p.rect_filled(bar_bg, CornerRadius::same(2), Color32::from_rgb(35, 62, 53));
            let frac = (st.use_percent as f32 / 100.0).clamp(0.0, 1.0);
            let bar_fill = Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * frac, 4.5));
            let bar_col = if st.use_percent >= 88 {
                Color32::from_rgb(238, 108, 102)
            } else if st.use_percent >= 72 {
                Color32::from_rgb(242, 174, 64)
            } else {
                emerald
            };
            p.rect_filled(bar_fill, CornerRadius::same(2), bar_col);
        }

        // Bottom Live Remote CTA strip
        let cta_rect = Rect::from_center_size(
            Pos2::new(screen.center().x, screen.bottom() - 16.5),
            Vec2::new((screen.width() - 20.0).max(120.0), 23.0),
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
        p.rect_filled(cta_rect, CornerRadius::same(6), cta_fill);
        p.text(
            cta_rect.center(),
            Align2::CENTER_CENTER,
            tr(
                lang,
                "▶ Live Remote (Tap & Swipe)",
                "▶ Live Remote (Tap & Swipe)",
            ),
            FontId::proportional(10.2),
            Color32::WHITE,
        );
        if cta_resp.clicked() {
            app.phone_stage_mode = PhoneStageMode::LiveRemote;
        }
        return;
    }

    // --- Portrait Connected Info Screen (Smartphone) ---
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
        if is_wireless_serial(&info.serial) {
            "WI-FI CONNECTED"
        } else {
            "USB CONNECTED"
        },
        FontId::proportional(10.5),
        emerald,
    );

    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.25),
        Align2::CENTER_CENTER,
        brand_upper,
        FontId::monospace(10.5),
        Color32::from_rgb(154, 192, 177),
    );

    let model_size = if model_title.len() > 16 { 14.5 } else { 17.5 };
    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.32),
        Align2::CENTER_CENTER,
        model_title,
        FontId::proportional(model_size),
        Color32::from_rgb(242, 250, 246),
    );

    p.text(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.39),
        Align2::CENTER_CENTER,
        os_short,
        FontId::proportional(11.0),
        Color32::from_rgb(176, 208, 196),
    );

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

    let box_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.top() + screen.height() * 0.65),
        Vec2::new(screen.width() * 0.88, 68.0),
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
        Pos2::new(box_rect.left() + 8.0, box_rect.top() + 15.0),
        Align2::LEFT_CENTER,
        tr(lang, "Paket Aktif", "Active Apps"),
        FontId::proportional(9.8),
        Color32::from_rgb(154, 186, 174),
    );
    p.text(
        Pos2::new(box_rect.right() - 8.0, box_rect.top() + 15.0),
        Align2::RIGHT_CENTER,
        format!("{active_pkgs}"),
        FontId::monospace(10.8),
        Color32::from_rgb(240, 248, 244),
    );

    if let Some(st) = &info.storage {
        p.text(
            Pos2::new(box_rect.left() + 8.0, box_rect.top() + 36.0),
            Align2::LEFT_CENTER,
            "Storage",
            FontId::proportional(9.6),
            Color32::from_rgb(154, 186, 174),
        );
        p.text(
            Pos2::new(box_rect.right() - 8.0, box_rect.top() + 36.0),
            Align2::RIGHT_CENTER,
            format!("{}/{} ({}%)", st.used, st.size, st.use_percent),
            FontId::monospace(8.8),
            Color32::from_rgb(218, 236, 228),
        );
        let bar_bg = Rect::from_min_max(
            Pos2::new(box_rect.left() + 8.0, box_rect.bottom() - 14.0),
            Pos2::new(box_rect.right() - 8.0, box_rect.bottom() - 9.0),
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

/// Compact hardware identity badge shown below landscape form factors (Tablet / Car HU / STB)
/// in Info/Standby modes to balance the stage and surface hardware capabilities cleanly.
fn render_hardware_identity_card(
    app: &ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    form_factor: DeviceFormFactor,
) {
    let res_note = app
        .active_device_info
        .as_ref()
        .and_then(|d| d.screen_size)
        .map(|(w, h)| format!("{w}×{h}"));

    let subtitle = match form_factor {
        DeviceFormFactor::Tablet => res_note.unwrap_or_else(|| {
            tr(
                lang,
                "Layar lebar · Mode Tablet otomatis",
                "Wide screen · Auto Tablet mode",
            )
            .to_string()
        }),
        DeviceFormFactor::CarHeadUnit => {
            if let Some(res) = res_note {
                format!("{res} · CarPlay/AA & SWC Shield")
            } else {
                tr(
                    lang,
                    "9\"/10\" · Proteksi CarPlay/AA, FM, BT & SWC",
                    "9\"/10\" · CarPlay/AA, FM, BT & SWC Shield",
                )
                .to_string()
            }
        }
        DeviceFormFactor::Stb => {
            if let Some(res) = res_note {
                format!("HDMI {res} · LAN / USB ADB")
            } else {
                tr(
                    lang,
                    "HDMI TV Output · LAN / Wi-Fi / USB ADB",
                    "HDMI TV Output · LAN / Wi-Fi / USB ADB",
                )
                .to_string()
            }
        }
        DeviceFormFactor::Phone => return,
    };

    Frame::new()
        .fill(c.bg_card_alt)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 4.0).min(264.0));
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    badge(ui, form_factor.standby_tag(), c.accent, c.bg_card);
                    ui.label(
                        RichText::new(form_factor.full_label(lang))
                            .size(11.0)
                            .strong()
                            .color(c.text),
                    );
                });
                ui.add_space(2.0);
                ui.label(RichText::new(subtitle).size(10.0).color(c.muted));
            });
        });
}

/// Interactive Live Screen Mirror inside the active device chassis with direct click/tap & drag/swipe.
fn render_live_remote_screen(
    app: &mut ColkeApp,
    ui: &mut Ui,
    _c: &ThemeColors,
    lang: Language,
    stage: &HardwareStage,
    form_factor: DeviceFormFactor,
) {
    let p = ui.painter();
    let screen = stage.screen_rect;
    let display_area = Rect::from_min_max(
        Pos2::new(screen.left() + 2.5, screen.top() + stage.remote_top_inset),
        Pos2::new(screen.right() - 2.5, screen.bottom() - 2.5),
    );
    p.rect_filled(
        display_area,
        CornerRadius::same(stage.screen_radius),
        Color32::from_rgb(10, 18, 15),
    );

    if let Some(tex) = &app.remote.texture {
        let tex_size = tex.resolution_vec2();
        let aspect = if tex_size.y > 0.0 {
            tex_size.x / tex_size.y
        } else if form_factor.is_landscape_preferred() {
            1.6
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

        // Handle direct tap & drag-swipe on the device screen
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
            FontId::proportional(11.5),
            Color32::from_rgb(242, 174, 64),
        );
        let short_err: String = err.chars().take(46).collect();
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 4.0),
            Align2::CENTER_CENTER,
            short_err,
            FontId::proportional(9.2),
            Color32::from_rgb(176, 204, 194),
        );
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 22.0),
            Align2::CENTER_CENTER,
            form_factor.wake_hint_label(lang),
            FontId::proportional(9.2),
            Color32::from_rgb(142, 178, 166),
        );
    } else {
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y - 6.0),
            Align2::CENTER_CENTER,
            form_factor.capturing_label(lang),
            FontId::proportional(11.2),
            Color32::from_rgb(186, 218, 204),
        );
        p.text(
            Pos2::new(display_area.center().x, display_area.center().y + 13.0),
            Align2::CENTER_CENTER,
            tr(lang, "Tap / Drag untuk kontrol", "Tap / Drag to control"),
            FontId::proportional(9.8),
            Color32::from_rgb(138, 174, 162),
        );
    }
}

/// Interactive hardware navigation dock, quick text sender, and screenshot bar
/// displayed cleanly below the device chassis when in `Live Remote` mode.
fn render_remote_controls_dock(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    form_factor: DeviceFormFactor,
) {
    let Some(serial) = app.selected_serial.clone() else {
        return;
    };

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
                                .min_size(Vec2::new(36.0, 24.0))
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

                // Row 2: Quick text input to focused field on connected device
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut app.remote.text_input)
                            .desired_width((ui.available_width() - 56.0).max(116.0))
                            .hint_text(form_factor.type_hint_label(lang)),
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

/// Paints the animated USB-C cable beneath the active device's port.
fn paint_usb_cable(ui: &mut Ui, c: &ThemeColors, port_center: Pos2, state: CableState) {
    let stage_h = 74.0;
    let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(140.0, stage_h), Sense::hover());
    let p = ui.painter();
    let cx = port_center.x;
    let top_y = port_center.y;

    let t = ui.input(|i| i.time);
    let (gap, halo_col) = match state {
        CableState::Waiting => {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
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

    if let Some(halo) = halo_col {
        p.circle_filled(Pos2::new(cx, top_y + 1.0), 12.0, halo);
    }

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

    let body_top = tip_top + tip_h - 1.0;
    let body_rect = Rect::from_min_size(Pos2::new(cx - 9.5, body_top), Vec2::new(19.0, 22.0));
    p.rect_filled(
        body_rect,
        CornerRadius::same(4),
        Color32::from_rgb(36, 48, 44),
    );
    p.rect_stroke(
        body_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, Color32::from_rgb(64, 82, 76)),
        StrokeKind::Inside,
    );
    for dy in [7.0_f32, 11.0, 15.0] {
        p.line_segment(
            [
                Pos2::new(body_rect.left() + 4.0, body_rect.top() + dy),
                Pos2::new(body_rect.right() - 4.0, body_rect.top() + dy),
            ],
            Stroke::new(1.0, Color32::from_rgb(66, 84, 78)),
        );
    }

    let neck_rect = Rect::from_min_size(
        Pos2::new(cx - 5.0, body_rect.bottom() - 1.0),
        Vec2::new(10.0, 7.0),
    );
    p.rect_filled(
        neck_rect,
        CornerRadius::same(2),
        Color32::from_rgb(28, 38, 35),
    );

    let cord_bottom = stage_rect.bottom().max(neck_rect.bottom() + 22.0);
    p.line_segment(
        [
            Pos2::new(cx, neck_rect.bottom()),
            Pos2::new(cx, cord_bottom),
        ],
        Stroke::new(4.2, Color32::from_rgb(34, 46, 42)),
    );
}

fn paint_wireless_indicator(
    ui: &mut Ui,
    c: &ThemeColors,
    chassis: Rect,
    form_factor: DeviceFormFactor,
) {
    let (stage, _) = ui.allocate_exact_size(Vec2::new(180.0, 54.0), Sense::hover());
    let p = ui.painter();
    let cx = chassis.center().x;
    let cy = stage.top() + 20.0;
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
    let lbl = match form_factor {
        DeviceFormFactor::CarHeadUnit => "Wi-Fi / Hotspot ADB Active",
        DeviceFormFactor::Stb => "LAN / Wi-Fi ADB Active",
        _ => "Wireless ADB Active",
    };
    p.text(
        Pos2::new(cx, stage.bottom() - 9.0),
        Align2::CENTER_CENTER,
        lbl,
        FontId::monospace(9.8),
        c.muted,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_chassis_never_exceeds_panel_width_across_os_viewports() {
        // Test across macOS, Windows (1366x768 @ 125% DPI -> 614px tall), Linux, and minimum window.
        for &(panel_w, avail_h) in &[
            (296.0_f32, 740.0_f32),
            (296.0, 560.0),
            (260.0, 520.0),
            (220.0, 480.0),
        ] {
            for &ff in &[
                DeviceFormFactor::Phone,
                DeviceFormFactor::Tablet,
                DeviceFormFactor::CarHeadUnit,
                DeviceFormFactor::Stb,
            ] {
                for &remote in &[false, true] {
                    for &portrait in &[false, true] {
                        let sz = compute_stage_chassis_size(ff, panel_w, avail_h, remote, portrait);
                        let alloc_w = sz.x + 10.0;
                        assert!(
                            alloc_w <= panel_w + 0.5,
                            "chassis {:?} alloc_w={alloc_w} overflowed panel_w={panel_w} (avail_h={avail_h}, remote={remote})",
                            ff
                        );
                    }
                }
            }
        }
    }
}
