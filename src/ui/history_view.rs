use crate::adb::{collect_apk_files, reveal_in_file_manager};
use crate::app::ColkeApp;
use crate::history::{history_dir, write_device_report};
use crate::i18n::tr;
use crate::models::{ActionResultRecord, DebloatAction};
use crate::ui::{badge, card_frame, kpi_card, primary_button, status_dot, subtle_card_frame};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use std::path::Path;

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "History Perangkat & Restore",
                    "Device History & 1-Click Restore",
                ))
                .size(19.0)
                .strong(),
            );
            ui.label(
                RichText::new(tr(
                    lang,
                    "Riwayat permanen setiap HP beserta daftar paket yang didebloat, backup .apk, dan export laporan.",
                    "Permanent history of every device debloated, backed-up .apk packages, 1-click restore, and reports.",
                ))
                .size(12.0)
                .color(c.muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(tr(lang, "Buka Folder History", "Open History Folder"))
                .clicked()
            {
                let dir = history_dir();
                let _ = std::fs::create_dir_all(&dir);
                reveal_in_file_manager(&dir, false);
            }
        });
    });

    ui.add_space(10.0);

    if app.history.devices.is_empty() {
        card_frame(&c).show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Belum ada riwayat perangkat tersimpan.",
                    "No device history saved yet.",
                ))
                .size(15.0)
                .strong(),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Begitu HP Android dipindai atau didebloat, profil & daftar paketnya otomatis tersimpan di sini.",
                    "As soon as an Android device is scanned or debloated, its profile and removed packages are saved here.",
                ))
                .color(c.text_secondary),
            );
        });
        return;
    }

    let mut serials: Vec<String> = app.history.devices.keys().cloned().collect();
    serials.sort_by(|a, b| {
        app.history.devices[b]
            .last_seen
            .cmp(&app.history.devices[a].last_seen)
    });

    if app
        .selected_history_serial
        .as_ref()
        .map(|s| !app.history.devices.contains_key(s))
        .unwrap_or(true)
    {
        app.selected_history_serial = serials.first().cloned();
    }

    let connected_serial = app.active_device_info.as_ref().map(|d| d.serial.clone());

    let mut restore_requests: Vec<(String, ActionResultRecord)> = Vec::new();
    let mut restore_all_request: Option<(String, Vec<ActionResultRecord>)> = None;
    let mut export_serial: Option<String> = None;

    ui.horizontal_top(|ui| {
        // Left Master List
        ui.allocate_ui_with_layout(
            egui::vec2(256.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        tr(lang, "PERANGKAT TERSIMPAN", "SAVED DEVICES"),
                        serials.len()
                    ))
                    .size(11.0)
                    .strong()
                    .color(c.muted),
                );
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt("history_devices_master")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for ser in &serials {
                            let dev = &app.history.devices[ser];
                            let is_sel = app.selected_history_serial.as_deref() == Some(ser);
                            let is_online = connected_serial.as_deref() == Some(ser);
                            let debloated_n = dev.active_debloated_packages().len();

                            let fill = if is_sel { c.blue_bg } else { c.bg_card };
                            let stroke = if is_sel {
                                Stroke::new(1.4, c.accent)
                            } else {
                                Stroke::new(1.0, c.border)
                            };

                            let resp = Frame::new()
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_min_width(232.0);
                                    ui.horizontal(|ui| {
                                        status_dot(
                                            ui,
                                            if is_online { c.green } else { c.muted },
                                            3.5,
                                        );
                                        ui.label(
                                            RichText::new(format!("{} {}", dev.brand, dev.model))
                                                .strong()
                                                .size(13.0),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{} • {}",
                                            dev.device_codename, dev.serial
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(c.muted),
                                    );
                                    ui.add_space(5.0);
                                    ui.horizontal(|ui| {
                                        badge(
                                            ui,
                                            &format!(
                                                "{debloated_n} {}",
                                                tr(lang, "terdebloat", "debloated")
                                            ),
                                            if debloated_n > 0 { c.amber } else { c.green },
                                            if debloated_n > 0 { c.amber_bg } else { c.green_bg },
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                dev.total_sessions_executed(),
                                                tr(lang, "sesi", "sessions")
                                            ))
                                            .size(11.0)
                                            .color(c.muted),
                                        );
                                    });
                                });

                            if resp.response.interact(egui::Sense::click()).clicked() {
                                app.selected_history_serial = Some(ser.clone());
                            }
                            ui.add_space(6.0);
                        }
                    });
            },
        );

        ui.add_space(12.0);

        // Right Detail Pane
        ui.vertical(|ui| {
            let Some(sel_ser) = app.selected_history_serial.clone() else {
                return;
            };
            let Some(dev) = app.history.devices.get(&sel_ser).cloned() else {
                return;
            };
            let is_online = connected_serial.as_deref() == Some(sel_ser.as_str());
            let busy = app.is_busy();
            let active_debloated = dev.active_debloated_packages();
            let restorable: Vec<ActionResultRecord> = active_debloated
                .iter()
                .filter(|r| is_record_restorable(r))
                .cloned()
                .collect();

            ScrollArea::vertical()
                .id_salt("history_detail_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    card_frame(&c).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} {}", dev.brand, dev.model))
                                            .size(17.5)
                                            .strong(),
                                    );
                                    if is_online {
                                        badge(ui, "ONLINE", c.green, c.green_bg);
                                    } else {
                                        badge(ui, "OFFLINE", c.muted, c.bg_card_alt);
                                    }
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "{} • Android {} • Serial {} • Update: {}",
                                        dev.os_display, dev.android_version, dev.serial, dev.last_seen
                                    ))
                                    .size(11.5)
                                    .color(c.muted),
                                );
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .button(tr(lang, "Export Laporan (.md)", "Export Report (.md)"))
                                    .clicked()
                                {
                                    export_serial = Some(dev.serial.clone());
                                }
                                if primary_button(
                                    ui,
                                    &c,
                                    &format!(
                                        "{} ({})",
                                        tr(lang, "Restore Semua", "Restore All"),
                                        restorable.len()
                                    ),
                                    is_online && !busy && !restorable.is_empty(),
                                    c.accent_btn,
                                )
                                .clicked()
                                {
                                    restore_all_request =
                                        Some((dev.serial.clone(), restorable.clone()));
                                }
                            });
                        });
                    });

                    ui.add_space(10.0);

                    ui.columns(3, |cols| {
                        kpi_card(
                            &mut cols[0],
                            &c,
                            tr(lang, "PAKET TERDEBLOAT", "DEBLOATED PACKAGES"),
                            &format!("{}", active_debloated.len()),
                            tr(lang, "Saat ini dihapus / nonaktif", "Currently removed / disabled"),
                            if active_debloated.is_empty() { c.muted } else { c.amber },
                        );
                        kpi_card(
                            &mut cols[1],
                            &c,
                            tr(lang, "SESI DEBLOAT", "DEBLOAT SESSIONS"),
                            &format!("{}", dev.total_sessions_executed()),
                            &format!(
                                "{}: {}",
                                tr(lang, "Total log", "Total logs"),
                                dev.sessions.len()
                            ),
                            c.accent,
                        );
                        kpi_card(
                            &mut cols[2],
                            &c,
                            tr(lang, "SNAPSHOT AWAL", "INITIAL SNAPSHOT"),
                            &format!("{} {}", dev.initial_package_count, tr(lang, "paket", "pkgs")),
                            &format!(
                                "{}: {}",
                                tr(lang, "Scan pertama", "First scan"),
                                dev.first_seen.split(' ').next().unwrap_or("")
                            ),
                            c.green,
                        );
                    });

                    ui.add_space(10.0);

                    card_frame(&c).show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                tr(lang, "Daftar Paket yang Didebloat", "Debloated Packages"),
                                active_debloated.len()
                            ))
                            .size(14.5)
                            .strong(),
                        );
                        ui.add_space(8.0);

                        if active_debloated.is_empty() {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Belum ada paket dalam status terdebloat pada HP ini.",
                                    "No packages are currently debloated on this device.",
                                ))
                                .color(c.muted),
                            );
                        } else {
                            for rec in &active_debloated {
                                let has_apk_backup = has_valid_apk_backup(rec);
                                subtle_card_frame(&c).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&rec.label).strong().size(12.5),
                                                );
                                                badge(
                                                    ui,
                                                    rec.action.label(),
                                                    c.amber,
                                                    c.amber_bg,
                                                );
                                                badge(
                                                    ui,
                                                    if rec.is_system { "System" } else { "3rd-Party" },
                                                    c.muted,
                                                    c.bg_card,
                                                );
                                                if has_apk_backup {
                                                    badge(ui, "APK Backup", c.green, c.green_bg);
                                                }
                                            });
                                            ui.label(
                                                RichText::new(&rec.package_name)
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(c.muted),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if is_record_restorable(rec) {
                                                    if ui
                                                        .add_enabled(
                                                            is_online && !busy,
                                                            egui::Button::new(
                                                                RichText::new("Restore").color(
                                                                    if is_online && !busy {
                                                                        c.green
                                                                    } else {
                                                                        c.muted
                                                                    },
                                                                ),
                                                            ),
                                                        )
                                                        .on_disabled_hover_text(tr(
                                                            lang,
                                                            "Sambungkan HP ini terlebih dahulu untuk restore.",
                                                            "Connect this phone first to restore.",
                                                        ))
                                                        .clicked()
                                                    {
                                                        restore_requests.push((
                                                            dev.serial.clone(),
                                                            rec.clone(),
                                                        ));
                                                    }
                                                } else {
                                                    ui.label(
                                                        RichText::new(tr(
                                                            lang,
                                                            "Install via Play Store",
                                                            "Reinstall via Play Store",
                                                        ))
                                                        .size(11.0)
                                                        .color(c.muted),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        }
                    });

                    ui.add_space(10.0);

                    card_frame(&c).show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                tr(lang, "Timeline Sesi Eksekusi", "Execution Session Timeline"),
                                dev.sessions.len()
                            ))
                            .size(14.5)
                            .strong(),
                        );
                        ui.add_space(8.0);
                        if dev.sessions.is_empty() {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Baru dilakukan pemindaian awal; belum ada sesi eksekusi.",
                                    "Initial snapshot only; no debloat sessions executed yet.",
                                ))
                                .color(c.muted),
                            );
                        } else {
                            for sess in dev.sessions.iter().rev() {
                                let ok_cnt = sess.results.iter().filter(|r| r.success).count();
                                let header = format!(
                                    "{}  •  {}{}  ({}/{} OK)",
                                    sess.timestamp,
                                    sess.preset_name.as_deref().unwrap_or("Manual Selection"),
                                    if sess.dry_run { " [DRY RUN]" } else { "" },
                                    ok_cnt,
                                    sess.results.len()
                                );
                                egui::CollapsingHeader::new(RichText::new(header).size(12.5))
                                    .id_salt(&sess.id)
                                    .show(ui, |ui| {
                                        for r in &sess.results {
                                            ui.horizontal_wrapped(|ui| {
                                                badge(
                                                    ui,
                                                    if r.success { "OK" } else { "FAIL" },
                                                    if r.success { c.green } else { c.red },
                                                    if r.success { c.green_bg } else { c.red_bg },
                                                );
                                                ui.label(
                                                    RichText::new(&r.package_name)
                                                        .monospace()
                                                        .size(11.0),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "({}) — {}",
                                                        r.label,
                                                        r.action.label()
                                                    ))
                                                    .size(11.5),
                                                );
                                                ui.label(
                                                    RichText::new(&r.raw_output)
                                                        .size(10.5)
                                                        .color(c.muted),
                                                );
                                            });
                                        }
                                    });
                            }
                        }
                    });
                });
        });
    });

    if let Some(ser) = export_serial
        && let Some(dev) = app.history.devices.get(&ser)
    {
        match write_device_report(dev) {
            Ok(path) => {
                app.log(format!("Report exported: {}", path.display()));
                app.toast = Some((
                    format!(
                        "{}: {}",
                        tr(lang, "Laporan diexport", "Report exported"),
                        path.display()
                    ),
                    c.green,
                ));
                reveal_in_file_manager(&path, true);
            }
            Err(e) => {
                app.toast = Some((e, c.red));
            }
        }
    }

    if let Some((serial, items)) = restore_all_request {
        app.trigger_restore_records(serial, items);
    } else if !restore_requests.is_empty() {
        let serial = restore_requests[0].0.clone();
        let items: Vec<ActionResultRecord> = restore_requests.into_iter().map(|(_, r)| r).collect();
        app.trigger_restore_records(serial, items);
    }
}

fn has_valid_apk_backup(rec: &ActionResultRecord) -> bool {
    rec.backup_apk_dir
        .as_deref()
        .map(|d| !collect_apk_files(Path::new(d)).is_empty())
        .unwrap_or(false)
}

fn is_record_restorable(rec: &ActionResultRecord) -> bool {
    rec.is_system || rec.action == DebloatAction::Disable || has_valid_apk_backup(rec)
}
