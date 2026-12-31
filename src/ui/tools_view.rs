use crate::adb::{pick_local_apk_files, reveal_in_file_manager};
use crate::app::{ColkeApp, MediaKindFilter, MediaSort, PendingMediaModal, ToolsSubTab};
use crate::history::media_backups_dir;
use crate::i18n::{Language, tr};
use crate::models::{
    AdbConnectionState, MediaFileEntry, MediaKind, format_bytes, format_epoch_date,
    format_relative_age,
};
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, perf_views, primary_button, section_kicker,
    subtle_card_frame, tool_icon,
};
use chrono::Local;
use egui::{
    Color32, CornerRadius, CursorIcon, Frame, Margin, ProgressBar, RichText, Stroke, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use std::path::Path;

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    let device_authorized = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Device);
    let device_unauthorized = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Unauthorized);

    // Fast automatic background scan on first visit to live Tools sub-tabs ONLY when authorized
    // (prevents Metri #17 `MEMORY_SCAN_FAILED: adb.exe: device unauthorized`).
    if device_authorized && !app.is_busy() {
        match app.tools_subtab {
            ToolsSubTab::Boost if !app.tune_auto_scanned => {
                app.tune_auto_scanned = true;
                app.trigger_scan_tune_state();
            }
            ToolsSubTab::Hibernate if !app.hibernate_auto_scanned => {
                app.hibernate_auto_scanned = true;
                app.trigger_scan_hibernate();
            }
            ToolsSubTab::Health if !app.health_auto_scanned => {
                app.health_auto_scanned = true;
                app.trigger_scan_health();
            }
            ToolsSubTab::Cache if !app.cache_auto_scanned => {
                app.cache_auto_scanned = true;
                app.trigger_scan_caches();
            }
            ToolsSubTab::Memory if !app.memory_auto_scanned => {
                app.memory_auto_scanned = true;
                app.trigger_scan_memory();
            }
            _ => {}
        }
    }

    // Section Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            section_kicker(
                ui,
                &c,
                "NON-ROOT",
                tr(
                    lang,
                    "Suite Performa, Pemeliharaan & Install APK",
                    "Android Performance Suite, Maintenance & APK Sideload",
                ),
                c.accent_btn,
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Optimasi kecepatan UI, Private DNS, ART Booster, Hibernasi, Suhu & CPU, Cache, Memori RAM, Media, Sampah Dalam & Install/Ekstrak APK.",
                    "UI speed tuning, Private DNS, ART Booster, Hibernate, Thermal & CPU, Cache, Memory, Media, Deep Junk & APK Sideload/Extractor.",
                ))
                .size(12.0)
                .color(c.muted),
            );
        });
    });

    ui.add_space(10.0);

    // Compact 8-Tool Studio Navigation Strip (clean, proportional, zero wasted height!)
    render_tools_studio_bar(app, ui, &c, lang);

    ui.add_space(12.0);

    if device_unauthorized {
        card_frame(&c).show(ui, |ui| {
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::ShieldCheck, 40.0, c.amber, c.amber_bg, true);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Perangkat Menunggu Otorisasi RSA (UNAUTHORIZED)",
                            "Device Waiting for RSA Authorization (UNAUTHORIZED)",
                        ))
                        .size(14.5)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Buka layar perangkat Android Anda -> centang 'Always allow' lalu tekan ALLOW / IZINKAN untuk mengaktifkan seluruh 8 utilitas Tools.",
                            "Unlock your Android screen -> check 'Always allow' and tap ALLOW to unlock all 8 Tools utilities.",
                        ))
                        .size(12.0)
                        .color(c.text_secondary),
                    );
                });
            });
        });
        return;
    }

    if !device_authorized {
        card_frame(&c).show(ui, |ui| {
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Bolt, 40.0, c.muted, c.bg_card_alt, false);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Perangkat Android Belum Terhubung",
                            "No Android Device Connected",
                        ))
                        .size(14.5)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Colok kabel USB atau sambungkan Wi-Fi ADB untuk mengaktifkan seluruh 8 utilitas performa, pembersihan & APK Sideload.",
                            "Plug USB cable or connect Wi-Fi ADB to unlock all 8 performance, maintenance & APK Sideload utilities.",
                        ))
                        .size(12.0)
                        .color(c.text_secondary),
                    );
                });
            });
        });
        return;
    }

    match app.tools_subtab {
        ToolsSubTab::Boost => perf_views::render_boost_and_tune(app, ui, &c, lang),
        ToolsSubTab::Hibernate => perf_views::render_hibernate(app, ui, &c, lang),
        ToolsSubTab::Health => perf_views::render_health_monitor(app, ui, &c, lang),
        ToolsSubTab::Cache => render_cache_cleaner(app, ui, &c, lang),
        ToolsSubTab::Memory => render_memory_cleaner(app, ui, &c, lang),
        ToolsSubTab::Media => render_media_cleaner(app, ui, &c, lang),
        ToolsSubTab::Junk => perf_views::render_deep_junk(app, ui, &c, lang),
        ToolsSubTab::ApkManager => render_apk_manager(app, ui, &c, lang),
    }
}

fn render_tools_studio_bar(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let boost_pill = app
        .tune_state
        .as_ref()
        .map(|s| format!("{:.1}x", s.window_scale))
        .unwrap_or_else(|| "ART".into());
    let hib_n = app
        .hibernate_apps
        .iter()
        .filter(|a| a.is_restricted)
        .count();
    let hib_pill = if hib_n > 0 {
        format!("{hib_n}")
    } else {
        "BG".into()
    };
    let health_pill = app
        .health_report
        .as_ref()
        .map(|h| format!("{:.0}°C", h.battery_temp_c))
        .unwrap_or_else(|| "CPU".into());
    let cache_pill = app
        .cache_report
        .as_ref()
        .and_then(|r| r.storage.as_ref())
        .or_else(|| {
            app.active_device_info
                .as_ref()
                .and_then(|d| d.storage.as_ref())
        })
        .map(|st| format!("{}%", st.use_percent))
        .unwrap_or_else(|| "DISK".into());
    let mem_pill = app
        .memory_report
        .as_ref()
        .map(|r| format!("{}%", r.ram.used_percent()))
        .unwrap_or_else(|| "RAM".into());
    let media_pill = if app.media_scanned {
        format!("{}", app.media_files.len())
    } else {
        "MP4".into()
    };
    let junk_pill = app
        .junk_report
        .as_ref()
        .map(|r| format_bytes(r.total_bytes))
        .unwrap_or_else(|| "JUNK".into());
    let apk_pill = if !app.apk_queue.is_empty() {
        format!("{}", app.apk_queue.len())
    } else {
        "APK".into()
    };

    let tabs: &[(ToolsSubTab, &str, &str)] = &[
        (
            ToolsSubTab::Boost,
            tr(lang, "Boost Cepat", "Quick Boost"),
            &boost_pill,
        ),
        (
            ToolsSubTab::Hibernate,
            tr(lang, "Hibernasi", "Hibernate"),
            &hib_pill,
        ),
        (
            ToolsSubTab::Health,
            tr(lang, "Suhu & CPU", "Thermal & CPU"),
            &health_pill,
        ),
        (ToolsSubTab::Cache, "Cache", &cache_pill),
        (
            ToolsSubTab::Memory,
            tr(lang, "Memori RAM", "Memory"),
            &mem_pill,
        ),
        (ToolsSubTab::Media, "Media", &media_pill),
        (
            ToolsSubTab::Junk,
            tr(lang, "Sampah Dalam", "Deep Junk"),
            &junk_pill,
        ),
        (
            ToolsSubTab::ApkManager,
            tr(lang, "Install APK", "APK Sideload"),
            &apk_pill,
        ),
    ];

    let active_fill = if c.dark {
        Color32::from_rgb(31, 88, 66)
    } else {
        Color32::from_rgb(30, 67, 53)
    };

    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for &(tab, label, pill) in tabs {
                    let sel = app.tools_subtab == tab;
                    let text_col = if sel {
                        Color32::from_rgb(245, 251, 248)
                    } else {
                        c.text_secondary
                    };
                    let btn = egui::Button::new(
                        RichText::new(format!("{label}  [{pill}]"))
                            .size(12.0)
                            .strong()
                            .color(text_col),
                    )
                    .fill(if sel { active_fill } else { c.bg_card_alt })
                    .stroke(Stroke::new(1.0, if sel { active_fill } else { c.border }))
                    .corner_radius(CornerRadius::same(7));
                    let resp = ui.add(btn);
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        app.tools_subtab = tab;
                    }
                }
            });
        });
}

// ============================================================================
// 1. CACHE CLEANER
// ============================================================================

fn render_cache_cleaner(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Primary 1-Click System Cache Hero Card
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            tool_icon(ui, ToolIconKind::Cache, 38.0, c.green, c.green_bg, true);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Pembersihan Cache Sistem Menyeluruh (`pm trim-caches`)",
                            "System-Wide App Cache Clean (`pm trim-caches`)",
                        ))
                        .size(14.5)
                        .strong(),
                    );
                    badge(
                        ui,
                        tr(lang, "100% AMAN • TANPA HAPUS LOGIN", "100% SAFE • KEEPS LOGINS"),
                        c.green,
                        c.green_bg,
                    );
                    if let Some(freed) = app.last_cache_freed_bytes
                        && freed > 0
                    {
                        badge(
                            ui,
                            &format!("+{} {}", format_bytes(freed), tr(lang, "dibebaskan", "freed")),
                            c.accent,
                            c.blue_bg,
                        );
                    }
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Membersihkan seluruh cache sementara aplikasi (/data/data/*/cache) lewat API resmi Android. Akun login, chat, dan file pribadi tetap 100% aman.",
                        "Purges temporary app caches (/data/data/*/cache) via official Android PackageManager API. Logins, chats, and user files stay 100% untouched.",
                    ))
                    .size(12.0)
                    .color(c.text_secondary),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if app.dry_run {
                    tr(lang, "Simulasi Trim Cache", "Simulate Trim Cache")
                } else {
                    tr(lang, "Bersihkan Semua Cache", "Clean All App Caches")
                };
                if primary_button(ui, c, lbl, !busy, c.accent_btn).clicked() {
                    app.trigger_trim_system_caches();
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(tr(lang, "Scan Ulang Cache", "Rescan Caches")),
                    )
                    .clicked()
                {
                    app.trigger_scan_caches();
                }
            });
        });
    });

    ui.add_space(8.0);

    // External Cache & Thumbnails table
    let entries = app
        .cache_report
        .as_ref()
        .map(|r| r.external_caches.clone())
        .unwrap_or_default();

    let selected_targets: Vec<(String, u64)> = entries
        .iter()
        .filter(|e| app.selected_cache_paths.contains(&e.path))
        .map(|e| (e.path.clone(), e.size_bytes))
        .collect();
    let sel_bytes: u64 = selected_targets.iter().map(|(_, s)| *s).sum();

    // Pin bottom Cache action bar FIRST so it never clips off-screen
    egui::Panel::bottom("tools_cache_action_bar")
        .resizable(false)
        .show_separator_line(false)
        .default_size(56.0)
        .frame(Frame::NONE.inner_margin(Margin {
            top: 8,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            Frame::new()
                .fill(c.bg_card)
                .stroke(Stroke::new(
                    if !selected_targets.is_empty() {
                        1.3
                    } else {
                        1.0
                    },
                    if !selected_targets.is_empty() {
                        c.accent
                    } else {
                        c.border
                    },
                ))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !entries.is_empty(),
                                egui::Button::new(tr(lang, "Pilih Semua", "Select All")),
                            )
                            .clicked()
                        {
                            for e in &entries {
                                app.selected_cache_paths.insert(e.path.clone());
                            }
                        }
                        if ui
                            .add_enabled(
                                !app.selected_cache_paths.is_empty(),
                                egui::Button::new("Reset"),
                            )
                            .clicked()
                        {
                            app.selected_cache_paths.clear();
                        }
                        ui.separator();
                        ui.checkbox(&mut app.dry_run, "Dry Run");

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_clean = !busy && !selected_targets.is_empty();
                            let btn_lbl = if app.dry_run {
                                format!(
                                    "{} ({} • ~{})",
                                    tr(lang, "Simulasi Hapus Cache", "Simulate Clean"),
                                    selected_targets.len(),
                                    format_bytes(sel_bytes)
                                )
                            } else {
                                format!(
                                    "{} ({} • ~{})",
                                    tr(lang, "Hapus Cache Terpilih", "Clean Selected Cache"),
                                    selected_targets.len(),
                                    format_bytes(sel_bytes)
                                )
                            };
                            if primary_button(
                                ui,
                                c,
                                &btn_lbl,
                                can_clean,
                                if app.dry_run {
                                    c.accent_btn
                                } else {
                                    c.danger_btn
                                },
                            )
                            .clicked()
                            {
                                app.trigger_clean_external_caches(selected_targets.clone());
                            }
                        });
                    });
                });
        });

    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let table_h = (ui.available_height() - 44.0).max(80.0);
            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    if app.cache_report.is_none() {
                        ui.set_min_height(table_h);
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            tool_icon(ui, ToolIconKind::Cache, 50.0, c.green, c.green_bg, true);
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Memindai Folder Cache Eksternal & Thumbnails",
                                    "Inspect External Cache & Thumbnails Folders",
                                ))
                                .size(14.5)
                                .strong(),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Mendeteksi cache di /sdcard/Android/data/*/cache, .thumbnails, dan log sistem.",
                                    "Detects caches in /sdcard/Android/data/*/cache, .thumbnails, and system logs.",
                                ))
                                .size(12.0)
                                .color(c.muted),
                            );
                            ui.add_space(12.0);
                            if primary_button(
                                ui,
                                c,
                                tr(
                                    lang,
                                    "Mulai Scan Cache Eksternal",
                                    "Start External Cache Scan",
                                ),
                                !busy,
                                c.accent_btn,
                            )
                            .clicked()
                            {
                                app.trigger_scan_caches();
                            }
                        });
                    } else if entries.is_empty() {
                        ui.set_min_height(table_h);
                        ui.vertical_centered(|ui| {
                            ui.add_space(34.0);
                            badge(ui, tr(lang, "BERSIH", "CLEAN"), c.green, c.green_bg);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Tidak ditemukan folder cache eksternal besar pada penyimpanan perangkat.",
                                    "No large external cache folders found on device storage.",
                                ))
                                .color(c.text_secondary),
                            );
                        });
                    } else {
                        TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .min_scrolled_height(table_h)
                            .max_scroll_height(table_h)
                            .column(Column::exact(36.0))
                            .column(Column::remainder().at_least(280.0))
                            .column(Column::initial(155.0).at_least(120.0))
                            .column(Column::initial(105.0).at_least(86.0))
                            .header(26.0, |mut header| {
                                header.col(|ui| {
                                    ui.label(RichText::new("✓").size(11.0).color(c.muted));
                                });
                                header.col(|ui| {
                                    let scanned_tag = app
                                        .cache_report
                                        .as_ref()
                                        .map(|r| format!("  •  {}", r.scanned_at))
                                        .unwrap_or_default();
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({}){scanned_tag}",
                                            tr(
                                                lang,
                                                "Folder Cache Eksternal",
                                                "External Cache Folder"
                                            ),
                                            entries.len()
                                        ))
                                        .size(11.5)
                                        .strong()
                                        .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Kategori", "Category"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Ukuran", "Size"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                            })
                            .body(|body| {
                                body.rows(42.0, entries.len(), |mut row| {
                                    let item = &entries[row.index()];
                                    row.col(|ui| {
                                        let mut chk = app.selected_cache_paths.contains(&item.path);
                                        if ui.checkbox(&mut chk, "").changed() {
                                            if chk {
                                                app.selected_cache_paths.insert(item.path.clone());
                                            } else {
                                                app.selected_cache_paths.remove(&item.path);
                                            }
                                        }
                                    });
                                    row.col(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&item.label).strong().size(12.5),
                                            );
                                            ui.label(
                                                RichText::new(&item.path)
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(c.muted),
                                            );
                                        });
                                    });
                                    row.col(|ui| {
                                        badge(ui, &item.category, c.accent, c.blue_bg);
                                    });
                                    row.col(|ui| {
                                        let col = if item.size_bytes >= 50 * 1024 * 1024 {
                                            c.red
                                        } else if item.size_bytes >= 10 * 1024 * 1024 {
                                            c.amber
                                        } else {
                                            c.text_secondary
                                        };
                                        ui.label(
                                            RichText::new(format_bytes(item.size_bytes))
                                                .strong()
                                                .size(12.0)
                                                .color(col),
                                        );
                                    });
                                });
                            });
                    }
                });
        });
}

// ============================================================================
// 2. MEMORY CLEANER (RAM)
// ============================================================================

fn render_memory_cleaner(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Compact live RAM telemetry banner + 1-Click Optimizer Hero Card
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            tool_icon(ui, ToolIconKind::Memory, 38.0, c.accent, c.blue_bg, true);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Optimasi Memori Latar Belakang (`am kill-all`)",
                            "Background RAM Optimizer (`am kill-all`)",
                        ))
                        .size(14.5)
                        .strong(),
                    );
                    badge(
                        ui,
                        tr(lang, "PROSES SISTEM DIKUNCI", "SYSTEM PROCESSES LOCKED"),
                        c.green,
                        c.green_bg,
                    );
                    if let Some(dkb) = app.last_memory_delta_kb
                        && dkb > 0
                    {
                        badge(
                            ui,
                            &format!(
                                "+{} RAM {}",
                                format_bytes(dkb as u64 * 1024),
                                tr(lang, "dibebaskan", "freed")
                            ),
                            c.green,
                            c.green_bg,
                        );
                    }
                });
                ui.add_space(2.0);
                if let Some(rep) = &app.memory_report {
                    let r = &rep.ram;
                    ui.label(
                        RichText::new(format!(
                            "Total {}  •  {}: {} ({}%)  •  {}: {}  •  Cached: {}  •  Swap: {}  ({})",
                            format_bytes(r.total_kb * 1024),
                            tr(lang, "Terpakai", "Used"),
                            format_bytes(r.used_kb() * 1024),
                            r.used_percent(),
                            tr(lang, "Tersedia", "Available"),
                            format_bytes(r.available_kb * 1024),
                            format_bytes(r.cached_kb * 1024),
                            format_bytes(r.swap_total_kb * 1024),
                            rep.scanned_at
                        ))
                        .size(11.5)
                        .color(c.text_secondary),
                    );
                } else {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Menutup proses background yang aman dibersihkan tanpa mematikan aplikasi yang sedang Anda buka atau layanan inti sistem.",
                            "Safely terminates killable background processes without disrupting foreground apps or core system daemons.",
                        ))
                        .size(12.0)
                        .color(c.text_secondary),
                    );
                }
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if app.dry_run {
                    tr(lang, "Simulasi Optimasi RAM", "Simulate Optimize RAM")
                } else {
                    tr(lang, "Optimalkan RAM Sekarang", "Optimize RAM Now")
                };
                if primary_button(ui, c, lbl, !busy, c.accent_btn).clicked() {
                    app.trigger_optimize_memory();
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(tr(lang, "Refresh RAM", "Refresh RAM")),
                    )
                    .clicked()
                {
                    app.trigger_scan_memory();
                }
            });
        });

        if let Some(rep) = &app.memory_report {
            let pct = rep.ram.used_percent();
            let bar_col = if pct >= 85 {
                c.red
            } else if pct >= 70 {
                c.amber
            } else {
                c.accent
            };
            ui.add_space(7.0);
            ui.add(
                ProgressBar::new((pct as f32 / 100.0).clamp(0.0, 1.0))
                    .desired_height(7.0)
                    .corner_radius(CornerRadius::same(4))
                    .fill(bar_col),
            );
        }
    });

    ui.add_space(8.0);

    let procs = app
        .memory_report
        .as_ref()
        .map(|r| r.processes.clone())
        .unwrap_or_default();

    let selected_pkgs: Vec<String> = app.selected_memory_pkgs.iter().cloned().collect();
    let sel_ram_bytes: u64 = procs
        .iter()
        .filter(|p| app.selected_memory_pkgs.contains(&p.package_name))
        .map(|p| p.rss_kb * 1024)
        .sum();
    let mut single_stop: Option<String> = None;

    // Pin bottom RAM action bar FIRST so it is always visible
    egui::Panel::bottom("tools_memory_action_bar")
        .resizable(false)
        .show_separator_line(false)
        .default_size(56.0)
        .frame(Frame::NONE.inner_margin(Margin {
            top: 8,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            Frame::new()
                .fill(c.bg_card)
                .stroke(Stroke::new(
                    if !selected_pkgs.is_empty() { 1.3 } else { 1.0 },
                    if !selected_pkgs.is_empty() {
                        c.accent
                    } else {
                        c.border
                    },
                ))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !procs.is_empty(),
                                egui::Button::new(tr(
                                    lang,
                                    "Pilih App User Berat (>150 MB)",
                                    "Select Heavy User Apps (>150 MB)",
                                )),
                            )
                            .clicked()
                        {
                            for p in &procs {
                                if !p.is_system_protected
                                    && p.is_third_party
                                    && p.rss_kb >= 150 * 1024
                                {
                                    app.selected_memory_pkgs.insert(p.package_name.clone());
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                !app.selected_memory_pkgs.is_empty(),
                                egui::Button::new("Reset"),
                            )
                            .clicked()
                        {
                            app.selected_memory_pkgs.clear();
                        }
                        ui.separator();
                        ui.checkbox(&mut app.dry_run, "Dry Run");

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_stop = !busy && !selected_pkgs.is_empty();
                            let btn_lbl = format!(
                                "{} ({} • ~{})",
                                tr(lang, "Force Stop Terpilih", "Force Stop Selected"),
                                selected_pkgs.len(),
                                format_bytes(sel_ram_bytes)
                            );
                            if primary_button(
                                ui,
                                c,
                                &btn_lbl,
                                can_stop,
                                if app.dry_run {
                                    c.accent_btn
                                } else {
                                    c.danger_btn
                                },
                            )
                            .clicked()
                            {
                                app.trigger_force_stop_selected(selected_pkgs.clone());
                            }
                        });
                    });
                });
        });

    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let table_h = (ui.available_height() - 44.0).max(80.0);
            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    if app.memory_report.is_none() {
                        ui.set_min_height(table_h);
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            tool_icon(ui, ToolIconKind::Memory, 50.0, c.accent, c.blue_bg, true);
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Analisis Pemakaian RAM & Proses Aktif",
                                    "Live RAM & Active Process Analyzer",
                                ))
                                .size(14.5)
                                .strong(),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Klik 'Mulai Scan RAM' untuk melihat aplikasi pemakan memori terberat dan force-stop secara selektif.",
                                    "Click 'Start RAM Scan' to inspect top memory-heavy apps and force-stop selectively.",
                                ))
                                .size(12.0)
                                .color(c.muted),
                            );
                            ui.add_space(12.0);
                            if primary_button(
                                ui,
                                c,
                                tr(lang, "Mulai Scan RAM", "Start RAM Scan"),
                                !busy,
                                c.accent_btn,
                            )
                            .clicked()
                            {
                                app.trigger_scan_memory();
                            }
                        });
                    } else {
                        TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .min_scrolled_height(table_h)
                            .max_scroll_height(table_h)
                            .column(Column::exact(44.0))
                            .column(Column::remainder().at_least(250.0))
                            .column(Column::initial(82.0).at_least(68.0))
                            .column(Column::initial(112.0).at_least(90.0))
                            .column(Column::initial(115.0).at_least(95.0))
                            .column(Column::initial(96.0).at_least(80.0))
                            .header(26.0, |mut header| {
                                header.col(|ui| {
                                    ui.label(RichText::new("✓").size(11.0).color(c.muted));
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({})",
                                            tr(
                                                lang,
                                                "Proses / Aplikasi Aktif",
                                                "Running App / Process"
                                            ),
                                            procs.len()
                                        ))
                                        .size(11.5)
                                        .strong()
                                        .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Proses", "Procs"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new("RAM (RSS)")
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Tipe", "Type"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Aksi", "Action"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                            })
                            .body(|body| {
                                body.rows(42.0, procs.len(), |mut row| {
                                    let proc = &procs[row.index()];
                                    row.col(|ui| {
                                        if proc.is_system_protected {
                                            ui.label(
                                                RichText::new("LOCK")
                                                    .size(9.5)
                                                    .strong()
                                                    .color(c.red),
                                            );
                                        } else {
                                            let mut chk = app
                                                .selected_memory_pkgs
                                                .contains(&proc.package_name);
                                            if ui.checkbox(&mut chk, "").changed() {
                                                if chk {
                                                    app.selected_memory_pkgs
                                                        .insert(proc.package_name.clone());
                                                } else {
                                                    app.selected_memory_pkgs
                                                        .remove(&proc.package_name);
                                                }
                                            }
                                        }
                                    });
                                    row.col(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&proc.label).strong().size(12.5),
                                            );
                                            ui.label(
                                                RichText::new(&proc.package_name)
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(c.muted),
                                            );
                                        });
                                    });
                                    row.col(|ui| {
                                        ui.label(
                                            RichText::new(format!("{}x", proc.process_count))
                                                .size(11.5)
                                                .color(c.muted),
                                        );
                                    });
                                    row.col(|ui| {
                                        let bytes = proc.rss_kb * 1024;
                                        let col = if bytes >= 250 * 1024 * 1024 {
                                            c.red
                                        } else if bytes >= 120 * 1024 * 1024 {
                                            c.amber
                                        } else {
                                            c.text_secondary
                                        };
                                        ui.label(
                                            RichText::new(format_bytes(bytes))
                                                .strong()
                                                .size(12.0)
                                                .color(col),
                                        );
                                    });
                                    row.col(|ui| {
                                        if proc.is_system_protected {
                                            badge(ui, "System Core", c.red, c.red_bg);
                                        } else if proc.is_third_party {
                                            badge(ui, "User App", c.accent, c.blue_bg);
                                        } else {
                                            badge(ui, "System App", c.muted, c.bg_card);
                                        }
                                    });
                                    row.col(|ui| {
                                        if !proc.is_system_protected
                                            && ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new("Force Stop").small(),
                                                )
                                                .clicked()
                                        {
                                            single_stop = Some(proc.package_name.clone());
                                        }
                                    });
                                });
                            });
                    }
                });
        });

    if let Some(pkg) = single_stop {
        app.trigger_force_stop_selected(vec![pkg]);
    }
}

// ============================================================================
// 3. MEDIA CLEANER (LARGEST PHOTOS / IMAGES / VIDEOS + LAST ACCESSED TIME)
// ============================================================================

fn render_media_cleaner(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();
    let now_secs = Local::now().timestamp();

    let total_count = app.media_files.len();
    let video_count = app
        .media_files
        .iter()
        .filter(|m| m.kind == MediaKind::Video)
        .count();
    let img_count = total_count.saturating_sub(video_count);
    let total_bytes: u64 = app.media_files.iter().map(|m| m.size_bytes).sum();

    let selected_entries: Vec<MediaFileEntry> = app
        .media_files
        .iter()
        .filter(|m| app.selected_media_paths.contains(&m.path))
        .cloned()
        .collect();
    let sel_bytes: u64 = selected_entries.iter().map(|m| m.size_bytes).sum();

    // Optional last media clean banner
    if let Some(res) = app.last_media_result.clone() {
        subtle_card_frame(c).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    if res.dry_run { "DRY RUN" } else { "SELESAI" },
                    c.green,
                    c.green_bg,
                );
                ui.label(
                    RichText::new(format!(
                        "{}: {} backup, {} dihapus (~{}){}",
                        tr(lang, "Hasil Terakhir", "Last Result"),
                        res.backed_up_count,
                        res.deleted_count,
                        format_bytes(res.bytes_reclaimed),
                        if res.failed_count > 0 {
                            format!(" • {} gagal", res.failed_count)
                        } else {
                            String::new()
                        }
                    ))
                    .size(12.0),
                );
                if let Some(dir) = &res.backup_root_dir
                    && !res.dry_run
                    && ui
                        .small_button(tr(lang, "Buka Folder Backup", "Open Backup Folder"))
                        .clicked()
                {
                    reveal_in_file_manager(Path::new(dir), false);
                }
            });
        });
        ui.add_space(6.0);
    }

    // Filter & Scan toolbar
    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if primary_button(
                    ui,
                    c,
                    tr(lang, "Scan Media HP", "Scan Device Media"),
                    !busy,
                    c.accent_btn,
                )
                .clicked()
                {
                    app.trigger_scan_media();
                }

                egui::ComboBox::from_id_salt("media_min_mb_combo")
                    .width(96.0)
                    .selected_text(format!(">= {} MB", app.media_min_mb))
                    .show_ui(ui, |ui| {
                        for mb in [1u64, 5, 10, 50, 100] {
                            ui.selectable_value(&mut app.media_min_mb, mb, format!(">= {mb} MB"));
                        }
                    });

                ui.separator();

                ui.selectable_value(
                    &mut app.media_kind_filter,
                    MediaKindFilter::All,
                    tr(lang, "Semua", "All"),
                );
                ui.selectable_value(
                    &mut app.media_kind_filter,
                    MediaKindFilter::VideoOnly,
                    format!("Video ({video_count})"),
                );
                ui.selectable_value(
                    &mut app.media_kind_filter,
                    MediaKindFilter::ImageOnly,
                    format!("{} ({img_count})", tr(lang, "Foto", "Photos")),
                );

                ui.separator();

                egui::ComboBox::from_id_salt("media_sort_combo")
                    .width(172.0)
                    .selected_text(format!(
                        "{}: {}",
                        tr(lang, "Urut", "Sort"),
                        app.media_sort.label(lang)
                    ))
                    .show_ui(ui, |ui| {
                        for s in [
                            MediaSort::Largest,
                            MediaSort::OldestAccess,
                            MediaSort::NewestAccess,
                            MediaSort::NameAsc,
                        ] {
                            ui.selectable_value(&mut app.media_sort, s, s.label(lang));
                        }
                    });

                ui.add(
                    egui::TextEdit::singleline(&mut app.media_search)
                        .desired_width(178.0)
                        .hint_text(tr(
                            lang,
                            "Cari folder / nama file...",
                            "Search folder / filename...",
                        )),
                );
                if !app.media_search.is_empty() && ui.small_button("×").clicked() {
                    app.media_search.clear();
                }

                if app.media_scanned {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge(
                            ui,
                            &format!("Total: {}", format_bytes(total_bytes)),
                            c.amber,
                            c.amber_bg,
                        );
                    });
                }
            });
        });

    ui.add_space(6.0);

    // Filter + Sort visible media indices
    let q = app.media_search.trim().to_lowercase();
    let mut visible: Vec<usize> = app
        .media_files
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            let kind_ok = match app.media_kind_filter {
                MediaKindFilter::All => true,
                MediaKindFilter::VideoOnly => m.kind == MediaKind::Video,
                MediaKindFilter::ImageOnly => m.kind == MediaKind::Image,
            };
            if !kind_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            m.file_name.to_lowercase().contains(&q)
                || m.folder_display.to_lowercase().contains(&q)
                || m.extension.to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect();

    match app.media_sort {
        MediaSort::Largest => {
            visible.sort_by(|&a, &b| {
                app.media_files[b]
                    .size_bytes
                    .cmp(&app.media_files[a].size_bytes)
            });
        }
        MediaSort::OldestAccess => {
            visible.sort_by(|&a, &b| {
                app.media_files[a]
                    .effective_access_epoch()
                    .cmp(&app.media_files[b].effective_access_epoch())
            });
        }
        MediaSort::NewestAccess => {
            visible.sort_by(|&a, &b| {
                app.media_files[b]
                    .effective_access_epoch()
                    .cmp(&app.media_files[a].effective_access_epoch())
            });
        }
        MediaSort::NameAsc => {
            visible.sort_by(|&a, &b| {
                app.media_files[a]
                    .file_name
                    .to_lowercase()
                    .cmp(&app.media_files[b].file_name.to_lowercase())
            });
        }
    }

    let mut preview_path: Option<String> = None;

    // Pin bottom Media safety action bar FIRST so delete/backup buttons are ALWAYS visible!
    egui::Panel::bottom("tools_media_action_bar")
        .resizable(false)
        .show_separator_line(false)
        .default_size(56.0)
        .frame(Frame::NONE.inner_margin(Margin {
            top: 8,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            Frame::new()
                .fill(c.bg_card)
                .stroke(Stroke::new(
                    if !selected_entries.is_empty() {
                        1.3
                    } else {
                        1.0
                    },
                    if !selected_entries.is_empty() {
                        c.accent
                    } else {
                        c.border
                    },
                ))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    let has_sel = !selected_entries.is_empty() && !busy;
                    let compact_bar = ui.available_width() < 900.0;
                    let draw_media_left = |ui: &mut Ui, app: &mut ColkeApp| {
                        if ui
                            .add_enabled(
                                app.media_scanned,
                                egui::Button::new(tr(lang, "Video > 100 MB", "Videos > 100 MB")),
                            )
                            .clicked()
                        {
                            for m in &app.media_files {
                                if m.kind == MediaKind::Video && m.size_bytes >= 100 * 1024 * 1024 {
                                    app.selected_media_paths.insert(m.path.clone());
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                app.media_scanned,
                                egui::Button::new(tr(lang, "> 90 Hari", "> 90 Days Old")),
                            )
                            .clicked()
                        {
                            for m in &app.media_files {
                                let age_days =
                                    now_secs.saturating_sub(m.effective_access_epoch()) / 86_400;
                                if age_days >= 90 {
                                    app.selected_media_paths.insert(m.path.clone());
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                !app.selected_media_paths.is_empty(),
                                egui::Button::new("Reset"),
                            )
                            .clicked()
                        {
                            app.selected_media_paths.clear();
                        }

                        ui.separator();

                        if ui
                            .checkbox(
                                &mut app.settings.auto_backup_media,
                                tr(lang, "Backup ke PC dulu", "Backup to PC first"),
                            )
                            .on_hover_text(tr(
                                lang,
                                "Sangat disarankan: salin foto/video ke folder backup ColkeApp di komputer sebelum dihapus dari HP.",
                                "Highly recommended: pull files to ColkeApp backup folder on your computer before deleting from phone.",
                            ))
                            .changed()
                        {
                            app.persist_settings();
                        }
                        ui.checkbox(&mut app.dry_run, "Dry Run");
                    };
                    let draw_media_right = |ui: &mut Ui, app: &mut ColkeApp| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let del_lbl = if app.dry_run {
                                format!(
                                    "{} ({} • ~{})",
                                    tr(lang, "Simulasi Hapus", "Simulate Delete"),
                                    selected_entries.len(),
                                    format_bytes(sel_bytes)
                                )
                            } else {
                                format!(
                                    "{} ({} • ~{})",
                                    tr(lang, "Hapus Media", "Delete Media"),
                                    selected_entries.len(),
                                    format_bytes(sel_bytes)
                                )
                            };
                            if primary_button(
                                ui,
                                c,
                                &del_lbl,
                                has_sel,
                                if app.dry_run {
                                    c.accent_btn
                                } else {
                                    c.danger_btn
                                },
                            )
                            .clicked()
                            {
                                app.pending_media_modal = Some(PendingMediaModal {
                                    files: selected_entries.clone(),
                                    backup_to_pc: app.settings.auto_backup_media,
                                    delete_from_phone: true,
                                });
                            }

                            if ui
                                .add_enabled(
                                    has_sel,
                                    egui::Button::new(format!(
                                        "{} ({})",
                                        tr(lang, "Backup Saja", "Backup Only"),
                                        selected_entries.len()
                                    )),
                                )
                                .clicked()
                            {
                                app.pending_media_modal = Some(PendingMediaModal {
                                    files: selected_entries.clone(),
                                    backup_to_pc: true,
                                    delete_from_phone: false,
                                });
                            }

                            if ui
                                .button(tr(lang, "Folder Backup", "Backup Folder"))
                                .clicked()
                            {
                                let d = media_backups_dir();
                                let _ = std::fs::create_dir_all(&d);
                                reveal_in_file_manager(&d, false);
                            }
                        });
                    };

                    if compact_bar {
                        ui.horizontal_wrapped(|ui| {
                            draw_media_left(ui, app);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            draw_media_right(ui, app);
                        });
                    } else {
                        ui.horizontal(|ui| {
                            draw_media_left(ui, app);
                            draw_media_right(ui, app);
                        });
                    }
                });
        });

    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let table_h = (ui.available_height() - 46.0).max(80.0);
            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    if !app.media_scanned {
                        ui.set_min_height(table_h);
                        ui.vertical_centered(|ui| {
                            ui.add_space(26.0);
                            tool_icon(ui, ToolIconKind::Media, 54.0, c.amber, c.amber_bg, true);
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Pindai Foto, Gambar & Video Terbesar",
                                    "Scan Largest Photos, Images & Videos",
                                ))
                                .size(15.0)
                                .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Memindai DCIM, Pictures, Movies, WhatsApp, Telegram, ScreenRecorder & Download — lengkap dengan ukuran + tanggal terakhir diakses.",
                                    "Scans DCIM, Pictures, Movies, WhatsApp, Telegram, ScreenRecorder & Download — with exact size + last accessed timestamp.",
                                ))
                                .size(12.0)
                                .color(c.text_secondary),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Aman: tersedia tombol Lihat (Preview) di PC & opsi Backup ke PC otomatis sebelum hapus.",
                                    "Safe by default: includes PC quick Preview & automatic Backup-to-PC before deleting.",
                                ))
                                .size(11.5)
                                .color(c.green),
                            );
                            ui.add_space(12.0);
                            if primary_button(
                                ui,
                                c,
                                tr(lang, "Mulai Scan Media Terbesar", "Start Large Media Scan"),
                                !busy,
                                c.accent_btn,
                            )
                            .clicked()
                            {
                                app.trigger_scan_media();
                            }
                        });
                    } else if visible.is_empty() {
                        ui.set_min_height(table_h);
                        ui.vertical_centered(|ui| {
                            ui.add_space(34.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Tidak ada file media yang cocok dengan filter saat ini.",
                                    "No media files match the current filter.",
                                ))
                                .color(c.muted),
                            );
                        });
                    } else {
                        TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .min_scrolled_height(table_h)
                            .max_scroll_height(table_h)
                            .column(Column::exact(36.0))
                            .column(Column::remainder().at_least(250.0))
                            .column(Column::initial(95.0).at_least(80.0))
                            .column(Column::initial(95.0).at_least(80.0))
                            .column(Column::initial(185.0).at_least(155.0))
                            .column(Column::initial(84.0).at_least(72.0))
                            .header(26.0, |mut header| {
                                header.col(|ui| {
                                    ui.label(RichText::new("✓").size(11.0).color(c.muted));
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({})",
                                            tr(lang, "Nama File & Folder", "File & Folder"),
                                            visible.len()
                                        ))
                                        .size(11.5)
                                        .strong()
                                        .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Tipe", "Type"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Ukuran", "Size"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Terakhir Diakses", "Last Accessed"))
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                                header.col(|ui| {
                                    ui.label(
                                        RichText::new("Preview")
                                            .size(11.5)
                                            .strong()
                                            .color(c.text_secondary),
                                    );
                                });
                            })
                            .body(|body| {
                                body.rows(44.0, visible.len(), |mut row| {
                                    let item = &app.media_files[visible[row.index()]];
                                    let path_clone = item.path.clone();

                                    row.col(|ui| {
                                        let mut chk =
                                            app.selected_media_paths.contains(&path_clone);
                                        if ui.checkbox(&mut chk, "").changed() {
                                            if chk {
                                                app.selected_media_paths.insert(path_clone.clone());
                                            } else {
                                                app.selected_media_paths.remove(&path_clone);
                                            }
                                        }
                                    });

                                    row.col(|ui| {
                                        let tip = format!(
                                            "{}\nTerakhir diakses: {}\nTerakhir diubah: {}",
                                            item.path,
                                            format_epoch_date(item.last_access_epoch),
                                            format_epoch_date(item.modified_epoch),
                                        );
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&item.file_name).strong().size(12.5),
                                            )
                                            .on_hover_text(&tip);
                                            ui.label(
                                                RichText::new(&item.folder_display)
                                                    .size(10.5)
                                                    .color(c.muted),
                                            )
                                            .on_hover_text(&tip);
                                        });
                                    });

                                    row.col(|ui| {
                                        let (fg, bg) = match item.kind {
                                            MediaKind::Video => (c.amber, c.amber_bg),
                                            MediaKind::Image => (c.blue, c.blue_bg),
                                        };
                                        badge(
                                            ui,
                                            &format!(
                                                "{} {}",
                                                item.kind.short_badge(lang),
                                                item.extension
                                            ),
                                            fg,
                                            bg,
                                        );
                                    });

                                    row.col(|ui| {
                                        let col = if item.size_bytes >= 200 * 1024 * 1024 {
                                            c.red
                                        } else if item.size_bytes >= 50 * 1024 * 1024 {
                                            c.amber
                                        } else {
                                            c.text_secondary
                                        };
                                        ui.label(
                                            RichText::new(format_bytes(item.size_bytes))
                                                .strong()
                                                .size(12.0)
                                                .color(col),
                                        );
                                    });

                                    row.col(|ui| {
                                        let access_ts = item.effective_access_epoch();
                                        let age_days =
                                            now_secs.saturating_sub(access_ts) / 86_400;
                                        let age_col = if age_days >= 180 {
                                            c.red
                                        } else if age_days >= 90 {
                                            c.amber
                                        } else {
                                            c.muted
                                        };
                                        let tip = format!(
                                            "Akses (atime): {}\nModifikasi (mtime): {}",
                                            format_epoch_date(item.last_access_epoch),
                                            format_epoch_date(item.modified_epoch)
                                        );
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(format_epoch_date(access_ts))
                                                    .size(11.5),
                                            )
                                            .on_hover_text(&tip);
                                            ui.label(
                                                RichText::new(format_relative_age(
                                                    access_ts, now_secs, lang,
                                                ))
                                                .size(10.5)
                                                .color(age_col),
                                            )
                                            .on_hover_text(&tip);
                                        });
                                    });

                                    row.col(|ui| {
                                        if ui
                                            .add_enabled(
                                                !busy,
                                                egui::Button::new(tr(lang, "Lihat", "View"))
                                                    .small(),
                                            )
                                            .on_hover_text(tr(
                                                lang,
                                                "Unduh sementara & buka di Preview / QuickTime untuk cek isi file sebelum dihapus.",
                                                "Pull temporarily & open in system viewer to inspect before deleting.",
                                            ))
                                            .clicked()
                                        {
                                            preview_path = Some(path_clone);
                                        }
                                    });
                                });
                            });
                    }
                });
        });

    if let Some(rp) = preview_path {
        app.trigger_preview_media(rp);
    }
}

// ============================================================================
// 8. APK SIDELOAD INSTALLER & APP APK EXTRACTOR (HP / TABLET / STB / CAR HU)
// ============================================================================

fn render_apk_manager(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Accept drag-and-drop .apk / .apks / .xapk / .zip files onto the ColkeApp window
    let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
    for f in dropped {
        let path = f.path().to_path_buf();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if matches!(ext.as_str(), "apk" | "apks" | "xapk" | "zip") && !app.apk_queue.contains(&path)
        {
            app.apk_queue.push(path);
        }
    }

    let mut do_pick_files = false;
    let mut do_clear_queue = false;
    let mut do_install = false;
    let mut remove_idx: Option<usize> = None;
    let mut extract_pkg: Option<String> = None;
    let mut open_last_extract = false;

    egui::ScrollArea::vertical()
        .id_salt("tools_apk_manager_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Card 1: Batch APK / Split-APK Sideload Installer
            card_frame(c).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    tool_icon(ui, ToolIconKind::BackupZip, 36.0, c.green, c.green_bg, true);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Batch Install APK (.apk / .apks / .xapk)",
                                    "Batch APK Sideload Installer (.apk / .apks / .xapk)",
                                ))
                                .size(15.0)
                                .strong()
                                .color(c.text),
                            );
                            badge(
                                ui,
                                tr(lang, "HP · TABLET · STB · CAR HU", "PHONE · TABLET · STB · CAR HU"),
                                c.blue,
                                c.blue_bg,
                            );
                            badge(
                                ui,
                                tr(lang, "DUKUNG SPLIT APK", "SPLIT APK READY"),
                                c.green,
                                c.green_bg,
                            );
                        });
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Pasang aplikasi langsung dari komputer (tarik & lepas / drag-and-drop file ke jendela ini) — ideal untuk pasang Waze, Spotify, VLC, SmartTube & peta offline di Car Head Unit atau STB tanpa Play Store.",
                                "Install apps directly from your computer (or drag-and-drop files onto this window) — ideal for sideloading Waze, Spotify, VLC, SmartTube & offline maps onto Car Head Units or STBs.",
                            ))
                            .size(11.5)
                            .color(c.text_secondary),
                        );
                    });
                });

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(
                        ui,
                        c,
                        tr(lang, "+ Pilih File APK / XAPK...", "+ Select APK / XAPK Files..."),
                        !busy,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        do_pick_files = true;
                    }
                    if !app.apk_queue.is_empty()
                        && ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(tr(lang, "Kosongkan Antrean", "Clear Queue")),
                            )
                            .clicked()
                    {
                        do_clear_queue = true;
                    }

                    ui.separator();
                    ui.checkbox(
                        &mut app.apk_install_opts.replace,
                        tr(lang, "Timpa versi lama (-r)", "Replace (-r)"),
                    );
                    ui.checkbox(
                        &mut app.apk_install_opts.grant_permissions,
                        tr(lang, "Beri izin runtime (-g)", "Grant perms (-g)"),
                    );
                    ui.checkbox(
                        &mut app.apk_install_opts.allow_downgrade,
                        tr(lang, "Izinkan downgrade (-d)", "Downgrade (-d)"),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let qlen = app.apk_queue.len();
                        let btn_lbl = if qlen > 0 {
                            format!(
                                "{} ({qlen})",
                                tr(lang, "Pasang ke Perangkat", "Install to Device")
                            )
                        } else {
                            tr(lang, "Pasang ke Perangkat", "Install to Device").to_string()
                        };
                        if primary_button(ui, c, &btn_lbl, !busy && qlen > 0, c.green).clicked() {
                            do_install = true;
                        }
                    });
                });

                ui.add_space(8.0);
                if app.apk_queue.is_empty() {
                    Frame::new()
                        .fill(c.bg_card_alt)
                        .stroke(Stroke::new(1.0, c.border_strong))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 16))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Drag & drop file .apk / .apks / .xapk ke sini, atau klik '+ Pilih File APK / XAPK...'",
                                        "Drag & drop .apk / .apks / .xapk files here, or click '+ Select APK / XAPK Files...'",
                                    ))
                                    .size(12.0)
                                    .color(c.muted),
                                );
                            });
                        });
                } else {
                    for (idx, path) in app.apk_queue.iter().enumerate() {
                        let fname = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("app.apk");
                        let size_txt = std::fs::metadata(path)
                            .map(|m| format_bytes(m.len()))
                            .unwrap_or_else(|_| "?".into());
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("apk")
                            .to_uppercase();
                        subtle_card_frame(c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, &ext, c.green, c.green_bg);
                                ui.label(RichText::new(fname).strong().size(12.0).color(c.text));
                                ui.label(
                                    RichText::new(size_txt)
                                        .monospace()
                                        .size(11.0)
                                        .color(c.muted),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").clicked() {
                                            remove_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }
                }

                if !app.apk_install_results.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(tr(lang, "Hasil Sideload Terakhir:", "Last Sideload Results:"))
                            .size(11.8)
                            .strong()
                            .color(c.text_secondary),
                    );
                    ui.add_space(4.0);
                    for res in &app.apk_install_results {
                        subtle_card_frame(c).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if res.success {
                                    badge(ui, tr(lang, "SUKSES", "SUCCESS"), c.green, c.green_bg);
                                } else {
                                    badge(ui, tr(lang, "GAGAL", "FAILED"), c.red, c.red_bg);
                                }
                                ui.label(RichText::new(&res.file_name).strong().size(11.8))
                                    .on_hover_text(&res.source_path);
                                if res.split_count > 1 {
                                    badge(
                                        ui,
                                        &format!("{} split", res.split_count),
                                        c.blue,
                                        c.blue_bg,
                                    );
                                }
                                ui.label(
                                    RichText::new(&res.detail)
                                        .monospace()
                                        .size(10.8)
                                        .color(c.text_secondary),
                                );
                            });
                        });
                        ui.add_space(3.0);
                    }
                }
            });

            ui.add_space(12.0);

            // Card 2: 1-Click App APK Extractor (Pull APK from Android -> PC)
            card_frame(c).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    tool_icon(ui, ToolIconKind::Boxes, 32.0, c.blue, c.blue_bg, true);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "App APK Extractor (Tarik APK dari Perangkat ke Komputer)",
                                "App APK Extractor (Pull APKs from Device to PC)",
                            ))
                            .size(14.6)
                            .strong()
                            .color(c.text),
                        );
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Backup atau salin aplikasi terpasang (termasuk Split APK) dari HP ke folder Downloads/ColkeApp-Extracted-APKs — siap dipasang ke HP lain, STB, atau Car Head Unit.",
                                "Extract installed apps (including split APKs) to Downloads/ColkeApp-Extracted-APKs — ready to sideload onto another phone, STB, or Car Head Unit.",
                            ))
                            .size(11.4)
                            .color(c.text_secondary),
                        );
                    });
                    if app.apk_last_extract_dir.is_some() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(tr(lang, "Buka Folder Hasil Ekstrak", "Open Extracted Folder"))
                                .clicked()
                            {
                                open_last_extract = true;
                            }
                        });
                    }
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.apk_extract_search)
                            .desired_width(280.0)
                            .hint_text(tr(
                                lang,
                                "Cari nama aplikasi / package ID...",
                                "Search app name or package ID...",
                            )),
                    );
                    ui.checkbox(
                        &mut app.apk_extract_include_system,
                        tr(lang, "Sertakan aplikasi sistem", "Include system apps"),
                    );
                });

                ui.add_space(8.0);
                let q = app.apk_extract_search.trim().to_lowercase();
                let mut rows: Vec<(String, String, u64, bool)> = app
                    .packages
                    .iter()
                    .filter(|p| {
                        p.is_installed_u0
                            && !p.is_overlay_or_apex()
                            && (app.apk_extract_include_system || !p.is_system)
                            && (q.is_empty()
                                || p.package_name.to_lowercase().contains(&q)
                                || p.display_label().to_lowercase().contains(&q))
                    })
                    .map(|p| {
                        (
                            p.package_name.clone(),
                            p.display_label(),
                            p.apk_size_bytes,
                            p.is_system,
                        )
                    })
                    .collect();
                rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

                if rows.is_empty() {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Tidak ada paket yang cocok dengan pencarian.",
                            "No matching packages found.",
                        ))
                        .size(11.6)
                        .color(c.muted),
                    );
                } else {
                    for (pkg, lbl, size_bytes, is_sys) in rows.into_iter().take(40) {
                        subtle_card_frame(c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&lbl).strong().size(12.0));
                                        if is_sys {
                                            badge(
                                                ui,
                                                tr(lang, "SISTEM", "SYSTEM"),
                                                c.muted,
                                                c.bg_card,
                                            );
                                        } else {
                                            badge(
                                                ui,
                                                tr(lang, "PENGGUNA", "USER APP"),
                                                c.green,
                                                c.green_bg,
                                            );
                                        }
                                        if size_bytes > 0 {
                                            badge(
                                                ui,
                                                &format_bytes(size_bytes),
                                                c.blue,
                                                c.blue_bg,
                                            );
                                        }
                                    });
                                    ui.label(
                                        RichText::new(&pkg)
                                            .monospace()
                                            .size(10.6)
                                            .color(c.muted),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add_enabled(
                                                !busy,
                                                egui::Button::new(tr(
                                                    lang,
                                                    "Ekstrak APK",
                                                    "Extract APK",
                                                ))
                                                .small(),
                                            )
                                            .clicked()
                                        {
                                            extract_pkg = Some(pkg);
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }
                }
            });
        });

    if do_pick_files {
        for p in pick_local_apk_files() {
            if !app.apk_queue.contains(&p) {
                app.apk_queue.push(p);
            }
        }
    }
    if let Some(idx) = remove_idx
        && idx < app.apk_queue.len()
    {
        app.apk_queue.remove(idx);
    }
    if do_clear_queue {
        app.apk_queue.clear();
        app.apk_install_results.clear();
    }
    if do_install {
        app.trigger_install_apk_queue();
    }
    if let Some(pkg) = extract_pkg {
        app.trigger_extract_package_apk(pkg);
    }
    if open_last_extract && let Some(dir) = app.apk_last_extract_dir.as_ref() {
        reveal_in_file_manager(dir, false);
    }
}
